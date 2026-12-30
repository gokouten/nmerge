//! 命令行。写法照 WinMerge 的命令行说明，参数用 `-` 或 `/` 开头都行。

use std::{collections::VecDeque, path::{Path, PathBuf}};

use nmerge_core::{Choice, Choices, Side};
use nsh_core::{element::desktop::quit, prelude::*};

use crate::{
    codepage::encoding,
    app::{App, ChosenEncoding, Doc, Kind},
    folder::settings::METHODS,
    settings,
    dialogs::character,
};
use nmerge_core::lang::{fill, tr};

/// 命令行要求的事。各栏一份的按画面从左到右，见 [`Launch::place`]。
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Launch {
    pub paths: Vec<PathBuf>,
    locks: [bool; 3],
    names: [Option<String>; 3],
    /// 不记到最近比较过的里。
    pub forget: bool,
    /// 按一次 Esc 就退出。
    pub esc_quits: bool,
    /// 相同就退出；`true` 时先说一声。
    close_if_same: Option<bool>,
    filter: Option<String>,
    subfolders: Option<bool>,
    method: Option<String>,
    kind: Option<String>,
    /// 改设置里的哪几项，名字和 [`settings`] 里的一样。
    changes: Vec<(String, String)>,
    encoding: Option<String>,
    language: Option<String>,
    delimiter: Option<char>,
    focus: Option<usize>,
    line: Option<u32>,
    column: Option<u32>,
    /// 这几个文件用哪些插件。
    choices: Choices,
    output: Option<PathBuf>,
    report: Option<PathBuf>,
    /// 不弹任何对话框，做完就退出。
    pub quiet: bool,
    /// 退出时用返回值说明比较结果。
    exit_code: bool,
    /// 三路比较完了就自动合并到这一栏。
    merge: Option<Side>,
    /// 设置存在这个文件里，不用平常的那份。
    pub settings: Option<PathBuf>,
    /// 不读也不存设置。
    pub fresh: bool,
    new: bool,
    twin: bool,
    clipboard: bool,
    pub minimized: bool,
    pub maximized: bool,
    /// 认得但还做不到的，和缺了值的。
    unused: Vec<String>,
}

/// 后面跟着一个值的参数。
const WITH_VALUE: &[&str] = &[
    "f", "m", "t", "dl", "dm", "dr", "o", "or", "l", "c", "cp", "fileext", "table-delimiter", "cfg", "inifile", "g", "unpacker", "prediffer",
];
const ALONE: &[&str] = &[
    "r", "r-", "e", "x", "xq", "s", "s-", "sw", "ul", "um", "ur", "u", "ub", "wl", "wm", "wr", "fl", "fm", "fr", "al", "am", "ar", "new",
    "self-compare", "clipboard-compare", "minimize", "maximize", "noninteractive", "noprefs", "enableexitcode", "?",
];
/// 忽略什么，可以带 `:0`、`:1`；后面是对应的设置。
const IGNORE: &[(&str, &str)] = &[
    ("ignorews", "whitespace"),
    ("ignoreblanklines", "ignore_blank_lines"),
    ("ignorecase", "ignore_case"),
    ("ignoreeol", "ignore_eol"),
    ("ignorecodepage", "ignore_codepage"),
    ("ignorecomments", "ignore_comments"),
];

/// 参数名；不是参数就是路径。`/` 开头的只认得名字才算，别的系统上那是路径。
fn option(arg: &str) -> Option<String> {
    let name = |rest: &str| {
        let rest = rest.to_ascii_lowercase();
        let plain = rest.split_once(':').map_or(rest.as_str(), |(name, _)| name);
        let known = WITH_VALUE.contains(&rest.as_str()) || ALONE.contains(&rest.as_str()) || IGNORE.iter().any(|i| i.0 == plain);
        (known, rest)
    };
    if let Some(rest) = arg.strip_prefix("--").or_else(|| arg.strip_prefix('-')).filter(|r| !r.is_empty()) {
        return Some(name(rest).1);
    }
    let (known, rest) = name(arg.strip_prefix('/')?);
    (known && !Path::new(arg).exists()).then_some(rest)
}

impl Launch {
    /// 命令行给了要比较的东西。
    pub fn has_work(&self) -> bool {
        !self.paths.is_empty() || self.new || self.clipboard
    }

    pub fn parse(args: impl IntoIterator<Item = String>) -> Launch {
        let mut args: VecDeque<String> = args.into_iter().collect();
        let mut l = Launch::default();
        while let Some(arg) = args.pop_front() {
            let Some(name) = option(&arg) else {
                if l.paths.len() < 3 && !arg.is_empty() {
                    l.paths.push(arg.into());
                }
                continue;
            };
            if WITH_VALUE.contains(&name.as_str()) {
                match args.pop_front() {
                    Some(value) => l.set(&name, value),
                    None => l.unused.push(arg),
                }
            } else if !l.turn_on(&name) {
                l.unused.push(arg);
            }
        }
        l
    }

    fn set(&mut self, name: &str, value: String) {
        match name {
            "f" => self.filter = Some(value),
            "m" => self.method = Some(value),
            "t" => self.kind = Some(value.to_ascii_lowercase()),
            "dl" => self.names[0] = Some(value),
            "dm" => self.names[1] = Some(value),
            "dr" => self.names[2] = Some(value),
            "unpacker" => self.choices.unpack = Choice::Use(value),
            "prediffer" => self.choices.prediff = Choice::Use(value),
            "o" => self.output = Some(value.into()),
            "inifile" => self.settings = Some(value.into()),
            // 启动界面以前就看过了，见 `general::group_now`。
            "g" => {}
            "or" => self.report = Some(value.into()),
            "l" => self.line = value.parse().ok(),
            "c" => self.column = value.parse().ok(),
            "cp" => self.encoding = Some(encoding(&value)),
            "fileext" => self.language = Some(value.trim_start_matches('.').to_owned()),
            "table-delimiter" => self.delimiter = character(&value),
            "cfg" => match value.split_once('=').and_then(|(name, value)| setting(name.trim(), value.trim())) {
                Some(change) => self.changes.push(change),
                None => self.unused.push(format!("-cfg {value}")),
            },
            _ => self.unused.push(format!("-{name} {value}")),
        }
    }

    fn turn_on(&mut self, name: &str) -> bool {
        let (plain, value) = name.split_once(':').unwrap_or((name, "1"));
        if let Some((_, setting)) = IGNORE.iter().find(|i| i.0 == plain) {
            let value = match (*setting, value) {
                ("whitespace", "0") => "compare",
                ("whitespace", "2") => "all",
                ("whitespace", _) => "changes",
                (_, "0") => "false",
                _ => "true",
            };
            self.changes.push(((*setting).to_owned(), value.to_owned()));
            return true;
        }
        match name {
            "r" => self.subfolders = Some(true),
            "r-" => self.subfolders = Some(false),
            "e" => self.esc_quits = true,
            "x" => self.close_if_same = Some(true),
            "xq" => self.close_if_same = Some(false),
            "u" | "ub" | "ul" | "um" | "ur" => self.forget = true,
            "wl" => self.locks[0] = true,
            "wm" => self.locks[1] = true,
            "wr" => self.locks[2] = true,
            "fl" => self.focus = Some(0),
            "fm" => self.focus = Some(1),
            "fr" => self.focus = Some(2),
            "al" => self.merge = Some(Side::Left),
            "am" => self.merge = Some(Side::Middle),
            "ar" => self.merge = Some(Side::Right),
            "new" => self.new = true,
            "self-compare" => self.twin = true,
            "clipboard-compare" => self.clipboard = true,
            "minimize" => self.minimized = true,
            "maximize" => self.maximized = true,
            "noninteractive" => self.quiet = true,
            "noprefs" => self.fresh = true,
            "enableexitcode" => self.exit_code = true,
            // 启动界面以前就看过了，见 `general::single_now`。
            "s" | "sw" | "s-" => {}
            _ => return false,
        }
        true
    }

    /// 第 `n` 个路径（共 `count` 个）是左、中、右里的哪一个。
    fn place(n: usize, count: usize) -> usize {
        if count == 2 && n == 1 { 2 } else { n }
    }
}

/// `-cfg` 写的一项设置：可以是自己的名字，也认 WinMerge 说明里举例的几个。
fn setting(name: &str, value: &str) -> Option<(String, String)> {
    let on = || if value == "0" { "false" } else { "true" }.to_owned();
    let (name, value) = match name.rsplit(['/', '\\']).next()? {
        "DiffContextV2" => ("context", if value == "-1" { "all".to_owned() } else { value.to_owned() }),
        "ViewLineNumbers" => ("line_numbers", on()),
        "DirViewExpandSubdirs" => ("folder_expand", ["none", "all", "different", "identical"].get(value.parse::<usize>().ok()?)?.to_string()),
        "ReportType" => ("report_style", ["csv", "txt", "html", "xml"].get(value.parse::<usize>().ok()?)?.to_string()),
        "IncludeFileCmpReport" => ("report_files", on()),
        "DiffAlgo" | "DiffAlgorithm" => ("algorithm", ["myers", "minimal", "histogram", "histogram"].get(value.parse::<usize>().ok()?)?.to_string()),
        own => (own, value.to_owned()),
    };
    Some((name.to_owned(), value))
}

impl App {
    /// 后来启动的那个在 `cwd` 里要求的事。它已经退出了，不用等它，也不能替它退出。
    pub fn launch_again(&self, mut launch: Launch, cwd: &Path) {
        let places = launch.paths.iter_mut().chain(&mut launch.output).chain(&mut launch.report);
        places.filter(|p| !crate::web::is_url(&p.to_string_lossy())).for_each(|p| *p = cwd.join(&p));
        (launch.quiet, launch.exit_code, launch.close_if_same) = (false, false, None);
        self.launched.replace(false);
        self.shown.set(true);
        self.launch(launch);
    }

    /// 启动时什么也没给，设置里又要求先选文件。
    pub fn opens_with_dialog(&self) -> bool {
        let empty = self.launch.with(|l| !l.has_work() && !l.quiet);
        empty && self.shared.general.with_untracked(|g| g.open_first)
    }

    /// 照命令行办事。
    pub fn launch(&self, launch: Launch) {
        self.launch.replace(launch.clone());
        for (name, value) in &launch.changes {
            settings::restore(self.shared, name, value);
        }
        if !launch.unused.is_empty() {
            self.log(fill!("命令行里这些没有用上：{0}", [launch.unused.join("  ")]));
        }
        self.shared.folder.update(|f| {
            f.filter = launch.filter.clone().unwrap_or(std::mem::take(&mut f.filter));
            f.include_subfolders = launch.subfolders.unwrap_or(f.include_subfolders);
            let names = [("full", "contents"), ("sizedate", "date_size")];
            if let Some(method) = &launch.method {
                let method = method.to_ascii_lowercase();
                let own = names.iter().find(|n| n.0 == method).map_or(method.as_str(), |n| n.1);
                f.method = settings::pick(&METHODS, own, f.method);
            }
        });
        if launch.clipboard {
            return self.open_clipboard();
        }
        let mut paths = launch.paths.clone();
        if launch.twin && let [one] = &paths[..] {
            paths = vec![one.clone(), one.clone()];
        }
        // 文件和文件夹放在一起时，指文件夹里同名的那个文件。
        if let Some(name) = paths.iter().find(|p| p.is_file()).and_then(|p| p.file_name()).map(ToOwned::to_owned) {
            for path in paths.iter_mut().filter(|p| p.is_dir() && p.join(&name).is_file()) {
                path.push(&name);
            }
        }
        if let Some(name) = &launch.encoding {
            let chosen = ChosenEncoding { load: name.clone(), save: name.clone(), bom: false };
            self.encodings.with(|all| all.extend(paths.iter().map(|p| (p.clone(), chosen.clone()))));
        }
        let kind = match launch.kind.as_deref() {
            Some("text" | "table") => Some(Kind::Text),
            Some("binary") => Some(Kind::Binary),
            Some("image") => Some(Kind::Image),
            Some("webpage") => Some(Kind::Web),
            _ => None,
        };
        let count = paths.len();
        let lock = |n: usize| launch.locks[Launch::place(n, count)] || launch.twin && n > 0;
        match count {
            0 if launch.new => match kind {
                Some(Kind::Binary) => self.new_binary(false),
                Some(Kind::Image) => drop(self.new_image(false)),
                Some(Kind::Web) => self.new_web(false),
                _ => drop(self.new_text()),
            },
            0 | 1 => self.dropped(paths),
            _ => {
                let given: Vec<_> = paths.into_iter().enumerate().map(|(n, p)| (p, lock(n))).collect();
                if launch.choices != Choices::default() {
                    self.choose_for(given.iter().map(|g| g.0.as_path()), &launch.choices);
                }
                match kind.filter(|_| given.iter().all(|g| !g.0.is_dir())) {
                    Some(kind) => self.show_files(kind, given.into_iter().map(|(p, l)| (Some(p), l)).collect(), None, None),
                    None => self.compare(given),
                }
                if let Some(doc) = untracked(|| self.doc()) {
                    let names = |s: Side| {
                        let place = match s {
                            Side::Left => 0,
                            Side::Middle => 1,
                            Side::Right => 2,
                        };
                        launch.names[place].clone().map(SharedString::from)
                    };
                    doc.sides().iter().for_each(|s| doc.set_caption(*s, names(*s)));
                }
            }
        }
    }

    /// 第一次比较完了，`same` 是全都相同。
    pub async fn finished(self, same: bool, doc: Doc) {
        let launch = self.launch.get();
        if launch.paths.is_empty() || self.launched.replace(true) {
            return;
        }
        if let Doc::Text(store) = doc {
            if let Some(name) = &launch.language {
                let known = crate::menu::language_of(name);
                store.sides().iter().for_each(|s| store.pane(*s).language.set(known));
            }
            if launch.kind.as_deref() == Some("table") || launch.delimiter.is_some() {
                store.show_as_delimited(launch.delimiter);
            }
            if launch.line.is_some() || launch.column.is_some() || launch.focus.is_some() {
                let side = store.sides()[launch.focus.map_or(0, |f| if store.three { f } else { f.min(1) })];
                store.go_to_position(side, launch.line.unwrap_or(1).max(1) - 1, launch.column.unwrap_or(1).max(1) - 1);
            }
            if let Some(to) = launch.merge.filter(|_| store.three) {
                store.auto_merge(to);
            }
            if let Some(output) = launch.output.clone() {
                store.begin_merge(Some(output));
            }
        }
        if let Some(to) = launch.report.clone().map(|p| std::path::absolute(&p).unwrap_or(p)) {
            let mut settings = self.shared.output.get_untracked();
            (settings.overwrite, settings.report_clipboard, settings.report_open) = (true, false, false);
            let to = to.display().to_string();
            match doc {
                Doc::Folder(folder) => {
                    let result = folder.result.get_untracked();
                    self.write_folder_report(result.0.clone(), folder.listed(), to, settings).await;
                }
                _ => {
                    self.write_report(doc, to, settings).await;
                }
            }
        }
        let code = i32::from(!same);
        if launch.exit_code {
            self.exit_code.replace(code);
        }
        if launch.quiet {
            self.exit(if launch.exit_code { code } else { 0 });
        }
        if same && let Some(say) = launch.close_if_same {
            if say {
                self.tell(tr("比较完了"), tr("内容完全相同。").to_owned()).await;
            }
            self.leave(quit);
        }
    }

    /// 用这个返回值结束程序。
    pub fn exit(&self, code: i32) -> ! {
        crate::app::clean_up();
        // 这里不在主线程上。`process::exit` 会跑各个库的退出清理，主线程要是正在画图就会崩溃，所以直接结束。
        #[cfg(unix)]
        {
            use std::io::Write;
            let _ = (std::io::stdout().flush(), std::io::stderr().flush());
            // SAFETY: 只是结束进程。
            unsafe { libc::_exit(code) }
        }
        #[cfg(not(unix))]
        std::process::exit(code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Launch {
        Launch::parse(args.iter().map(|a| (*a).to_owned()))
    }

    #[test]
    fn options_mix_with_paths() {
        let l = parse(&["/r", "-e", "/xq", "/f", "*.c;*.h", "/tmp/a", "/dl", "old one", "-wr", "/tmp/b", "/ignorews:2", "/ignorecase"]);
        assert_eq!(l.paths, [PathBuf::from("/tmp/a"), "/tmp/b".into()]);
        assert_eq!((l.subfolders, l.esc_quits, l.close_if_same), (Some(true), true, Some(false)));
        assert_eq!((l.filter.as_deref(), l.names[0].as_deref(), l.locks), (Some("*.c;*.h"), Some("old one"), [false, false, true]));
        assert_eq!(l.changes, [("whitespace".into(), "all".into()), ("ignore_case".into(), "true".into())]);
        assert!(l.unused.is_empty());
    }

    #[test]
    fn what_is_not_understood_is_reported() {
        // 不认得的 `/名字` 在这里是路径。
        let l = parse(&["/etc", "-nope", "/al", "-g", "one", "-inifile", "a.ini", "-cfg", "Settings/DiffContextV2=-1", "-cfg", "x", "-cp", "1251", "-or"]);
        assert_eq!(l.paths, [PathBuf::from("/etc")]);
        assert_eq!(l.unused, ["-nope", "-cfg x", "-or"]);
        assert_eq!((l.merge, l.settings), (Some(Side::Left), Some("a.ini".into())));
        assert_eq!(l.changes, [("context".into(), "all".into())]);
        assert_eq!(l.encoding.as_deref(), Some("windows-1251"));
    }
}
