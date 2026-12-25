//! 三路对比：打开、跳转、复制和自动合并。

mod common;

use std::fs;

use common::{Case, open_one, open_three};
use nsh_testing::DialogAnswer;

/// 自动合并直接改中间一栏，不另外拼结果。
fn merge_in_place(t: &mut Case) {
    t.choose(&["编辑(E)", "选项(O)..."]);
    t.app.press("role:button[比较/合并]").unwrap();
    t.app.press("role:checkbox[合并时另外拼出合并结果]").unwrap();
    t.app.press("role:button[确定]").unwrap();
}

/// 第 1 处左侧改过，第 2 处右侧改过，第 3 处是冲突。
const FILES: [&str; 3] = ["A\nb\nc\nd\ne1\n", "a\nb\nc\nd\ne\n", "a\nb\nC\nd\ne2\n"];

#[test]
fn merges_both_sides_into_the_middle_and_stops_at_the_conflict() {
    let mut t = open_three("merge", FILES);
    t.see("有 3 处差异");
    merge_in_place(&mut t);
    t.keys(&["ctrl+alt+m"]);
    t.see("自动合并了 2 处，还有 1 处冲突");
    t.see("第 3 处差异（共 3 处）");
    let middle = t.left.with_file_name("middle.txt");
    t.keys(&["mod+s"]);
    t.saying("已保存");
    assert_eq!(fs::read_to_string(&middle).unwrap(), "A\nb\nC\nd\ne\n");
    // 其余两个文件没动。
    assert_eq!(fs::read_to_string(&t.left).unwrap(), FILES[0]);
    assert_eq!(fs::read_to_string(&t.right).unwrap(), FILES[2]);
}

#[test]
fn a_second_merge_does_not_undo_the_first() {
    let mut t = open_three("again", FILES);
    t.see("有 3 处差异");
    merge_in_place(&mut t);
    t.keys(&["ctrl+alt+m"]);
    t.see("自动合并了 2 处，还有 1 处冲突");
    t.keys(&["ctrl+alt+m"]);
    t.saying("中间已经改过");
    t.keys(&["mod+z", "ctrl+alt+m"]);
    t.see("自动合并了 2 处，还有 1 处冲突");
}

#[test]
fn copies_go_to_the_neighbour_of_the_active_pane() {
    let mut t = open_three("copy", FILES);
    t.see("有 3 处差异");
    // 从左边往右复制，到的是中间。
    t.keys(&["alt+down", "alt+right"]);
    t.see("有 3 处差异");
    // 到了右栏，再往右没有了，就从中间复制过来。
    t.keys(&["f6", "f6", "alt+home", "alt+right", "mod+s"]);
    t.see("有 2 处差异");
    // 先存中间，再存右侧；等到右侧也存好。
    let right = t.right.clone();
    let saved = move || fs::read_to_string(&right).is_ok_and(|s| s == "A\nb\nC\nd\ne2\n");
    t.app.wait_until("右侧已保存", std::time::Duration::from_secs(5), move |_| saved()).unwrap();
    assert_eq!(fs::read_to_string(t.left.with_file_name("middle.txt")).unwrap(), "A\nb\nc\nd\ne\n");
}

#[test]
fn jumps_by_who_changed() {
    let mut t = open_three("jump", FILES);
    t.see("有 3 处差异");
    t.keys(&["shift+f8"]);
    t.see("第 3 处差异（共 3 处）");
    t.keys(&["alt+shift+3"]);
    t.see("第 2 处差异（共 3 处）");
    t.keys(&["alt+shift+7"]);
    t.see("第 1 处差异（共 3 处）");
    t.keys(&["alt+3"]);
    t.see("第 2 处差异（共 3 处）");
}

#[test]
fn a_conflicted_file_opens_in_three_panes_and_saves_back() {
    let text = "1\n<<<<<<< HEAD\nmine\n||||||| base\nold\n=======\ntheirs\n>>>>>>> topic\n2\n";
    let mut t = open_one("conflict", "merge.txt", text);
    let file = t.left.with_file_name("merge.txt");
    t.see("对方的：topic");
    t.see("共同祖先：base");
    t.see("冲突：1，没选的：1");
    // 没选就存，冲突标记还在；选了再存就没有了。
    t.app.on_dialog(|_| DialogAnswer::Press("保存".to_owned()));
    t.keys(&["mod+s"]);
    t.saying("已保存");
    let kept = fs::read_to_string(&file).unwrap();
    assert!(kept.contains("mine\n|||||||") && kept.contains("=======\ntheirs\n>>>>>>>"), "{kept}");
    t.keys(&["mod+shift+3"]);
    t.see("冲突：0，没选的：0");
    t.keys(&["mod+s"]);
    t.app.wait_until("saved", std::time::Duration::from_secs(5), |_| fs::read_to_string(&file).unwrap() == "1\nmine\n2\n").unwrap();
}

#[test]
fn builds_a_result_without_touching_the_files() {
    let mut t = open_three("result", FILES);
    t.see("有 3 处差异");
    t.keys(&["ctrl+alt+m"]);
    t.see("自动合并了 2 处，还有 1 处冲突");
    t.see("冲突：1，没选的：1");
    // 选右侧再加上左侧，两份都要；撤销一次只剩右侧。
    t.keys(&["mod+shift+3"]);
    t.see("冲突：0，没选的：0");
    t.keys(&["mod+shift+1"]);
    t.see("e1\u{fffc}");
    t.keys(&["mod+z"]);
    t.app.wait_until("只剩右侧", std::time::Duration::from_secs(5), |s| !s.texts().contains(&"e1\u{fffc}")).unwrap();
    t.see("e2\u{fffc}");
    t.keys(&["mod+z"]);
    t.see("冲突：1，没选的：1");
    t.keys(&["mod+y"]);
    t.see("冲突：0，没选的：0");
    // 原文没有动；结束时问要不要保存。
    t.app.on_dialog(|d| {
        assert_eq!(d.title.as_deref(), Some("保存合并结果？"));
        DialogAnswer::Press("不保存".to_owned())
    });
    t.choose(&["合并(M)", "结束合并"]);
    t.see("合并已结束");
    for (name, text) in ["left.txt", "middle.txt", "right.txt"].iter().zip(FILES) {
        assert_eq!(fs::read_to_string(t.left.with_file_name(name)).unwrap(), text);
    }
}

#[test]
fn a_placeholder_cannot_be_typed_over() {
    let mut t = open_three("placeholder", FILES);
    t.see("有 3 处差异");
    t.choose(&["合并(M)", "开始合并(I)"]);
    t.see("冲突：1，没选的：3");
    t.app.type_text("合并结果", "x").unwrap();
    t.see("先给这处差异选取一侧，再修改");
    t.see("冲突：1，没选的：3");
}

#[test]
fn a_patch_is_made_from_two_of_the_three() {
    let mut t = open_three("patch3", FILES);
    t.see("有 3 处差异");
    t.choose(&["工具(T)", "生成补丁(G)..."]);
    t.see("挑两个文件写进补丁：");
    let [left, middle, right] = ["left.txt", "middle.txt", "right.txt"].map(|n| t.left.with_file_name(n).display().to_string());
    t.see(&format!("{left}  ↔  {middle}"));
    t.app.press(&format!("{middle}  ↔  {right}")).unwrap();
    let out = t.left.with_file_name("out.patch");
    t.app.type_text("结果", &out.display().to_string()).unwrap();
    t.app.press("role:button[确定]").unwrap();
    let written = out.clone();
    t.app.wait_until("写好", std::time::Duration::from_secs(5), move |_| written.exists()).unwrap();
    assert_eq!(fs::read_to_string(&out).unwrap(), "3c3\n< c\n---\n> C\n5c5\n< e\n---\n> e2\n");
}
