//! 送到程序外面的东西：补丁、报告、打印、外部编辑器；以及转到定义。

use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Command,
    time::SystemTime,
};

use chrono::{DateTime, Local};
use nmerge_core::{Comparison, Context, FolderComparison, Options, PatchFile, PatchStyle, Side, TextFile, definition, html_report, patch, word_at};
use nsh_base::editor::{EditorPosition, EditorSelection};
use nsh_core::prelude::*;

use crate::{
    app::App,
    folder::columns,
    store::Store,
};

/// 补丁文件的格式。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PatchFormat {
    Text(PatchStyle),
    Html,
}

pub const FORMATS: [(PatchFormat, &str, &str); 4] = [
    (PatchFormat::Text(PatchStyle::Normal), "normal", "普通格式 (Normal)"),
    (PatchFormat::Text(PatchStyle::Context), "context", "带上下文 (Context)"),
    (PatchFormat::Text(PatchStyle::Unified), "unified", "统一格式 (Unified)"),
    (PatchFormat::Html, "html", "HTML"),
];

/// 生成补丁和报告时的选择，下次打开对话框时还在。
#[derive(Clone, PartialEq, Debug)]
pub struct OutputSettings {
    pub format: PatchFormat,
    pub context: u32,
    pub command_line: bool,
    pub clipboard: bool,
    pub append: bool,
    pub edit: bool,
    pub report_clipboard: bool,
    pub report_open: bool,
    pub report_style: ReportStyle,
    pub report_files: bool,
}

impl Default for OutputSettings {
    fn default() -> OutputSettings {
        OutputSettings {
            format: PatchFormat::Text(PatchStyle::Normal),
            context: 0,
            command_line: false,
            clipboard: false,
            append: false,
            edit: false,
            report_clipboard: false,
            report_open: false,
            report_style: ReportStyle::Commas,
            report_files: false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReportStyle {
    Commas,
    Tabs,
    Html,
    Xml,
}

pub const REPORTS: [(ReportStyle, &str, &str); 4] = [
    (ReportStyle::Commas, "csv", "CSV（逗号分隔）"),
    (ReportStyle::Tabs, "txt", "制表符分隔的文本"),
    (ReportStyle::Html, "html", "简单 HTML"),
    (ReportStyle::Xml, "xml", "简单 XML"),
];

/// 读一个文件；没有路径或文件不存在时按没有这个文件算。
fn read(path: Option<&Path>) -> Result<PatchFile, String> {
        let Some(path) = path else { return Ok(PatchFile::default()) };
        // 补丁里的路径一律用 `/`。
        let name = path.display().to_string().replace('\\', "/");
        if !path.exists() {
            return Ok(PatchFile { name, ..PatchFile::default() });
        }
        let (file, _) = TextFile::load(path).map_err(|e| format!("{}\n{e}", path.display()))?;
        let modified = fs::metadata(path).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
        let time = DateTime::<Local>::from(modified).format("%Y-%m-%d %H:%M:%S%.9f %z").to_string();
        Ok(PatchFile { name, time, file: Some(file) })
}

/// 一批文件的补丁，依次写在一起。
pub fn patch_text(pairs: &[[Option<PathBuf>; 2]], settings: &OutputSettings, options: &Options) -> Result<String, String> {
    let mut out = String::new();
    for paths in pairs {
        let files = [read(paths[0].as_deref())?, read(paths[1].as_deref())?];
        let one = match settings.format {
            PatchFormat::Text(style) => patch(&files, style, settings.context, options),
            PatchFormat::Html => report_of(&files, options, Some(settings.context)),
        };
        if one.is_empty() {
            continue;
        }
        if settings.command_line && let PatchFormat::Text(style) = settings.format {
            let flag = match style {
                PatchStyle::Normal => String::new(),
                PatchStyle::Context => format!(" -C {}", settings.context),
                PatchStyle::Unified => format!(" -U {}", settings.context),
            };
            out.push_str(&format!("diff{flag} \"{}\" \"{}\"\n", files[0].name, files[1].name));
        }
        out.push_str(&one);
    }
    Ok(out)
}

/// 两个或三个文件的 HTML 报告，按画面从左到右。
fn report_of(files: &[PatchFile], options: &Options, context: Option<u32>) -> String {
    let texts: Vec<&str> = files.iter().map(|f| f.file.as_ref().map_or("", |f| f.text.as_str())).collect();
    let comparison = match texts[..] {
        [left, middle, right] => Comparison::three_way([left, middle, right], options, None, &[], &Context::default()),
        _ => Comparison::new(texts[0], texts[1], options),
    };
    let panes: Vec<_> = Side::all(files.len() > 2).iter().zip(files).zip(texts).map(|((s, f), text)| (*s, f.name.as_str(), text)).collect();
    html_report(&panes, &comparison, context)
}

/// 写进文件；`append` 时接在原来的后面。
fn put(path: &Path, text: &str, append: bool) -> io::Result<()> {
    use io::Write;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::File::options().create(true).write(true).append(append).truncate(!append).open(path)?.write_all(text.as_bytes())
}

impl App {
    /// 生成补丁。返回是否做成，没做成时对话框不关。
    pub async fn write_patch(self, pairs: Vec<[Option<PathBuf>; 2]>, to: String, settings: OutputSettings) -> bool {
        let path = PathBuf::from(to.trim());
        if to.trim().is_empty() && !settings.clipboard {
            self.tell("补丁生成器", "请填写结果文件，或选择复制到剪贴板。".to_owned()).await;
            return false;
        }
        if !to.trim().is_empty() {
            if !path.is_absolute() {
                self.tell("补丁生成器", format!("请写完整路径，现在写的是：{}", path.display())).await;
                return false;
            }
            let ask = path.exists() && !settings.append;
            if ask && !self.ask("已有同名的补丁文件，要覆盖它吗？", path.display().to_string(), "覆盖").await {
                return false;
            }
        }
        let options = self.shared.options.get_untracked();
        let (chosen, target) = (settings.clone(), path.clone());
        let made = blocking(move || {
            let text = patch_text(&pairs, &chosen, &options)?;
            if !target.as_os_str().is_empty() {
                put(&target, &text, chosen.append).map_err(|e| format!("{}\n{e}", target.display()))?;
            }
            Ok::<_, String>(text)
        })
        .await;
        let text = match made {
            Ok(Ok(text)) => text,
            Ok(Err(e)) => {
                self.tell("无法创建补丁", e).await;
                return false;
            }
            Err(e) => {
                self.tell("无法创建补丁", e.to_string()).await;
                return false;
            }
        };
        if text.is_empty() {
            self.tell("补丁生成器", "所选的文件没有差异，补丁是空的。".to_owned()).await;
        }
        if settings.clipboard {
            let _ = set_clipboard_text(text);
        }
        if settings.edit && !path.as_os_str().is_empty() {
            self.edit_outside(&path, 0).await;
        }
        true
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
            self.tell("无法打开外部编辑器", e).await;
        }
    }

    /// 文件夹比较报告。
    pub async fn write_folder_report(self, result: std::rc::Rc<FolderComparison>, rows: Vec<usize>, to: String, settings: OutputSettings) -> bool {
        let path = PathBuf::from(to.trim());
        if to.trim().is_empty() && !settings.report_clipboard {
            self.tell("文件夹比较报告", "请填写报告文件，或选择复制到剪贴板。".to_owned()).await;
            return false;
        }
        if path.is_file() && !self.ask("已有同名的报告，要覆盖它吗？", path.display().to_string(), "覆盖").await {
            return false;
        }
        let has_file = !path.as_os_str().is_empty();
        // 每个不同的文件另写一份报告，放在旁边同名的文件夹里。
        let beside = path.with_extension("files");
        let mut links = std::collections::HashMap::new();
        if settings.report_files && has_file && settings.report_style == ReportStyle::Html {
            let options = self.shared.options.get_untracked();
            let different = rows.iter().copied().filter(|&i| !result.items[i].is_folder && result.items[i].is_difference());
            for i in different {
                let item = &result.items[i];
                let paths: Vec<_> = result.sides().iter().map(|&s| item.exists(s).then(|| result.path(i, s))).collect();
                let name = format!("{i}.html");
                let target = beside.join(&name);
                let done = blocking(move || {
                    let files = paths.iter().map(|p| read(p.as_deref())).collect::<Result<Vec<_>, _>>()?;
                    put(&target, &report_of(&files, &options, None), false).map_err(|e| e.to_string())
                });
                // 二进制文件没有逐行的报告，不加链接。
                if matches!(done.await, Ok(Ok(()))) {
                    let folder = beside.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    links.insert(i, format!("{folder}/{name}"));
                }
            }
        }
        let shown = self.shared.folder.with_untracked(|s| s.shown_columns(result.sides().len() > 2));
        let text = folder_report(&result, &rows, settings.report_style, &shown, &links);
        if has_file && let Err(e) = put(&path, &text, false) {
            self.tell("报告没有写成", format!("{}\n{e}", path.display())).await;
            return false;
        }
        if settings.report_clipboard {
            let _ = set_clipboard_text(text);
        }
        self.finish_report(&path, settings.report_open && has_file).await;
        true
    }

    async fn finish_report(self, path: &Path, open: bool) {
        if !open {
            self.tell("报告已写好", path.display().to_string()).await;
        } else if let Err(e) = open_path(path.to_owned()).await {
            self.tell("无法打开报告", e).await;
        }
    }
}

/// 运行外部编辑器的命令。带空格的程序路径要用引号括起来。
fn launch(command: &str, path: &Path, line: u32) -> io::Result<()> {
    let words = split_command(command);
    let Some((program, arguments)) = words.split_first() else { return Ok(()) };
    let file = path.display().to_string();
    let mut run = Command::new(program);
    run.args(arguments.iter().map(|a| a.replace("$file", &file).replace("$linenum", &(line + 1).to_string())));
    if !command.contains("$file") {
        run.arg(path);
    }
    let mut child = run.spawn()?;
    // 等它结束，免得在 Linux 上留下僵尸进程。
    std::thread::spawn(move || child.wait());
    Ok(())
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

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// 文件夹对比的结果写成一份报告，列和窗口里显示的相同。`links` 是各条目自己的报告。
fn folder_report(
    result: &FolderComparison,
    rows: &[usize],
    style: ReportStyle,
    shown: &[&columns::Column],
    links: &std::collections::HashMap<usize, String>,
) -> String {
    let roots: Vec<String> = result.roots.iter().map(|r| r.display().to_string()).collect();
    let in_order: Vec<&str> = result.sides().iter().map(|s| roots[s.index()].as_str()).collect();
    let title = format!("比较 {}", in_order.join(" 和 "));
    let made = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let titles: Vec<&str> = shown.iter().map(|c| c.title).collect();
    let cells = rows.iter().map(|&i| {
        (i, shown.iter().map(|c| columns::cell(c.kind, &result.items[i], &roots)).collect::<Vec<String>>())
    });
    match style {
        ReportStyle::Commas | ReportStyle::Tabs => {
            let separator = if style == ReportStyle::Tabs { "\t" } else { "," };
            let quote = |c: &str| if c.contains([',', '"', '\n']) { format!("\"{}\"", c.replace('"', "\"\"")) } else { c.to_owned() };
            let line = |cells: Vec<&str>| {
                let cells: Vec<String> =
                    cells.into_iter().map(|c| if style == ReportStyle::Tabs { c.replace('\t', " ") } else { quote(c) }).collect();
                cells.join(separator) + "\n"
            };
            let body: String = cells.map(|(_, c)| line(c.iter().map(String::as_str).collect())).collect();
            format!("{title}\n{made}\n{}{body}", line(titles))
        }
        ReportStyle::Html => {
            let head: String = titles.iter().map(|t| format!("<th>{}</th>", escape(t))).collect();
            let body: String = cells
                .map(|(i, cells)| {
                    let class = if result.items[i].is_difference() { "d" } else { "" };
                    let cells = cells.iter().enumerate().map(|(n, c)| match links.get(&i).filter(|_| n == 0) {
                        Some(link) => format!("<td><a href=\"{}\">{}</a></td>", escape(link), escape(c)),
                        None => format!("<td>{}</td>", escape(c)),
                    });
                    format!("<tr class=\"{class}\">{}</tr>\n", cells.collect::<String>())
                })
                .collect();
            format!(
                "<!DOCTYPE html>\n<html lang=\"zh\"><head><meta charset=\"utf-8\"><title>{title}</title>\n<style>\
                 body{{font:13px sans-serif}}table{{border-collapse:collapse}}td,th{{border:1px solid #b0b0b0;padding:2px 6px;text-align:left}}\
                 th{{background:#99b4d1}}.d{{background:#fbf2bf}}</style></head><body>\n<h2>{title}</h2>\n<p>{made}</p>\n\
                 <table><tr>{head}</tr>\n{body}</table></body></html>\n",
                title = escape(&title)
            )
        }
        ReportStyle::Xml => {
            let body: String = cells
                .map(|(_, cells)| {
                    let cells = titles.iter().zip(&cells).map(|(t, c)| format!("<column name=\"{}\">{}</column>", escape(t), escape(c)));
                    format!("  <item>{}</item>\n", cells.collect::<String>())
                })
                .collect();
            let side = |side: &Side| {
                let name = match side {
                    Side::Left => "left",
                    Side::Middle => "middle",
                    Side::Right => "right",
                };
                format!(" {name}=\"{}\"", escape(&roots[side.index()]))
            };
            let folders: String = result.sides().iter().map(side).collect();
            format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<comparison{folders} time=\"{made}\">\n{body}</comparison>\n")
        }
    }
}

impl Store {
    /// 现在两栏内容的 HTML 报告。
    fn report_text(&self) -> String {
        let compared = self.fresh();
        let sides = self.sides();
        let names: Vec<String> = untracked(|| sides.iter().map(|s| self.pane(*s).title()).collect());
        let context = self.view.with_untracked(|v| v.context);
        let panes: Vec<_> =
            sides.iter().zip(&names).map(|(s, name)| (*s, name.as_str(), compared.source.texts[s.index()].as_ref())).collect();
        html_report(&panes, &compared.comparison, context)
    }

    /// 文件比较报告。
    pub async fn write_report(self, to: String, settings: OutputSettings) -> bool {
        let app = self.app;
        let path = PathBuf::from(to.trim());
        if to.trim().is_empty() && !settings.report_clipboard {
            app.tell("文件比较报告", "请填写报告文件，或选择复制到剪贴板。".to_owned()).await;
            return false;
        }
        if path.is_file() && !app.ask("已有同名的报告，要覆盖它吗？", path.display().to_string(), "覆盖").await {
            return false;
        }
        let text = self.report_text();
        let has_file = !path.as_os_str().is_empty();
        if has_file && let Err(e) = put(&path, &text, false) {
            app.tell("报告没有写成", format!("{}\n{e}", path.display())).await;
            return false;
        }
        if settings.report_clipboard {
            let _ = set_clipboard_text(text);
        }
        app.finish_report(&path, settings.report_open && has_file).await;
        true
    }

    /// 打印。NSH 不能打印，所以在浏览器里打开同样内容的网页；`now` 时网页一打开就弹出打印框。
    pub fn print(&self, now: bool) {
        let mut text = self.report_text();
        if now {
            text = text.replace("</body>", "<script>print()</script></body>");
        }
        let this = *self;
        self.start(async move {
            let made = blocking(move || {
                // 放进新建的文件夹，不会覆盖或顺着别人留下的链接写。
                let id = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
                let folder = std::env::temp_dir().join(format!("nmerge-{}-{id}", std::process::id()));
                fs::create_dir(&folder)?;
                let path = folder.join("print.html");
                fs::write(&path, text)?;
                Ok::<_, io::Error>(path)
            })
            .await;
            let opened = match made {
                Ok(Ok(path)) => open_path(path).await,
                Ok(Err(e)) => Err(e.to_string()),
                Err(e) => Err(e.to_string()),
            };
            if let Err(e) = opened {
                this.fail("无法打印", e).await;
            }
        });
    }

    pub fn open_in_editor(&self) {
        let pane = self.pane(self.active.get_untracked());
        let Some(path) = pane.document.with_untracked(|d| d.path.clone()) else { return };
        let (line, _) = pane.caret.get_untracked();
        let app = self.app;
        self.start(async move { app.edit_outside(&path, line).await });
    }

    /// 转到光标处那个名字的定义。先在这一栏里找，再到别的栏找。
    pub fn go_to_definition(&self) {
        let side = self.active.get_untracked();
        let text = |s: Side| self.pane(s).text.get_untracked();
        let (line, column) = self.pane(side).caret.get_untracked();
        let Some(name) = word_at(&text(side), line, column).map(str::to_owned) else {
            return self.say("光标不在名字上");
        };
        let here = |s: Side| s == side;
        let found = std::iter::once(side).chain(self.sides().iter().copied().filter(|s| *s != side)).find_map(|s| {
            let place = definition(&text(s), &name, if here(s) { line } else { u32::MAX })?;
            // 已经站在唯一的定义上，就到另一栏找。
            (!here(s) || place.0 != line).then_some((s, place))
        });
        let Some((to, (line, column))) = found else {
            return self.say(format!("找不到“{name}”的定义"));
        };
        self.go_to_line(to, line);
        if let Some(api) = self.pane(to).api() {
            let end = column + name.encode_utf16().count() as u32;
            api.set_selections(vec![EditorSelection::new(EditorPosition::new(line, column), EditorPosition::new(line, end))]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::split_command;

    #[test]
    fn editor_commands_split_like_a_shell() {
        assert_eq!(split_command(r#""C:\Program Files\a.exe" -n$linenum  "$file""#), [r"C:\Program Files\a.exe", "-n$linenum", "$file"]);
        assert!(split_command("  ").is_empty());
    }
}
