//! 设置和最近的文件，存在 NSH 的本机存储里，每行一个“名字=值”。

use std::{path::{Path, PathBuf}, sync::OnceLock};

use nmerge_core::{InlineLevel, Marker, Marks, Unit, Whitespace};
use nsh_core::{prelude::*, storage::Storage};

use crate::{
    app::Shared,
    dialogs,
    general,
    rules::RuleSettings,
    plugins::PluginSettings,
    output::{FORMATS, PAPERS, Paper, REPORTS},
    store::{Esc, Reload},
    ui::{colors::MODES, tool_button::ToolSize},
};

const SETTINGS: &str = "settings";
const RECENT: &str = "recent";
/// 与 WinMerge 默认的一样多。
const RECENT_COUNT: usize = 15;
/// 命令行里用 `-inifile` 指定的设置文件。
static FILE: OnceLock<PathBuf> = OnceLock::new();

/// 选项里“按 Esc 关闭窗口”的几种，次序与 WinMerge 相同。
pub const ESC: [(Esc, &str, &str); 4] = [
    (Esc::Nothing, "nothing", "不关闭"),
    (Esc::TabThenWindow, "tab_then_window", "关闭标签，没有标签时关闭主窗口"),
    (Esc::Tab, "tab", "只关闭标签"),
    (Esc::Window, "window", "只有一个标签时关闭主窗口"),
];

pub const RELOAD: [(Reload, &str, &str); 2] =
    [(Reload::Ask, "ask", "先询问"), (Reload::OnReturn, "return", "回到窗口时自动加载")];

/// 有选区时复制多少，次序与 WinMerge 相同。
pub const COPY_UNITS: [(Option<Unit>, &str, &str); 4] = [
    (None, "hunk", "整处差异"),
    (Some(Unit::Inline), "inline", "碰到的行内差异"),
    (Some(Unit::Line), "line", "碰到的整行"),
    (Some(Unit::Character), "character", "正好选中的字"),
];

/// 用户的设置文件夹里属于 nmerge 的那个。
pub fn folder() -> PathBuf {
    let home = || std::env::home_dir().unwrap_or_default();
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let settings = if cfg!(windows) {
        var("APPDATA").unwrap_or_else(|| home().join("AppData/Roaming"))
    } else if cfg!(target_os = "macos") {
        home().join("Library/Application Support")
    } else {
        var("XDG_CONFIG_HOME").unwrap_or_else(|| home().join(".config"))
    };
    settings.join("nmerge")
}

/// 0.8 以前设置存在界面库给没起名的程序公用的 `default` 文件夹里，第一次启动时抄过来。
pub fn bring_old(folder: &Path) {
    const FILES: [&str; 2] = ["storage.json", "storage.log"];
    let shared = if cfg!(any(windows, target_os = "macos")) {
        folder.parent().map(|f| f.join("default"))
    } else {
        std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| Some(std::env::home_dir()?.join(".local/share"))).map(|f| f.join("default"))
    };
    let Some(shared) = shared.filter(|_| FILES.iter().all(|f| !folder.join(f).exists())) else { return };
    let ours = |f: &&str| std::fs::read(shared.join(f)).is_ok_and(|b| String::from_utf8_lossy(&b).contains("location_pane="));
    if FILES.iter().any(|f| ours(&f)) && std::fs::create_dir_all(folder).is_ok() {
        for file in FILES {
            // 只是设置，抄不过来就从默认的开始。
            let _ = std::fs::copy(shared.join(file), folder.join(file));
        }
    }
}

/// 启动时读回设置，之后一有变化就保存。
pub fn keep(shared: Shared, fresh: bool, file: Option<PathBuf>) {
    if fresh {
        return;
    }
    let own = file.is_some();
    if let Some(file) = file {
        let _ = FILE.set(std::path::absolute(&file).unwrap_or(file));
    }
    if let Some(saved) = read(SETTINGS) {
        for (name, value) in saved.lines().filter_map(|l| l.split_once('=')) {
            restore(shared, name, value);
        }
    }
    shared.rules.update(RuleSettings::compile);
    if let Some(saved) = read(RECENT) {
        let all = saved.lines().map(|l| l.split('\t').map(str::to_owned).collect::<Vec<_>>());
        // 只有一个路径的是项目文件。
        let (projects, recent): (Vec<_>, Vec<_>) = all.partition(|paths: &Vec<String>| paths.len() == 1);
        shared.recent.set(recent.into_iter().filter(|paths: &Vec<String>| matches!(paths.len(), 2 | 3)).collect());
        shared.projects.set(projects.into_iter().flatten().filter(|p| !p.is_empty()).collect());
    }
    effect(move || write(SETTINGS, describe(shared)));
    if !own {
        effect(move || general::note_single(shared.general.with(|g| g.single)));
    }
    effect(move || {
        let lines = shared.recent.with(|r| r.iter().map(|paths| paths.join("\t") + "\n").collect::<String>());
        let projects = shared.projects.with(|p| p.iter().map(|path| path.clone() + "\n").collect::<String>());
        write(RECENT, lines + &projects);
    });
}

/// 从保存的设置里重新读插件，别的窗口刚加的也就有了。
pub fn reload_plugins(shared: Shared) {
    let Some(saved) = read(SETTINGS) else { return };
    let mut new = PluginSettings::default();
    for (name, value) in saved.lines().filter_map(|l| l.split_once('=')) {
        new.restore(name, value);
    }
    shared.plugins.set(new);
}

fn read(key: &str) -> Option<String> {
    let Some(file) = FILE.get() else { return Storage::get_item(key) };
    section(&std::fs::read_to_string(file).ok()?, key)
}

fn write(key: &str, value: String) {
    if read(key).as_deref() == Some(&value) {
        return;
    }
    match FILE.get() {
        Some(file) => {
            let whole = [SETTINGS, RECENT]
                .map(|k| format!("[{k}]\n{}\n", if k == key { value.clone() } else { read(k).unwrap_or_default() }))
                .concat();
            if let Err(e) = std::fs::write(file, whole) {
                log::warn!("设置没有保存到 {}：{e}", file.display());
            }
        }
        None if Storage::set_item(key, value).is_err() => log::warn!("设置没有保存：存储空间已满"),
        None => {}
    }
}

/// 设置文件里 `[name]` 下面的各行，到下一个这样的标题为止。
fn section(text: &str, name: &str) -> Option<String> {
    let mut lines = text.lines().skip_while(|l| l.trim() != format!("[{name}]")).skip(1).peekable();
    lines.peek()?;
    let own = lines.take_while(|l| ![SETTINGS, RECENT].iter().any(|k| l.trim() == format!("[{k}]")));
    Some(own.filter(|l| !l.is_empty()).map(|l| format!("{l}\n")).collect())
}

pub fn describe(shared: Shared) -> String {
    let o = shared.options.get();
    let v = shared.view.get();
    let whitespace = match o.whitespace {
        Whitespace::Compare => "compare",
        Whitespace::IgnoreChanges => "changes",
        Whitespace::IgnoreAll => "all",
    };
    let inline = match o.inline_level {
        InlineLevel::Character => "character".to_owned(),
        InlineLevel::Word => "word".to_owned(),
        InlineLevel::WordAndMarks(marks) => format!("word {marks}"),
    };
    let (files, output, markers, colors) = (shared.files.get(), shared.output.get(), shared.markers.get(), shared.colors.get());
    let context = v.context.map_or_else(|| "all".to_owned(), |n| n.to_string());
    let mut entries = vec![
        ("whitespace", whitespace.to_owned()),
        ("ignore_case", o.ignore_case.to_string()),
        ("ignore_blank_lines", o.ignore_blank_lines.to_string()),
        ("ignore_numbers", o.ignore_numbers.to_string()),
        ("ignore_eol", o.ignore_eol.to_string()),
        ("ignore_missing_trailing_eol", o.ignore_missing_trailing_eol.to_string()),
        ("ignore_comments", o.ignore_comments.to_string()),
        ("ignore_codepage", o.ignore_codepage.to_string()),
        ("algorithm", dialogs::algorithm_name(o.algorithm).to_owned()),
        ("indent_heuristic", o.indent_heuristic.to_string()),
        ("inline", o.inline.to_string()),
        ("inline_level", inline),
        ("copy_unit", name_in(&COPY_UNITS, v.copy_unit).to_owned()),
        ("toolbar", v.toolbar.name().to_owned()),
        ("status_bar", v.status_bar.to_string()),
        ("tab_bar", v.tab_bar.to_string()),
        ("menu_bar", v.menu_bar.to_string()),
        ("output_pane", v.output_pane.to_string()),
        ("line_filter_bar", v.filter_bar.to_string()),
        ("stacked", v.stacked.to_string()),
        ("location_pane", v.location_pane.to_string()),
        ("moved_shown", v.moved_shown.to_string()),
        ("location_moves_caret", v.location_moves_caret.to_string()),
        ("diff_pane", v.diff_pane.to_string()),
        ("merge_apart", v.merge_apart.to_string()),
        ("whitespace_shown", v.whitespace.to_string()),
        ("line_numbers", v.line_numbers.to_string()),
        ("margins", v.margins.to_string()),
        ("zoom", v.zoom.to_string()),
        ("base_size", v.base_size.to_string()),
        ("tab_size", v.tab_size.to_string()),
        ("tab_spaces", v.tab_spaces.to_string()),
        ("highlight", v.highlight.to_string()),
        ("hide_ignored", v.hide_ignored.to_string()),
        ("auto_rescan", v.auto_rescan.to_string()),
        ("lock_panes", v.lock_panes.to_string()),
        ("font", shared.font.get().to_string()),
        ("ignore_line_breaks", o.ignore_line_breaks.to_string()),
        ("align_similar", o.align_similar.to_string()),
        ("moved_blocks", o.moved_blocks.to_string()),
        ("eol_marks", v.eol_marks.to_string()),
        ("context", context),
        ("ruler", v.ruler.to_string()),
        ("wrap", v.wrap.to_string()),
        ("scroll_to_first", v.scroll_to_first.to_string()),
        ("scroll_to_first_inline", v.scroll_to_first_inline.to_string()),
        ("esc", name_in(&ESC, v.esc).to_owned()),
        ("reload", name_in(&RELOAD, v.reload).to_owned()),
        ("color_mode", name_in(&MODES, colors.mode).to_owned()),
        ("colors", colors.describe(false)),
        ("colors_dark", colors.describe(true)),
        ("syntax_colors", colors.describe_inks(false)),
        ("syntax_colors_dark", colors.describe_inks(true)),
        ("hatch", colors.hatch.to_string()),
        ("color_schemes", colors.describe_saved()),
        ("backup_files", files.backup_files.to_string()),
        ("backup_folders", files.backup_folders.to_string()),
        ("backup_elsewhere", files.backup_elsewhere.to_string()),
        ("backup_dir", files.backup_dir),
        ("backup_bak", files.backup_bak.to_string()),
        ("backup_time", files.backup_time.to_string()),
        ("keep_times", files.keep_times.to_string()),
        ("editor", files.editor),
        ("filter_dir", files.filter_dir),
        ("patch_format", name_in(&FORMATS, output.format).to_owned()),
        ("patch_context", output.context.to_string()),
        ("patch_command_line", output.command_line.to_string()),
        ("patch_clipboard", output.clipboard.to_string()),
        ("patch_append", output.append.to_string()),
        ("patch_edit", output.edit.to_string()),
        ("report_clipboard", output.report_clipboard.to_string()),
        ("report_open", output.report_open.to_string()),
        ("report_style", name_in(&REPORTS, output.report_style).to_owned()),
        ("report_files", output.report_files.to_string()),
        ("paper", output.paper.0.to_owned()),
        ("landscape", output.landscape.to_string()),
        ("page_margins", output.page_margins.map(|m| m.to_string()).join(",")),
        ("markers", markers.enabled.to_string()),
    ];
    // 每个标记一行，读回时依次加上。
    entries.extend(shared.general.with(|g| g.describe()));
    entries.extend(shared.rules.with(|r| r.describe()));
    entries.extend(shared.codepage.with(|c| c.describe()));
    entries.extend(shared.keys.with(|k| k.describe()));
    entries.extend(shared.plugins.with(|p| p.describe()));
    entries.extend(markers.list.iter().map(|m| ("marker", describe_marker(m))));
    let folder = shared.folder.with(|f| f.describe());
    let table = shared.table.with(|t| t.describe());
    let image = shared.image.with(|i| i.describe());
    shared.binary.with(|b| {
        entries.push(("binary_patterns", b.patterns.clone()));
        entries.push(("binary_row", b.row.to_string()));
        entries.push(("binary_big_endian", b.big_endian.to_string()));
    });
    entries.extend(shared.web.with(|w| w.describe()));
    entries.iter().chain(&folder).chain(&table).chain(&image).map(|(name, value)| format!("{name}={value}\n")).collect()
}

/// 一张“值、保存用的名字、界面上的名字”的表里，`value` 的保存名。
pub fn name_in<T: Copy + PartialEq>(table: &[(T, &'static str, &'static str)], value: T) -> &'static str {
    table.iter().find(|t| t.0 == value).map_or("", |t| t.1)
}

/// [`name_in`] 反过来；认不出时保留 `now`。
pub fn pick<T: Copy + PartialEq>(table: &[(T, &'static str, &'static str)], name: &str, now: T) -> T {
    table.iter().find(|t| t.1 == name).map_or(now, |t| t.0)
}

fn describe_marker(m: &Marker) -> String {
    let flags = [m.enabled, m.whole_word, m.match_case, m.regex].map(|on| if on { '1' } else { '0' });
    // 文字放最后，里面有逗号也不要紧；它总在一行以内。
    format!("{:06x},{},{}", m.color, flags.iter().collect::<String>(), m.text)
}

fn parse_marker(value: &str) -> Option<Marker> {
    let mut parts = value.splitn(3, ',');
    let color = u32::from_str_radix(parts.next()?, 16).ok()?;
    let flags: Vec<bool> = parts.next()?.chars().map(|c| c == '1').collect();
    let [enabled, whole_word, match_case, regex] = flags[..] else { return None };
    Some(Marker { text: parts.next()?.to_owned(), color, whole_word, match_case, regex, enabled })
}

/// 认不出的名字和值跳过，保留默认。
pub fn restore(shared: Shared, name: &str, value: &str) {
    let on = value == "true";
    shared.options.update(|o| match name {
        "whitespace" => {
            o.whitespace = match value {
                "changes" => Whitespace::IgnoreChanges,
                "all" => Whitespace::IgnoreAll,
                _ => Whitespace::Compare,
            }
        }
        "ignore_case" => o.ignore_case = on,
        "ignore_blank_lines" => o.ignore_blank_lines = on,
        "ignore_numbers" => o.ignore_numbers = on,
        "ignore_eol" => o.ignore_eol = on,
        "ignore_missing_trailing_eol" => o.ignore_missing_trailing_eol = on,
        "ignore_comments" => o.ignore_comments = on,
        "ignore_codepage" => o.ignore_codepage = on,
        "algorithm" => o.algorithm = dialogs::algorithm(value),
        "indent_heuristic" => o.indent_heuristic = on,
        "inline" => o.inline = on,
        "inline_level" => {
            o.inline_level = match value.split_once(' ') {
                Some((_, marks)) => InlineLevel::WordAndMarks(Marks::new(marks)),
                None if value == "word" => InlineLevel::Word,
                None => InlineLevel::Character,
            }
        }
        "ignore_line_breaks" => o.ignore_line_breaks = on,
        "align_similar" => o.align_similar = on,
        "moved_blocks" => o.moved_blocks = on,
        _ => {}
    });
    shared.view.update(|v| match name {
        "toolbar" => v.toolbar = ToolSize::from_name(value),
        "status_bar" => v.status_bar = on,
        "tab_bar" => v.tab_bar = on,
        "menu_bar" => v.menu_bar = on,
        "output_pane" => v.output_pane = on,
        "line_filter_bar" => v.filter_bar = on,
        "stacked" => v.stacked = on,
        "location_pane" => v.location_pane = on,
        "moved_shown" => v.moved_shown = on,
        "location_moves_caret" => v.location_moves_caret = on,
        "diff_pane" => v.diff_pane = on,
        "merge_apart" => v.merge_apart = on,
        "whitespace_shown" => v.whitespace = on,
        "line_numbers" => v.line_numbers = on,
        "margins" => v.margins = on,
        "zoom" => v.zoom = value.parse().unwrap_or(v.zoom),
        "base_size" => v.base_size = value.parse().unwrap_or(v.base_size),
        "tab_size" => v.tab_size = value.parse().unwrap_or(v.tab_size),
        "tab_spaces" => v.tab_spaces = on,
        "highlight" => v.highlight = on,
        "hide_ignored" => v.hide_ignored = on,
        "auto_rescan" => v.auto_rescan = on,
        "lock_panes" => v.lock_panes = on,
        "eol_marks" => v.eol_marks = on,
        "context" => v.context = value.parse().ok(),
        "ruler" => v.ruler = on,
        "wrap" => v.wrap = on,
        "scroll_to_first" => v.scroll_to_first = on,
        "scroll_to_first_inline" => v.scroll_to_first_inline = on,
        "copy_unit" => v.copy_unit = pick(&COPY_UNITS, value, v.copy_unit),
        "esc" => v.esc = pick(&ESC, value, v.esc),
        "reload" => v.reload = pick(&RELOAD, value, v.reload),
        _ => {}
    });
    shared.files.update(|f| match name {
        "backup_files" => f.backup_files = on,
        "backup_folders" => f.backup_folders = on,
        "backup_elsewhere" => f.backup_elsewhere = on,
        "backup_dir" => f.backup_dir = value.to_owned(),
        "backup_bak" => f.backup_bak = on,
        "backup_time" => f.backup_time = on,
        "keep_times" => f.keep_times = on,
        "editor" => f.editor = value.to_owned(),
        "filter_dir" => f.filter_dir = value.to_owned(),
        _ => {}
    });
    shared.output.update(|f| match name {
        "patch_format" => f.format = pick(&FORMATS, value, f.format),
        "patch_context" => f.context = value.parse().unwrap_or(f.context),
        "patch_command_line" => f.command_line = on,
        "patch_clipboard" => f.clipboard = on,
        "patch_append" => f.append = on,
        "patch_edit" => f.edit = on,
        "report_clipboard" => f.report_clipboard = on,
        "report_open" => f.report_open = on,
        "report_style" => f.report_style = pick(&REPORTS, value, f.report_style),
        "report_files" => f.report_files = on,
        "paper" => f.paper = PAPERS.iter().find(|p| p.0 == value).map_or(f.paper, |p| Paper(p.0)),
        "landscape" => f.landscape = on,
        "page_margins" => {
            for (kept, value) in f.page_margins.iter_mut().zip(value.split(',')) {
                *kept = value.parse().unwrap_or(*kept);
            }
        }
        _ => {}
    });
    shared.rules.update(|r| r.restore(name, value));
    shared.markers.update(|m| match name {
        "markers" => m.enabled = on,
        "marker" => m.list.extend(parse_marker(value)),
        _ => {}
    });
    shared.colors.update(|c| match name {
        "color_mode" => c.mode = pick(&MODES, value, c.mode),
        "colors" => c.restore(false, value),
        "colors_dark" => c.restore(true, value),
        "syntax_colors" => c.restore_inks(false, value),
        "syntax_colors_dark" => c.restore_inks(true, value),
        "hatch" => c.hatch = on,
        "color_schemes" => c.restore_saved(value),
        _ => {}
    });
    shared.general.update(|g| g.restore(name, value));
    if name.starts_with("key") {
        shared.keys.update(|k| k.restore(name, value));
    }
    if name.starts_with("codepage") {
        shared.codepage.update(|c| c.restore(name, value));
    }
    if name.starts_with("plugin") {
        shared.plugins.update(|p| p.restore(name, value));
    }
    shared.folder.update(|f| f.restore(name, value));
    shared.table.update(|t| t.restore(name, value));
    shared.image.update(|i| i.restore(name, value));
    if name.starts_with("web_") {
        shared.web.update(|w| w.restore(name, value));
    }
    shared.binary.update(|b| match name {
        "binary_patterns" => b.patterns = value.to_owned(),
        "binary_row" => b.row = value.parse().ok().filter(|n| (1..=64).contains(n)).unwrap_or(b.row),
        "binary_big_endian" => b.big_endian = on,
        _ => {}
    });
    if name == "font" && !value.is_empty() {
        shared.font.set(SharedString::from(value.to_owned()));
    }
}

/// 记下刚比较的几个文件或文件夹，最近的排在最前。
pub fn remember(shared: Shared, paths: Vec<String>) {
    first(shared.recent, paths);
}

/// 记下刚打开或保存的项目。
pub fn remember_project(shared: Shared, path: &Path) {
    first(shared.projects, path.display().to_string());
}

fn first<T: Clone + PartialEq + 'static>(list: Signal<Vec<T>>, new: T) {
    list.update(|r| {
        r.retain(|old| *old != new);
        r.insert(0, new);
        r.truncate(RECENT_COUNT);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markers_survive_saving() {
        let marker = Marker { text: "a,b=c".to_owned(), color: 0x99ff, regex: true, enabled: true, ..Marker::default() };
        assert_eq!(parse_marker(&describe_marker(&marker)), Some(marker));
        assert_eq!(parse_marker("zz,1,x"), None);
    }

    #[test]
    fn a_settings_file_has_two_sections() {
        let text = "[settings]\na=1\nb=[x]\n\n[recent]\nc\td\n";
        assert_eq!(section(text, "settings").as_deref(), Some("a=1\nb=[x]\n"));
        assert_eq!(section(text, "recent").as_deref(), Some("c\td\n"));
        assert_eq!(section("a=1", "settings"), None);
    }
}
