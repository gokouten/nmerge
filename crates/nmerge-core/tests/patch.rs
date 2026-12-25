//! 用系统的 `patch` 和 `diff` 检验补丁，以及对齐、移动的块和报告。

use std::{fs, process::Command};

use nmerge_core::{Comparison, Context, Options, PatchFile, PatchStyle, Side, TextFile, html_report, patch};

fn file(name: &str, text: &str) -> PatchFile {
    PatchFile { name: name.to_owned(), time: String::new(), file: Some(TextFile::decode(text.as_bytes()).unwrap()) }
}

const CASES: [(&str, &str); 9] = [
    ("a\nb\nc\nd\ne\nf\ng\nh\ni\nj\n", "a\nB\nc\nd\ne\nf\ng\nh\nx\ni\nj\n"),
    ("a\nb\n", "a\nb"),
    ("a\nb", "a\nb\n"),
    ("a\nb", "a\nb\nc"),
    ("a\nb\nc", "a\n"),
    ("a\n", "x\na\n"),
    ("a\nb\nc\n", "b\nc\n"),
    ("a\nb\nc\nd\ne\nf\ng\nh\ni\nj\n", "A\nb\nc\nd\ne\nf\ng\nh\ni\nJ\n"),
    ("one", "two"),
];

/// 打上补丁后左侧要变成右侧。
#[test]
fn patches_apply_in_every_style() {
    if Command::new("patch").arg("--version").output().is_err() {
        eprintln!("没有 patch 命令，跳过");
        return;
    }
    // macOS 自带的 patch 很旧，上下文格式里省掉没改的一半（GNU diff 也这样写）时会打错位置，
    // 也不认“文件末尾没有换行”的说明，所以那里不验上下文格式。
    let version = Command::new("patch").arg("--version").output().unwrap().stdout;
    let gnu = String::from_utf8_lossy(&version).contains("GNU");
    let dir = std::env::temp_dir().join(format!("nmerge-patch-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    for (n, (left, right)) in CASES.iter().enumerate() {
        for style in [PatchStyle::Normal, PatchStyle::Context, PatchStyle::Unified] {
            for context in [0, 1, 3] {
                // GNU patch 认不出自家 diff -C0 的某些结果，这一种不验。
                if style == PatchStyle::Context && (context == 0 || !gnu) {
                    continue;
                }
                let text = patch(&[file("a.txt", left), file("a.txt", right)], style, context, &Options::default());
                let (target, input) = (dir.join("a.txt"), dir.join("a.patch"));
                fs::write(&target, left).unwrap();
                fs::write(&input, &text).unwrap();
                // Windows 上的 patch 不加 --binary 就读不了 LF 换行的补丁。
                let out = Command::new("patch").arg("--binary").arg(&target).arg(&input).output().unwrap();
                let after = fs::read_to_string(&target).unwrap();
                assert_eq!(after, *right, "例 {n} {style:?} {context}\n{text}\n{}", String::from_utf8_lossy(&[out.stdout, out.stderr].concat()));
            }
        }
    }
}

#[test]
fn equal_files_give_no_patch() {
    assert_eq!(patch(&[file("a", "x\n"), file("b", "x\n")], PatchStyle::Unified, 3, &Options::default()), "");
}

#[test]
fn a_missing_file_is_written_as_dev_null() {
    let none = PatchFile { name: "b".into(), ..PatchFile::default() };
    let text = patch(&[none, file("b", "x\n")], PatchStyle::Unified, 3, &Options::default());
    assert_eq!(text, "--- /dev/null\n+++ b\n@@ -0,0 +1 @@\n+x\n");
}

#[test]
fn similar_lines_are_paired() {
    let left = "start\nlet total = count + 1;\nend\n";
    let right = "start\n// 完全不相干的一行\nlet total = count + 2;\nend\n";
    let options = Options { align_similar: true, ..Options::default() };
    let c = Comparison::new(left, right, &options);
    let ranges: Vec<_> = c.hunks.iter().map(|h| (h.left.clone(), h.right.clone())).collect();
    assert_eq!(ranges, [(1..1, 1..2), (1..2, 2..3)]);
    // 对齐以后，两侧相同的行仍在同一行。
    assert_eq!(c.row_of(Side::Left, 2), c.row_of(Side::Right, 3));
}

#[test]
fn moved_lines_are_found() {
    let options = Options { moved_blocks: true, ..Options::default() };
    let c = Comparison::new("m1\nm2\na\nb\nc\n", "a\nb\nc\nm1\nm2\n", &options);
    assert_eq!(c.moves.len(), 1);
    assert_eq!((c.moves[0].left.clone(), c.moves[0].right.clone()), (0..2, 3..5));
}

#[test]
fn line_breaks_can_count_as_spaces() {
    let (left, right) = ("one two\nthree four\nend\n", "one\ntwo three four\nend\n");
    let options = Options { ignore_line_breaks: true, ..Options::default() };
    assert_eq!(Comparison::new(left, right, &options).significant(), 0);
    assert_eq!(Comparison::new(left, "one\ntwo three five\nend\n", &options).significant(), 1);
}

#[test]
fn the_report_escapes_text_and_leaves_out_far_lines() {
    let same: String = (0..20).map(|i| format!("line {i}\n")).collect();
    let (left, right) = (format!("{same}<b>\n"), format!("{same}<i>\n"));
    let c = Comparison::new(&left, &right, &Options::default());
    let html = html_report(&[(Side::Left, "l", &left), (Side::Right, "r", &right)], &c, Some(2));
    assert!(html.contains("&lt;<span class=\"w\">b</span>&gt;"));
    assert!(html.contains("省略 18 行") && !html.contains("line 5<"));
}

#[test]
fn moved_lines_are_found_between_neighbours_of_three() {
    let options = Options { moved_blocks: true, ..Options::default() };
    let texts = ["m1\nm2\na\nb\nc\n", "a\nb\nc\nm1\nm2\n", "a\nm1\nm2\nb\nc\n"];
    let c = Comparison::three_way(texts, &options, None, &[], &Context::default());
    let moves: Vec<_> = c.moves.iter().map(|m| (m.sides(), m.left.clone(), m.middle.clone(), m.right.clone())).collect();
    assert_eq!(moves.len(), 2);
    assert_eq!(moves[0], ([Side::Left, Side::Middle], 0..2, 3..5, 0..0));
    assert_eq!(moves[1].0, [Side::Middle, Side::Right]);
    assert_eq!(c.moved_line(Side::Left, 1, Side::Middle), Some(4));
    assert_eq!(c.moved_line(Side::Left, 1, Side::Right), None);
}
