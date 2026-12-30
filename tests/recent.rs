//! 最近的文件、文件夹和项目。

mod common;

use common::{Case, open, start_with};

const PROJECT: &str = "<project><paths><left>left.txt</left><right>right.txt</right></paths></project>";

fn shows(t: &Case, part: &str) -> bool {
    t.app.screen().texts().iter().any(|x| x.contains(part))
}

#[test]
fn a_recent_comparison_is_opened_from_the_open_dialog() {
    let mut t = open("recent-dialog", "a\n", "b\n");
    t.keys(&["mod+w"]);
    t.keys(&["mod+o"]);
    assert!(!shows(&t, "left.txt - right.txt"));
    t.app.press("显示最近的比较").unwrap();
    t.see("left.txt - right.txt");
    t.app.press("left.txt - right.txt").unwrap();
    t.see("文件已选好");
    t.app.press("比较").unwrap();
    t.see("有 1 处差异");
    // 记得上次列出来了。
    t.keys(&["mod+w"]);
    t.keys(&["mod+o"]);
    t.see("left.txt - right.txt");
}

#[test]
fn everything_recent_can_be_cleared() {
    let mut t = start_with("recent-project", &[("left.txt", "a\n"), ("right.txt", "b\n"), ("p.WinMerge", PROJECT)], 1);
    t.see("有 1 处差异");
    let project = t.left.with_file_name("p.WinMerge").display().to_string();
    t.keys(&["mod+w"]);
    t.choose(&["文件(F)", "最近的项目", &format!("1 {project}")]);
    t.see("有 1 处差异");
    t.choose(&["文件(F)", "最近的文件或文件夹(I)", "清除所有最近的条目"]);
    t.keys(&["mod+o"]);
    t.app.press("显示最近的比较").unwrap();
    t.see("还没有比较过");
}
