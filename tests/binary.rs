//! 二进制比较：认出来、复制、改写、保存。

mod common;

use std::{fs, time::Duration};

use common::{Case, start};

fn open(name: &str) -> Case {
    let left: Vec<u8> = (0..=99).collect();
    let mut right = left.clone();
    right[5] = 0xAA;
    right[50] = 0xBB;
    let mut t = start(name, &[("left.bin", left), ("right.bin", right)]);
    t.see("有 2 处差异");
    t
}

fn menu(t: &mut Case, item: &str) {
    t.app.right_click("十六进制 >> nth=0").unwrap();
    t.app.choose_menu_item(item).unwrap();
}

fn saved(t: &mut Case, side: &str, check: impl Fn(&[u8]) -> bool + 'static) {
    let path = t.left.with_file_name(side);
    t.keys(&["mod+s"]);
    t.app.wait_until("已保存", Duration::from_secs(5), move |_| fs::read(&path).is_ok_and(|b| check(&b))).unwrap();
}

#[test]
fn differences_are_copied_and_undone() {
    let mut t = open("copy");
    t.saying("共 100 字节");
    t.keys(&["alt+down", "alt+right"]);
    t.saying("1 处");
    t.keys(&["mod+z"]);
    t.saying("2 处");
    t.keys(&["mod+y"]);
    t.saying("1 处");
    saved(&mut t, "right.bin", |b| b.len() == 100 && b[5] == 5 && b[50] == 0xBB);
}

#[test]
fn the_keyboard_works_without_a_click_first() {
    let mut t = open("keys");
    // 画面出来后再过一帧才拿到焦点；慢的机器上，按键会赶在它前面。
    t.app.idle(Duration::from_millis(200)).unwrap();
    t.keys(&["alt+down"]);
    t.see("第 1 处差异（共 2 处）");
    t.keys(&["Delete"]);
    t.saying("共 99 字节");
    saved(&mut t, "left.bin", |b| b.len() == 99 && b[5] == 6);
}

#[test]
fn bytes_are_replaced_and_the_row_length_changes() {
    let mut t = open("replace");
    t.keys(&["mod+h"]);
    t.app.type_text("查找内容", "00 01").unwrap();
    t.app.type_text("替换为", "FF").unwrap();
    t.app.press("role:button[后面的全部换]").unwrap();
    t.see("替换了 1 处");
    t.app.press("role:button[取消]").unwrap();
    t.saying("共 99 字节");
    saved(&mut t, "left.bin", |b| b.len() == 99 && b[0] == 0xFF && b[1] == 2);
}

#[test]
fn a_report_shows_the_rows_that_differ() {
    let mut t = open("report");
    let report = common::report(&mut t);
    assert!(report.contains("有 2 处差异"));
    assert!(report.contains("<span class=\"w\">AA</span>"));
    assert!(!report.contains("<span class=\"w\">06</span>"));
}

#[test]
fn bookmarks_are_named_jumped_to_and_removed() {
    let mut t = open("bookmarks");
    t.app.idle(Duration::from_millis(200)).unwrap();
    menu(&mut t, "书签(B) > 添加(A)...");
    t.app.clear("位置").unwrap();
    t.app.type_text("位置", "0x20").unwrap();
    t.app.type_text("名字", "文件头").unwrap();
    t.app.press("role:button[确定]").unwrap();
    t.keys(&["mod+f2", "f2"]);
    t.saying("位置 20 (32)  值 20 (32)  书签 文件头");
    t.keys(&["f2"]);
    t.saying("位置 0 (0)  值 00 (0)  书签");
    menu(&mut t, "书签(B) > 全部书签(R)...");
    t.app.press("role:button[删除]").unwrap();
    t.app.press("role:button[转到]").unwrap();
    t.saying("位置 20 (32)");
}

#[test]
fn bytes_are_encoded_and_a_dump_reads_back() {
    let mut t = open("codec");
    t.app.idle(Duration::from_millis(200)).unwrap();
    t.keys(&["mod+a"]);
    menu(&mut t, "编辑字节(E) > 编码和解码(C)...");
    t.app.press("role:button[确定]").unwrap();
    t.saying("共 136 字节");
    menu(&mut t, "编辑字节(E) > 编码和解码(C)...");
    t.app.press("role:radio[解码]").unwrap();
    t.app.press("role:button[确定]").unwrap();
    t.see("有 2 处差异");

    let dump = t.left.with_file_name("dump.txt");
    fs::write(&dump, "00000000  01 02 03  ...\n").unwrap();
    t.app.on_open_dialog(vec![dump]).unwrap();
    menu(&mut t, "编辑字节(E) > 读回导出的文字(U)...");
    t.saying("共 3 字节");
}

#[test]
fn a_template_shows_what_the_bytes_mean() {
    let mut t = open("template");
    t.app.idle(Duration::from_millis(200)).unwrap();
    let template = t.left.with_file_name("head.tpl");
    fs::write(&template, "WORD first; char letters[2]; // 头\n").unwrap();
    t.app.on_open_dialog(vec![template]).unwrap();
    menu(&mut t, "编辑字节(E) > 套用模板(L)...");
    t.see("00000000  first = 256 (0x0100)");
    t.see("00000002  letters = \"\\x02\\x03\"");
}
