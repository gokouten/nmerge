use std::sync::Arc;

use nmerge_core::{Comparison, Context, Options, Replacement, Rules};

/// 差异数，和其中计数的。
fn count(l: &str, r: &str, lines: &[&str], pairs: &[Replacement]) -> (usize, usize) {
    let context = Context { rules: Arc::new(Rules::new(lines.iter().copied(), pairs)), ..Context::default() };
    let c = Comparison::with_context(l, r, &Options::default(), &context);
    (c.hunks.len(), c.significant())
}

#[test]
fn lines_that_match_are_not_compared() {
    let (l, r) = ("a\n# one\nb\nx", "a\n# two\n# three\nb\ny");
    assert_eq!(count(l, r, &[], &[]), (2, 2));
    assert_eq!(count(l, r, &["^#"], &[]), (2, 1));
    // 写错的不管用，也不碍事。
    assert_eq!(count(l, r, &["(", "", "^#", "^[xy]$"], &[]), (2, 0));
}

#[test]
fn listed_changes_do_not_count() {
    let pair = |find: &str, with: &str| Replacement { find: find.into(), with: with.into(), enabled: true, ..Replacement::default() };
    let (l, r) = ("old_name(1)\nz", "NEW.(1)\nz");
    assert_eq!(count(l, r, &[], &[pair("old_name", "NEW.")]), (1, 0));
    // 不是正则时，点就是点，$ 也不特别。
    assert_eq!(count("a.b", "$1", &[], &[pair("a.b", "$1")]), (1, 0));
    assert_eq!(count("axb", "$1", &[], &[pair("a.b", "$1")]), (1, 1));
    let regex = Replacement { regex: true, ..pair(r"v(\d+)\.\d+", "v$1") };
    assert_eq!(count("v1.2", "v1.7", &[], &[regex.clone()]), (1, 0));
    assert_eq!(count("v1.2", "v2.7", &[], &[regex]), (1, 1));
    let off = Replacement { enabled: false, ..pair("a", "b") };
    assert_eq!(count("a", "b", &[], &[off]), (1, 1));
    let word = Replacement { whole_word: true, match_case: true, ..pair("a", "b") };
    assert_eq!(count("a ab", "b ab", &[], &[word.clone()]), (1, 0));
    assert_eq!(count("A", "b", &[], &[word]), (1, 1));
}
