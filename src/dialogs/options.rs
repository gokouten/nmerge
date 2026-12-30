//! 选项。左边选页，右边改设置，按“确定”才生效。

use std::io::ErrorKind;

use nmerge_core::{Condition, DiffAlgorithm, ENCODINGS, InlineLevel, Marks, Options, Whitespace};
use nsh_base::{button, shortcut_input};
use nsh_core::{element::{AnyElement, desktop::{MenuItem, popup_menu}, os}, platform::Os, prelude::*};

use super::{folder::reset_compare_page, table::{character, shown}};
use crate::{
    app::{App, FileSettings},
    binary::BinarySettings,
    codepage::{Assume, CodepageSettings, REGIONS},
    filter_files,
    general::{COMPLETE, GeneralSettings, SINGLE, language_name},
    folder::{FolderSettings, settings::{DETECTIONS, EXPANDS, METHODS, RENAME_KEYS}},
    explorer::{self, Listed},
    keys::{self, KeySettings, NAMES},
    image::{ImageSettings, OCR_RESULTS, OcrResult, chosen, named},
    web::WebSettings,
    settings::{self, COPY_UNITS, ESC, RELOAD, name_in},
    store::ViewOptions,
    table::TableSettings,
    ui::{
        form::{check, choice, close, field, group, label, list, open_dialog, push, words},
        colors::{ColorMode, Colors, INKS, MODES, built_in, plain_inks},
        theme::{self, Shade, Swatch},
    },
};
use super::color::swatch;
use nmerge_core::lang::{Lang, fill, tr, tr_or};

#[derive(Clone, Copy, PartialEq)]
enum Page {
    General,
    Compare,
    Folder,
    Table,
    Binary,
    Image,
    Web,
    Editor,
    Merge,
    Schemes,
    Colors,
    Inks,
    System,
    Explorer,
    Codepage,
    Backup,
    Keys,
}

/// 页、名字、缩进。
const PAGES: [(Page, &str, f32); 17] = [
    (Page::General, "常规", 0.0),
    (Page::Compare, "比较", 0.0),
    (Page::Folder, "文件夹", 14.0),
    (Page::Table, "表格", 14.0),
    (Page::Binary, "二进制", 14.0),
    (Page::Image, "图像", 14.0),
    (Page::Web, "网页", 14.0),
    (Page::Editor, "编辑器", 0.0),
    (Page::Merge, "比较/合并", 14.0),
    (Page::Schemes, "颜色", 0.0),
    (Page::Colors, "差异", 14.0),
    (Page::Inks, "语法", 14.0),
    (Page::System, "系统", 0.0),
    (Page::Explorer, "资源管理器", 0.0),
    (Page::Codepage, "代码页", 0.0),
    (Page::Backup, "备份文件", 0.0),
    (Page::Keys, "快捷键", 0.0),
];

#[derive(Clone, Copy)]
struct Draft {
    app: App,
    options: Signal<Options>,
    view: Signal<ViewOptions>,
    folder: Signal<FolderSettings>,
    files: Signal<FileSettings>,
    colors: Signal<Colors>,
    general: Signal<GeneralSettings>,
    codepage: Signal<CodepageSettings>,
    keys: Signal<KeySettings>,
    /// 自定义的代码页。
    custom: Signal<String>,
    backup_dir: Signal<String>,
    editor: Signal<String>,
    tab: Signal<String>,
    /// 隔开单词的标点。
    marks: Signal<String>,
    quick: Signal<String>,
    binary: Signal<String>,
    also: Signal<String>,
    threads: Signal<String>,
    filter_dir: Signal<String>,
    rename_keys: Signal<String>,
    table: TableDraft,
    binary_patterns: Signal<String>,
    image_patterns: Signal<String>,
    image_in_folders: Signal<bool>,
    image_ocr: Signal<OcrResult>,
    explorer: Signal<Listed>,
    web_include: Signal<String>,
    web_exclude: Signal<String>,
    web_apart: Signal<bool>,
}

/// “表格”一页，每个输入框一个。
#[derive(Clone, Copy)]
struct TableDraft {
    csv: Signal<String>,
    csv_delimiter: Signal<String>,
    tsv: Signal<String>,
    other: Signal<String>,
    other_delimiter: Signal<String>,
    quote: Signal<String>,
    newlines: Signal<bool>,
}

impl TableDraft {
    fn new(t: TableSettings) -> TableDraft {
        TableDraft {
            csv: signal(t.csv),
            csv_delimiter: signal(shown(Some(t.csv_delimiter))),
            tsv: signal(t.tsv),
            other: signal(t.other),
            other_delimiter: signal(shown(Some(t.other_delimiter))),
            quote: signal(shown(t.quote)),
            newlines: signal(t.newlines),
        }
    }

    fn set(&self, t: TableSettings) {
        batch(|| {
            self.csv.set(t.csv);
            self.csv_delimiter.set(shown(Some(t.csv_delimiter)));
            self.tsv.set(t.tsv);
            self.other.set(t.other);
            self.other_delimiter.set(shown(Some(t.other_delimiter)));
            self.quote.set(shown(t.quote));
            self.newlines.set(t.newlines);
        });
    }

    fn get(&self) -> TableSettings {
        let old = TableSettings::default();
        TableSettings {
            csv: self.csv.get_untracked().trim().to_owned(),
            csv_delimiter: character(&self.csv_delimiter.get_untracked()).unwrap_or(old.csv_delimiter),
            tsv: self.tsv.get_untracked().trim().to_owned(),
            other: self.other.get_untracked().trim().to_owned(),
            other_delimiter: character(&self.other_delimiter.get_untracked()).unwrap_or(old.other_delimiter),
            quote: character(&self.quote.get_untracked()),
            newlines: self.newlines.get_untracked(),
        }
    }
}

pub fn options(app: App) {
    let shared = app.shared;
    open_dialog("options", "选项", (454.0, 332.0), move || {
        let page = signal(Page::General);
        let draft = Draft {
            app,
            options: signal(shared.options.get_untracked()),
            view: signal(shared.view.get_untracked()),
            folder: signal(shared.folder.get_untracked()),
            files: signal(shared.files.get_untracked()),
            colors: signal(shared.colors.get_untracked()),
            general: signal(shared.general.get_untracked()),
            codepage: signal(shared.codepage.get_untracked()),
            keys: signal(shared.keys.get_untracked()),
            custom: signal(match shared.codepage.get_untracked().assume {
                Assume::Custom(name) => name,
                _ => "GBK".to_owned(),
            }),
            backup_dir: signal(shared.files.with_untracked(|f| f.backup_dir.clone())),
            editor: signal(shared.files.with_untracked(|f| f.editor.clone())),
            quick: signal(shared.folder.with_untracked(|f| f.quick_limit).to_string()),
            binary: signal(shared.folder.with_untracked(|f| f.binary_limit).to_string()),
            also: signal(shared.folder.with_untracked(|f| f.also.clone())),
            threads: signal(shared.folder.with_untracked(|f| f.threads).to_string()),
            filter_dir: signal(shared.files.with_untracked(|f| f.filter_dir.clone())),
            rename_keys: signal(shared.folder.with_untracked(|f| f.rename_keys.clone())),
            table: TableDraft::new(shared.table.get_untracked()),
            binary_patterns: signal(shared.binary.with_untracked(|b| b.patterns.clone())),
            image_patterns: signal(shared.image.with_untracked(|i| i.patterns.clone())),
            image_in_folders: signal(shared.image.with_untracked(|i| i.in_folders)),
            image_ocr: signal(shared.image.with_untracked(|i| i.ocr)),
            explorer: signal(explorer::listed()),
            web_include: signal(shared.web.with_untracked(|w| w.include.clone())),
            web_exclude: signal(shared.web.with_untracked(|w| w.exclude.clone())),
            web_apart: signal(shared.web.with_untracked(|w| w.apart)),
            marks: signal(match shared.options.with_untracked(|o| o.inline_level) {
                InlineLevel::WordAndMarks(marks) => marks.to_string(),
                _ => Marks::default().to_string(),
            }),
            tab: signal(shared.view.with_untracked(|v| v.tab_size).to_string()),
        };
        let apply = move || {
            let mut view = draft.view.get_untracked();
            if let Ok(size) = draft.tab.get_untracked().trim().parse::<u32>() {
                view.tab_size = size.clamp(1, 64);
            }
            let mut folder = draft.folder.get_untracked();
            // 写错的条件不收，免得以后每次比较都悄悄不管用。
            let also = draft.also.get_untracked().trim().to_owned();
            if also.is_empty() || Condition::of_files(&also).is_ok() {
                folder.also = also;
            }
            folder.threads = draft.threads.get_untracked().trim().parse().unwrap_or(folder.threads);
            folder.rename_keys = draft.rename_keys.get_untracked().trim().to_owned();
            // 填错的数字不改原来的。
            for (text, limit) in [(draft.quick, &mut folder.quick_limit), (draft.binary, &mut folder.binary_limit)] {
                *limit = text.get_untracked().trim().parse().map_or(*limit, |n: u64| n.clamp(1, 1 << 20));
            }
            let mut files = draft.files.get_untracked();
            files.backup_dir = draft.backup_dir.get_untracked().trim().to_owned();
            files.filter_dir = draft.filter_dir.get_untracked().trim().to_owned();
            files.editor = draft.editor.get_untracked().trim().to_owned();
            let mut options = draft.options.get_untracked();
            if let InlineLevel::WordAndMarks(marks) = &mut options.inline_level {
                *marks = Marks::new(&draft.marks.get_untracked());
            }
            let mut colors = draft.colors.get_untracked();
            if colors != shared.colors.get_untracked() {
                colors.version = colors.version.wrapping_add(1);
            }
            let listed = draft.explorer.get_untracked();
            if listed != explorer::listed()
                && let Err(e) = explorer::list(listed)
            {
                app.start(app.tell(tr("改不了资源管理器的右键菜单"), e));
            }
            batch(|| {
                shared.files.set(files);
                shared.table.set(draft.table.get());
                shared.binary.update(|b| b.patterns = draft.binary_patterns.get_untracked().trim().to_owned());
                shared.image.update(|i| {
                    i.patterns = draft.image_patterns.get_untracked().trim().to_owned();
                    i.in_folders = draft.image_in_folders.get_untracked();
                    i.ocr = draft.image_ocr.get_untracked();
                });
                shared.web.update(|w| {
                    w.include = draft.web_include.get_untracked().trim().to_owned();
                    w.exclude = draft.web_exclude.get_untracked().trim().to_owned();
                    w.apart = draft.web_apart.get_untracked();
                });
                shared.colors.set(colors);
                shared.codepage.set(draft.codepage.get_untracked());
                shared.keys.set(draft.keys.get_untracked());
                shared.general.set(draft.general.get_untracked());
                shared.folder.set(folder);
                shared.options.set(options);
                shared.view.set(view);
            });
            close();
        };
        // 资源管理器只有 Windows 有，Ctrl 换 ⌘ 只有 macOS 有。
        let here = |page: Page| match page {
            Page::Explorer => cfg!(windows),
            Page::Keys => os() == Os::MacOs,
            _ => true,
        };
        let tree = PAGES.into_iter().filter(move |p| here(p.0)).map(move |(p, title, indent)| {
            button()
                .h(px(20.0))
                .pl(px(6.0 + indent))
                .justify_center()
                .bg(move || if page.get() == p { theme::CHROME_PRESSED } else { theme::EDITOR })
                .on_press(move || page.set(p))
                .child(text(tr(title)).text_size(theme::UI_TEXT).text_color(theme::TEXT))
        });
        view()
            .flex_1()
            .child(
                view()
                    .absolute()
                    .left(px(9.0))
                    .top(px(10.0))
                    .w(px(164.0))
                    .h(px(474.0))
                    .bg(theme::EDITOR)
                    .border_1()
                    .border_color(theme::BOX)
                    .children(tree),
            )
            .child(view().absolute().left(px(183.0)).top_0().w(px(488.0)).h(px(478.0)).child(dynamic(move || {
                view().flex_1().children(match page.get() {
                    Page::General => general(draft),
                    Page::Compare => compare(draft),
                    Page::Folder => folder(draft),
                    Page::Table => table(draft.table),
                    Page::Binary => binary(draft),
                    Page::Image => image(draft),
                    Page::Web => web(draft),
                    Page::Editor => editor(draft),
                    Page::Merge => merge(draft),
                    Page::Schemes => schemes(draft),
                    Page::Colors => colors(draft),
                    Page::Inks => inks(draft),
                    Page::System => system(draft),
                    Page::Explorer => explorer_menu(draft),
                    Page::Codepage => codepage(draft),
                    Page::Backup => backup(draft),
                    Page::Keys => keys(draft),
                })
            })))
            .child(push((289.0, 309.0, 50.0, 14.0), "确定", true, apply))
            .child(push((343.0, 309.0, 50.0, 14.0), "取消", false, close))
    });
}

type ViewFlag = (fn(&ViewOptions) -> bool, fn(&mut ViewOptions, bool));
type GeneralFlag = (fn(&GeneralSettings) -> bool, fn(&mut GeneralSettings, bool));
type FileFlag = (fn(&FileSettings) -> bool, fn(&mut FileSettings, bool));

fn view_check(d: Draft, y: f32, title: &'static str, (get, set): ViewFlag) -> AnyElement {
    check((7.0, y, 310.0, 10.0), title, move || d.view.with(get), move |on| d.view.update(|v| set(v, on))).into_element()
}

fn file_check(d: Draft, (x, y): (f32, f32), title: &'static str, (get, set): FileFlag) -> AnyElement {
    check((x, y, 299.0, 10.0), title, move || d.files.with(get), move |on| d.files.update(|f| set(f, on))).into_element()
}

fn general_check(d: Draft, y: f32, title: &'static str, (get, set): GeneralFlag) -> AnyElement {
    let g = d.general;
    check((7.0, y, 310.0, 10.0), title, move || g.with(get), move |on| g.update(|g| set(g, on))).into_element()
}

fn titles<T>(table: &[(T, &str, &'static str)]) -> Vec<(String, String)> {
    table.iter().map(|t| (t.1.to_owned(), tr(t.2).to_owned())).collect()
}

fn general(d: Draft) -> Vec<AnyElement> {
    let v = d.view;
    let esc = move || v.with(|v| ESC.iter().find(|e| e.0 == v.esc).map_or("", |e| e.1).to_owned());
    let reload = move || v.with(|v| RELOAD.iter().find(|r| r.0 == v.reload).map_or("", |r| r.1).to_owned());
    let set_esc = move |name: &str| v.update(|v| v.esc = ESC.iter().find(|e| e.1 == name).map_or(v.esc, |e| e.0));
    let set_reload = move |name: &str| v.update(|v| v.reload = RELOAD.iter().find(|r| r.1 == name).map_or(v.reload, |r| r.0));
    let g = d.general;
    let single = move || g.with(|g| name_in(&SINGLE, g.single).to_owned());
    let set_single = move |name: &str| g.update(|g| g.single = settings::pick(&SINGLE, name, g.single));
    let complete = move || g.with(|g| name_in(&COMPLETE, g.complete).to_owned());
    let set_complete = move |name: &str| g.update(|g| g.complete = settings::pick(&COMPLETE, name, g.complete));
    let language = move || g.with(|g| language_name(g.language).to_owned());
    let set_language = move |name: &str| g.update(|g| g.language = Lang::from_code(name));
    let system = ("system".to_owned(), fill!("跟随系统（{0}）", [crate::lang::system().name()]));
    let languages = std::iter::once(system).chain(Lang::ALL.map(|l| (l.code().to_owned(), l.name().to_owned()))).collect();
    vec![
        view_check(d, 6.0, "打开后跳到第一处差异", (|v| v.scroll_to_first, |v, on| v.scroll_to_first = on)),
        view_check(d, 18.0, "打开后跳到第一处行内差异", (|v| v.scroll_to_first_inline, |v, on| v.scroll_to_first_inline = on)),
        label((7.0, 29.0, 310.0, 10.0), tr("按下 Esc 时：")).into_element(),
        list((7.0, 39.0, 310.0, 14.0), "按 Esc 关闭窗口", titles(&ESC), esc, set_esc).into_element(),
        general_check(d, 56.0, "在打开对话框里自动检查路径", (|g| g.verify, |g, on| g.verify = on)),
        label((7.0, 67.0, 310.0, 10.0), tr("已经开着时再启动（重新启动后生效）：")).into_element(),
        list((7.0, 77.0, 310.0, 14.0), "单一实例模式", titles(&SINGLE), single, set_single).into_element(),
        general_check(d, 95.0, "关闭多个标签时先询问", (|g| g.ask_many, |g, on| g.ask_many = on)),
        file_check(d, (7.0, 107.0), "保存后保留原来的修改时间", (|f| f.keep_times, |f, on| f.keep_times = on)),
        general_check(d, 119.0, "启动时显示打开对话框", (|g| g.open_first, |g, on| g.open_first = on)),
        general_check(d, 131.0, "点“比较”后关闭打开对话框", (|g| g.close_open, |g, on| g.close_open = on)),
        label((7.0, 148.0, 310.0, 10.0), tr("在打开对话框里输入路径时提示：")).into_element(),
        list((7.0, 158.0, 310.0, 14.0), "自动完成", titles(&COMPLETE), complete, set_complete).into_element(),
        label((7.0, 174.0, 310.0, 10.0), tr("文件在外部改动后：")).into_element(),
        list((7.0, 184.0, 310.0, 14.0), "自动重新加载", titles(&RELOAD), reload, set_reload).into_element(),
        label((7.0, 200.0, 310.0, 10.0), tr("界面语言：")).into_element(),
        list((7.0, 210.0, 310.0, 14.0), "界面语言", languages, language, set_language).into_element(),
        push((230.0, 280.0, 88.0, 14.0), "默认", false, move || {
            g.set(GeneralSettings::default());
            let new = ViewOptions::default();
            v.update(|v| {
                (v.scroll_to_first, v.scroll_to_first_inline) = (new.scroll_to_first, new.scroll_to_first_inline);
                (v.esc, v.reload) = (new.esc, new.reload);
            });
            d.files.update(|f| f.keep_times = false);
        })
        .into_element(),
    ]
}

/// 正在设置的是哪种外观的方案；跟随系统时是系统现在的。
fn is_dark(d: Draft) -> bool {
    match d.colors.with(|c| c.mode) {
        ColorMode::Light => false,
        ColorMode::Dark => true,
        ColorMode::System => dark(),
    }
}

fn schemes(d: Draft) -> Vec<AnyElement> {
    let c = d.colors;
    let mode = move || c.with(|c| name_in(&MODES, c.mode).to_owned());
    let set_mode = move |name: &str| c.update(|c| c.mode = settings::pick(&MODES, name, c.mode));
    let scheme = |y, title, dark| {
        let names = c.with(|c| c.schemes(dark)).into_iter().map(|s| (tr_or(&s.name).to_owned(), s.name)).map(|(title, name)| (name, title)).collect();
        let now = move || c.with(|c| c.scheme(dark).name.clone());
        list((7.0, y, 306.0, 14.0), title, names, now, move |name: &str| c.update(|c| c.choose(dark, name))).into_element()
    };
    vec![
        label((7.0, 10.0, 306.0, 10.0), tr("色彩模式：")).into_element(),
        list((7.0, 22.0, 306.0, 14.0), "色彩模式", titles(&MODES), mode, set_mode).into_element(),
        label((7.0, 38.0, 306.0, 10.0), tr("浅色模式方案：")).into_element(),
        scheme(50.0, tr("浅色方案"), false),
        label((7.0, 66.0, 306.0, 10.0), tr("深色模式方案：")).into_element(),
        scheme(78.0, tr("深色方案"), true),
        group((7.0, 94.0, 311.0, 70.0), "你的定制方案").into_element(),
        push((17.0, 112.0, 292.0, 14.0), "保存当前方案...", false, move || save_scheme(d)).into_element(),
        push((17.0, 136.0, 292.0, 14.0), "删除当前方案", false, move || {
            let dark = untracked(|| is_dark(d));
            if c.with_untracked(|c| c.can_delete(dark)) {
                c.update(|c| c.delete(dark));
            }
        })
        .into_element(),
    ]
}

/// 问方案的名字，把正在设置的颜色存成方案。
fn save_scheme(d: Draft) {
    let dark = untracked(|| is_dark(d));
    let now = d.colors.with_untracked(|c| if c.can_delete(dark) { c.scheme(dark).name.clone() } else { String::new() });
    open_dialog("scheme-name", "保存方案", (200.0, 48.0), move || {
        let name = signal(now.clone());
        let done = move || {
            let mut saved = false;
            d.colors.update(|c| saved = c.save(dark, &name.get_untracked()));
            if saved {
                close();
            }
        };
        view()
            .flex_1()
            .child(label((7.0, 9.0, 30.0, 10.0), tr("名字：")))
            .child(field((38.0, 7.0, 155.0, 14.0), "方案的名字", name, true, done))
            .child(push((88.0, 28.0, 50.0, 14.0), "确定", true, done))
            .child(push((143.0, 28.0, 50.0, 14.0), "取消", false, close))
    });
}

fn colors(d: Draft) -> Vec<AnyElement> {
    let get = move |shade: Shade| d.colors.with(|c| c.scheme(is_dark(d)).palette[shade]);
    // 没指定过文字颜色时，从这种外观平常的文字颜色开始选。
    let ink = move || if untracked(|| is_dark(d)) { 0xe4_e4e4 } else { 0 };
    let set = move |shade: Shade, change: &dyn Fn(&mut Swatch)| {
        let dark = untracked(|| is_dark(d));
        d.colors.update(|c| change(&mut c.scheme_mut(dark).palette.shades[shade as usize]));
    };
    let rows = [
        (Shade::Difference, tr("差异"), 29.0),
        (Shade::Selected, tr("选中的差异"), 49.0),
        (Shade::Ignored, tr("忽略的差异"), 69.0),
        (Shade::Moved, tr("移动的行"), 89.0),
        (Shade::SelectedMoved, tr("选中的移动行"), 109.0),
        (Shade::Same, tr("与另一栏相同（三路）"), 129.0),
        (Shade::SelectedSame, tr("选中的与另一栏相同"), 149.0),
        (Shade::Word, tr("单词差异"), 169.0),
        (Shade::SelectedWord, tr("选中的单词差异"), 189.0),
    ];
    let mut all = vec![
        label((115.0, 15.0, 45.0, 10.0), tr("背景")).into_element(),
        label((163.0, 15.0, 38.0, 10.0), tr("已删除")).into_element(),
        label((207.0, 15.0, 29.0, 10.0), tr("文字")).into_element(),
    ];
    for (shade, title, y) in rows {
        all.push(label((4.0, y, 116.0, 14.0), fill!("{0}：", [tr(title)])).into_element());
        all.push(swatch((132.0, y, 17.0, 14.0), title, move || get(shade).back, move |c| set(shade, &|s| s.back = c)).into_element());
        // 行内不同的字没有“已删除”这一栏可画，不列。
        if !matches!(shade, Shade::Word | Shade::SelectedWord) {
            all.push(
                swatch((174.0, y, 17.0, 14.0), tr("已删除"), move || get(shade).ghost, move |c| set(shade, &|s| s.ghost = c))
                    .into_element(),
            );
        }
        all.push(
            check((203.0, y, 10.0, 14.0), "", move || get(shade).text.is_some(), move |on| {
                set(shade, &|s| s.text = on.then_some(s.text.unwrap_or_else(ink)));
            })
            .into_element(),
        );
        all.push(
            swatch((214.0, y, 17.0, 14.0), tr("文字颜色"), move || get(shade).text.unwrap_or_else(ink), move |c| {
                set(shade, &|s| s.text = Some(c));
            })
            .into_element(),
        );
    }
    all.push(
        check((4.0, 214.0, 300.0, 10.0), "补齐的空行画上斜纹", move || d.colors.with(|c| c.hatch), move |on| d.colors.update(|c| c.hatch = on))
            .into_element(),
    );
    all.push(
        push((230.0, 280.0, 88.0, 14.0), "默认", false, move || {
            let dark = untracked(|| is_dark(d));
            d.colors.update(|c| *c.scheme_mut(dark) = built_in(dark).swap_remove(0));
        }).into_element(),
    );
    all
}

/// 语法高亮的颜色。
fn inks(d: Draft) -> Vec<AnyElement> {
    let get = move |i: usize| d.colors.with(|c| c.inks[usize::from(is_dark(d))][i]);
    let paint = move |i: usize, color: u32| {
        let dark = untracked(|| is_dark(d));
        d.colors.update(|c| c.inks[usize::from(dark)][i].color = color);
    };
    let thicken = move |i: usize, bold: bool| d.colors.update(|c| c.inks.iter_mut().for_each(|inks| inks[i].bold = bold));
    let mut all = vec![label((115.0, 15.0, 45.0, 10.0), tr("文字")).into_element()];
    for (i, (_, title, ..)) in INKS.iter().enumerate() {
        let y = 29.0 + 20.0 * i as f32;
        all.push(label((4.0, y, 116.0, 14.0), fill!("{0}：", [tr(title)])).into_element());
        all.push(swatch((118.0, y, 17.0, 14.0), tr(title), move || get(i).color, move |c| paint(i, c)).into_element());
        all.push(check((150.0, y, 80.0, 14.0), "加粗", move || get(i).bold, move |on| thicken(i, on)).into_element());
    }
    all.push(label((4.0, 196.0, 310.0, 10.0), tr("浅色和深色外观各有一套颜色；加粗两种外观共用。")).into_element());
    all.push(
        push((230.0, 280.0, 88.0, 14.0), "默认", false, move || {
            let dark = untracked(|| is_dark(d));
            d.colors.update(|c| c.inks[usize::from(dark)] = plain_inks(dark));
            (0..INKS.len()).for_each(|i| thicken(i, false));
        })
        .into_element(),
    );
    all
}

/// 选文件或文件夹填进输入框。
fn pick(value: Signal<String>, folder: bool) -> impl Fn() + Copy + 'static {
    move || {
        spawn(async move {
            let dialog = file_dialog().title(tr("浏览"));
            let picked = if folder { dialog.open_folder().await } else { dialog.open_file().await };
            if let Ok(Some(path)) = picked {
                let path = path.display().to_string();
                // 编辑器的命令里，带空格的路径要加引号。
                value.set(if !folder && path.contains(' ') { format!("\"{path}\"") } else { path });
            }
        });
    }
}

fn system(d: Draft) -> Vec<AnyElement> {
    let f = d.folder;
    vec![
        check((7.0, 6.0, 309.0, 10.0), "删除时放进回收站", move || f.with(|f| f.recycle), move |on| f.update(|f| f.recycle = on))
            .into_element(),
        label((7.0, 18.0, 309.0, 10.0), tr("外部编辑器：")).into_element(),
        field((7.0, 30.0, 257.0, 14.0), "外部编辑器", d.editor, false, || {}).into_element(),
        push((269.0, 30.0, 50.0, 14.0), "浏览...", false, pick(d.editor, false)).into_element(),
        label((7.0, 46.0, 309.0, 10.0), tr("不填时用系统默认程序；命令里可以写 $file 和 $linenum")).into_element(),
        label((7.0, 62.0, 309.0, 10.0), tr("过滤器文件放在哪个文件夹：")).into_element(),
        field((7.0, 74.0, 257.0, 14.0), "过滤器文件夹", d.filter_dir, false, || {}).into_element(),
        push((269.0, 74.0, 50.0, 14.0), "浏览...", false, pick(d.filter_dir, true)).into_element(),
        label((7.0, 90.0, 309.0, 10.0), fill!("不填时是 {0}", [filter_files::default_folder().display()])).into_element(),
        check((7.0, 110.0, 309.0, 10.0), "复制文件前先确认", move || f.with(|f| f.confirm_copy), move |on| f.update(|f| f.confirm_copy = on)).into_element(),
        check((7.0, 122.0, 309.0, 10.0), "移动文件前先确认", move || f.with(|f| f.confirm_move), move |on| f.update(|f| f.confirm_move = on)).into_element(),
        push((230.0, 280.0, 88.0, 14.0), "默认", false, move || {
            f.update(|f| (f.recycle, f.confirm_copy, f.confirm_move) = (true, true, true));
            d.filter_dir.set(String::new());
            d.editor.set(FileSettings::default().editor);
        })
        .into_element(),
    ]
}

fn explorer_menu(d: Draft) -> Vec<AnyElement> {
    let e = d.explorer;
    vec![
        group((6.0, 6.0, 310.0, 60.0), "右键点文件或文件夹时").into_element(),
        check((14.0, 18.0, 296.0, 10.0), "有“用 nmerge 比较”，选中两三个一起比较", move || e.get().compare, move |on| e.update(|e| e.compare = on))
            .into_element(),
        check((14.0, 32.0, 296.0, 10.0), "有“先选这个”，再右键点另一个来比较", move || e.get().steps, move |on| e.update(|e| e.steps = on))
            .into_element(),
        label((14.0, 48.0, 296.0, 10.0), tr("Windows 11 上这些在“显示更多选项”里。挪动 nmerge.exe 以后要去掉再重新加上。")).into_element(),
        group((6.0, 164.0, 310.0, 44.0), "最近的条目").into_element(),
        push((16.0, 180.0, 290.0, 14.0), "清除所有最近的条目", false, move || d.app.forget_recent()).into_element(),
        push((230.0, 280.0, 88.0, 14.0), "默认", false, move || e.set(Listed::default())).into_element(),
    ]
}

fn codepage(d: Draft) -> Vec<AnyElement> {
    let c = d.codepage;
    let assume = move |new: Assume| c.update(|c| c.assume = new);
    let names = ENCODINGS.iter().map(|(name, title)| ((*name).to_owned(), tr(title).to_owned())).collect();
    vec![
        group((7.0, 7.0, 311.0, 93.0), "默认代码页").into_element(),
        label((14.0, 22.0, 298.0, 10.0), tr("不是 Unicode、也认不出来的文件，当成哪种编码：")).into_element(),
        choice((13.0, 42.0, 300.0, 10.0), "系统的代码页", move || c.with(|c| c.assume == Assume::System), move || assume(Assume::System)).into_element(),
        choice((13.0, 55.0, 300.0, 10.0), "跟随界面的语言", move || c.with(|c| c.assume == Assume::Interface), move || assume(Assume::Interface)).into_element(),
        choice((13.0, 68.0, 300.0, 10.0), "自己指定：", move || c.with(|c| matches!(c.assume, Assume::Custom(_))), move || {
            assume(Assume::Custom(d.custom.get_untracked()));
        })
        .into_element(),
        list((12.0, 80.0, 299.0, 14.0), "默认代码页", names, move || d.custom.get(), move |v| {
            d.custom.set(v.to_owned());
            assume(Assume::Custom(v.to_owned()));
        })
        .into_element(),
        check((13.0, 112.0, 309.0, 10.0), "先看 .html、.rc、.xml 文件里自己写的编码", move || c.with(|c| c.declared), move |on| c.update(|c| c.declared = on)).into_element(),
        check((13.0, 146.0, 309.0, 10.0), "再按文件内容猜是哪种编码，偏向：", move || c.with(|c| c.guess), move |on| c.update(|c| c.guess = on)).into_element(),
        list((23.0, 160.0, 287.0, 14.0), "猜编码时偏向哪种文字", REGIONS.map(|(v, t)| (v.to_owned(), tr(t).to_owned())).to_vec(), move || c.with(|c| c.region.clone()), move |v| c.update(|c| c.region = v.to_owned())).into_element(),
        label((13.0, 182.0, 309.0, 10.0), tr("改了以后，再打开的文件才照新的读。")).into_element(),
        push((230.0, 280.0, 88.0, 14.0), "默认", false, move || c.set(CodepageSettings::default())).into_element(),
    ]
}

fn backup(d: Draft) -> Vec<AnyElement> {
    let f = d.files;
    vec![
        label((7.0, 6.0, 309.0, 10.0), tr("哪些操作前先留备份：")).into_element(),
        file_check(d, (17.0, 18.0), "文件夹比较", (|f| f.backup_folders, |f, on| f.backup_folders = on)),
        file_check(d, (17.0, 30.0), "文件比较", (|f| f.backup_files, |f, on| f.backup_files = on)),
        label((7.0, 42.0, 309.0, 10.0), tr("备份放在哪里：")).into_element(),
        choice((17.0, 54.0, 299.0, 10.0), "原文件旁边", move || !f.with(|f| f.backup_elsewhere), move || {
            f.update(|f| f.backup_elsewhere = false);
        })
        .into_element(),
        choice((17.0, 66.0, 299.0, 10.0), "统一放进这个文件夹：", move || f.with(|f| f.backup_elsewhere), move || {
            f.update(|f| f.backup_elsewhere = true);
        })
        .into_element(),
        field((29.0, 78.0, 235.0, 14.0), "统一放进这个文件夹", d.backup_dir, false, || {}).into_element(),
        push((269.0, 78.0, 50.0, 14.0), "浏览...", false, pick(d.backup_dir, true)).into_element(),
        label((7.0, 96.0, 309.0, 10.0), tr("备份怎么命名：")).into_element(),
        file_check(d, (17.0, 108.0), "名称后加 .bak", (|f| f.backup_bak, |f, on| f.backup_bak = on)),
        file_check(d, (17.0, 120.0), "名称里加上时间", (|f| f.backup_time, |f, on| f.backup_time = on)),
        push((230.0, 280.0, 88.0, 14.0), "默认", false, move || {
            let new = FileSettings::default();
            f.update(|f| {
                let (editor, keep_times) = (f.editor.clone(), f.keep_times);
                *f = FileSettings { editor, keep_times, ..new };
            });
            d.backup_dir.set(String::new());
        })
        .into_element(),
    ]
}

/// 快捷键的文件放在哪里。
#[derive(Clone, Copy, PartialEq)]
enum Place {
    Cloud,
    Chosen,
}

/// 存或读快捷键的文件，结果写在 `told` 里。读进来的也要按“确定”才生效。
fn keys_file(place: Place, save: bool, k: Signal<KeySettings>, told: Signal<String>) {
    spawn(async move {
        let file = match place {
            Place::Cloud => keys::cloud_file(save).ok_or(tr("这台 Mac 没有打开 iCloud 云盘，可以在系统设置里打开。")),
            Place::Chosen => {
                let dialog = file_dialog().title(if save { tr("导出快捷键") } else { tr("导入快捷键") });
                let chosen = if save { dialog.file_name(keys::FILE_NAME).save_file().await } else { dialog.open_file().await };
                let Ok(Some(file)) = chosen else { return };
                Ok(file)
            }
        };
        let file = match file {
            Ok(file) => file,
            Err(why) => return told.set(why.to_owned()),
        };
        let (new, path) = (k.get_untracked(), file.clone());
        // iCloud 上的文件可能要先下载。
        let done = blocking(move || if save { new.save(&path).map(|()| None) } else { KeySettings::load(&path).map(Some) }).await;
        let done = done.unwrap_or_else(|e| Err(std::io::Error::other(e)));
        told.set(match done {
            Ok(None) if place == Place::Cloud => tr("存好了，在 iCloud 云盘的 nmerge 文件夹里。").to_owned(),
            Ok(None) => fill!("存好了：{0}", [file.display()]),
            Ok(Some(new)) => {
                k.set(new);
                tr("读进来了，按“确定”生效。").to_owned()
            }
            Err(e) if e.kind() == ErrorKind::NotFound => tr("iCloud 云盘里还没有存过快捷键，或者还没有同步过来。").to_owned(),
            Err(e) => fill!("没有成功：{e}", e),
        });
    });
}

fn keys(d: Draft) -> Vec<AnyElement> {
    let k = d.keys;
    let (only, chosen, told) = (signal(false), signal(None::<&'static str>), signal(String::new()));
    let count = move || k.with(|k| NAMES.iter().filter(|n| k.conflict(n.0).is_some()).count());
    let line = move |(id, name): (&'static str, &'static str)| {
        button()
            .flex_row()
            .items_center()
            .h(px(18.0))
            .px(px(3.0))
            .bg(move || if chosen.get() == Some(id) { theme::CHROME_PRESSED } else { theme::EDITOR })
            .on_press(move || chosen.set(Some(id)))
            .child(words(tr(name)).number_of_lines(1).w(px(182.0)))
            .child(words(move || k.with(|k| k.now(id, Os::MacOs).map_or_else(String::new, keys::shown))).w(px(54.0)))
            .child(words(move || k.with(|k| k.conflict(id).unwrap_or_default())).number_of_lines(1).flex_1())
            .into_element()
    };
    let lines = move || {
        let all = NAMES.iter().copied().filter(|n| !only.get() || k.with(|k| k.conflict(n.0).is_some()));
        view().children(all.map(line).collect::<Vec<_>>())
    };
    // 焦点在里面时，按什么都只当作新的快捷键。
    let press = shortcut_input()
        .accessibility_label(tr("新的快捷键"))
        .placeholder(tr("先在上面选一项"))
        .disabled(move || chosen.get().is_none())
        .value(move || {
            let now = chosen.get().and_then(|id| k.with(|k| k.now(id, Os::MacOs)));
            Some(SharedString::from(now.map_or_else(String::new, |now| now.to_string())))
        })
        .on_change(move |new: &SharedString| {
            let Some(id) = chosen.get_untracked() else { return };
            match keys::usable(new) {
                Some(new) => {
                    told.set(String::new());
                    k.update(|k| k.change(id, Some(new)));
                }
                None => told.set(tr("快捷键里要有 ⌃、⌥、⌘ 或 F1 到 F24。").to_owned()),
            }
        })
        .app_class("absolute left-[12px] top-[342px] w-[136px] h-[22px] justify-center px-1 bg-white dark:bg-[#1e1e1e] border border-[#7a7a7a] text-xs text-black dark:text-[#e4e4e4] focus:border-2 focus:border-[#0078d7]");
    vec![
        check((7.0, 6.0, 310.0, 10.0), "用 ⌘ 替换 Ctrl", move || k.with(|k| k.command), move |on| k.update(|k| k.command = on)).into_element(),
        label((7.0, 18.0, 310.0, 10.0), tr("不替换时和 Windows 上一样用 Ctrl。撤销、复制、粘贴这些一直也能用 ⌘。")).into_element(),
        check((7.0, 32.0, 120.0, 10.0), "只列出有冲突的", move || only.get(), move |on| only.set(on)).into_element(),
        label((130.0, 32.0, 187.0, 10.0), move || match count() {
            0 => SharedString::from(tr("没有冲突")),
            n => fill!("有 {n} 个和系统或别的快捷键冲突", n).into(),
        })
        .into_element(),
        view()
            .absolute()
            .left(px(11.0))
            .top(px(74.0))
            .w(px(466.0))
            .h(px(258.0))
            .bg(theme::EDITOR)
            .border_1()
            .border_color(theme::BOX)
            .child(scroll().flex_1().child(dynamic(lines)))
            .into_element(),
        press.into_element(),
        label((104.0, 215.0, 143.0, 10.0), move || match chosen.get().and_then(|id| NAMES.iter().find(|n| n.0 == id)) {
            Some((_, name)) => fill!("← 点一下再按：{0}", [tr(name)]).into(),
            None => SharedString::default(),
        })
        .into_element(),
        push((250.0, 213.0, 68.0, 14.0), "改回默认", false, move || {
            if let Some(id) = chosen.get_untracked() {
                k.update(|k| k.change(id, None));
            }
        })
        .into_element(),
        group((7.0, 233.0, 311.0, 42.0), "几台 Mac 之间用一样的快捷键").into_element(),
        push((14.0, 244.0, 72.0, 14.0), "存到 iCloud", false, move || {
            keys_file(Place::Cloud, true, k, told);
        })
        .into_element(),
        push((90.0, 244.0, 72.0, 14.0), "从 iCloud 读取", false, move || {
            keys_file(Place::Cloud, false, k, told);
        })
        .into_element(),
        push((166.0, 244.0, 72.0, 14.0), "导出...", false, move || keys_file(Place::Chosen, true, k, told)).into_element(),
        push((242.0, 244.0, 72.0, 14.0), "导入...", false, move || keys_file(Place::Chosen, false, k, told)).into_element(),
        label((14.0, 261.0, 298.0, 10.0), move || SharedString::from(told.get())).into_element(),
        push((230.0, 280.0, 88.0, 14.0), "默认", false, move || k.set(KeySettings::default())).into_element(),
    ]
}

fn compare(d: Draft) -> Vec<AnyElement> {
    let o = d.options;
    let space = |y: f32, title, w: Whitespace| {
        choice((14.0, y, 256.0, 10.0), title, move || o.get().whitespace == w, move || o.update(|o| o.whitespace = w))
            .into_element()
    };
    let flag = |y: f32, title, get: fn(&Options) -> bool, set: fn(&mut Options, bool)| {
        check((7.0, y, 309.0, 10.0), title, move || o.with(get), move |v| o.update(|o| set(o, v))).into_element()
    };
    let algorithms = [("myers", tr("默认 (Myers)")), ("minimal", tr("最小 (Minimal)")), ("histogram", tr("直方图 (Histogram)"))];
    vec![
        group((7.0, 5.0, 311.0, 52.0), "空白").into_element(),
        space(19.0, tr("空白也要比较"), Whitespace::Compare),
        space(30.0, tr("空白多少不算差异"), Whitespace::IgnoreChanges),
        space(41.0, tr("完全不看空白"), Whitespace::IgnoreAll),
        flag(60.0, "忽略空行", |o| o.ignore_blank_lines, |o, v| o.ignore_blank_lines = v),
        flag(72.0, "忽略大小写", |o| o.ignore_case, |o, v| o.ignore_case = v),
        flag(84.0, "不比较换行符种类（CRLF/LF/CR）", |o| o.ignore_eol, |o, v| o.ignore_eol = v),
        flag(96.0, "忽略数字", |o| o.ignore_numbers, |o, v| o.ignore_numbers = v),
        flag(108.0, "编码不同不算差异", |o| o.ignore_codepage, |o, v| o.ignore_codepage = v),
        flag(120.0, "注释不同不算差异", |o| o.ignore_comments, |o, v| o.ignore_comments = v),
        flag(132.0, "文件末尾少个换行不算差异", |o| o.ignore_missing_trailing_eol, |o, v| o.ignore_missing_trailing_eol = v),
        flag(144.0, "把换行当作空格", |o| o.ignore_line_breaks, |o, v| o.ignore_line_breaks = v),
        flag(156.0, "识别移动过的行", |o| o.moved_blocks, |o, v| o.moved_blocks = v),
        flag(168.0, "对齐相似的行", |o| o.align_similar, |o, v| o.align_similar = v),
        label((7.0, 180.0, 309.0, 10.0), tr("比较算法：")).into_element(),
        list(
            (6.0, 192.0, 310.0, 14.0),
            "比较算法",
            algorithms.map(|(v, t)| (v.to_owned(), t.to_owned())).to_vec(),
            move || o.with(|o| algorithm_name(o.algorithm).to_owned()),
            move |v| o.update(|o| o.algorithm = algorithm(v)),
        )
        .into_element(),
        flag(210.0, "按缩进调整差异边界", |o| o.indent_heuristic, |o, v| o.indent_heuristic = v),
        check(
            (7.0, 222.0, 309.0, 10.0),
            "被忽略的差异不涂颜色",
            move || d.view.with(|v| v.hide_ignored),
            move |on| d.view.update(|v| v.hide_ignored = on),
        )
        .into_element(),
        push((230.0, 280.0, 88.0, 14.0), "默认", false, move || {
            // 行内差异在另一页，不动它。
            o.update(|o| *o = Options { inline: o.inline, inline_level: o.inline_level, ..Options::default() });
            d.view.update(|v| v.hide_ignored = false);
        })
        .into_element(),
    ]
}

fn folder(d: Draft) -> Vec<AnyElement> {
    let f = d.folder;
    let flag = |y: f32, title, get: fn(&FolderSettings) -> bool, set: fn(&mut FolderSettings, bool)| {
        check((6.0, y, 279.0, 10.0), title, move || f.with(get), move |v| f.update(|f| set(f, v))).into_element()
    };
    let pairs = |all: Vec<(&str, &str)>| all.into_iter().map(|(v, t)| (v.to_owned(), t.to_owned())).collect::<Vec<_>>();
    let methods = pairs(METHODS.iter().map(|m| (m.1, tr(m.2))).collect());
    let expands = pairs(EXPANDS.iter().map(|e| (e.1, tr(e.2))).collect());
    let method = move || f.with(|f| METHODS.iter().find(|m| m.0 == f.method).map_or("", |m| m.1).to_owned());
    let also_title = move || SharedString::from(match d.also.with(|a| if a.trim().is_empty() { Ok(()) } else { Condition::of_files(a).map(drop) }) {
        Ok(()) => tr("还要符合这个条件才算相同：").to_owned(),
        Err(e) => fill!("附加的条件有错，不会采用：{e}", e),
    });
    let expand = move || f.with(|f| EXPANDS.iter().find(|e| e.0 == f.expand).map_or("", |e| e.1).to_owned());
    vec![
        label((7.0, 6.0, 309.0, 10.0), tr("比较方法：")).into_element(),
        list((6.0, 18.0, 310.0, 14.0), "比较方法", methods, method, move |v| f.update(|f| f.restore("folder_method", v))).into_element(),
        flag(46.0, "时间相差不到 3 秒算相同", |f| f.ignore_small_time_difference, |f, v| f.ignore_small_time_difference = v),
        flag(58.0, "包含子目录", |f| f.include_subfolders, |f, v| f.include_subfolders = v),
        label((7.0, 70.0, 309.0, 10.0), tr("比较完后展开哪些子文件夹")).into_element(),
        list((6.0, 82.0, 310.0, 14.0), "自动展开", expands, expand, move |v| f.update(|f| f.restore("folder_expand", v))).into_element(),
        flag(98.0, "列出单侧子文件夹里的内容", |f| f.walk_unique_folders, |f, v| f.walk_unique_folders = v),
        label((6.0, 122.0, 279.0, 10.0), tr("超过多少 MB 改用快速比较：")).into_element(),
        field((285.0, 122.0, 30.0, 14.0), "快速比较的最小值", d.quick, false, || {}).into_element(),
        label((6.0, 138.0, 279.0, 10.0), tr("超过多少 MB 改按二进制比较：")).into_element(),
        field((285.0, 138.0, 30.0, 14.0), "二进制比较的最小值", d.binary, false, || {}).into_element(),
        flag(34.0, "发现不同就停下，不数有几处", |f| f.stop_at_first, |f, v| f.stop_at_first = v),
        flag(110.0, "不看符号链接和目录联接", |f| f.skip_links, |f, v| f.skip_links = v),
        label((6.0, 154.0, 279.0, 10.0), tr("用几个处理器核心（0 是全部）：")).into_element(),
        field((285.0, 154.0, 30.0, 14.0), "处理器核心数", d.threads, false, || {}).into_element(),
        label((6.0, 170.0, 310.0, 10.0), also_title).into_element(),
        field((6.0, 180.0, 296.0, 14.0), "附加的比较条件", d.also, false, || {}).into_element(),
        push((302.0, 180.0, 14.0, 14.0), "=", false, move || {
            let add = move |part: &'static str| {
                d.also.update(|a| *a = if a.trim().is_empty() { part.to_owned() } else { format!("{} and {part}", a.trim()) });
            };
            let item = |title: &str, part: &'static str| MenuItem::new(title.to_owned()).on_select(move || add(part));
            drop(popup_menu(vec![
                MenuItem::new(tr("清掉")).on_select(move || d.also.set(String::new())),
                MenuItem::separator(),
                item(tr("大小要相同"), "leftSize = rightSize"),
                item(tr("日期要相同"), "leftDate = rightDate"),
                item(tr("只读属性要相同"), "leftReadOnly = rightReadOnly"),
                item(tr("内容要相同"), "leftContent = rightContent"),
            ]));
        })
        .into_element(),
        label((6.0, 196.0, 279.0, 10.0), tr("找出改了名或换了文件夹的文件：")).into_element(),
        list((6.0, 208.0, 310.0, 14.0), "改名检测", titles(&DETECTIONS), move || f.with(|f| f.detection().to_owned()), move |v| {
            f.update(|f| f.restore("folder_detection", v));
        })
        .into_element(),
        label((6.0, 224.0, 279.0, 10.0), tr("哪些对得上才算同一个文件（不填时看内容）：")).into_element(),
        field((6.0, 236.0, 296.0, 14.0), "改名检测看什么", d.rename_keys, false, || {}).into_element(),
        push((302.0, 236.0, 14.0, 14.0), "=", false, move || {
            let add = move |word: &'static str| {
                d.rename_keys.update(|k| {
                    if !k.split(';').any(|w| w.trim() == word) {
                        *k = if k.trim().is_empty() { word.to_owned() } else { format!("{};{word}", k.trim()) };
                    }
                });
            };
            let mut menu = vec![MenuItem::new(tr("清掉")).on_select(move || d.rename_keys.set(String::new())), MenuItem::separator()];
            menu.extend(RENAME_KEYS.iter().map(|k| MenuItem::new(tr(k.2)).on_select(move || add(k.1))));
            drop(popup_menu(menu));
        })
        .into_element(),
        label((6.0, 252.0, 279.0, 10.0), tr("找到以后：")).into_element(),
        list((6.0, 264.0, 310.0, 14.0), "找到以后", vec![("false".to_owned(), tr("分开列，注明另一个在哪里").to_owned()), ("true".to_owned(), tr("合成一条来比较").to_owned())], move || f.with(|f| f.merge_renames.to_string()), move |v| {
            f.update(|f| f.restore("folder_merge_renames", v));
        })
        .into_element(),
        push((230.0, 280.0, 88.0, 14.0), "默认", false, move || {
            f.update(reset_compare_page);
            d.quick.set(f.with_untracked(|f| f.quick_limit).to_string());
            d.binary.set(f.with_untracked(|f| f.binary_limit).to_string());
            d.rename_keys.set(String::new());
            d.also.set(String::new());
            d.threads.set("0".to_owned());
        })
        .into_element(),
    ]
}

fn editor(d: Draft) -> Vec<AnyElement> {
    let v = d.view;
    vec![
        check((7.0, 6.0, 309.0, 10.0), "语法高亮", move || v.with(|v| v.highlight), move |on| v.update(|v| v.highlight = on))
            .into_element(),
        group((7.0, 24.0, 311.0, 72.0), "制表符").into_element(),
        label((14.0, 36.0, 256.0, 10.0), tr("制表符宽度")).into_element(),
        field((24.0, 48.0, 24.0, 13.0), "制表符宽度", d.tab, false, || {}).into_element(),
        choice((14.0, 66.0, 256.0, 10.0), "插入制表符", move || !v.with(|v| v.tab_spaces), move || v.update(|v| v.tab_spaces = false))
            .into_element(),
        choice((14.0, 78.0, 256.0, 10.0), "插入空格", move || v.with(|v| v.tab_spaces), move || v.update(|v| v.tab_spaces = true))
            .into_element(),
        push((230.0, 280.0, 88.0, 14.0), "默认", false, move || {
            d.tab.set("4".to_owned());
            v.update(|v| (v.highlight, v.tab_spaces) = (true, false));
        })
        .into_element(),
    ]
}

fn merge(d: Draft) -> Vec<AnyElement> {
    let (o, v) = (d.options, d.view);
    let level = move || o.with(|o| o.inline_level);
    let set = move |level| o.update(|o| o.inline_level = level);
    let marks = || InlineLevel::WordAndMarks(Marks::default());
    vec![
        check((7.0, 6.0, 309.0, 10.0), "编辑时自动重新比较", move || v.with(|v| v.auto_rescan), move |on| v.update(|v| v.auto_rescan = on))
            .into_element(),
        label((6.0, 18.0, 310.0, 10.0), tr("有选区时，复制差异里的多少：")).into_element(),
        list((6.0, 30.0, 310.0, 14.0), "复制多少", titles(&COPY_UNITS), move || v.with(|v| name_in(&COPY_UNITS, v.copy_unit).to_owned()), move |name| {
            v.update(|v| v.copy_unit = settings::pick(&COPY_UNITS, name, v.copy_unit));
        })
        .into_element(),
        group((7.0, 46.0, 311.0, 96.0), "行内差异").into_element(),
        check((14.0, 58.0, 296.0, 10.0), "显示行内差异", move || o.with(|o| o.inline), move |on| o.update(|o| o.inline = on))
            .into_element(),
        choice((24.0, 68.0, 286.0, 10.0), "细到字符", move || level() == InlineLevel::Character, move || set(InlineLevel::Character))
            .into_element(),
        choice((24.0, 82.0, 286.0, 10.0), "按单词：", move || level() != InlineLevel::Character, move || {
            if untracked(level) == InlineLevel::Character {
                set(marks());
            }
        })
        .into_element(),
        list(
            (36.0, 94.0, 274.0, 14.0),
            "单词怎么分",
            vec![("space".to_owned(), tr("用空白隔开").to_owned()), ("marks".to_owned(), tr("用空白或标点隔开").to_owned())],
            move || if level() == InlineLevel::Word { "space" } else { "marks" }.to_owned(),
            move |name| set(if name == "space" { InlineLevel::Word } else { marks() }),
        )
        .into_element(),
        label((24.0, 112.0, 286.0, 10.0), tr("哪些标点隔开单词：")).into_element(),
        field((24.0, 124.0, 286.0, 14.0), "隔开单词的标点", d.marks, false, || {}).into_element(),
        check((7.0, 144.0, 309.0, 10.0), "合并时另外拼出合并结果", move || v.with(|v| v.merge_apart), move |on| v.update(|v| v.merge_apart = on))
            .into_element(),
        push((230.0, 280.0, 88.0, 14.0), "默认", false, move || {
            let old = ViewOptions::default();
            v.update(|v| (v.auto_rescan, v.merge_apart, v.copy_unit) = (old.auto_rescan, old.merge_apart, old.copy_unit));
            o.update(|o| (o.inline, o.inline_level) = (true, InlineLevel::Character));
            d.marks.set(Marks::default().to_string());
        })
        .into_element(),
    ]
}

fn binary(d: Draft) -> Vec<AnyElement> {
    let patterns = d.binary_patterns;
    vec![
        label((7.0, 6.0, 309.0, 10.0), tr("哪些文件（里面有空字节的文件总按二进制比较）：")).into_element(),
        field((7.0, 18.0, 310.0, 14.0), "二进制文件", patterns, false, || {}).into_element(),
        push((230.0, 280.0, 88.0, 14.0), "默认", false, move || patterns.set(BinarySettings::default().patterns)).into_element(),
    ]
}

fn image(d: Draft) -> Vec<AnyElement> {
    let (patterns, folders, ocr) = (d.image_patterns, d.image_in_folders, d.image_ocr);
    let results = OCR_RESULTS.iter().map(|r| (r.1.to_owned(), tr(r.2).to_owned())).collect();
    let reset = move || {
        let old = ImageSettings::default();
        patterns.set(old.patterns);
        folders.set(old.in_folders);
        ocr.set(old.ocr);
    };
    vec![
        label((7.0, 6.0, 309.0, 10.0), tr("哪些文件：")).into_element(),
        field((7.0, 18.0, 310.0, 14.0), "图像文件", patterns, false, || {}).into_element(),
        check((7.0, 34.0, 310.0, 10.0), "文件夹比较也按像素比较图像", move || folders.get(), move |on| folders.set(on)).into_element(),
        label((7.0, 58.0, 309.0, 10.0), tr("认出来的文字怎么写：")).into_element(),
        list((7.0, 70.0, 309.0, 14.0), "认出来的文字", results, move || named(OCR_RESULTS, ocr.get()).to_owned(), move |v| {
            ocr.set(chosen(OCR_RESULTS, v, ocr.get_untracked()));
        })
        .into_element(),
        push((230.0, 280.0, 88.0, 14.0), "默认", false, reset).into_element(),
    ]
}

fn web(d: Draft) -> Vec<AnyElement> {
    let (include, exclude, apart) = (d.web_include, d.web_exclude, d.web_apart);
    let reset = move || {
        let old = WebSettings::default();
        include.set(old.include);
        exclude.set(old.exclude);
        apart.set(old.apart);
    };
    vec![
        label((7.0, 6.0, 309.0, 10.0), tr("哪些文件打开时按网页比较（正则表达式）：")).into_element(),
        field((7.0, 18.0, 310.0, 14.0), "按网页比较的文件", include, false, || {}).into_element(),
        label((7.0, 32.0, 309.0, 10.0), tr("其中哪些不要（正则表达式）：")).into_element(),
        field((7.0, 44.0, 310.0, 14.0), "不按网页比较的文件", exclude, false, || {}).into_element(),
        check((7.0, 88.0, 310.0, 10.0), "每个窗格各存各的数据", move || apart.get(), move |on| apart.set(on)).into_element(),
        push((230.0, 280.0, 88.0, 14.0), "默认", false, reset).into_element(),
    ]
}

fn table(t: TableDraft) -> Vec<AnyElement> {
    let text = |place, name, value| field(place, name, value, false, || {}).into_element();
    vec![
        group((6.0, 6.0, 310.0, 72.0), "CSV").into_element(),
        label((12.0, 16.0, 288.0, 10.0), tr("哪些文件：")).into_element(),
        text((12.0, 28.0, 298.0, 14.0), tr("CSV 文件"), t.csv),
        label((12.0, 46.0, 298.0, 10.0), tr("分隔符：")).into_element(),
        text((12.0, 58.0, 30.0, 14.0), tr("CSV 的分隔符"), t.csv_delimiter),
        group((6.0, 80.0, 310.0, 42.0), "TSV").into_element(),
        label((12.0, 90.0, 298.0, 10.0), tr("哪些文件：")).into_element(),
        text((12.0, 102.0, 298.0, 14.0), tr("TSV 文件"), t.tsv),
        group((6.0, 124.0, 310.0, 72.0), "自己指定分隔符").into_element(),
        label((12.0, 136.0, 298.0, 10.0), tr("哪些文件：")).into_element(),
        text((12.0, 148.0, 298.0, 14.0), tr("其他表格文件"), t.other),
        label((12.0, 166.0, 298.0, 10.0), tr("分隔符：")).into_element(),
        text((12.0, 178.0, 30.0, 14.0), tr("指定的分隔符"), t.other_delimiter),
        check((6.0, 202.0, 310.0, 10.0), "引号里可以换行", move || t.newlines.get(), move |on| t.newlines.set(on)).into_element(),
        label((6.0, 214.0, 310.0, 10.0), tr("引号：")).into_element(),
        text((6.0, 226.0, 30.0, 14.0), tr("引号"), t.quote),
        push((230.0, 280.0, 88.0, 14.0), "默认", false, move || t.set(TableSettings::default())).into_element(),
    ]
}

pub fn algorithm_name(a: DiffAlgorithm) -> &'static str {
    match a {
        DiffAlgorithm::Myers => "myers",
        DiffAlgorithm::Minimal => "minimal",
        DiffAlgorithm::Histogram => "histogram",
    }
}

pub fn algorithm(name: &str) -> DiffAlgorithm {
    match name {
        "minimal" => DiffAlgorithm::Minimal,
        "histogram" => DiffAlgorithm::Histogram,
        _ => DiffAlgorithm::Myers,
    }
}
