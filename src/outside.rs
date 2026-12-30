//! 把文件交给别的程序：外部编辑器、另选的程序、系统剪贴板。

use std::{
    io,
    path::{Path, PathBuf},
    process::Command,
};

use nmerge_core::Side;
use nsh_core::prelude::*;

use crate::{app::App, settings};
use nmerge_core::lang::{self, Lang, fill, tr};

/// 项目的网页。
const HOME: &str = "https://github.com/gokouten/nmerge";

impl App {
    pub fn visit(&self, page: &str) {
        // 帮助是项目的首页，换成界面语言写的那一份。
        let page = match lang::current() {
            Lang::English => page.to_owned(),
            lang if page == "#readme" => format!("/blob/main/docs/readme/README.{}.md", lang.code()),
            _ => page.to_owned(),
        };
        let (app, url) = (*self, format!("{HOME}{page}"));
        self.start(async move {
            if !open_url(url.clone()).await {
                app.tell(tr("没有打开浏览器"), url).await;
            }
        });
    }

    pub fn show_configuration(&self) {
        let mut text = fill!(
            "nmerge {0}\n系统：{1} {2}\n设置文件夹：{3}\n\n",
            [env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            settings::folder().display()],
        );
        text.push_str(&untracked(|| settings::describe(self.shared)));
        self.new_text().fill(Side::Left, &text);
    }

    /// 用外部编辑器打开；没设时用系统默认程序。命令里的 `$file`、`$linenum` 换成文件和行号。
    pub async fn edit_outside(self, path: &Path, line: u32) {
        let command = self.shared.files.with_untracked(|f| f.editor.trim().to_owned());
        let answer = if command.is_empty() {
            open_path(path.to_owned()).await
        } else {
            launch(&command, path, line).map_err(|e| format!("{command}\n{e}"))
        };
        if let Err(e) = answer {
            self.tell(tr("无法打开外部编辑器"), e).await;
        }
    }

    /// 选一个程序来打开。Windows 用系统的“打开方式”窗口，别处选程序文件。
    pub async fn open_with(self, path: PathBuf) {
        let started = if cfg!(windows) {
            start(Command::new("rundll32.exe").arg("shell32.dll,OpenAs_RunDLL").arg(&path))
        } else {
            let program = match file_dialog().title(tr("用哪个程序打开")).open_file().await {
                Ok(Some(program)) => program,
                Ok(None) => return,
                Err(e) => return self.tell(tr("无法打开对话框"), e).await,
            };
            // macOS 的程序是一个 `.app` 文件夹，要交给 `open`。
            if cfg!(target_os = "macos") {
                start(Command::new("open").arg("-a").arg(&program).arg(&path))
            } else {
                start(Command::new(&program).arg(&path))
            }
        };
        if let Err(e) = started {
            self.tell(tr("无法用这个程序打开"), format!("{}\n{e}", path.display())).await;
        }
    }

    /// 弹出系统给这些文件的右键菜单。
    pub async fn system_menu(self, paths: Vec<PathBuf>) {
        #[cfg(windows)]
        if let Err(e) = blocking(move || crate::shell_menu::show(paths)).await.map_err(|e| e.to_string()).and_then(|r| r) {
            self.tell(tr("无法打开系统的右键菜单"), e).await;
        }
        #[cfg(not(windows))]
        let _ = paths;
    }

    /// 把文件本身放进剪贴板，到文件管理器里粘贴就是复制它们。NSH 只会放文字和图像，
    /// 所以借系统自带的命令。
    pub async fn copy_files(self, paths: Vec<PathBuf>) {
        let failed = match blocking(move || put_on_clipboard(&paths)).await {
            Ok(done) => done.err().map(|e| e.to_string()),
            Err(e) => Some(e.to_string()),
        };
        if let Some(e) = failed {
            self.tell(tr("无法复制到剪贴板"), e).await;
        }
    }
}

fn start(command: &mut Command) -> io::Result<()> {
    let mut child = command.spawn()?;
    // 等它结束，免得在 Linux 上留下僵尸进程。
    std::thread::spawn(move || child.wait());
    Ok(())
}

fn launch(command: &str, path: &Path, line: u32) -> io::Result<()> {
    let words = split_command(command);
    let Some((program, arguments)) = words.split_first() else { return Ok(()) };
    let file = path.display().to_string();
    let mut run = Command::new(program);
    run.args(arguments.iter().map(|a| a.replace("$file", &file).replace("$linenum", &(line + 1).to_string())));
    if !command.contains("$file") {
        run.arg(path);
    }
    start(&mut run)
}

fn split_command(command: &str) -> Vec<String> {
    let mut words = Vec::new();
    let (mut word, mut quoted, mut started) = (String::new(), false, false);
    for c in command.chars() {
        match c {
            '"' => (quoted, started) = (!quoted, true),
            c if c.is_whitespace() && !quoted => {
                if started {
                    words.push(std::mem::take(&mut word));
                }
                started = false;
            }
            c => {
                word.push(c);
                started = true;
            }
        }
    }
    if started {
        words.push(word);
    }
    words
}

#[cfg(windows)]
fn put_on_clipboard(paths: &[PathBuf]) -> io::Result<()> {
    use std::os::windows::process::CommandExt;
    /// 不闪出控制台窗口。
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    // 路径走环境变量，不拼进脚本里。
    let list = paths.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("\n");
    let script = "$ErrorActionPreference = 'Stop'; Set-Clipboard -LiteralPath ($env:NMERGE_FILES -split \"`n\")";
    let mut run = Command::new("powershell.exe");
    run.args(["-NoProfile", "-STA", "-Command", script]).env("NMERGE_FILES", list).creation_flags(CREATE_NO_WINDOW);
    finish(&mut run)
}

#[cfg(target_os = "macos")]
fn put_on_clipboard(paths: &[PathBuf]) -> io::Result<()> {
    const SCRIPT: &str = "ObjC.import('AppKit');
        function run(files) {
            const board = $.NSPasteboard.generalPasteboard;
            board.clearContents;
            if (!board.writeObjects($(files.map(f => $.NSURL.fileURLWithPath(f))))) throw new Error('The clipboard refused the files');
        }";
    finish(Command::new("osascript").args(["-l", "JavaScript", "-e", SCRIPT]).args(paths))
}

#[cfg(any(windows, target_os = "macos"))]
fn finish(command: &mut Command) -> io::Result<()> {
    let output = command.output()?;
    if output.status.success() { Ok(()) } else { Err(io::Error::other(String::from_utf8_lossy(&output.stderr).trim().to_owned())) }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn put_on_clipboard(paths: &[PathBuf]) -> io::Result<()> {
    use std::{io::Write, process::Stdio};
    let list: String = paths.iter().map(|p| format!("{}\r\n", file_uri(p))).collect();
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
    let tools: [(&str, &[&str]); 2] = [
        ("wl-copy", &["--type", "text/uri-list"]),
        ("xclip", &["-selection", "clipboard", "-t", "text/uri-list"]),
    ];
    for (tool, arguments) in &tools[usize::from(!wayland)..] {
        // 它们放好以后转到后台，所以不能等输出关上。
        let spawned = Command::new(tool).args(*arguments).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        match spawned {
            Ok(mut child) => {
                child.stdin.take().expect("上面接了管道").write_all(list.as_bytes())?;
                return if child.wait()?.success() { Ok(()) } else { Err(io::Error::other(fill!("{tool} 没有成功", tool))) };
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other(tr("Linux 上需要先装 wl-clipboard（Wayland）或 xclip（X11）。")))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn file_uri(path: &Path) -> String {
    use std::{fmt::Write, os::unix::ffi::OsStrExt};
    path.as_os_str().as_bytes().iter().fold("file://".to_owned(), |mut uri, b| {
        if b.is_ascii_alphanumeric() || b"/-._~".contains(b) {
            uri.push(char::from(*b));
        } else {
            let _ = write!(uri, "%{b:02X}");
        }
        uri
    })
}

#[cfg(test)]
mod tests {
    use super::split_command;

    #[test]
    fn editor_commands_split_like_a_shell() {
        assert_eq!(split_command(r#""C:\Program Files\a.exe" -n$linenum  "$file""#), [r"C:\Program Files\a.exe", "-n$linenum", "$file"]);
        assert!(split_command("  ").is_empty());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn paths_become_uris() {
        assert_eq!(super::file_uri("/a b/中.txt".as_ref()), "file:///a%20b/%E4%B8%AD.txt");
    }
}
