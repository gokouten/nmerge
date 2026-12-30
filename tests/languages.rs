//! 换一种语言：界面上不留中文，没保存的改动还在。

mod common;

use std::{collections::BTreeSet, time::Duration};

use common::{Case, start};
use nmerge_core::lang::tr;
use nsh_app_nmerge::{Workspace, WorkspaceProps};
use nsh_core::platform::{Idiom, Os};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;

/// 屏幕上带汉字的文字，除了语言的名字。
fn leftovers(t: &Case) -> BTreeSet<String> {
    let screen = t.app.screen();
    let mut all: Vec<String> = screen.texts().into_iter().map(str::to_owned).collect();
    let mut nodes = vec![screen.accessibility(None).unwrap().unwrap()];
    while let Some(node) = nodes.pop() {
        all.push(node.name);
        all.extend([node.label, node.value, node.description].into_iter().flatten());
        nodes.extend(node.children);
    }
    for part in NAMES {
        all.iter_mut().for_each(|s| *s = s.replace(part, ""));
    }
    all.retain(|s| !s.contains(RULER) && s.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c) || "，。：（）".contains(c)));
    all.into_iter().collect()
}

/// 语言的名字用它自己的写法。
const NAMES: [&str; 3] = ["简体中文", "繁體中文", "日本語"];
/// 表格按这一串字量列宽，看不见。
const RULER: &str = "中中中中";

/// 边看边记下留着中文的地方。
#[derive(Default)]
struct Found(Vec<String>);

impl Found {
    fn look(&mut self, t: &mut Case, place: &str) {
        let _ = t.app.idle(Duration::from_millis(100));
        for text in leftovers(t) {
            if !self.0.iter().any(|w| w.ends_with(&format!(": {text}"))) {
                self.0.push(format!("{place}: {text}"));
            }
        }
    }
}

/// 从“帮助”菜单换成英文。
fn to_english(t: &mut Case) {
    t.choose(&["帮助(H)", "界面语言(T)", "English"]);
    t.saying("Help");
}

/// 语言是整个程序的，所以几种窗口在一个测试里挨个看。
#[test]
fn switching_the_language_leaves_nothing_behind() {
    let mut found = Found::default();
    text_window(&mut found);
    for (name, files) in OTHERS {
        let mut t = start(&format!("languages-{name}"), files);
        let _ = t.app.idle(Duration::from_millis(200));
        to_english(&mut t);
        found.look(&mut t, name);
    }
    let mut t = folders();
    to_english(&mut t);
    // 说过的话不会改口，重新比较一次才换。
    t.keys(&["f5"]);
    t.saying("Took");
    found.look(&mut t, "文件夹");
    for path in [&["工具(T)", "选择列(C)..."][..], &["工具(T)", "过滤器(F)..."], &["工具(T)", "生成报告(R)..."]] {
        t.choose(&path.iter().map(|p| tr(p)).collect::<Vec<_>>());
        found.look(&mut t, path[1]);
        t.keys(&["escape"]);
    }
    for menu in ["文件(F)", "编辑(E)", "视图(V)", "合并(M)", "工具(T)"] {
        t.app.press(tr(menu)).unwrap();
        found.look(&mut t, menu);
        t.keys(&["escape"]);
    }
    assert!(found.0.is_empty(), "{}", found.0.join("\n"));
}

/// 比较两个文件夹。
fn folders() -> Case {
    let dir = std::env::temp_dir().join(format!("nmerge-languages-folder-{}", std::process::id()));
    let sides = ["left", "right"].map(|side| dir.join(side));
    for side in &sides {
        std::fs::create_dir_all(side).unwrap();
        std::fs::write(side.join("same.txt"), "1\n").unwrap();
        std::fs::write(side.join("differs.txt"), side.display().to_string()).unwrap();
    }
    std::fs::write(sides[0].join("only.txt"), "1\n").unwrap();
    let files: Vec<String> = sides.iter().map(|s| s.display().to_string()).collect();
    let root = Root::new::<Workspace>(move || WorkspaceProps { files: files.clone().into() });
    let mut config = EngineConfig::new(root);
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    let mut t = Case { app: Headless::start(config).unwrap(), left: sides[0].clone(), right: sides[1].clone() };
    t.saying("用时");
    t
}

type Files = &'static [(&'static str, &'static [u8])];
const OTHERS: [(&str, Files); 5] = [
    ("image", &[("a.png", include_bytes!("languages.png")), ("b.png", include_bytes!("languages.png"))]),
    ("table", &[("a.csv", b"x,y\n1,2\n"), ("b.csv", b"x,y\n1,3\n")]),
    ("binary", &[("a.bin", b"ab\0cd"), ("b.bin", b"ab\0ce")]),
    ("three", &[("a.txt", b"1\n2\n"), ("b.txt", b"1\n3\n"), ("c.txt", b"1\n4\n")]),
    ("conflict", &[("a.txt", b"1\n<<<<<<< a\n2\n=======\n3\n>>>>>>> b\n"), ("b.txt", b"1\n")]),
];

fn text_window(found: &mut Found) {
    let mut t = start("languages", &[("left.txt", "one\ntwo\nthree\n"), ("right.txt", "one\n2\nthree\n")]);
    t.saying("有 1 处差异");
    t.keys(&["alt+down", "alt+right"]);
    to_english(&mut t);
    found.look(&mut t, "主窗口");
    // 没保存的改动还在。
    t.keys(&["mod+s"]);
    t.saying("Saved");
    assert_eq!(std::fs::read_to_string(&t.right).unwrap(), "one\ntwo\nthree\n");

    for menu in ["文件(F)", "编辑(E)", "视图(V)", "合并(M)", "工具(T)", "插件(P)", "窗口(W)", "帮助(H)"] {
        t.app.press(tr(menu)).unwrap();
        found.look(&mut t, menu);
        t.keys(&["escape"]);
    }
    let dialogs: [&[&str]; 13] = [
        &["文件(F)", "打开(O)..."],
        &["文件(F)", "文件编码(F)..."],
        &["编辑(E)", "查找(I)..."],
        &["编辑(E)", "替换(C)..."],
        &["编辑(E)", "标记(M)..."],
        &["编辑(E)", "转到(G)..."],
        &["视图(V)", "选择字体(F)..."],
        &["文件(F)", "页面设置(U)..."],
        &["工具(T)", "过滤器(F)..."],
        &["工具(T)", "生成补丁(G)..."],
        &["工具(T)", "生成报告(R)..."],
        &["插件(P)", "插件设置(L)..."],
        &["帮助(H)", "关于 nmerge(A)..."],
    ];
    for path in dialogs {
        t.choose(&path.iter().map(|p| tr(p)).collect::<Vec<_>>());
        found.look(&mut t, path[1]);
        t.keys(&["escape"]);
    }
    t.keys(&["mod+,"]);
    for page in ["常规", "比较", "文件夹", "表格", "二进制", "图像", "网页", "编辑器", "比较/合并", "颜色", "差异", "语法", "系统", "代码页", "备份文件"] {
        // 状态栏上也有叫“语法”的，选项窗口的在后面。
        let button = format!("role:button[{}]", tr(page));
        let last = t.app.screen().count(&button).unwrap() - 1;
        t.app.press(&format!("{button} >> nth={last}")).unwrap();
        found.look(&mut t, page);
    }
    t.keys(&["escape"]);
}
