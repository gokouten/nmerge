use nmerge_core::{Comparison, Context, Labels, MergeResult, Options, Origin, Side, apply_edits, conflicts, lines_of};
use proptest::prelude::*;

const LABELS: Labels = Labels { conflict: "<冲突>", unresolved: "<没选>", nothing: "<没有行>" };

/// 三份原文、对比，和跟着编辑走的结果文字。
struct Session {
    texts: [String; 3],
    comparison: Comparison,
    result: MergeResult,
    now: String,
}

impl Session {
    fn new(left: &str, middle: &str, right: &str) -> Session {
        let comparison = Comparison::three_way([left, middle, right], &Options::default(), None, &[], &Context::default());
        let result = MergeResult::new(&comparison, Side::Middle, LABELS);
        let texts = [left, right, middle].map(str::to_owned);
        let mut session = Session { texts, comparison, result, now: String::new() };
        session.now = session.with(|s, texts| s.result.text(&s.comparison, texts));
        session
    }

    fn with<T>(&mut self, f: impl FnOnce(&mut Session, &[&[&str]]) -> T) -> T {
        let texts = self.texts.clone();
        let lines = texts.each_ref().map(|t| lines_of(t));
        f(self, &lines.each_ref().map(|t| &t[..]))
    }

    fn toggle(&mut self, hunk: usize, side: Side) {
        let edits = self.with(|s, texts| s.result.toggle(hunk, side, &s.comparison, texts, &s.now.clone()));
        self.now = apply_edits(&self.now, &edits);
    }

    fn resolve(&mut self) -> usize {
        let (count, edits) = self.with(|s, texts| s.result.resolve(&s.comparison, texts, &s.now.clone()));
        self.now = apply_edits(&self.now, &edits);
        count
    }

    fn output(&mut self) -> String {
        let names = ["theirs", "mine", "base"].map(str::to_owned);
        self.with(|s, texts| s.result.output(&s.comparison, texts, &s.now, &names)).text
    }

    /// 每一行的来历都要和文字对得上。
    fn check(&mut self) {
        self.with(|s, texts| {
            let shown: Vec<&str> = s.now.split('\n').collect();
            assert_eq!(shown.len(), s.result.lines().len(), "{:?}", s.now);
            for (line, text) in s.result.lines().iter().zip(shown) {
                match line.origin {
                    Origin::From(side, l) => assert_eq!(text, texts[side.index()][l as usize]),
                    Origin::Unresolved => assert!([LABELS.conflict, LABELS.unresolved].contains(&text)),
                    Origin::Nothing => assert_eq!(text, LABELS.nothing),
                    Origin::Edited => {}
                }
            }
        });
    }
}

#[test]
fn choosing_toggles_and_keeps_the_order_of_choosing() {
    let mut s = Session::new("a\nL\nz\n", "a\nM\nz\n", "a\nR\nz\n");
    assert_eq!(s.now, "a\n<冲突>\nz\n");
    s.toggle(0, Side::Right);
    s.toggle(0, Side::Left);
    assert_eq!(s.now, "a\nR\nL\nz\n");
    s.toggle(0, Side::Right);
    assert_eq!(s.now, "a\nL\nz\n");
    s.toggle(0, Side::Left);
    assert_eq!(s.now, "a\n<冲突>\nz\n");
    assert_eq!(s.result.unresolved(), [0]);
}

#[test]
fn deleting_a_side_leaves_a_placeholder_that_is_not_saved() {
    let mut s = Session::new("a\nz\n", "a\nM\nz\n", "a\nM\nz\n");
    assert_eq!(s.now, "a\n<没选>\nz\n");
    assert_eq!(s.resolve(), 1);
    assert_eq!(s.now, "a\n<没有行>\nz\n");
    assert_eq!(s.output(), "a\nz\n");
}

#[test]
fn unresolved_conflicts_are_saved_with_markers_that_open_again() {
    let (left, middle, right) = ("a\nL\nz\n1\n", "a\nM\nz\n2\n", "a\nR\nz\n2\n");
    let mut s = Session::new(left, middle, right);
    let saved = s.output();
    assert_eq!(saved, "a\n<<<<<<< mine\nR\n||||||| base\nM\n=======\nL\n>>>>>>> theirs\nz\n1\n");
    let parts = conflicts(&saved).unwrap();
    assert_eq!((parts.ours.1.as_str(), parts.theirs.1.as_str()), ("a\nR\nz\n1\n", "a\nL\nz\n1\n"));
}

#[test]
fn typing_is_kept_except_on_placeholders() {
    let mut s = Session::new("a\nL\nz\n", "a\nM\nz\n", "a\nR\nz\n");
    let old = s.now.clone();
    assert!(s.result.typed(&old, "a\n<冲x突>\nz\n").is_err());
    s.toggle(0, Side::Left);
    let old = s.now.clone();
    s.now = "a\nmine\nand more\nz\n".to_owned();
    s.result.typed(&old, &s.now).unwrap();
    s.check();
    assert_eq!(s.output(), "a\nmine\nand more\nz\n");
    // 整处都删掉以后，还能再选回来。
    let old = s.now.clone();
    s.now = "a\nz\n".to_owned();
    s.result.typed(&old, &s.now).unwrap();
    s.toggle(0, Side::Right);
    assert_eq!(s.now, "a\nL\nR\nz\n");
    s.check();
}

proptest! {
    #[test]
    fn everything_taken_from_one_side_is_that_side(
        texts in prop::array::uniform3(prop::collection::vec("[abc]", 0..7).prop_map(|l| l.join("\n"))),
        order in prop::collection::vec((0_usize..6, 0_usize..3), 0..12),
    ) {
        let [left, middle, right] = &texts;
        let mut s = Session::new(left, middle, right);
        s.check();
        // 随便点一通，来历始终对得上。
        let hunks = s.comparison.hunks.len();
        for (hunk, side) in order {
            if hunk < hunks {
                s.toggle(hunk, Side::all(true)[side]);
                s.check();
            }
        }
        // 每处都只留右侧，存出来就是右侧的文件。
        for hunk in 0..hunks {
            for &side in Side::all(true) {
                if s.result.chosen(hunk).contains(&side) != (side == Side::Right) {
                    s.toggle(hunk, side);
                }
            }
        }
        s.check();
        let saved = s.output();
        prop_assert_eq!(&saved, right);
    }
}
