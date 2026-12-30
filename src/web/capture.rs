//! 给网页截图：叫电脑上装着的浏览器在后台打开它。
//!
//! 界面库不能给它自己显示的网页截图，所以截到的是重新打开的网页，没有登录，也没有后来的操作。

use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use nmerge_core::lang::{fill, tr};

/// 最多等这么久。
const PATIENCE: Duration = Duration::from_secs(60);

/// 装着的 Edge、Chrome 或 Chromium。
pub fn browser() -> Option<PathBuf> {
    let from = |var: &str, rest: &str| std::env::var_os(var).map(|v| Path::new(&v).join(rest));
    let known: Vec<Option<PathBuf>> = if cfg!(windows) {
        let edge = r"Microsoft\Edge\Application\msedge.exe";
        let chrome = r"Google\Chrome\Application\chrome.exe";
        let folders = ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"];
        [edge, chrome].iter().flat_map(|exe| folders.map(|f| from(f, exe))).collect()
    } else if cfg!(target_os = "macos") {
        ["Google Chrome", "Microsoft Edge", "Chromium", "Brave Browser"]
            .iter()
            .map(|name| Some(format!("/Applications/{name}.app/Contents/MacOS/{name}").into()))
            .collect()
    } else {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let names = ["google-chrome", "google-chrome-stable", "chromium", "chromium-browser", "microsoft-edge"];
        let folders: Vec<PathBuf> = std::env::split_paths(&path).collect();
        names.iter().flat_map(|name| folders.iter().map(move |f| Some(f.join(name)))).collect()
    };
    known.into_iter().flatten().find(|p| p.is_file())
}

/// 把 `url` 按 `size` 截成图，写到 `to`。`scratch` 是给浏览器放临时数据的文件夹。
pub fn shoot(browser: &Path, url: &str, (width, height): (u32, u32), agent: &str, to: &Path, scratch: &Path) -> Result<(), String> {
    let mut run = Command::new(browser);
    run.args(["--headless=new", "--hide-scrollbars", "--disable-gpu", "--no-first-run", "--force-device-scale-factor=1", "--timeout=30000"])
        .arg(format!("--user-data-dir={}", scratch.display()))
        .arg(format!("--window-size={width},{height}"))
        .arg(format!("--screenshot={}", to.display()));
    if !agent.is_empty() {
        run.arg(format!("--user-agent={agent}"));
    }
    let mut child = run.arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?;
    let started = Instant::now();
    loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(_) if to.is_file() => return Ok(()),
            Some(status) => return Err(fill!("浏览器没有交出截图（{status}）", status)),
            None if started.elapsed() > PATIENCE => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(tr("浏览器一分钟还没有截好").to_owned());
            }
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}
