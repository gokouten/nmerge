//! 三路对比、自动合并和冲突文件。

use nmerge_core::{Comparison, Context, Odd, Options, Side, apply_edits, auto_merge, conflicts, copy_all, lines_of};
use proptest::prelude::*;

fn three(l: &str, m: &str, r: &str) -> Comparison {
    Comparison::three_way([l, m, r], &Options::default(), None, &Context::default())
}

/// 自动合并后中间的文本。
fn merged(l: &str, m: &str, r: &str) -> String {
    let c = three(l, m, r);
    let (_, edits) = auto_merge(&c, &[&lines_of(l), &lines_of(r), &lines_of(m)]);
    apply_edits(m, &edits)
}

#[test]
fn says_which_side_changed() {
    let c = three("A\nb\nc\nd\nE\nf\ng1\n", "a\nb\nc\nd\ne\nf\ng\n", "a\nb\nC\nd\nE\nf\ng2\n");
    let odd: Vec<_> = c.hunks.iter().map(|h| h.odd).collect();
    assert_eq!(odd, [Odd::One(Side::Left), Odd::One(Side::Right), Odd::One(Side::Middle), Odd::All]);
    assert_eq!(c.rows, 8);
}

#[test]
fn takes_changes_from_both_sides_and_leaves_conflicts() {
    assert_eq!(merged("x\na\nb\nc\n", "a\nb\nc\n", "a\nb\nc\nd\n"), "x\na\nb\nc\nd\n");
    assert_eq!(merged("a\nsame\nc\n", "a\nb\nc\n", "a\nsame\nc\n"), "a\nsame\nc\n");
    assert_eq!(merged("a\n1\nc\n", "a\nb\nc\n", "a\n2\nc\n"), "a\nb\nc\n");
    // 同一个地方各插入一行，不知道谁先谁后。
    assert_eq!(merged("a\n1\nb\n", "a\nb\n", "a\n2\nb\n"), "a\nb\n");
}

#[test]
fn a_line_changed_on_both_sides_marks_all_three_inline() {
    let c = three("let a = 1;\n", "let a = 0;\n", "let b = 0;\n");
    let spans = |s| c.inline(s).iter().map(|s| s.columns.clone()).collect::<Vec<_>>();
    assert_eq!((spans(Side::Left), spans(Side::Right)), (vec![8..9], vec![4..5]));
    assert_eq!(spans(Side::Middle), [4..5, 8..9]);
}

#[test]
fn hides_the_same_lines_in_all_panes() {
    let same: String = (0..20).map(|i| format!("{i}\n")).collect();
    let c = three(&format!("x\n{same}"), &same, &format!("{same}y\n"));
    let skips = c.skips(2);
    assert_eq!(skips.len(), 1);
    assert_eq!((&skips[0].left, &skips[0].middle, &skips[0].right), (&(3..19), &(2..18), &(2..18)));
}

#[test]
fn splits_a_conflicted_file() {
    let found = conflicts("a\n<<<<<<< HEAD\nx\n||||||| base\nb\n=======\ny\n>>>>>>> feature\nc\n").unwrap();
    assert_eq!(found.ours, ("HEAD".to_owned(), "a\nx\nc\n".to_owned()));
    assert_eq!(found.base, Some(("base".to_owned(), "a\nb\nc\n".to_owned())));
    assert_eq!(found.theirs, ("feature".to_owned(), "a\ny\nc\n".to_owned()));
    // 正文里的等号分隔线不是标记；没写祖先就没有祖先。
    let found = conflicts("t\n=======\n<<<<<<< a\n1\n=======\n2\n>>>>>>> b\n").unwrap();
    assert_eq!((found.ours.1.as_str(), found.base), ("t\n=======\n1\n", None));
    assert_eq!(conflicts("<<<<<<< a\n1\n"), None);
    assert_eq!(conflicts("plain\n"), None);
}

fn text() -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(vec!["a\n", "b\n", "c\n", "\n", "d\n"]), 0..12).prop_map(|v| v.concat())
}

proptest! {
    #[test]
    fn every_pane_fills_the_same_rows(l in text(), m in text(), r in text()) {
        let c = three(&l, &m, &r);
        let texts = [lines_of(&l), lines_of(&r), lines_of(&m)];
        for side in [Side::Left, Side::Middle, Side::Right] {
            let ghosts: u32 = c.ghosts(side).iter().map(|g| g.rows).sum();
            prop_assert_eq!(c.line_counts[side.index()] + ghosts, c.rows);
        }
        // 差异之外的行三栏都相同，而且落在同一行上。
        for line in 0..texts[2].len() as u32 {
            if c.hunk_at(Side::Middle, line).is_some() {
                continue;
            }
            let row = c.row_of(Side::Middle, line);
            for side in [Side::Left, Side::Right] {
                let other = c.line_at(side, row);
                prop_assert_eq!(texts[side.index()][other as usize], texts[2][line as usize]);
                prop_assert_eq!(c.row_of(side, other), row);
            }
        }
    }

    #[test]
    fn copying_everything_makes_two_panes_equal(l in text(), m in text(), r in text()) {
        let c = three(&l, &m, &r);
        let (tl, tr, tm) = (lines_of(&l), lines_of(&r), lines_of(&m));
        prop_assert_eq!(apply_edits(&m, &copy_all(&c, &[&tl, &tr, &tm], Side::Left, Side::Middle)), l.clone());
        prop_assert_eq!(apply_edits(&l, &copy_all(&c, &[&tl, &tr, &tm], Side::Right, Side::Left)), r);
    }

    #[test]
    fn merging_an_unchanged_side_gives_the_other(l in text(), m in text()) {
        prop_assert_eq!(merged(&l, &m, &m), l.clone());
        prop_assert_eq!(merged(&m, &m, &l), l);
    }
}
