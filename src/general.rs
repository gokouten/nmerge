//! “常规”设置：打开对话框、关闭窗口和只开一个 nmerge。

use std::{
    fs::File,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use nmerge_core::lang::Lang;
use nsh_core::element::next_second_instance;

use crate::{
    app::App,
    launch::Launch,
    settings::{name_in, pick},
};

/// 已经开着一个 nmerge 时，再启动一次怎么办。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Single {
    /// 另开一个。
    #[default]
    Off,
    /// 交给开着的那个，自己退出。
    On,
    /// 交给开着的那个，等它关掉才退出；给等着返回的程序（例如 Git）用。
    Wait,
}

pub const SINGLE: [(Single, &str, &str); 3] =
    [(Single::Off, "off", "可以同时开几个"), (Single::On, "on", "只开一个"), (Single::Wait, "wait", "只开一个，后来的等它关掉")];

/// 打开对话框里输入路径时提示什么。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Complete {
    Nothing,
    #[default]
    Files,
    Recent,
}

pub const COMPLETE: [(Complete, &str, &str); 3] =
    [(Complete::Nothing, "nothing", "不提示"), (Complete::Files, "files", "磁盘上的文件和文件夹"), (Complete::Recent, "recent", "最近比较过的")];

#[derive(Clone, PartialEq, Debug)]
pub struct GeneralSettings {
    /// 在打开对话框里边输入边检查路径。
    pub verify: bool,
    pub single: Single,
    /// 一次关掉几个标签时先问。
    pub ask_many: bool,
    /// 启动时没有给文件就显示打开对话框。
    pub open_first: bool,
    /// 按“比较”后关掉打开对话框。
    pub close_open: bool,
    pub complete: Complete,
    /// 打开对话框下面列出最近的比较。
    pub show_recent: bool,
    /// 界面语言；`None` 跟随系统。
    pub language: Option<Lang>,
}

impl Default for GeneralSettings {
    fn default() -> GeneralSettings {
        GeneralSettings { verify: true, single: Single::Off, ask_many: false, open_first: false, close_open: true, complete: Complete::Files, show_recent: false, language: None }
    }
}

impl GeneralSettings {
    pub fn describe(&self) -> [(&'static str, String); 8] {
        [
            ("open_verify", self.verify.to_string()),
            ("single_instance", name_in(&SINGLE, self.single).to_owned()),
            ("ask_closing_many", self.ask_many.to_string()),
            ("open_at_start", self.open_first.to_string()),
            ("open_closes", self.close_open.to_string()),
            ("open_completes", name_in(&COMPLETE, self.complete).to_owned()),
            ("open_shows_recent", self.show_recent.to_string()),
            ("language", language_name(self.language).to_owned()),
        ]
    }

    pub fn restore(&mut self, name: &str, value: &str) {
        let on = value == "true";
        match name {
            "open_verify" => self.verify = on,
            "single_instance" => self.single = pick(&SINGLE, value, self.single),
            "ask_closing_many" => self.ask_many = on,
            "open_at_start" => self.open_first = on,
            "open_closes" => self.close_open = on,
            "open_completes" => self.complete = pick(&COMPLETE, value, self.complete),
            "open_shows_recent" => self.show_recent = on,
            "language" => self.language = Lang::from_code(value),
            _ => {}
        }
    }
}

/// 保存设置用的语言名字。
pub fn language_name(language: Option<Lang>) -> &'static str {
    language.map_or("system", Lang::code)
}

/// 要不要只开一个，得在界面启动以前知道，所以除了设置里那份，再单独记一个小文件。
const NOTE: &str = "single-instance";
/// 开着的那个锁住它，后来的等锁放开。
const LOCK: &str = "running";
static STARTED: AtomicBool = AtomicBool::new(false);

pub fn note_single(single: Single) {
    let note = crate::settings::folder().join(NOTE);
    let text = name_in(&SINGLE, single);
    let old = std::fs::read_to_string(&note).unwrap_or_else(|_| name_in(&SINGLE, Single::Off).to_owned());
    if old != text && std::fs::write(&note, text).is_err() {
        log::warn!("没有记下只开一个的设置");
    }
}

/// 这次启动怎么办：命令行里写了的优先，否则看设置。
pub fn single_now(folder: &Path, args: impl Iterator<Item = String>) -> Single {
    let asked = args.filter_map(|a| match a.trim_start_matches(['-', '/']).to_ascii_lowercase().as_str() {
        _ if !a.starts_with(['-', '/']) => None,
        "s" => Some(Single::On),
        "sw" => Some(Single::Wait),
        "s-" => Some(Single::Off),
        _ => None,
    });
    asked.last().unwrap_or_else(|| pick(&SINGLE, std::fs::read_to_string(folder.join(NOTE)).unwrap_or_default().trim(), Single::Off))
}

/// `-g 名字` 的名字，换成能放进文件名和程序标识里的写法；没有写就是空的。只开一个时，不同的组各开各的。
pub fn group_now(args: impl Iterator<Item = String>) -> String {
    let after = args.skip_while(|a| !["-g", "/g", "--g"].contains(&a.to_ascii_lowercase().as_str())).nth(1);
    after.map_or(String::new(), |name| ".g".to_owned() + &name.bytes().take(40).map(|b| format!("{b:02x}")).collect::<String>())
}

/// 界面启动前调用。开着的那个从头到尾拿着返回的锁。
pub fn hold(folder: &Path, group: &str, single: Single) -> Option<File> {
    if single == Single::Off || std::fs::create_dir_all(folder).is_err() {
        return None;
    }
    let file = File::create(folder.join(format!("{LOCK}{group}"))).ok()?;
    file.try_lock().ok()?;
    Some(file)
}

/// 界面结束后调用：自己没有开过窗口，就是交给了别的，按要求等它关掉。
pub fn wait(folder: &Path, group: &str, single: Single) {
    if single == Single::Wait
        && !STARTED.load(Ordering::Relaxed)
        && let Ok(file) = File::open(folder.join(format!("{LOCK}{group}")))
        && let Err(error) = file.lock()
    {
        log::warn!("没法等开着的 nmerge：{error}");
    }
}

/// 后来启动的把命令行交过来，照着打开。
pub fn listen(app: App) {
    STARTED.store(true, Ordering::Relaxed);
    app.start(async move {
        loop {
            let other = next_second_instance().await;
            app.launch_again(Launch::parse(other.args), Path::new(&other.cwd));
        }
    });
}

/// 名字以输入的开头的文件和文件夹，文件夹在前；最多 `most` 个。
pub fn completions(typed: &str, most: usize) -> Vec<String> {
    let separators: &[char] = if cfg!(windows) { &['/', '\\'] } else { &['/'] };
    let Some(cut) = typed.rfind(separators) else { return Vec::new() };
    let (folder, start) = typed.split_at(cut + 1);
    let start = start.to_lowercase();
    let Ok(entries) = std::fs::read_dir(PathBuf::from(folder)) else { return Vec::new() };
    let mut found: Vec<(bool, String)> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let fits = name.to_lowercase().starts_with(&start) && (!name.starts_with('.') || start.starts_with('.'));
            fits.then(|| (!e.path().is_dir(), name))
        })
        .collect();
    found.sort_by_cached_key(|(file, name)| (*file, name.to_lowercase()));
    found.truncate(most);
    found.into_iter().map(|(_, name)| format!("{folder}{name}")).filter(|p| p != typed).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_line_wins_over_the_setting() {
        let nowhere = Path::new("/no/such/folder");
        let now = |args: &[&str]| single_now(nowhere, args.iter().map(|a| a.to_string()));
        assert_eq!(now(&[]), Single::Off);
        assert_eq!(now(&["-s", "a.txt"]), Single::On);
        assert_eq!(now(&["/sw", "a.txt"]), Single::Wait);
        assert_eq!(now(&["s", "sw"]), Single::Off);
    }

    #[test]
    fn a_typed_path_is_completed() {
        let root = std::env::temp_dir().join(format!("nmerge-complete-{}", std::process::id()));
        std::fs::create_dir_all(root.join("Beta")).unwrap();
        for name in ["beta.txt", "alpha.txt", ".bet"] {
            std::fs::write(root.join(name), "").unwrap();
        }
        let at = |name: &str| root.join(name).display().to_string();
        assert_eq!(completions(&at("be"), 9), [at("Beta"), at("beta.txt")]);
        assert_eq!(completions(&at("alpha.txt"), 9), Vec::<String>::new());
        assert_eq!(completions("be", 9), Vec::<String>::new());
    }
}
