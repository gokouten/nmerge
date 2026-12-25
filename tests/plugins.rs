//! 插件：解包、预比较、对齐、改写文字，和它们的对话框。

mod common;

use common::{open, start};

#[test]
fn json_files_are_tidied_before_they_are_compared() {
    let mut t = start("json", &[("a.json", "{\"a\":1,\"b\":2}"), ("b.json", "{\n \"a\": 1,\n \"b\": 3\n}\n")]);
    t.choose(&["插件(P)", "解包：按文件名自动"]);
    t.see("  \"b\": 3");
    t.see("有 1 处差异");
    // 解出来的写不回去，只能看。
    t.keys(&["alt+down", "alt+right"]);
    t.saying("只读");
    t.choose(&["插件(P)", "解包插件(U)", "不用"]);
    t.see("{\"a\":1,\"b\":2}");
}

#[test]
fn a_prediffer_hides_line_numbers_from_the_comparison() {
    let mut t = open("prediff", "1: a\n2: b\n", "7: a\n8: c\n");
    t.see("有 1 处差异");
    t.choose(&["插件(P)", "预比较插件(P)", "不看行首的行号"]);
    t.choose(&["编辑(E)"]);
    t.keys(&["escape"]);
    t.see("2: b");
    t.keys(&["alt+down", "alt+right"]);
    // 只有第二行算不同，第一行没有被复制。
    t.see("7: a");
    t.see("完全相同");
}

#[test]
fn a_script_rewrites_the_text_and_can_be_undone() {
    let mut t = open("script", "b\na\n", "a\nB\n");
    t.choose(&["插件(P)", "脚本(S)", "按行从小到大排"]);
    t.choose(&["插件(P)", "用脚本改写(T)..."]);
    t.app.type_text("流水线", "Replace b B | Nobody").unwrap();
    t.app.press("role:button[确定]").unwrap();
    t.saying("没有叫“Nobody”的插件");
    t.app.clear("流水线").unwrap();
    t.app.type_text("流水线", "Replace b B").unwrap();
    t.app.press("role:button[确定]").unwrap();
    t.see("完全相同");
    t.keys(&["mod+z"]);
    t.see("有 1 处差异");
}

#[test]
fn a_script_can_change_what_is_copied() {
    let mut t = open("copying", "ab\n", "x\n");
    t.choose(&["插件(P)", "复制时用的脚本(C)", "脚本", "变成大写"]);
    t.keys(&["alt+down", "alt+right"]);
    t.see("AB");
}

#[test]
fn a_new_plugin_is_added_and_used() {
    let mut t = open("new-plugin", "a\n", "z\n");
    t.choose(&["插件(P)", "插件设置(L)..."]);
    t.see("整理 JSON");
    t.app.press("role:button[添加 ▾]").unwrap();
    t.app.choose_menu_item("添加编辑脚本插件...").unwrap();
    t.app.type_text("插件名称", "Zed").unwrap();
    t.app.type_text("菜单里的名字", "变成 z").unwrap();
    t.app.press("插件流水线").unwrap();
    t.app.type_text("做法", "Replace a z").unwrap();
    t.app.press("role:button[确定] >> nth=1").unwrap();
    t.app.press("role:button[确定]").unwrap();
    t.choose(&["插件(P)", "脚本(S)", "变成 z"]);
    t.see("完全相同");
}

#[test]
fn plugins_come_from_the_command_line() {
    let mut t = common::start_args("args", &["-prediffer", "Replace a z | Lower"], &[("l.txt", "a\n"), ("r.txt", "Z\n")]);
    t.see("完全相同");
}
