use std::{fs, sync::Arc, time::Instant};

use nmerge_core::*;
use proptest::prelude::*;

fn diff(a: &str, b: &str) -> Comparison {
    Comparison::new(a, b, &Options::default())
}

#[test]
fn identical_texts_have_no_differences() {
    let c = diff("a\nb\n", "a\nb\n");
    assert!(c.hunks.is_empty());
    assert_eq!((c.line_counts, c.rows), ([3, 3, 0], 3));
}

#[test]
fn a_changed_an_added_and_a_removed_line() {
    let c = diff("a\nb\nc\nd\ne\n", "a\nB\nc\nx\nd\n");
    let ranges: Vec<_> = c.hunks.iter().map(|h| (h.left.clone(), h.right.clone())).collect();
    assert_eq!(ranges, [(1..2, 1..2), (3..3, 3..4), (4..5, 5..5)]);
    // 左侧为多出的 x 补一行，右侧为少掉的 e 补一行。
    assert_eq!(c.ghosts(Side::Left), [Ghost { before_line: 3, rows: 1, hunk: 1 }]);
    assert_eq!(c.ghosts(Side::Right), [Ghost { before_line: 5, rows: 1, hunk: 2 }]);
    assert_eq!(c.rows, 7);
}

#[test]
fn rows_line_up_across_ghosts() {
    let c = diff("a\nb\nc", "a\nx\ny\nz\nc");
    assert_eq!(c.row_of(Side::Left, 2), 4);
    assert_eq!(c.row_of(Side::Right, 4), 4);
    assert_eq!(c.hunk_at(Side::Right, 2), Some(0));
    assert_eq!(c.hunk_at(Side::Left, 2), None);
}

#[test]
fn whitespace_case_and_blank_line_options() {
    let with = |o: Options, a: &str, b: &str| Comparison::new(a, b, &o).significant();
    let base = Options::default();
    let changes = Options { whitespace: Whitespace::IgnoreChanges, ..base };
    let all = Options { whitespace: Whitespace::IgnoreAll, ..base };
    assert_eq!(with(base, "a  b", "a b"), 1);
    assert_eq!(with(changes, "a  b  ", "a b"), 0);
    assert_eq!(with(changes, "ab", "a b"), 1);
    assert_eq!(with(all, "ab", " a b "), 0);
    assert_eq!(with(Options { ignore_case: true, ..base }, "Ab", "aB"), 0);
    let blank = Options { ignore_blank_lines: true, ..base };
    let c = Comparison::new("a\nb", "a\n\n\nb", &blank);
    assert_eq!((c.hunks.len(), c.significant()), (1, 0));
    assert_eq!(c.next(None, |_| true), None);
}

#[test]
fn inline_differences_count_utf16_columns() {
    let (l, r) = inline_diff("let 😀 = foo(1);", "let 😀 = bar(1);", &Options::default());
    assert_eq!((l, r), (vec![9..12], vec![9..12]));
    // 中文逐字比较。
    let (l, r) = inline_diff("对比文件", "对照文件", &Options::default());
    assert_eq!((l, r), (vec![1..2], vec![1..2]));
}

#[test]
fn next_and_previous_skip_and_filter() {
    let c = diff("a\nb\nc\nd\ne", "a\nB\nc\nd\nx\ne");
    assert_eq!(c.next(None, |_| true), Some(0));
    assert_eq!(c.next(Some(0), |_| true), Some(1));
    assert_eq!(c.next(Some(1), |_| true), None);
    assert_eq!(c.previous(None, |_| true), Some(1));
    assert_eq!(c.next(None, |h| h.left.is_empty()), Some(1));
    assert_eq!(c.ordinal(1), Some(2));
}

#[test]
fn mixed_line_endings_survive_an_edit() {
    let bytes = b"a\r\nb\nc\r\nd";
    let file = TextFile::decode(bytes).unwrap();
    assert!(file.is_mixed_eol());
    assert_eq!(file.eol(), Eol::CrLf);
    assert_eq!(file.encode(&file.text).unwrap(), bytes);
    assert_eq!(file.encode("a\nb\nnew\nc\nd").unwrap(), b"a\r\nb\nnew\r\nc\r\nd");
}

#[test]
fn encodings_round_trip() {
    let (gbk, _, _) = encoding_rs::GBK.encode("你好，世界。这是一个用来测试编码识别的文件。\r\n第二行内容\r\n");
    let utf16: Vec<u8> =
        [0xFF, 0xFE].into_iter().chain("中文\r\nb".encode_utf16().flat_map(u16::to_le_bytes)).collect();
    for bytes in [&gbk[..], &utf16, b"\xEF\xBB\xBFhi\n", b"plain", b""] {
        let file = TextFile::decode(bytes).unwrap();
        assert_eq!(file.encode(&file.text).unwrap(), bytes, "{}", file.encoding_name());
    }
    assert!(TextFile::decode(&gbk).unwrap().text.starts_with("你好"));
}

#[test]
fn unsafe_files_are_refused() {
    assert!(matches!(TextFile::decode(b"a\0b"), Err(LoadError::Binary)));
    let (gbk, _, _) = encoding_rs::GBK.encode("你好，世界。这是一个用来测试编码识别的文件。");
    let file = TextFile::decode(&gbk).unwrap();
    assert!(matches!(file.encode("emoji 😀 ไทย"), Err(SaveError::Unencodable(_))));
    // 截断的 UTF-16 无法还原，不允许保存。
    let broken = TextFile::decode(&[0xFF, 0xFE, 0x41, 0x00, 0x42]).unwrap();
    assert!(broken.is_lossy());
    assert!(matches!(broken.encode("x"), Err(SaveError::Lossy)));
}

#[test]
fn saving_replaces_the_file_and_leaves_no_temp() {
    let dir = std::env::temp_dir().join(format!("nmerge-test-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a.txt");
    fs::write(&path, "one\r\ntwo\r\n").unwrap();
    let (file, before) = TextFile::load(&path).unwrap();
    let after = file.save(&path, "one\nTWO!\n").unwrap();
    assert_ne!(before, after);
    assert_eq!(fs::read(&path).unwrap(), b"one\r\nTWO!\r\n");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    fs::remove_dir_all(&dir).unwrap();
}

#[cfg(unix)]
#[test]
fn saving_through_a_link_keeps_the_link() {
    let dir = std::env::temp_dir().join(format!("nmerge-link-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let (real, link) = (dir.join("real.txt"), dir.join("link.txt"));
    fs::write(&real, "a\n").unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let (file, _) = TextFile::load(&link).unwrap();
    file.save(&link, "b\n").unwrap();
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(fs::read(&real).unwrap(), b"b\n");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_large_file_compares_quickly() {
    let left: String = (0..200_000).map(|i| format!("line {i} some text here\n")).collect();
    let right: String = (0..200_000)
        .map(|i| if i % 100 == 0 { format!("line {i} other text here\n") } else { format!("line {i} some text here\n") })
        .collect();
    let start = Instant::now();
    let c = diff(&left, &right);
    let took = start.elapsed();
    assert_eq!(c.hunks.len(), 2_000);
    println!("20 万行、2000 处差异：{took:?}");
    assert!(took.as_secs() < 10);
}

/// 行的种类少，才会有大量相同行和各种边界。
fn text() -> impl Strategy<Value = String> {
    prop::collection::vec("[ab]{0,2}|中😀|  a", 0..12).prop_map(|l| l.join("\n"))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    fn copying_everything_makes_both_sides_equal(a in text(), b in text()) {
        let c = diff(&a, &b);
        let (l, r) = (lines_of(&a), lines_of(&b));
        prop_assert_eq!(&apply_edits(&b, &copy_all(&c, &[&l, &r], Side::Left, Side::Right)), &a);
        prop_assert_eq!(&apply_edits(&a, &copy_all(&c, &[&l, &r], Side::Right, Side::Left)), &b);
    }

    #[test]
    fn copying_one_by_one_makes_both_sides_equal(a in text(), b in text()) {
        let mut right = b;
        for _ in 0..50 {
            let c = diff(&a, &right);
            if c.hunks.is_empty() { break; }
            let edit = copy_hunks(&c, &[&lines_of(&a), &lines_of(&right)], [0], Side::Left, Side::Right).remove(0);
            right = apply_edits(&right, &[edit]);
        }
        prop_assert_eq!(right, a);
    }

    #[test]
    fn both_sides_have_the_same_height(a in text(), b in text()) {
        let c = diff(&a, &b);
        for side in [Side::Left, Side::Right] {
            let ghosts: u32 = c.ghosts(side).iter().map(|g| g.rows).sum();
            prop_assert_eq!(c.line_counts[side.index()] + ghosts, c.rows);
        }
    }

    #[test]
    fn line_endings_round_trip(s in "[ab\r\n]{0,20}") {
        let file = TextFile::decode(s.as_bytes()).unwrap();
        prop_assert_eq!(file.encode(&file.text).unwrap(), s.as_bytes());
    }
}

#[test]
fn numbers_comments_and_the_last_line_break_can_be_ignored() {
    let base = Options::default();
    let count = |o: Options, a: &str, b: &str, ext: &str| {
        let context = Context { comments: CommentStyle::of_extension(ext), ..Context::default() };
        Comparison::with_context(a, b, &o, &context).significant()
    };
    assert_eq!(count(Options { ignore_numbers: true, ..base }, "v12 a", "v3 a", ""), 0);
    assert_eq!(count(Options { ignore_missing_trailing_eol: true, ..base }, "a\n", "a", ""), 0);
    assert_eq!(count(base, "a\n", "a", ""), 1);
    let comments = Options { ignore_comments: true, ..base };
    assert_eq!(count(comments, "x = 1; // one\n", "x = 1; // 1\n", "rs"), 0);
    assert_eq!(count(comments, "a\n/* old\ntext */\nb", "a\n/* new */\nb", "c"), 0);
    // 字符串里的不是注释。
    assert_eq!(count(comments, "u = \"http://a\"", "u = \"http://b\"", "js"), 1);
    assert_eq!(count(comments, "x = 1 # one", "x = 2 # one", "py"), 1);
    assert_eq!(count(comments, "a // b", "a // c", "txt"), 1);
}

#[test]
fn line_endings_count_unless_ignored() {
    let (a, b) = (TextFile::decode(b"a\r\nb\nc\n").unwrap(), TextFile::decode(b"a\nb\nc").unwrap());
    let context = Context { eols: Some([a.eols(&a.text), b.eols(&b.text)]), ..Context::default() };
    let count = |o: Options| Comparison::with_context(&a.text, &b.text, &o, &context).significant();
    assert_eq!(count(Options::default()), 2);
    let eol = Options { ignore_eol: true, ..Options::default() };
    assert_eq!(count(eol), 1);
    assert_eq!(count(Options { ignore_missing_trailing_eol: true, ..eol }), 0);
}

#[test]
fn copied_lines_bring_their_line_endings() {
    let mut file = TextFile::decode(b"a\nb\nc\n").unwrap();
    file.adopt_eols("a\nB\nc\n", &[(1, vec![Eol::CrLf])]);
    assert!(file.is_converted());
    assert_eq!(file.encode("a\nB\nc\n").unwrap(), b"a\nB\r\nc\n");
    assert_eq!(file.encode("new\na\nB\nc\n").unwrap(), b"new\na\nB\r\nc\n");
    file.adopt_eols("a\nB\nc\n", &[(1, vec![Eol::Lf])]);
    assert_eq!(file.eols("a\nB\nc\n"), Eols::All(Eol::Lf));
}

#[test]
fn a_chosen_encoding_reads_and_writes() {
    let (gbk, _, _) = encoding_rs::GBK.encode("中文");
    let mut file = TextFile::decode_as(&gbk, Some("GBK")).unwrap();
    assert_eq!(file.text, "中文");
    file.set_encoding("UTF-8", true);
    assert_eq!(file.encode("中文").unwrap(), "\u{feff}中文".as_bytes());
    for (name, _) in ENCODINGS {
        file.set_encoding(name, false);
        assert_eq!(file.encoding(), *name);
    }
}

#[test]
fn a_plugin_changes_what_is_compared_but_not_what_is_shown() {
    use nmerge_core::{Context, PluginKind, Plugins};
    let texts = ["1 same\n2 old\n3 c\n", "7 same\n8 new\n9 c\n", "4 same\n5 mid\n6 c\n"];
    let read = Plugins::default().apply_all(PluginKind::Prediff, "IgnoreLineNumbers", texts, Side::all(true)).unwrap();
    let context = Context { read_as: Some(Arc::new(read)), ..Context::default() };
    let two = Comparison::with_context(texts[0], texts[1], &Options::default(), &context);
    assert_eq!(two.hunks.iter().map(|h| (h.left.clone(), h.right.clone())).collect::<Vec<_>>(), [(1..2, 1..2)]);
    let three = Comparison::three_way([texts[0], texts[2], texts[1]], &Options::default(), None, &[], &context);
    assert_eq!(three.hunks.len(), 1);
    // 只用来对齐时，对上的行仍要比较原文。
    let align = Context { align_as: context.read_as, ..Context::default() };
    let aligned = Comparison::with_context("0 x\n1 a\n2 b\n", "5 a\n2 b\n", &Options::default(), &Context {
        align_as: Some(Arc::new(["x\na\nb\n".into(), "a\nb\n".into(), String::new()])),
        ..Context::default()
    });
    assert_eq!(aligned.hunks.iter().map(|h| (h.left.clone(), h.right.clone())).collect::<Vec<_>>(), [(0..1, 0..0), (1..2, 0..1)]);
    assert_eq!(Comparison::with_context(texts[0], texts[1], &Options::default(), &align).hunks.len(), 3);
}

#[test]
fn a_file_may_name_its_own_encoding() {
    let gbk = |head: &str| [head.as_bytes(), b"\xc4\xe3\xba\xc3"].concat();
    for head in ["<?xml version=\"1.0\" encoding=\"gb2312\"?>", "<meta charset=gbk>", "<meta http-equiv=x content=\"text/html; charset=gbk\">", "#pragma code_page(936)\n"] {
        let file = TextFile::decode(&gbk(head)).unwrap();
        assert!(file.encoding() == "GBK" && file.text.ends_with("你好"), "{head}");
    }
}
