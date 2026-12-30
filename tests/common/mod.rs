//! 打开一对文件，和几个常用的步骤。

#![allow(dead_code, reason = "各个测试文件只用到其中一部分")]

use std::{fs, path::PathBuf, time::Duration};

use nsh_app_nmerge::{Workspace, WorkspaceProps};
use nsh_core::platform::{Idiom, Os};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;

pub struct Case {
    pub app: Headless,
    pub left: PathBuf,
    pub right: PathBuf,
}

/// 在各自的临时目录里打开两个文件。
pub fn open(name: &str, left: &str, right: &str) -> Case {
    start(name, &[("left.txt", left), ("right.txt", right)])
}

/// 打开三个文件：左、中、右。
pub fn open_three(name: &str, [left, middle, right]: [&str; 3]) -> Case {
    start(name, &[("left.txt", left), ("middle.txt", middle), ("right.txt", right)])
}

/// 只打开一个文件。
pub fn open_one(name: &str, file: &str, text: &str) -> Case {
    start(name, &[(file, text)])
}

pub fn start(name: &str, files: &[(&str, impl AsRef<[u8]>)]) -> Case {
    start_with(name, files, files.len())
}

/// 写好全部文件，只打开最后 `opened` 个。
pub fn start_with(name: &str, files: &[(&str, impl AsRef<[u8]>)], opened: usize) -> Case {
    launch(name, &[], files, opened)
}

/// 带着命令行参数打开。
pub fn start_args(name: &str, args: &[&str], files: &[(&str, impl AsRef<[u8]>)]) -> Case {
    launch(name, args, files, files.len())
}

/// 当作 macOS 来打开。
pub fn start_mac_args(name: &str, args: &[&str], files: &[(&str, impl AsRef<[u8]>)]) -> Case {
    launch_on(Os::MacOs, name, args, files, files.len())
}

fn launch(name: &str, args: &[&str], files: &[(&str, impl AsRef<[u8]>)], opened: usize) -> Case {
    launch_on(Os::Linux, name, args, files, opened)
}

fn launch_on(os: Os, name: &str, args: &[&str], files: &[(&str, impl AsRef<[u8]>)], opened: usize) -> Case {
    // 测试按中文找字；`tests/languages.rs` 会先定成别的。
    nsh_app_nmerge::lang::pretend(nmerge_core::lang::Lang::Chinese);
    let dir = std::env::temp_dir().join(format!("nmerge-{}-{name}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    for (name, text) in files {
        fs::write(dir.join(name), text).unwrap();
    }
    let paths = files[files.len() - opened..].iter().map(|(name, _)| dir.join(name).display().to_string()).collect::<Vec<_>>();
    // 项目文件自己不显示，显示的是里面的路径。
    let shown = paths[paths.len() - 1].clone();
    let shown = if shown.ends_with(".WinMerge") { dir.join(files[0].0).display().to_string() } else { shown };
    let paths: Vec<String> = args.iter().map(|a| (*a).to_owned()).chain(paths).collect();
    let root = Root::new::<Workspace>(move || WorkspaceProps { files: paths.clone().into() });
    // 默认是手机，换成桌面才有窗口。
    let mut config = EngineConfig::new(root);
    config.environment.os = os;
    config.environment.idiom = Idiom::Desktop;
    let mut app = Headless::start(config).unwrap();
    // 空窗口也显示“完全相同”，所以先等文件读进来。
    app.wait_until("文件读进来", Duration::from_secs(5), |s| s.texts().iter().any(|t| t.contains(&shown))).unwrap();
    Case { app, left: dir.join("left.txt"), right: dir.join("right.txt") }
}

impl Case {
    /// 等对话框出来，按 `on_dialog` 回答。框架只在走一步时回答，光等着不回答；机器忙时对话框会晚出来。
    #[allow(dead_code)]
    pub fn answer_dialog(&mut self) {
        self.app.wait_until("对话框", Duration::from_secs(20), |s| !s.dialogs().is_empty()).unwrap();
        self.keys(&[]);
    }

    pub fn keys(&mut self, keys: &[&str]) {
        self.app.press_keys(keys).unwrap();
    }

    pub fn see(&mut self, text: &str) {
        self.app.wait_for(text).unwrap();
    }

    /// 选应用菜单里的一项。
    pub fn menu(&mut self, label: &str) {
        self.app.press("文件(F)").unwrap();
        self.app.press(label).unwrap();
    }

    pub fn save(&mut self, side: &str) {
        self.keys(&["mod+s"]);
        self.app
            .wait_until("saved", Duration::from_secs(5), |s| s.texts().iter().any(|t| t.contains("已保存") && t.contains(side)))
            .unwrap();
    }

    /// 等到有一段文字包含 `part`。
    pub fn saying(&mut self, part: &str) {
        let found = self.app.wait_until(part, Duration::from_secs(5), |s| s.texts().iter().any(|t| t.contains(part)));
        found.unwrap_or_else(|e| panic!("{e}\n{:?}", self.app.screen().texts()));
    }

    /// 依次按菜单里的几项。
    pub fn choose(&mut self, path: &[&str]) {
        for label in path {
            self.app.press(*label).unwrap();
        }
    }
}

/// 从“生成报告”对话框写一份报告，返回内容。
#[allow(dead_code)]
pub fn report(t: &mut Case) -> String {
    let out = t.left.with_file_name("report.html");
    t.choose(&["工具(T)", "生成报告(R)..."]);
    t.app.type_text("报告文件", &out.display().to_string()).unwrap();
    t.app.press("role:button[确定]").unwrap();
    let written = out.clone();
    t.app.wait_until("报告写好", Duration::from_secs(5), move |_| std::fs::read_to_string(&written).is_ok_and(|s| s.ends_with("</html>\n"))).unwrap();
    std::fs::read_to_string(&out).unwrap()
}
