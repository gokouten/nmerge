//! 网页比较。测试用的界面没有浏览器组件，网页里面的事测不到，只测外面的。

mod common;

use common::start_args;

const FILES: [(&str, &str); 2] = [("left.html", "<title>左</title>"), ("right.html", "<title>右</title>")];

#[test]
fn page_files_open_as_pages_or_as_text() {
    let mut t = start_args("web", &["-t", "Webpage"], &FILES);
    t.see("浏览器标识：");
    // 换成文本比较，读的还是那两个文件。
    t.choose(&["文件(F)", "重新比较为(M)", "文本(T)"]);
    t.see("有 1 处差异");
    t.choose(&["文件(F)", "重新比较为(M)", "网页(W)"]);
    t.see("浏览器标识：");
}

#[test]
fn files_picked_in_the_options_open_as_pages() {
    let mut t = start_args("web-picked", &[], &FILES);
    t.see("有 1 处差异");
    t.choose(&["编辑(E)", "选项(O)..."]);
    t.app.press("role:button[网页]").unwrap();
    t.app.type_text("按网页比较的文件", r"\.html$").unwrap();
    t.app.press("role:button[确定]").unwrap();
    // 打开对话框里已经填好这两个文件。
    t.keys(&["mod+o"]);
    t.see("文件已选好");
    t.app.press("role:button[比较]").unwrap();
    t.see("浏览器标识：");
}

#[test]
fn the_page_size_is_checked_and_an_empty_page_opens_nothing() {
    let mut t = common::open("web-size", "a\n", "b\n");
    t.choose(&["文件(F)", "新建(N)", "网页(W)"]);
    t.see("文字完全相同");
    t.app.clear("宽").unwrap();
    t.app.type_text("宽", "99999").unwrap();
    t.keys(&["enter"]);
    t.app.wait_until("改回去", std::time::Duration::from_secs(5), |s| !s.texts().iter().any(|t| *t == "99999")).unwrap();
}
