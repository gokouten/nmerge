//! 不开窗口，按用户的操作步骤检查文件夹对比。

use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use nsh_app_nmerge::{Workspace, WorkspaceProps};
use nsh_core::platform::{Idiom, Os};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::{DialogAnswer, Headless};

struct Case {
    app: Headless,
    left: PathBuf,
    right: PathBuf,
}

fn put(root: &Path, files: &[(&str, &str)]) {
    for (name, text) in files {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

/// 在各自的临时目录里比较两个文件夹。
fn open(name: &str, left: &[(&str, &str)], right: &[(&str, &str)]) -> Case {
    start(name, &[("left", left), ("right", right)])
}

/// 每组是文件夹名和里面的文件，按画面从左到右。
fn start(name: &str, folders: &[(&str, &[(&str, &str)])]) -> Case {
    let dir = std::env::temp_dir().join(format!("nmerge-folder-{}-{name}", std::process::id()));
    for (folder, files) in folders {
        fs::create_dir_all(dir.join(folder)).unwrap();
        put(&dir.join(folder), files);
    }
    let files = folders.iter().map(|(n, _)| dir.join(n).display().to_string()).collect::<Vec<_>>();
    nsh_app_nmerge::lang::pretend(nmerge_core::lang::Lang::Chinese);
    let root = Root::new::<Workspace>(move || WorkspaceProps { files: files.clone().into() });
    let mut config = EngineConfig::new(root);
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    let app = Headless::start(config).unwrap();
    let mut case = Case { app, left: dir.join("left"), right: dir.join("right") };
    case.saying("用时");
    case
}

impl Case {
    fn keys(&mut self, keys: &[&str]) {
        self.app.press_keys(keys).unwrap();
    }

    fn see(&mut self, text: &str) {
        self.app.wait_for(text).unwrap();
    }

    /// 等到有一段文字包含 `part`。
    fn saying(&mut self, part: &str) {
        let found = self.app.wait_until(part, Duration::from_secs(5), |s| s.texts().iter().any(|t| t.contains(part)));
        found.unwrap_or_else(|e| panic!("{e}\n{:?}", self.app.screen().texts()));
    }

    fn gone(&mut self, text: &str) {
        let left = |s: &nsh_testing::Screen| !s.texts().iter().any(|t| *t == text);
        self.app.wait_until(text, Duration::from_secs(5), left).unwrap();
    }

    /// 选应用菜单里的一项。
    fn menu(&mut self, path: &[&str]) {
        for label in path {
            self.app.press(*label).unwrap();
        }
    }
}

#[test]
fn steps_through_differences_and_opens_folders_on_the_way() {
    let mut t = open(
        "steps",
        &[("a/same.txt", "x\n"), ("b/deep/changed.txt", "1\n"), ("z.txt", "z\n")],
        &[("a/same.txt", "x\n"), ("b/deep/changed.txt", "2\n"), ("new.txt", "n\n"), ("z.txt", "z\n")],
    );
    t.gone("changed.txt");
    t.keys(&["alt+down"]);
    t.see("changed.txt");
    t.see("文本内容不一致");
    t.see("第 4 项，共 6 项");
    t.keys(&["f8"]);
    t.see("第 5 项，共 6 项");
    t.keys(&["alt+up"]);
    t.see("第 4 项，共 6 项");
    // 左键先到上级，再收起。
    t.keys(&["left", "left"]);
    t.gone("changed.txt");
}

#[test]
fn copies_to_the_other_side_after_asking() {
    let mut t = open("copy", &[("a.txt", "left\n"), ("only/x.txt", "x\n")], &[("a.txt", "right\n")]);
    t.see("文本内容不一致");
    t.keys(&["mod+a", "alt+right"]);
    t.see("复制这 2 个条目？");
    t.app.press("role:button[否]").unwrap();
    assert_eq!(fs::read_to_string(t.right.join("a.txt")).unwrap(), "right\n");
    t.keys(&["alt+right"]);
    t.see("复制这 2 个条目？");
    t.app.press("role:button[是]").unwrap();
    t.see("文本内容一致");
    t.gone("文本内容不一致");
    assert_eq!(fs::read_to_string(t.right.join("a.txt")).unwrap(), "left\n");
    assert_eq!(fs::read_to_string(t.right.join("only/x.txt")).unwrap(), "x\n");
}

#[test]
fn a_file_opens_in_its_own_tab_and_saving_updates_the_list() {
    let mut t = open("tab", &[("a.txt", "1\n2\n"), ("b.txt", "b\n")], &[("a.txt", "1\n3\n"), ("b.txt", "c\n")]);
    t.keys(&["alt+down", "enter"]);
    t.see("有 1 处差异");
    t.keys(&["alt+down", "alt+right", "mod+s"]);
    t.saying("已保存");
    assert_eq!(fs::read_to_string(t.right.join("a.txt")).unwrap(), "1\n2\n");
    // 直接看下一个文件。
    t.keys(&["mod+f8"]);
    let next = t.right.join("b.txt").display().to_string();
    t.see(&next);
    // 关掉标签回到列表，刚存的那个已经相同。
    t.keys(&["mod+w"]);
    t.see("文本内容一致");
    t.see("第 2 项，共 2 项");
}

#[test]
fn a_file_on_one_side_opens_against_an_empty_text() {
    let mut t = open("single", &[("a.txt", "1\n2\n")], &[]);
    t.keys(&["alt+down", "enter"]);
    t.see("未命名");
    t.see("有 1 处差异");
}

#[test]
fn deletes_only_after_asking() {
    let mut t = open("delete", &[("a.txt", "1\n"), ("b.txt", "b\n")], &[("a.txt", "2\n"), ("b.txt", "b\n")]);
    t.menu(&["编辑(E)", "选项(O)..."]);
    t.app.press("role:button[系统]").unwrap();
    t.see("删除时放进回收站");
    t.app.press("role:checkbox[删除时放进回收站]").unwrap();
    t.app.press("role:button[确定]").unwrap();
    t.app.on_dialog(|d| {
        assert_eq!(d.title.as_deref(), Some("删除这 1 个条目？"));
        assert!(d.message.as_deref().unwrap().contains("不能找回"));
        DialogAnswer::Press("取消".to_owned())
    });
    t.keys(&["alt+down", "delete"]);
    t.app.settle();
    assert!(t.left.join("a.txt").exists() && t.right.join("a.txt").exists());
    t.app.on_dialog(|_| DialogAnswer::Press("删除".to_owned()));
    t.keys(&["delete"]);
    t.gone("a.txt");
    assert!(!t.left.join("a.txt").exists() && !t.right.join("a.txt").exists());
    assert!(t.left.join("b.txt").exists());
    // 键盘停到下一个条目上。
    t.see("第 1 项，共 1 项");
}

#[test]
fn renames_both_sides_in_place() {
    let mut t = open("rename", &[("a.txt", "1\n")], &[("a.txt", "2\n")]);
    t.keys(&["alt+down", "f2"]);
    t.app.clear("新的名字").unwrap();
    t.app.type_text("新的名字", "b.txt").unwrap();
    t.app.submit("新的名字").unwrap();
    t.see("b.txt");
    assert!(t.left.join("b.txt").exists() && t.right.join("b.txt").exists());
    assert!(!t.left.join("a.txt").exists() && !t.right.join("a.txt").exists());
}

#[test]
fn a_read_only_side_is_left_alone() {
    let mut t = open("lock", &[("a.txt", "1\n")], &[("a.txt", "2\n")]);
    t.menu(&["文件(F)", "只读(R)", "右侧只读(G)"]);
    t.see("右侧只读");
    t.keys(&["alt+down", "alt+right"]);
    t.app.settle();
    t.gone("复制这 1 个条目？");
    t.keys(&["alt+left"]);
    t.see("复制这 1 个条目？");
}

#[test]
fn filters_and_view_switches_decide_what_is_listed() {
    let files = [("a.c", "1\n"), ("a.o", "1\n"), ("sub/b.c", "b\n")];
    let mut t = open("filter", &files, &[("a.c", "2\n"), ("a.o", "1\n"), ("sub/b.c", "b\n")]);
    t.menu(&["视图(V)", "包括相同的条目(I)"]);
    t.gone("a.o");
    t.gone("sub");
    t.see("a.c");
    t.menu(&["视图(V)", "包括相同的条目(I)"]);
    t.see("a.o");
    t.menu(&["工具(T)", "过滤器(F)..."]);
    t.app.clear("掩码").unwrap();
    t.app.type_text("掩码", "*.c").unwrap();
    t.app.press("role:button[确定]").unwrap();
    t.gone("a.o");
    // 平铺时子文件夹里的文件直接列出来。
    t.menu(&["视图(V)", "树状模式(E)"]);
    t.see("b.c");
    t.gone("a.o");
}

#[test]
fn columns_can_be_chosen() {
    let mut t = open("columns", &[("a.txt", "1\n")], &[("a.txt", "2\n")]);
    t.menu(&["工具(T)", "选择列(C)..."]);
    t.app.press("role:checkbox[差异]").unwrap();
    t.app.press("role:button[确定]").unwrap();
    t.see("差异");
    t.menu(&["视图(V)", "比较结果统计(P)..."]);
    t.see("仅在单侧");
}

#[test]
fn swapping_sides_turns_the_result_around() {
    let mut t = open("swap", &[("a.txt", "1\n")], &[]);
    let place = format!("仅在左侧：{}", t.left.display());
    t.see(&place);
    t.menu(&["视图(V)", "交换窗格(A)", "交换组1与组2"]);
    let place = format!("仅在右侧：{}", t.left.display());
    t.see(&place);
}

/// 文件先建好才写内容，要等到有内容。
fn written(path: &std::path::Path) -> bool {
    fs::metadata(path).is_ok_and(|m| m.len() > 0)
}

#[test]
fn makes_a_patch_and_a_report() {
    let mut t = open("output", &[("a.txt", "1\n"), ("same.txt", "s\n")], &[("a.txt", "2\n"), ("same.txt", "s\n")]);
    let patch = t.left.with_file_name("out.patch");
    t.keys(&["alt+down"]);
    t.menu(&["工具(T)", "生成补丁(G)..."]);
    t.see("要写进补丁的文件：");
    t.app.type_text("结果", &patch.display().to_string()).unwrap();
    t.app.submit("结果").unwrap();
    t.app.wait_until("补丁", Duration::from_secs(5), |_| written(&patch)).unwrap();
    let text = fs::read_to_string(&patch).unwrap();
    assert!(text.contains("< 1\n---\n> 2\n") && !text.contains("same"), "{text}");

    let report = t.left.with_file_name("report.csv");
    t.app.on_dialog(|_| DialogAnswer::Press("确定".to_owned()));
    t.menu(&["工具(T)", "生成报告(R)..."]);
    t.see("附上每个文件的比较报告");
    t.app.type_text("报告文件", &report.display().to_string()).unwrap();
    t.app.submit("报告文件").unwrap();
    t.app.wait_until("报告", Duration::from_secs(5), |_| written(&report)).unwrap();
    let text = fs::read_to_string(&report).unwrap();
    assert!(text.lines().any(|l| l.starts_with("a.txt,")) && text.contains("same.txt"), "{text}");
}

#[test]
fn three_folders_show_the_odd_one_and_open_in_three_panes() {
    let mut t = start("three", &[
        ("left", &[("a.txt", "1\nleft\n"), ("b.txt", "b\n"), ("same.txt", "s\n")]),
        ("middle", &[("a.txt", "1\n2\n"), ("same.txt", "s\n")]),
        ("right", &[("a.txt", "1\n2\n"), ("b.txt", "b\n"), ("same.txt", "s\n")]),
    ]);
    t.see("文本内容不一致（中间与右侧一致）");
    t.see("中间日期");
    let middle = t.left.with_file_name("middle");
    t.see(&format!("中间没有：{}（左侧与右侧一致）", middle.display()));
    t.menu(&["视图(V)", "比较结果统计(P)..."]);
    t.see("中间没有：");
    t.app.press("role:button[关闭]").unwrap();
    // 只有左侧不同的不看了，再看回来。
    t.menu(&["视图(V)", "三路比较", "包括只有左侧不同的条目"]);
    t.gone("a.txt");
    t.menu(&["视图(V)", "三路比较", "包括只有左侧不同的条目"]);
    t.see("a.txt");
    t.keys(&["alt+down", "enter"]);
    t.see("有 1 处差异");
    t.see(&middle.join("a.txt").display().to_string());
    t.keys(&["mod+w"]);
    // 左边复制到右边后，变成只有中间不同。
    t.keys(&["alt+right"]);
    t.see("复制这 1 个条目？");
    t.app.press("role:button[是]").unwrap();
    t.see("文本内容不一致（左侧与右侧一致）");
    assert_eq!(fs::read_to_string(t.right.join("a.txt")).unwrap(), "1\nleft\n");
    assert_eq!(fs::read_to_string(middle.join("a.txt")).unwrap(), "1\n2\n");
}

#[test]
fn the_filter_bar_narrows_the_list_without_comparing_again() {
    let files = [("a.txt", "one\n"), ("b.rs", "TODO\n"), ("in/c.txt", "c\n"), ("in/d.rs", "d\n"), (".git/e.rs", "e\n")];
    let mut t = open("bar", &files, &files);
    t.keys(&["mod+a"]);
    t.see("已选 4 个条目");
    t.see("共 4 项");
    t.keys(&["mod+shift+l"]);
    t.app.type_text("只显示符合的条目", "*.rs|!.git\\\n").unwrap();
    t.gone("a.txt");
    t.see("b.rs");
    t.see("in");
    t.gone(".git");
    // 藏起来的不再算选中。
    t.see("已选 2 个条目");
    // 写错时说明原因，列表不变。
    t.app.type_text("只显示符合的条目", "|fe:Sise > 1\n").unwrap();
    t.see("过滤器：不认识“Sise”");
    t.see("b.rs");
    t.app.press("关闭").unwrap();
    t.see("a.txt");
    t.see(".git");
}

#[test]
fn conditions_are_added_from_the_menu() {
    let files = [("a.txt", "one\n"), ("b.rs", "TODO\n")];
    let mut t = open("bar-menu", &files, &files);
    t.keys(&["mod+shift+l"]);
    t.app.press("=").unwrap();
    t.app.choose_menu_item("加文件的条件 > 内容 > 全文里有...").unwrap();
    t.app.type_text("要找的文字", "todo").unwrap();
    t.app.press("role:button[确定]").unwrap();
    t.app.press("应用").unwrap();
    t.gone("a.txt");
    t.see("b.rs");
}

#[test]
fn a_renamed_file_is_found_and_compared() {
    let mut t = open("renamed", &[("old.txt", "same\n")], &[("new.txt", "same\n")]);
    t.menu(&["编辑(E)", "选项(O)..."]);
    t.app.press("role:button[文件夹]").unwrap();
    t.app.press("改名检测").unwrap();
    t.app.press("只找改了名的").unwrap();
    t.app.press("role:button[确定]").unwrap();
    t.saying("（右侧改成了 new.txt）");
    t.saying("（左侧改成了 old.txt）");
}

#[test]
fn files_can_be_given_an_encoding() {
    let mut t = open("encoding", &[("a.txt", "")], &[("a.txt", "")]);
    // 简体中文的“你”，也可以当成别的文字。
    fs::write(t.left.join("a.txt"), b"\xc4\xe3 1\n").unwrap();
    fs::write(t.right.join("a.txt"), b"\xc4\xe3 2\n").unwrap();
    t.keys(&["f5"]);
    t.see("文本内容不一致");
    t.keys(&["alt+down"]);
    t.menu(&["文件(F)", "文件编码(F)..."]);
    t.see("选中了 1 个文件");
    t.app.press("打开文件的代码页").unwrap();
    t.app.press("西里尔文 (Windows-1251)").unwrap();
    t.app.press("role:button[确定]").unwrap();
    t.keys(&["enter"]);
    t.see("Дг 1");
    t.see("Дг 2");
}

#[test]
fn a_new_folder_comparison_waits_for_its_folders() {
    let mut t = open("new-folder", &[("only.txt", "x")], &[]);
    t.menu(&["文件(F)", "新建(N)", "文件夹(F)"]);
    t.saying("请点上面的路径栏");
    for path in [t.left.clone(), t.right.clone()] {
        t.app.on_open_dialog(vec![path]).unwrap();
        // 选好的那一栏不再显示这句话。
        t.app.press("点这里选文件夹 >> nth=0").unwrap();
        t.app.idle(Duration::from_millis(200)).unwrap();
    }
    t.gone("点这里选文件夹");
    t.saying("用时");
    t.see("only.txt");
}

#[test]
fn a_property_of_the_files_becomes_a_column() {
    let mut t = open("properties", &[("a.txt", "abc")], &[("a.txt", "abc")]);
    t.menu(&["工具(T)", "选择列(C)..."]);
    t.app.press("role:button[附加属性]").unwrap();
    t.app.press("role:button[展开校验值]").unwrap();
    t.app.press("role:button[MD5]").unwrap();
    t.app.press("role:button[>]").unwrap();
    t.app.press("role:button[确定] >> nth=1").unwrap();
    t.see("左侧MD5");
    t.app.press("role:button[确定]").unwrap();
    // 列里要的东西变了，重新比较一遍。
    t.see("900150983cd24fb0d6963f7d28e17f72");
}
