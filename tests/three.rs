//! 三路对比：打开、跳转、复制和自动合并。

mod common;

use std::fs;

use common::{open_one, open_three};

/// 第 1 处左侧改过，第 2 处右侧改过，第 3 处是冲突。
const FILES: [&str; 3] = ["A\nb\nc\nd\ne1\n", "a\nb\nc\nd\ne\n", "a\nb\nC\nd\ne2\n"];

#[test]
fn merges_both_sides_into_the_middle_and_stops_at_the_conflict() {
    let mut t = open_three("merge", FILES);
    t.see("有 3 处差异");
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
    t.saying("已保存");
    t.see("有 2 处差异");
    assert_eq!(fs::read_to_string(&t.right).unwrap(), "A\nb\nC\nd\ne2\n");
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
    t.see("有 1 处差异");
    // 三栏各不相同；把对方的一路带到右边，存回原文件。
    t.keys(&["f6", "f6", "alt+down"]);
    t.keys(&["mod+s"]);
    t.saying("已保存");
    assert_eq!(fs::read_to_string(&file).unwrap(), "1\nmine\n2\n");
}
