//! 不开窗口，按用户的操作步骤检查界面。

mod common;

use std::{fs, time::Duration};

use common::{Case, open};
use nsh_testing::DialogAnswer;

const LEFT: &str = "one\ntwo\nthree\nfour\nfive\n";
const RIGHT: &str = "one\n2\nthree\nfour\nadded\nfive\n";

/// 把一对换行符不同的文件拖进来，提问时回答 `answer`。
fn open_mixed(name: &str, left: &str, right: &str, answer: &'static str) -> Case {
    let mut t = open(name, "a\n", "a\n");
    t.see("完全相同");
    // 换新文件，不改写开着的，免得同时触发“文件已在外部改动”的检查。
    t.left = t.left.with_file_name("left-mixed.txt");
    t.right = t.right.with_file_name("right-mixed.txt");
    fs::write(&t.left, left).unwrap();
    fs::write(&t.right, right).unwrap();
    t.app.on_dialog(move |d| {
        assert_eq!(d.title.as_deref(), Some("几个文件的换行符不同"));
        DialogAnswer::Press(answer.to_owned())
    });
    let uris = [&t.left, &t.right].map(|p| format!("file://{}", p.display())).to_vec();
    t.app.drop_files("左侧", uris).unwrap();
    t.answer_dialog();
    t
}

#[test]
fn counts_and_steps_through_the_differences() {
    let mut t = open("steps", LEFT, RIGHT);
    t.see("有 2 处差异");
    t.keys(&["alt+down"]);
    t.see("第 1 处差异（共 2 处）");
    t.keys(&["f8"]);
    t.see("第 2 处差异（共 2 处）");
    t.keys(&["f7"]);
    t.see("第 1 处差异（共 2 处）");
    t.keys(&["alt+end"]);
    t.see("第 2 处差异（共 2 处）");
}

#[test]
fn copies_a_difference_and_saves_it() {
    let mut t = open("copy", LEFT, RIGHT);
    t.see("有 2 处差异");
    t.keys(&["alt+down", "alt+right"]);
    t.see("有 1 处差异");
    // 复制后再按“下一处”接着往下走。
    t.keys(&["alt+down"]);
    t.see("第 1 处差异（共 1 处）");
    t.save("right.txt");
    assert_eq!(fs::read_to_string(&t.right).unwrap(), "one\ntwo\nthree\nfour\nadded\nfive\n");
    assert_eq!(fs::read_to_string(&t.left).unwrap(), LEFT);
}

#[test]
fn saving_keeps_each_files_line_endings() {
    let mut t = open_mixed("eol", "a\r\nb\r\nc\r\nd\r\n", "a\nx\nc\ny\n", "忽略");
    // 不忽略换行符时整个文件是 1 处差异。
    t.see("有 2 处差异");
    t.keys(&["alt+down", "alt+left"]);
    t.see("有 1 处差异");
    t.save("left-mixed.txt");
    assert_eq!(fs::read_to_string(&t.left).unwrap(), "a\r\nx\r\nc\r\nd\r\n");
}

#[test]
fn undo_takes_back_the_last_change_on_either_side() {
    let mut t = open("undo", LEFT, RIGHT);
    t.see("有 2 处差异");
    // 先改右侧，再改左侧，光标一直在左侧。
    t.keys(&["alt+down", "alt+right"]);
    t.see("有 1 处差异");
    t.keys(&["alt+down", "alt+left"]);
    t.see("完全相同");
    t.keys(&["mod+z"]);
    t.see("有 1 处差异");
    t.keys(&["mod+z"]);
    t.see("有 2 处差异");
    // 打开文件不算修改，撤不掉。
    t.keys(&["mod+z"]);
    t.see("有 2 处差异");
    t.keys(&["mod+y", "mod+y"]);
    t.see("完全相同");
}

#[test]
fn closing_with_changes_asks_first() {
    let mut t = open("close", LEFT, RIGHT);
    t.see("有 2 处差异");
    t.keys(&["alt+down", "alt+right"]);
    t.see("有 1 处差异");
    t.app.on_dialog(|dialog| {
        assert_eq!(dialog.title.as_deref(), Some("保存修改？"));
        DialogAnswer::Press("取消".to_owned())
    });
    let window = t.app.window_ids().unwrap();
    t.app.press_window_close(&window[0]).unwrap();
    t.app.settle();
    assert_eq!(t.app.screen().dialogs().len(), 1);
    t.see("有 1 处差异");
    assert_eq!(fs::read_to_string(&t.right).unwrap(), RIGHT);
}

#[test]
fn quitting_with_changes_asks_first() {
    let mut t = open("quit", LEFT, RIGHT);
    t.see("有 2 处差异");
    t.keys(&["alt+down", "alt+right"]);
    t.see("有 1 处差异");
    t.app.on_dialog(|_| DialogAnswer::Press("取消".to_owned()));
    t.app.quit_request().unwrap();
    t.app.settle();
    assert_eq!(t.app.screen().dialogs().len(), 1);
    t.see("有 1 处差异");
}

#[test]
fn jumping_far_in_a_long_file_comes_to_rest() {
    let left: String = (0..5000).map(|i| format!("line {i}\n")).collect();
    let right = left.replace("line 10\n", "").replace("line 4990\n", "changed\n");
    let mut t = open("far", &left, &right);
    t.see("有 2 处差异");
    t.keys(&["alt+end"]);
    t.see("第 2 处差异（共 2 处）");
    t.keys(&["alt+up", "alt+end"]);
    // 两栏互相带动停不下来时，这里等不到安静。
    assert!(t.app.idle(Duration::from_millis(200)).unwrap());
}

#[test]
fn the_open_dialog_compares_two_chosen_files() {
    let mut t = open("open", "a\n", "a\n");
    t.see("完全相同");
    let other = t.left.with_file_name("other.txt");
    fs::write(&other, "b\n").unwrap();
    t.keys(&["mod+o"]);
    t.see("文件已选好");
    // 手写一个不存在的路径，不能比较。
    t.app.clear("第一个路径").unwrap();
    t.app.type_text("第一个路径", "/no/such/file").unwrap();
    t.see("第一个路径不对");
    // 用“浏览”选。
    t.app.on_open_dialog(vec![other.clone()]).unwrap();
    t.app.press("role:button[浏览...] >> nth=0").unwrap();
    t.see("文件已选好");
    t.app.press("role:button[比较]").unwrap();
    t.see("有 1 处差异");
}

#[test]
fn save_as_writes_a_new_file() {
    let mut t = open("saveas", "a\n", "b\n");
    t.see("有 1 处差异");
    let target = t.right.with_file_name("copy.txt");
    t.app.on_save_dialog(Some(target.clone())).unwrap();
    t.menu("另存为(A)");
    t.app.press("左侧另存为(L)...").unwrap();
    let saved = format!("已保存 {}", target.display());
    t.see(&saved);
    assert_eq!(fs::read_to_string(&target).unwrap(), "a\n");
}

#[test]
fn dropped_files_open_on_both_sides() {
    let mut t = open("drop", "a\n", "a\n");
    t.see("完全相同");
    let paths = ["x.txt", "y.txt"].map(|n| t.left.with_file_name(n));
    fs::write(&paths[0], "x\n").unwrap();
    fs::write(&paths[1], "y\n").unwrap();
    let uris = paths.iter().map(|p| format!("file://{}", p.display())).collect();
    t.app.drop_files("左侧", uris).unwrap();
    t.see("有 1 处差异");
    let right = paths[1].display().to_string();
    t.see(&right);
}

#[test]
fn finds_and_replaces() {
    let mut t = open("find", "cat\ndog\ncat cat\n", "cat\n");
    t.see("有 1 处差异");
    t.keys(&["mod+h"]);
    t.see("替换范围");
    t.app.type_text("查找内容", "cat").unwrap();
    t.app.type_text("替换为", "cow").unwrap();
    t.see("共 3 个匹配");
    t.app.press("role:button[替换]").unwrap();
    t.see("第 1 个，共 3 个");
    t.app.press("role:button[替换]").unwrap();
    t.see("第 1 个，共 2 个");
    t.app.press("role:button[全部替换]").unwrap();
    t.see("替换了 2 处");
    t.app.press("role:button[取消]").unwrap();
    t.save("left.txt");
    assert_eq!(fs::read_to_string(&t.left).unwrap(), "cow\ndog\ncow cow\n");
}

#[test]
fn goes_to_a_line_or_a_difference() {
    let left: String = (1..=300).map(|i| format!("{i}\n")).collect();
    let mut t = open("goto", &left, &left.replace("\n100\n", "\nx\n").replace("\n200\n", "\ny\n"));
    t.see("有 2 处差异");
    t.keys(&["mod+g"]);
    t.see("1 - 301");
    t.app.clear("转到").unwrap();
    t.app.type_text("转到", "150").unwrap();
    t.app.submit("转到").unwrap();
    t.see("行：150  列：1/4");
    t.keys(&["mod+g"]);
    t.see("1 - 301");
    t.app.press("role:radio[差异]").unwrap();
    t.app.clear("转到").unwrap();
    t.app.type_text("转到", "2").unwrap();
    t.app.submit("转到").unwrap();
    t.see("第 2 处差异（共 2 处）");
}

#[test]
fn options_apply_only_when_confirmed() {
    let mut t = open("options", "v1\n", "v2\n");
    t.see("有 1 处差异");
    t.keys(&["mod+,"]);
    t.app.press("role:button[比较]").unwrap();
    t.see("忽略数字");
    t.app.press("role:checkbox[忽略数字]").unwrap();
    t.app.press("role:button[取消]").unwrap();
    t.see("有 1 处差异");
    t.keys(&["mod+,"]);
    t.app.press("role:button[比较]").unwrap();
    t.see("忽略数字");
    t.app.press("role:checkbox[忽略数字]").unwrap();
    t.app.press("role:button[确定]").unwrap();
    t.see("完全相同");
}

#[test]
fn different_line_endings_are_asked_about_and_can_be_copied() {
    let mut t = open_mixed("eoldiff", "a\r\nb\r\n", "a\nb\n", "不忽略");
    t.see("有 1 处差异");
    t.keys(&["alt+down", "alt+right"]);
    t.see("完全相同");
    t.save("right-mixed.txt");
    assert_eq!(fs::read_to_string(&t.right).unwrap(), "a\r\nb\r\n");
}

#[test]
fn a_color_scheme_can_be_saved_and_the_mode_changed() {
    let mut t = open("schemes", "v1\n", "v2\n");
    t.see("有 1 处差异");
    t.keys(&["mod+,"]);
    t.app.press("role:button[颜色]").unwrap();
    t.see("你的定制方案");
    t.app.press("role:button[保存当前方案...]").unwrap();
    // 自带方案的名字不能用，对话框留着。
    t.app.type_text("方案的名字", "默认\n").unwrap();
    t.app.type_text("方案的名字", "二\n").unwrap();
    t.see("默认二");
    t.app.press("role:button[删除当前方案]").unwrap();
    t.app.wait_until("方案删掉", std::time::Duration::from_secs(5), |s| !s.texts().iter().any(|s| s.contains("默认二"))).unwrap();
    t.app.press("role:button[确定]").unwrap();
    t.see("有 1 处差异");
}

#[test]
fn a_path_can_be_completed_while_typing() {
    let mut t = open("complete", "a\n", "a\n");
    t.see("完全相同");
    let other = t.left.with_file_name("another.txt");
    fs::write(&other, "b\n").unwrap();
    t.keys(&["mod+o"]);
    t.see("文件已选好");
    let start = other.display().to_string();
    t.app.clear("第一个路径").unwrap();
    t.app.type_text("第一个路径", start.strip_suffix("ther.txt").unwrap()).unwrap();
    t.see(&start);
    // 选中候选的回车只填上，再按一次才比较。
    t.keys(&["down", "enter"]);
    t.see("文件已选好");
    t.keys(&["enter"]);
    t.see("有 1 处差异");
}

#[test]
fn closing_many_tabs_asks_first_when_told_to() {
    let mut t = open("many", "a\n", "b\n");
    t.see("有 1 处差异");
    t.keys(&["mod+,"]);
    t.see("关闭多个标签时先询问");
    t.app.press("关闭多个标签时先询问").unwrap();
    t.app.press("role:button[确定]").unwrap();
    t.keys(&["mod+n"]);
    t.app.wait_until("第二个标签", Duration::from_secs(5), |s| s.texts().iter().any(|t| t.contains("未命名"))).unwrap();
    t.app.on_dialog(|d| {
        assert_eq!(d.title.as_deref(), Some("关闭多个标签"));
        DialogAnswer::Press("关闭".to_owned())
    });
    t.choose(&["窗口(W)", "全部关闭(S)"]);
    let empty = |s: &nsh_testing::Screen| !s.texts().iter().any(|t| t.contains("未命名") || t.contains("left.txt"));
    t.app.wait_until("全部关掉", Duration::from_secs(5), empty).unwrap();
}
