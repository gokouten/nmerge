//! macOS 上的快捷键。

mod common;

use std::time::Duration;

use common::{Case, start_mac_args};

/// 等到两边相同，或者不同。
fn same(t: &mut Case, same: bool) {
    let is = move |s: &nsh_testing::Screen| s.texts().iter().any(|x| x.contains("完全相同")) == same;
    t.app.wait_until("比较完", Duration::from_secs(5), is).unwrap();
}

#[test]
fn control_can_be_swapped_for_command() {
    let mut t = start_mac_args("mac-keys", &[], &[("left.txt", "a\n"), ("right.txt", "b\n")]);
    t.keys(&["alt+right"]);
    same(&mut t, true);
    // 默认两样都能撤销，但别的只认 Ctrl。
    t.keys(&["cmd+z"]);
    same(&mut t, false);
    t.keys(&["ctrl+y"]);
    same(&mut t, true);
    t.keys(&["ctrl+z", "cmd+y"]);
    same(&mut t, false);
    t.keys(&["ctrl+,"]);
    t.app.press("快捷键").unwrap();
    t.see("有 4 个和系统或别的快捷键冲突");
    t.app.press("用 ⌘ 替换 Ctrl").unwrap();
    t.app.press("只列出有冲突的").unwrap();
    t.see("⌘H 是系统的“隐藏程序”，先保留 Ctrl");
    t.app.press("确定").unwrap();
    t.keys(&["ctrl+y"]);
    same(&mut t, false);
    t.keys(&["cmd+y"]);
    same(&mut t, true);
    // 有冲突的还是 Ctrl。
    t.keys(&["ctrl+h"]);
    t.see("替换为：");
}
