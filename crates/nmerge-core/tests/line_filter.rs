//! 行过滤器。

use nmerge_core::{Comparison, Eols, Eol, LineFilter, Lines, Options, Side, Skip, lines_of};

const LEFT: &str = "one\ntwo words\nold\nsame 12\nonly left\nend";
const RIGHT: &str = "one\ntwo words\nnew\nsame 12\nend";

/// 留下的行：对齐后的行号。
fn kept(filter: &str) -> Vec<usize> {
    let comparison = Comparison::new(LEFT, RIGHT, &Options::default());
    let (left, right) = (lines_of(LEFT), lines_of(RIGHT));
    let eols = [Eols::All(Eol::CrLf), Eols::All(Eol::Lf), Eols::All(Eol::Lf)];
    let cell = |side: Side, line: u32, column: u32| {
        let text = if side == Side::Left { &left } else { &right };
        text[line as usize].split(' ').nth(column as usize).map(str::to_owned)
    };
    let lines = Lines { comparison: &comparison, texts: [&left, &right, &[]], eols: &eols, bookmarks: [vec![1], vec![], vec![]], cell: &cell };
    let keeps = LineFilter::parse(filter).unwrap().keeps(&lines);
    (0..keeps.len()).filter(|&i| keeps[i]).collect()
}

#[test]
fn text_and_patterns() {
    assert_eq!(kept(""), [0, 1, 2, 3, 4, 5]);
    assert_eq!(kept("OLD"), [2]);
    assert_eq!(kept("new"), [2]);
    assert_eq!(kept("!o"), [3, 5]);
    assert_eq!(kept("/^(one|end)$/"), [0, 5]);
    assert_eq!(kept("o | !/w/"), [0, 4]);
    assert!(LineFilter::parse("/(/").is_err());
}

#[test]
fn conditions() {
    assert_eq!(kept("le:Different"), [2, 4]);
    assert_eq!(kept("le:rightMissing"), [4]);
    assert_eq!(kept("le:leftLine != rightLine"), [2]);
    assert_eq!(kept("le:WordCount = 2 and Identical"), [1, 3]);
    assert_eq!(kept("le:number(Column2) > 10"), [3]);
    assert_eq!(kept("le:Bookmarked"), [1]);
    assert_eq!(kept("le:contains(Line, \"o\") | le:LineNumber <= 2"), [0, 1]);
    // 最后一行没有换行。
    assert_eq!(kept("le:leftEOL = \"CRLF\""), [0, 1, 2, 3, 4]);
    assert_eq!(kept("le:matches(regexReplace(Line, \"t.o\", \"9\"), \"^9\")"), [1]);
    assert!(LineFilter::parse("le:Size > 1").is_err());
}

#[test]
fn found_lines_can_be_refined() {
    assert_eq!(kept("le:Different | first:1"), [2]);
    assert_eq!(kept("le:Different | last:1 | context:1"), [3, 4, 5]);
    assert_eq!(kept("after:4"), [4, 5]);
    assert!(LineFilter::parse("first:x").is_err());
}

#[test]
fn hidden_rows_become_skips() {
    let comparison = Comparison::new(LEFT, RIGHT, &Options::default());
    let skips = comparison.hide(&[true, true, false, false, true, true]);
    // 第一行留着；左侧藏两行时右侧只有一行，另一行是补的。
    assert_eq!(skips, [
        Skip { left: 1..2, right: 1..2, middle: 0..0, rows: 1..2 },
        Skip { left: 4..6, right: 4..5, middle: 0..0, rows: 4..6 },
    ]);
}
