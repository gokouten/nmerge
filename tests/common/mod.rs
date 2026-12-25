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
    let dir = std::env::temp_dir().join(format!("nmerge-{}-{name}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let paths = ["left.txt", "right.txt"].map(|n| dir.join(n));
    fs::write(&paths[0], left).unwrap();
    fs::write(&paths[1], right).unwrap();
    let files = paths.iter().map(|p| p.display().to_string()).collect::<Vec<_>>();
    let root = Root::new::<Workspace>(move || WorkspaceProps { files: files.clone().into() });
    // 默认是手机，换成桌面才有窗口。
    let mut config = EngineConfig::new(root);
    config.environment.os = Os::Linux;
    config.environment.idiom = Idiom::Desktop;
    let mut app = Headless::start(config).unwrap();
    let [left, right] = paths;
    // 空窗口也显示“完全相同”，所以先等文件读进来。
    let shown = right.display().to_string();
    app.wait_for(shown.as_str()).unwrap();
    Case { app, left, right }
}

impl Case {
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
