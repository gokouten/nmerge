//! 标记、转到定义和差异上下文。

use nmerge_core::{Comparison, Marker, Options, definition, word_at};

fn marker(text: &str) -> Marker {
    Marker { text: text.to_owned(), enabled: true, ..Marker::default() }
}

#[test]
fn markers_find_text_in_utf16_columns() {
    assert_eq!(marker("ab").find("😀ab\nAB ab", 10), [(0, 2..4), (1, 0..2), (1, 3..5)]);
    let exact = Marker { match_case: true, whole_word: true, ..marker("ab") };
    assert_eq!(exact.find("abc AB ab", 10), [(0, 7..9)]);
    assert_eq!(Marker { regex: true, ..marker(r"\d+") }.find("a12 b3", 1), [(0, 1..3)]);
    assert!(Marker { regex: true, ..marker("(") }.find("(", 10).is_empty());
}

#[test]
fn definitions_in_common_languages() {
    assert_eq!(word_at("let 变量 = foo;", 0, 11), Some("foo"));
    assert_eq!(word_at("a  b", 0, 2), None);
    let find = |text: &str, name: &str| definition(text, name, 0).map(|p| p.0);
    assert_eq!(find("foo();\npub fn foo() {\n}\n", "foo"), Some(1));
    assert_eq!(find("x = foo()\nclass Bar:\n    def foo(self):\n", "foo"), Some(2));
    assert_eq!(find("return foo(1);\nfoo(2);\nstatic int foo(int a)\n{\n", "foo"), Some(2));
    assert_eq!(find("foo(2)\nconst foo = () => 1\n", "foo"), Some(1));
    assert_eq!(find("foo(2);\n  foo(2);\n", "foo"), None);
}

#[test]
fn context_hides_the_same_lines_on_both_sides() {
    let lines = |n: u32| (0..n).map(|i| format!("l{i}\n")).collect::<String>();
    // 第 10 行改过，第 20 行前右侧多两行。
    let right = lines(30).replace("l10\n", "x\n").replace("l20\n", "new\nnew2\nl20\n");
    let c = Comparison::new(&lines(30), &right, &Options::default());
    let skips = c.skips(3);
    let left: Vec<_> = skips.iter().map(|s| s.left.clone()).collect();
    // 第一行留着，每处差异前后各三行；末尾空行也算一行。
    assert_eq!(left, [1..7, 14..17, 23..31]);
    assert_eq!(skips[2].right, 25..33);
    assert_eq!(skips[2].rows, 25..33);
    // 0 行时每段仍留第一行。
    assert_eq!(c.skips(0)[1].left, 12..20);
    assert!(Comparison::new("a\nb\nc\n", "a\nb\nc\n", &Options::default()).skips(0).is_empty());
}

#[test]
fn the_line_carrying_blank_rows_at_the_end_stays() {
    let c = Comparison::new("a\nb\nc\nd", "a\nb\nc\nd\ne", &Options::default());
    assert_eq!(c.skips(0)[0].left, 1..3);
}
