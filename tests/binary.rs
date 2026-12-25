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
