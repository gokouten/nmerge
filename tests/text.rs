//! 文本对比里较晚加上的功能：标记、转到定义、补丁、备份等。

mod common;

use std::{fs, time::Duration};

use common::open;
use nsh_testing::DialogAnswer;

#[test]
fn line_breaks_as_spaces_and_the_context_menu_items() {
    let mut t = open("breaks", "one two\nthree\n", "one\ntwo three\n");
    t.see("有 1 处差异");
    t.keys(&["mod+,"]);
    t.app.press("role:button[比较]").unwrap();
    t.app.press("role:checkbox[把换行当作空格]").unwrap();
    t.app.press("role:button[确定]").unwrap();
    t.see("完全相同");
}

#[test]
fn context_keeps_navigation_and_editing_working() {
    let left: String = (1..=200).map(|i| format!("line {i}\n")).collect();
    let right = left.replace("line 50\n", "x\n").replace("line 150\n", "y\nz\n");
    let mut t = open("context", &left, &right);
    t.see("有 2 处差异");
    t.choose(&["视图(V)", "差异上下文(D)", "3 行(3)"]);
    t.keys(&["alt+down", "alt+down"]);
    t.see("第 2 处差异（共 2 处）");
    t.see("行：150  列：1/9");
    // 转到藏起来的行，那一段会展开。
    t.keys(&["mod+g"]);
    t.app.clear("转到").unwrap();
    t.app.type_text("转到", "100").unwrap();
    t.app.submit("转到").unwrap();
    t.see("行：100  列：1/9");
    t.keys(&["alt+down", "alt+right"]);
    t.see("有 1 处差异");
}

#[test]
fn undoing_a_copy_brings_back_the_line_endings() {
    let mut t = open("undoeol", "same\n", "same\n");
    t.see("完全相同");
    t.left = t.left.with_file_name("l.txt");
    t.right = t.right.with_file_name("r.txt");
    fs::write(&t.left, "a\r\nb\r\nc\r\n").unwrap();
    fs::write(&t.right, "a\nx\nc\n").unwrap();
    let answered = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let answer = answered.clone();
    t.app.on_dialog(move |_| {
        answer.store(true, std::sync::atomic::Ordering::SeqCst);
        DialogAnswer::Press("不忽略".to_owned())
    });
    let uris = [&t.left, &t.right].map(|p| format!("file://{}", p.display())).to_vec();
    t.app.drop_files("左侧", uris).unwrap();
    // 差异数先显示，然后才问；问的时候快捷键不管用，要等答完。
    t.app.wait_until("答完", std::time::Duration::from_secs(5), |_| answered.load(std::sync::atomic::Ordering::SeqCst)).unwrap();
    t.app.settle();
    t.see("有 1 处差异");
    t.keys(&["alt+down", "alt+right"]);
    t.see("完全相同");
    t.keys(&["mod+z"]);
    t.see("有 1 处差异");
    // 换行符也回去了，所以没有要保存的。
    t.keys(&["mod+s"]);
    t.app.settle();
    assert_eq!(fs::read_to_string(&t.right).unwrap(), "a\nx\nc\n");
    t.keys(&["mod+y"]);
    t.see("完全相同");
    t.save("r.txt");
    assert_eq!(fs::read_to_string(&t.right).unwrap(), "a\r\nb\r\nc\r\n");
}

#[test]
fn saving_leaves_a_backup() {
    let mut t = open("backup", "a\n", "b\n");
    t.see("有 1 处差异");
    t.keys(&["alt+down", "alt+right"]);
    t.see("完全相同");
    t.save("right.txt");
    assert_eq!(fs::read_to_string(t.right.with_file_name("right.txt.bak")).unwrap(), "b\n");
    assert_eq!(fs::read_to_string(&t.right).unwrap(), "a\n");
}

#[test]
fn goes_to_a_definition() {
    let mut t = open("definition", "run();\n\nfn run() {}\n", "");
    t.see("有 1 处差异");
    t.keys(&["f12"]);
    t.see("行：3  列：7/12");
}

#[test]
fn markers_are_kept_until_deleted() {
    let mut t = open("markers", "todo: one\n", "todo: two\n");
    t.see("有 1 处差异");
    t.keys(&["mod+shift+m"]);
    t.see("启用标记");
    // 清单空着时不用先按“新建”。
    t.app.type_text("查找内容", "to(").unwrap();
    t.app.press("role:checkbox[正则表达式]").unwrap();
    t.see("正则表达式有误");
    t.app.type_text("查找内容", "to(do)").unwrap();
    t.see("to(do)");
    t.app.press("role:button[确定]").unwrap();
    t.keys(&["mod+shift+m"]);
    t.see("to(do)");
    t.app.press("role:button[删除]").unwrap();
    t.app.press("role:button[确定]").unwrap();
    t.keys(&["mod+shift+m"]);
    t.see("启用标记");
    assert!(!t.app.screen().texts().iter().any(|x| *x == "to(do)"));
}

#[test]
fn writes_a_unified_patch_and_a_report() {
    let mut t = open("output", "a\nb\n", "a\nc\n");
    t.see("有 1 处差异");
    let out = |name: &str| t.left.with_file_name(name);
    let (patch, report) = (out("p.patch"), out("r.html"));
    t.choose(&["工具(T)", "生成补丁(G)..."]);
    t.app.press("role:checkbox[复制到剪贴板]").unwrap();
    t.app.press("样式").unwrap();
    t.app.press("统一格式 (Unified)").unwrap();
    t.app.clear("上下文").unwrap();
    t.app.type_text("上下文", "1").unwrap();
    t.app.type_text("结果", &patch.display().to_string()).unwrap();
    t.app.submit("结果").unwrap();
    t.app.wait_until("补丁", Duration::from_secs(5), |_| patch.exists()).unwrap();
    let text = fs::read_to_string(&patch).unwrap();
    assert!(text.ends_with("@@ -1,2 +1,2 @@\n a\n-b\n+c\n"), "{text}");

    t.app.on_dialog(|_| DialogAnswer::Press("确定".to_owned()));
    t.choose(&["工具(T)", "生成报告(R)..."]);
    t.app.type_text("报告文件", &report.display().to_string()).unwrap();
    t.app.submit("报告文件").unwrap();
    t.app.wait_until("报告", Duration::from_secs(5), |_| report.exists()).unwrap();
    assert!(fs::read_to_string(&report).unwrap().contains("共 1 处差异"));
}

#[test]
fn escape_closes_what_the_options_say() {
    let mut t = open("escape", "a\n", "b\n");
    t.see("有 1 处差异");
    t.keys(&["mod+,"]);
    t.app.press("按 Esc 关闭窗口").unwrap();
    t.app.press("不关闭").unwrap();
    t.app.press("role:button[确定]").unwrap();
    t.keys(&["escape"]);
    t.app.settle();
    t.see("有 1 处差异");
    t.keys(&["mod+,"]);
    t.app.press("按 Esc 关闭窗口").unwrap();
    t.app.press("只关闭标签").unwrap();
    t.app.press("role:button[确定]").unwrap();
    t.keys(&["escape"]);
    t.app.wait_until("空窗口", Duration::from_secs(5), |s| !s.texts().iter().any(|x| *x == "有 1 处差异")).unwrap();
}

#[test]
fn a_sync_point_lines_up_the_caret_lines() {
    let mut t = open("sync", "a\nfoo\nb\n", "a\nb\nfoo\nb\n");
    t.see("有 1 处差异");
    // 左边的光标在 b，右边的在第一个 b：强行对齐。
    t.app.press("text:b >> nth=0").unwrap();
    t.keys(&["f6"]);
    t.keys(&["down"]);
    t.see("行：2  列：1/2");
    t.keys(&["alt+s"]);
    t.see("已添加同步点：从各栏光标所在的行起，前后分开比较");
    t.see("有 2 处差异");
    t.keys(&["alt+s"]);
    t.see("已去掉同步点");
    t.see("有 1 处差异");
}

#[test]
fn copies_only_what_is_selected() {
    let mut t = open("part", "a\none 1\ntwo 2\nz\n", "a\nuno 5\ndos 6\nz\n");
    t.see("有 1 处差异");
    // 选中第一段行内差异，只复制它。
    t.keys(&["alt+down", "f4", "alt+right"]);
    t.see("有 1 处差异");
    t.save("right.txt");
    assert_eq!(fs::read_to_string(&t.right).unwrap(), "a\none 5\ndos 6\nz\n");
    t.keys(&["mod+z"]);
    // 改成按整行复制。
    t.keys(&["mod+,"]);
    t.app.press("比较/合并").unwrap();
    t.app.press("复制多少").unwrap();
    t.app.press("碰到的整行").unwrap();
    t.app.press("role:button[确定]").unwrap();
    t.keys(&["alt+down", "f4", "alt+right"]);
    t.keys(&["mod+s"]);
    let right = t.right.clone();
    let saved = move || fs::read_to_string(&right).is_ok_and(|text| text == "a\none 1\ndos 6\nz\n");
    t.app.wait_until("只复制了一行", Duration::from_secs(5), |_| saved()).unwrap();
}

#[test]
fn inline_differences_by_word() {
    let mut t = open("words", "get_name\n", "get_same\n");
    t.see("有 1 处差异");
    t.keys(&["f4"]);
    t.see("行：1  列：6/9");
    t.keys(&["mod+,"]);
    t.app.press("比较/合并").unwrap();
    t.app.press("按单词：").unwrap();
    t.app.press("role:button[确定]").unwrap();
    t.keys(&["f4"]);
    t.see("行：1  列：9/9");
}

#[test]
fn chosen_lines_and_changes_are_not_differences() {
    let mut t = open("rules", "# one\nb\nsize = 10px\n", "# two\nb\nsize = 12px\n");
    t.see("有 2 处差异");
    t.choose(&["工具(T)", "过滤器(F)..."]);
    t.app.press("role:button[新建]").unwrap();
    t.app.type_text("正则表达式", "(").unwrap();
    t.app.press("role:button[确定]").unwrap();
    t.see("正则表达式有误：(");
    // 接着刚才的括号写完。
    t.app.type_text("正则表达式", "?:^#)").unwrap();
    t.app.press("置换过滤器").unwrap();
    t.app.press("role:button[添加]").unwrap();
    t.app.type_text("查找", "10").unwrap();
    t.app.type_text("替换成", "12").unwrap();
    t.app.press("role:button[确定]").unwrap();
    t.see("完全相同");
}

#[test]
fn the_command_line_sets_up_the_comparison() {
    let mut t = common::start_args("args", &["/ignorecase", "-dl", "旧的", "-wr", "-l", "2", "-c", "2"], &[("left.txt", "a\nbcd\n"), ("right.txt", "A\nbxd\n")]);
    t.see("有 1 处差异");
    t.see("旧的");
    t.see("行：2  列：2/4");
    // 右边只读，复制不过去。
    t.keys(&["alt+right"]);
    t.see("有 1 处差异");
}

#[test]
fn the_command_line_writes_a_report() {
    let to = std::env::temp_dir().join(format!("nmerge-report-{}.html", std::process::id()));
    fs::write(&to, "").unwrap();
    let mut t = common::start_args("args-report", &["-or", &to.display().to_string()], &[("left.txt", "a\n"), ("right.txt", "b\n")]);
    let written = to.clone();
    t.app.wait_until("报告", Duration::from_secs(5), move |_| fs::read_to_string(&written).is_ok_and(|s| s.contains("</html>"))).unwrap();
    fs::remove_file(to).unwrap();
}

#[test]
fn a_split_window_edits_the_same_text() {
    let mut t = open("split", "one\ntwo\n", "one\ntwo\n");
    t.see("完全相同");
    t.choose(&["窗口(W)", "拆分(L)"]);
    t.app.wait_for("下面的右侧").unwrap();
    t.app.type_text("下面的右侧", "three\n").unwrap();
    t.see("有 1 处差异");
    // 撤销记录是上下两排共用的。
    for _ in 0..8 {
        t.keys(&["mod+z"]);
    }
    t.choose(&["窗口(W)", "拆分(L)"]);
    t.see("完全相同");
}

#[test]
fn the_caret_follows_a_moved_line() {
    let mut t = open("moved", "m1\nm2\na\nb\nc\n", "a\nb\nc\nm1\nm2\n");
    t.see("有 2 处差异");
    t.choose(&["编辑(E)", "选项(O)..."]);
    t.app.press("role:button[比较]").unwrap();
    t.app.press("role:checkbox[识别移动过的行]").unwrap();
    t.app.press("role:button[确定]").unwrap();
    t.app.idle(std::time::Duration::from_millis(200)).unwrap();
    t.keys(&["mod+shift+g"]);
    t.see("行：4  列：1/3");
}

#[test]
fn the_command_line_merges_into_a_side() {
    let files = [("mine.txt", "A\nb\nc\nd\n"), ("theirs.txt", "a\nb\nC\nd\n"), ("base.txt", "a\nb\nc\nd\n")];
    let mut t = common::start_args("args-merge", &["-al"], &files);
    t.see("自动合并了 1 处，还有 0 处冲突");
    let path = t.left.with_file_name("mine.txt");
    t.keys(&["mod+s"]);
    t.app.wait_until("已保存", Duration::from_secs(5), move |_| fs::read(&path).is_ok_and(|b| b == b"A\nb\nC\nd\n")).unwrap();
}
