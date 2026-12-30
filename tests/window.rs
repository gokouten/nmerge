//! 项目文件、输出窗格和菜单栏。

mod common;

use std::time::Duration;

use common::{open, start_with};

const PROJECT: &str = "<project><paths><left>left.txt</left><right>right.txt</right><right-readonly>1</right-readonly></paths></project>";

#[test]
fn a_project_opens_what_it_lists() {
    let mut t = start_with("project", &[("left.txt", "a\n"), ("right.txt", "b\n"), ("p.WinMerge", PROJECT)], 1);
    t.saying("right.txt");
    t.see("有 1 处差异");
    t.see("只读");
}

#[test]
fn the_output_pane_tells_what_was_done() {
    let mut t = open("output", "a\n", "b\n");
    t.choose(&["视图(V)", "输出窗格"]);
    t.see("输出窗格");
    t.keys(&["alt+right"]);
    t.save("right.txt");
    let logged = |t: &common::Case, part: &str| t.app.screen().texts().iter().any(|x| x.contains(part));
    assert!(logged(&t, "  比较 ") && logged(&t, "文件已保存："));
    t.app.press("关闭输出窗格").unwrap();
    assert!(!logged(&t, "文件已保存："));
}

#[test]
fn f10_brings_the_menu_bar_back() {
    let mut t = open("menu-bar", "a\n", "b\n");
    t.choose(&["视图(V)", "菜单栏(U)"]);
    assert!(t.app.press("视图(V)").is_err());
    t.keys(&["f10"]);
    t.see("视图(V)");
}

#[test]
fn the_filter_bar_shows_only_matching_lines() {
    let mut t = open("line-filter", "first\nalpha\nbeta\ngamma\nend\n", "first\nalpha\nBETA\nmore\ngamma\nend\n");
    let shown = |t: &common::Case, line: &str| t.app.screen().texts().iter().any(|x| x.trim_end_matches(" ⋯ ") == line);
    assert!(shown(&t, "alpha"));
    t.keys(&["mod+shift+l"]);
    t.app.type_text("只显示符合的行", "le:Different\n").unwrap();
    t.app.wait_until("只剩不同的行", Duration::from_secs(5), |s| !s.texts().iter().any(|x| x.starts_with("alpha"))).unwrap();
    // 第一行藏不掉。
    assert!(shown(&t, "first") && shown(&t, "beta") && shown(&t, "more") && !shown(&t, "gamma"));

    // 看得见一半的差异不能复制。
    t.keys(&["mod+a"]);
    t.app.type_text("只显示符合的行", "more\n").unwrap();
    t.app.wait_until("只剩一行", Duration::from_secs(5), |s| !s.texts().iter().any(|x| x.starts_with("beta"))).unwrap();
    t.choose(&["合并(M)", "全部复制到右侧(A)"]);
    t.saying("先清掉过滤条件");

    t.app.press("关闭").unwrap();
    t.app.wait_until("全部显示", Duration::from_secs(5), |s| s.texts().iter().any(|x| *x == "gamma")).unwrap();
}

#[test]
fn different_lines_can_be_hidden_instead() {
    let mut t = open("invert", "first\nold\nend\n", "first\nnew\nend\n");
    t.choose(&["视图(V)", "差异上下文(D)", "反转，藏起不同的行(I)"]);
    t.app.wait_until("不同的行藏起来", Duration::from_secs(5), |s| !s.texts().iter().any(|x| *x == "old" || *x == "new")).unwrap();
    t.see("end");
}

#[test]
fn comparisons_can_be_tiled_and_enlarged_again() {
    let mut t = open("tiled", "a\n", "b\n");
    t.see("有 1 处差异");
    t.choose(&["窗口(W)", "垂直平铺(V)"]);
    t.app.wait_for("role:button[放大]").unwrap();
    t.app.press("role:button[放大]").unwrap();
    t.app.wait_until("边框没了", Duration::from_secs(5), |s| !s.texts().iter().any(|t| *t == "□")).unwrap();
    t.see("有 1 处差异");
}

/// macOS 关掉窗口后程序还在 Dock 里，点图标要重新打开自己的窗口。
#[test]
fn the_window_comes_back_after_closing() {
    let mut t = open("reopen", "a\n", "b\n");
    t.app.press_window_close("main").unwrap();
    assert!(t.app.window_ids().unwrap().is_empty());
    t.app.reopen().unwrap();
    assert_eq!(t.app.window_ids().unwrap(), ["main"]);
    // 和刚启动一样，不带着上次的标签。
    assert!(!t.app.screen().texts().iter().any(|x| x.contains("right.txt")));
    t.menu("新建(N)");
    // 开着的时候再点，窗口还是那一个。
    t.app.reopen().unwrap();
    assert_eq!(t.app.window_ids().unwrap(), ["main"]);
}

#[test]
fn unsaved_changes_are_asked_about_before_the_window_closes() {
    let mut t = open("close-asks", "a\n", "b\n");
    t.keys(&["alt+right"]);
    t.app.press_window_close("main").unwrap();
    assert_eq!(t.app.window_ids().unwrap(), ["main"]);
}
