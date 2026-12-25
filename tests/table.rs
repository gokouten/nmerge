//! 表格比较：按文件名认出来，分列，不比较某几列。

mod common;

use common::start;
use std::fs;

#[test]
fn a_csv_file_opens_as_a_table_and_can_go_back_to_text() {
    let mut t = start("csv", &[("left.csv", "id,name\n1,a\n"), ("right.csv", "id,name\n1,b\n")]);
    t.see("有 1 处差异");
    t.see("A");
    t.see("B");
    t.choose(&["文件(F)", "重新比较为(M)", "文本(T)"]);
    t.app.wait_until("列标题没了", std::time::Duration::from_secs(5), |s| !s.texts().contains(&"B")).unwrap();
    t.see("有 1 处差异");
    // 文件名认得出来，不用问分隔符。
    t.choose(&["文件(F)", "重新比较为(M)", "表格(A)"]);
    t.see("B");
}

#[test]
fn cells_are_edited_and_copied_like_text() {
    let mut t = start("cells", &[("left.csv", "id,name\n1,a\n"), ("right.csv", "id,name\n1,b\n")]);
    t.see("有 1 处差异");
    t.keys(&["alt+down", "alt+right"]);
    t.see("完全相同");
    t.keys(&["mod+s"]);
    let right = t.left.with_file_name("right.csv");
    let saved = move || fs::read_to_string(&right).is_ok_and(|s| s == "id,name\n1,a\n");
    t.app.wait_until("已保存", std::time::Duration::from_secs(5), move |_| saved()).unwrap();
}
