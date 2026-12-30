//! 菜单：结构、顺序和文字照 WinMerge 的文件对比窗口。
//!
//! 还没实现的命令也列出来，但不可选，这样位置不会随版本变动。

use nmerge_core::{Eol, lang::Lang, PluginKind, Side, Whitespace};
use nsh_core::{
    desktop::MenuRole,
    element::{desktop::{MenuItem, set_application_menu}, os},
    platform::Os,
    prelude::*,
};

use crate::{
    frames::Arrange as How,
    app::{App, Doc},
    command::{ColumnKind, Command::{self, *}},
    folder,
    plugins::{self, Listed, PluginCommand as P},
    merge_result::choose_label,
    store::Store,
    ui::tool_button::ToolSize,
};

/// 菜单里的一行。
pub enum Row {
    Run(&'static str, Command),
    /// 尚未实现。
    Todo(&'static str),
    Line,
    More(&'static str, Vec<Row>),
    /// 最近比较过的文件，运行时才知道有哪些。
    Recent,
    RecentProjects,
    /// 活动窗格可选的语言。
    Languages,
    /// 现有的插件。
    Plugins(Listed),
}

use Row::{Languages, Line, More, Recent, RecentProjects, Run, Todo};
use nmerge_core::lang::tr;

const L: Side = Side::Left;
const R: Side = Side::Right;
const M: Side = Side::Middle;

fn file() -> Vec<Row> {
    let mut new = vec![Run("文本(T)", New), Run("表格(T)", NewTable(false)), Run("二进制(B)", NewBinary(false)), Run("图像(I)", NewImage(false))];
    new.extend([Run("网页(W)", NewWeb(false)), Run("文件夹(F)", NewFolder(false))]);
    let mut new3 = vec![Run("文本(T)", New3), Run("表格(T)", NewTable(true)), Run("二进制(B)", NewBinary(true)), Run("图像(I)", NewImage(true))];
    new3.extend([Run("网页(W)", NewWeb(true)), Run("文件夹(F)", NewFolder(true))]);
    vec![
        More("新建(N)", new),
        More("新建(3 个窗格)", new3),
        Run("打开(O)...", Open),
        Run("打开带冲突的文件(T)...", OpenConflict),
        Run("打开剪贴板(L)", OpenClipboard),
        Line,
        Run("打开项目(J)...", OpenProject),
        Run("保存项目(V)...", SaveProject),
        Line,
        Run("保存(S)", Save),
        More("保存(E)", vec![
            Run("保存左侧(L)", SaveSide(L)),
            Run("保存中间(M)", SaveSide(M)),
            Run("保存右侧(R)", SaveSide(R)),
            Run("保存合并结果(S)", SaveResult),
        ]),
        More("另存为(A)", vec![
            Run("左侧另存为(L)...", SaveAs(L)),
            Run("中间另存为(M)...", SaveAs(M)),
            Run("右侧另存为(R)...", SaveAs(R)),
            Run("另存合并结果(A)...", SaveResultAs),
        ]),
        Line,
        Run("打印(P)...", Print),
        Run("页面设置(U)...", PageSetup),
        Run("打印预览(W)...", PrintPreview),
        Line,
        More("只读(R)", vec![
            Run("左侧只读(E)", ReadOnly(L)),
            Run("中间只读(I)", ReadOnly(M)),
            Run("右侧只读(G)", ReadOnly(R)),
        ]),
        Line,
        More("转换换行符为(C)", eols()),
        Line,
        Run("合并模式(G)", MergeMode),
        Line,
        Run("重新加载(D)", Reload),
        Run("文件编码(F)...", Encoding),
        More("重新比较为(M)", {
            let mut kinds = vec![Run("文本(T)", AsText), Run("表格(A)", AsTable), Run("二进制(B)", AsBinary), Run("图像(I)", AsImage)];
            kinds.extend([Run("网页(W)", AsWeb), Run("压缩包(R)", AsArchive)]);
            kinds
        }),
        Line,
        More("最近的项目", vec![RecentProjects]),
        More("最近的文件或文件夹(I)", vec![Recent, Line, Run("清除所有最近的条目", ForgetRecent)]),
        Line,
        Run("退出(X)", Exit),
    ]
}

fn edit() -> Vec<Row> {
    vec![
        Run("撤销(U)", Undo),
        Run("重作(R)", Redo),
        Line,
        Run("剪切(T)", Cut),
        Run("复制(C)", Copy),
        Run("粘贴(P)", Paste),
        Line,
        Run("选取下一段行内差异(D)", SelectLineDifference),
        Run("全选(A)", SelectAll),
        Line,
        Run("查找(I)...", Find),
        Run("替换(C)...", Replace),
        Run("标记(M)...", Markers),
        Line,
        More("高级", vec![Run("复制并带上行号(C)", CopyWithLineNumbers)]),
        More("书签(B)", vec![
            Run("切换书签(T)", ToggleBookmark),
            Run("下一个书签(N)", NextBookmark),
            Run("上一个书签(P)", PreviousBookmark),
            Run("去掉全部书签(C)", ClearBookmarks),
        ]),
        Run("转到(G)...", GoTo),
        Run("转到定义(D)", GoToDefinition),
        Line,
        Run("选项(O)...", Options),
    ]
}

/// 工具栏“选项”按钮的下拉菜单。
fn compare_options() -> Vec<Row> {
    vec![
        Run("空白也要比较", CompareWhitespace(Whitespace::Compare)),
        Run("空白多少不算差异", CompareWhitespace(Whitespace::IgnoreChanges)),
        Run("完全不看空白", CompareWhitespace(Whitespace::IgnoreAll)),
        Line,
        Run("忽略空行", IgnoreBlankLines),
        Run("忽略大小写", IgnoreCase),
        Run("忽略数字", IgnoreNumbers),
        Run("注释不同不算差异", IgnoreComments),
        Run("不比较换行符种类（CRLF/LF/CR）", IgnoreEol),
        Run("编码不同不算差异", IgnoreCodepage),
        Run("文件末尾少个换行不算差异", IgnoreTrailingEol),
        Run("把换行当作空格", IgnoreLineBreaks),
        Line,
        Run("选项(O)...", Options),
    ]
}

fn view(three: bool) -> Vec<Row> {
    vec![
        Run("选择字体(F)...", SelectFont),
        Run("使用默认字体", DefaultFont),
        More("缩放(Z)", vec![
            Run("放大(I)", ZoomIn),
            Run("缩小(O)", ZoomOut),
            Line,
            Run("正常(N)", ZoomNormal),
        ]),
        More("语法高亮", vec![Run("启用语法高亮", Highlight), Line, Languages]),
        Line,
        More("差异上下文(D)", vec![
            Run("所有行(A)", Context(None)),
            Run("0 行(0)", Context(Some(0))),
            Run("1 行(1)", Context(Some(1))),
            Run("3 行(3)", Context(Some(3))),
            Run("5 行(5)", Context(Some(5))),
            Run("7 行(7)", Context(Some(7))),
            Run("9 行(9)", Context(Some(9))),
            Line,
            Run("在所有行和选过的行数之间切换(T)", ToggleContext),
            Run("反转，藏起不同的行(I)", InvertContext),
        ]),
        Line,
        Run("锁定窗格(L)", LockPanes),
        Run("显示空白字符(V)", ViewWhitespace),
        Run("显示换行符(O)", ViewEol),
        Run("显示行内差异(W)", ViewLineDifferences),
        Run("显示行号(N)", ViewLineNumbers),
        Run("显示页边距(M)", Margins),
        Run("显示顶部标尺(P)", Ruler),
        Run("自动换行(R)", Wrap),
        Line,
        More("交换窗格(A)", vec![
            Run("交换组1与组2", SwapPanes(L, if three { M } else { R })),
            Run("交换组2与组3", SwapPanes(M, R)),
            if three { Run("交换组1与组3", SwapPanes(L, R)) } else { Todo("交换组1与组3") },
        ]),
        Run("垂直拆分(E)", SplitVertically),
        Line,
        Run("标签栏(B)", TabBar),
        More("工具栏(T)", vec![
            Run("无(N)", Toolbar(ToolSize::Hidden)),
            Run("小(S)", Toolbar(ToolSize::Small)),
            Run("中(M)", Toolbar(ToolSize::Medium)),
            Run("大(B)", Toolbar(ToolSize::Big)),
            Run("特大(H)", Toolbar(ToolSize::Huge)),
        ]),
        Run("菜单栏(U)", MenuBar),
        Run("显示过滤器栏(Y)", FilterBar),
        Run("状态栏(S)", StatusBar),
        Run("对比窗格(P)", DiffPane),
        Run("定位窗格(C)", LocationPane),
        Run("合并结果窗格", ResultPane),
        Run("输出窗格", OutputPane),
        Line,
        Run("刷新", Refresh),
    ]
}

fn merge() -> Vec<Row> {
    vec![
        Run("下一处差异(N)", Next),
        Run("上一处差异(P)", Previous),
        Line,
        Run("下一处冲突(X)", NextConflict),
        Run("上一处冲突(V)", PreviousConflict),
        Line,
        Run("第一处差异(F)", First),
        Run("当前差异(C)", Current),
        Run("最后一处差异(L)", Last),
        Line,
        More("高级(D)", vec![
            Run("下一处左侧和中间不同", NextBetween(L, M)),
            Run("上一处左侧和中间不同", PreviousBetween(L, M)),
            Line,
            Run("下一处左侧和右侧不同", NextBetween(L, R)),
            Run("上一处左侧和右侧不同", PreviousBetween(L, R)),
            Line,
            Run("下一处中间和右侧不同", NextBetween(M, R)),
            Run("上一处中间和右侧不同", PreviousBetween(M, R)),
            Line,
            Run("下一处左侧独有", NextOnly(L)),
            Run("上一处左侧独有", PreviousOnly(L)),
            Line,
            Run("下一处中间独有", NextOnly(M)),
            Run("上一处中间独有", PreviousOnly(M)),
            Line,
            Run("下一处右侧独有", NextOnly(R)),
            Run("上一处右侧独有", PreviousOnly(R)),
            Line,
            More("从左侧复制到", vec![Run("中间", CopyBetween(L, M)), Run("右侧", CopyBetween(L, R))]),
            More("从中间复制到", vec![Run("左侧", CopyBetween(M, L)), Run("右侧", CopyBetween(M, R))]),
            More("从右侧复制到", vec![Run("左侧", CopyBetween(R, L)), Run("中间", CopyBetween(R, M))]),
            Line,
            More("从左侧复制选中的行到", vec![Run("中间", CopyLines(L, M)), Run("右侧", CopyLines(L, R))]),
            More("从中间复制选中的行到", vec![Run("左侧", CopyLines(M, L)), Run("右侧", CopyLines(M, R))]),
            More("从右侧复制选中的行到", vec![Run("左侧", CopyLines(R, L)), Run("中间", CopyLines(R, M))]),
        ]),
        Line,
        Run("复制到右侧(R)", CopyFrom(L)),
        Run("复制到左侧(E)", CopyFrom(R)),
        Line,
        Run("从左侧复制", CopyIntoActive(L)),
        Run("从右侧复制", CopyIntoActive(R)),
        Line,
        Run("复制到右侧，跳到下一处(O)", CopyAndAdvance(L)),
        Run("复制到左侧，跳到下一处(T)", CopyAndAdvance(R)),
        Line,
        Run("全部复制到右侧(A)", CopyAll(L)),
        Run("全部复制到左侧(Y)", CopyAll(R)),
        Line,
        Run("开始合并(I)", StartMerge),
        Run("结束合并", EndMerge),
        Run("自动合并(U)", AutoMerge),
        Line,
        Run("添加同步点(S)", ToggleSync),
        Run("去掉全部同步点(H)", ClearSync),
    ]
}

/// `files` 时比较的是文件，不是文件夹。
pub fn window(files: bool) -> Vec<Row> {
    let mut rows = vec![
        Run("关闭(O)", CloseTab),
        Run("全部关闭(S)", CloseAllTabs),
        Line,
        Run("切换窗格(P)", NextPane),
        Line,
    ];
    if files {
        rows.extend([Run("拆分(L)", SplitWindow), Line]);
    }
    rows.extend([
        Run("水平平铺(H)", Arrange(How::Horizontal)),
        Run("垂直平铺(V)", Arrange(How::Vertical)),
        Run("层叠(C)", Arrange(How::Cascade)),
    ]);
    rows
}

pub fn bar(app: App) -> Vec<Row> {
    if let Some(Doc::Folder(folder)) = app.doc() {
        return folder::menu_bar(folder.three);
    }
    let three = match app.doc() {
        Some(Doc::Text(store)) => store.three,
        Some(Doc::Image(i)) => i.files.three,
        Some(Doc::Binary(b)) => b.files.three,
        Some(Doc::Web(w)) => w.three,
        _ => false,
    };
    vec![
        More("文件(F)", file()),
        More("编辑(E)", edit()),
        More("视图(V)", view(three)),
        More("合并(M)", merge()),
        More("工具(T)", vec![
            Run("过滤器(F)...", LineRules),
            Run("生成补丁(G)...", GeneratePatch),
            Run("生成报告(R)...", GenerateReport),
            Run("生成压缩包(A)...", GenerateArchive),
        ]),
        More("插件(P)", plugin_rows(matches!(app.doc(), Some(Doc::Text(_))))),
        More("窗口(W)", window(true)),
        More("帮助(H)", help()),
    ]
}

/// 插件菜单。`text` 时还有这份对比用哪些、和改写文字的脚本。
pub fn plugin_rows(text: bool) -> Vec<Row> {
    use PluginKind::{Align, Prediff, Unpack};
    let own = |label, command| Run(label, Plugin(command));
    let mut rows = vec![
        own("插件设置(L)...", P::Settings),
        Line,
        own("对齐：自己指定", P::Automatic(Align, false)),
        own("对齐：按文件名自动", P::Automatic(Align, true)),
        Line,
        own("预比较：自己指定", P::Automatic(Prediff, false)),
        own("预比较：按文件名自动", P::Automatic(Prediff, true)),
        Line,
        own("解包：自己指定", P::Automatic(Unpack, false)),
        own("解包：按文件名自动", P::Automatic(Unpack, true)),
        Line,
    ];
    if text {
        rows.push(More("解包插件(U)", vec![Row::Plugins(Listed::Choose(Unpack))]));
    }
    rows.push(own("经解包插件编辑(E)...", P::OpenUnpacked));
    if text {
        rows.extend([
            Line,
            More("预比较插件(P)", vec![Row::Plugins(Listed::Choose(Prediff))]),
            own("指定预比较插件...", P::Ask(Prediff)),
            Line,
            More("对齐插件(A)", vec![Row::Plugins(Listed::Choose(Align))]),
            own("指定对齐插件...", P::Ask(Align)),
            Line,
            More("脚本(S)", vec![Row::Plugins(Listed::Scripts)]),
            own("用脚本改写(T)...", P::AskScript),
            More("复制时用的脚本(C)", vec![
                More("脚本", vec![Row::Plugins(Listed::CopyScripts)]),
                own("指定脚本...", P::AskCopyScript),
            ]),
        ]);
    }
    rows.extend([Line, own("重新读取插件(R)", P::Reload)]);
    rows
}

/// 展开以后的一行：运行时才知道的几种都已换成具体的项目。
pub enum Entry {
    /// 没有命令的不可选。
    Item(String, Option<Command>),
    Line,
    More(&'static str, Vec<Entry>),
}

pub fn entries(rows: Vec<Row>, app: App) -> Vec<Entry> {
    rows.into_iter()
        .flat_map(|row| match row {
            Line => vec![Entry::Line],
            Todo(label) => vec![Entry::Item(tr(label).to_owned(), None)],
            More(label, rows) => vec![Entry::More(tr(label), entries(rows, app))],
            Run(label, command) => vec![Entry::Item(tr(label).to_owned(), Some(command))],
            Recent => recent(app),
            RecentProjects => recent_projects(app),
            Row::Plugins(listed) => plugins::entries(listed, app),
            Languages => match app.doc() {
                Some(Doc::Text(store)) => entries(language_rows(store.active.get()), app),
                _ => Vec::new(),
            },
        })
        .collect()
}

fn recent_projects(app: App) -> Vec<Entry> {
    let all = app.shared.projects.get();
    if all.is_empty() {
        return vec![Entry::Item(tr("< 空 >").to_owned(), None)];
    }
    all.iter().enumerate().map(|(i, path)| Entry::Item(format!("{} {path}", i + 1), Some(Command::RecentProject(i)))).collect()
}

fn recent(app: App) -> Vec<Entry> {
    let pairs = app.shared.recent.get();
    if pairs.is_empty() {
        return vec![Entry::Item(tr("< 空 >").to_owned(), None)];
    }
    let item = |(i, paths): (usize, &Vec<String>)| {
        Entry::Item(format!("{} {}", i + 1, paths.join(" - ")), Some(Command::Recent(i)))
    };
    pairs.iter().enumerate().map(item).collect()
}

/// 系统画的菜单：macOS 的菜单栏，和各处的右键、下拉菜单。
pub fn items(rows: Vec<Row>, app: App) -> Vec<MenuItem> {
    native(entries(rows, app), app)
}

fn native(entries: Vec<Entry>, app: App) -> Vec<MenuItem> {
    let item = |entry| match entry {
        Entry::Line => MenuItem::separator(),
        Entry::More(label, rows) => MenuItem::submenu(label, native(rows, app)),
        Entry::Item(label, None) => MenuItem::new(label).disabled(true),
        Entry::Item(label, Some(command)) => {
            // 带上标准角色，NSH 才不会另外插系统的“编辑”菜单和 Quit。
            let item = match command {
                Copy => MenuItem::role(MenuRole::Copy).label(label),
                SelectAll => MenuItem::role(MenuRole::SelectAll).label(label),
                Exit => MenuItem::role(MenuRole::Quit).label(label),
                _ => MenuItem::new(label),
            };
            let mut item = item.disabled(!command.enabled(app)).on_select(move || command.run(app));
            // macOS 的菜单快捷键在对话框里也管用，单独的回车和删除键会抢走对话框的。
            let bare = |k: &String| cfg!(target_os = "macos") && matches!(k.as_str(), "enter" | "delete");
            if let Some(keys) = command.shortcut(app).filter(|k| !bare(k)) {
                item = item.shortcut(keys.as_str());
            }
            match command.checked(app) {
                Some(on) => item.checked(on),
                None => item,
            }
        }
    };
    entries.into_iter().map(item).collect()
}

/// 名字和 NSH 编辑器认得的语言。
const LANGUAGES: &[(&str, &str)] = &[
    ("纯文本", "text"),
    ("Bash", "bash"),
    ("C", "c"),
    ("C#", "csharp"),
    ("C++", "cpp"),
    ("CSS", "css"),
    ("Go", "go"),
    ("HTML", "html"),
    ("Java", "java"),
    ("JavaScript", "js"),
    ("JSON", "json"),
    ("Kotlin", "kt"),
    ("Lua", "lua"),
    ("Markdown", "md"),
    ("Objective-C", "objc"),
    ("PHP", "php"),
    ("PowerShell", "ps1"),
    ("Python", "py"),
    ("Ruby", "rb"),
    ("Rust", "rs"),
    ("SQL", "sql"),
    ("Swift", "swift"),
    ("TOML", "toml"),
    ("TypeScript", "ts"),
    ("XML", "xml"),
    ("YAML", "yaml"),
];

/// 扩展名对应的语言。
pub fn language_of(extension: &str) -> Option<&'static str> {
    LANGUAGES.iter().find(|l| l.1.eq_ignore_ascii_case(extension)).map(|l| l.1)
}

/// 选择一栏的语言。
pub fn languages(store: Store, side: Side) -> Vec<MenuItem> {
    items(language_rows(side), store.app)
}

fn language_rows(side: Side) -> Vec<Row> {
    let automatic = [(tr("按文件名判断"), None)];
    let all = automatic.into_iter().chain(LANGUAGES.iter().map(|(label, name)| (*label, Some(*name))));
    all.map(|(label, name)| Run(label, Language(side, name))).collect()
}

pub fn line_endings(store: Store) -> Vec<MenuItem> {
    items(eols(), store.app)
}

fn eols() -> Vec<Row> {
    vec![
        Run("Windows (CRLF)", ConvertEol(Eol::CrLf)),
        Run("Unix (LF)", ConvertEol(Eol::Lf)),
        Run("Mac (CR)", ConvertEol(Eol::Cr)),
    ]
}

/// 文本栏的右键菜单。
pub fn context(store: Store, side: Side) -> Vec<MenuItem> {
    let to = |s: Side| match s {
        Side::Left => tr("复制到左侧(L)"),
        Side::Middle => tr("复制到中间"),
        Side::Right => tr("复制到右侧(R)"),
    };
    let from = |s: Side| match s {
        Side::Left => tr("从左侧复制"),
        Side::Middle => tr("从中间复制"),
        Side::Right => tr("从右侧复制"),
    };
    let others = || store.sides().iter().copied().filter(move |s| *s != side);
    let mut rows: Vec<Row> = others().map(|s| Run(to(s), CopyBetween(side, s))).collect();
    rows.extend(others().map(|s| Run(from(s), CopyBetween(s, side))));
    let lines = |from: Side, to: Side| {
        let title = match (from, to) {
            (_, to) if to == side => match from {
                Side::Left => tr("从左侧复制选中的行"),
                Side::Middle => tr("从中间复制选中的行"),
                Side::Right => tr("从右侧复制选中的行"),
            },
            (_, Side::Left) => tr("把选中的行复制到左侧"),
            (_, Side::Middle) => tr("把选中的行复制到中间"),
            (_, Side::Right) => tr("把选中的行复制到右侧"),
        };
        Run(title, CopyLines(from, to))
    };
    rows.push(Line);
    rows.extend(others().map(|s| lines(side, s)));
    rows.extend(others().map(|s| lines(s, side)));
    rows.extend([
        Line,
        Run("选取下一段行内差异(D)", SelectLineDifference),
        More("加到过滤器", vec![
            Run("只看有选中文字的行", AddToDisplayFilter),
            Run("不管有选中文字的行", AddToLineFilters),
            Run("不管这种改动", AddToReplacements),
        ]),
        Line,
        Run("撤销(U)", Undo),
        Run("重复(R)", Redo),
        Line,
        Run("剪切(T)", Cut),
        Run("复制(C)", Copy),
        Run("粘贴(P)", Paste),
        Line,
        Run("复制这处差异的左侧内容", CopyDifferenceText(L)),
    ]);
    if store.three {
        rows.push(Run("复制这处差异的中间内容", CopyDifferenceText(M)));
    }
    rows.extend([
        Run("复制这处差异的右侧内容", CopyDifferenceText(R)),
        Line,
        Run("转到(G)...", GoTo),
        Run("转到定义(D)", GoToDefinition),
    ]);
    if store.three {
        rows.push(Run("转到左侧和中间之间移动的行", GoToMoved(false)));
        rows.push(Run("转到中间和右侧之间移动的行", GoToMoved(true)));
    } else {
        rows.push(Run("转到移动后的行", GoToMoved(false)));
    }
    rows.extend([
        Line,
        More("打开(O)", vec![
            Run("用默认程序打开(A)", OpenOutside { folder: false }),
            Run("用外部编辑器打开(E)", OpenInEditor),
            Run("用其他程序打开(W)...", OpenWith),
            Run("在文件管理器中显示(F)...", OpenOutside { folder: true }),
        ]),
    ]);
    items(rows, store.app)
}

pub fn help() -> Vec<Row> {
    let mut languages = vec![Run("跟随系统(S)", Interface(None)), Line];
    languages.extend(Lang::ALL.map(|l| Run(l.name(), Interface(Some(l)))));
    vec![
        Run("nmerge 帮助(W)", Website("#readme")),
        Line,
        Run("更新记录(R)", Website("/commits/main")),
        More("界面语言(T)", languages),
        Line,
        Run("配置(C)", ShowConfiguration),
        Line,
        Run("关于 nmerge(A)...", About),
    ]
}

/// 定位窗格的右键菜单，点在对齐后的第 `row` 行。
pub fn location_context(store: Store, row: u32) -> Vec<MenuItem> {
    let rows = vec![
        Run("转到差异处(G)", GoToNearest(row)),
        Run("转到(O)...", GoTo),
        Run("转到定义(D)", GoToDefinition),
        Line,
        Run("点击时移动光标(M)", LocationMovesCaret),
        Line,
        Run("不显示移动的行块(N)", ShowMoved(false)),
        Run("显示移动的行块(A)", ShowMoved(true)),
    ];
    items(rows, store.app)
}

/// macOS 的菜单栏由系统画。
pub fn install(app: App) {
    if os() == Os::MacOs {
        effect(move || {
            let menus = bar(app).into_iter().filter_map(|row| {
                let More(title, rows) = row else { return None };
                let mut inside = items(rows, app);
                // “窗口”菜单里有这几项，NSH 才不会在最后再加一个“窗口”菜单。
                if title == "窗口(W)" {
                    inside.push(MenuItem::separator());
                    inside.extend([MenuRole::Minimize, MenuRole::Zoom, MenuRole::ToggleFullScreen, MenuRole::Close].map(MenuItem::role));
                }
                Some(MenuItem::submenu(tr(title), inside))
            });
            set_application_menu(menus.collect::<Vec<_>>());
        });
    }
}

/// 合并结果的右键菜单。
pub fn result_context(store: Store) -> Vec<MenuItem> {
    let sides = || store.sides().iter().copied();
    let mut rows: Vec<Row> = sides().map(|s| Run(choose_label(s, false), Choose(s))).collect();
    rows.extend(sides().map(|s| Run(choose_label(s, true), ChooseAll(s))));
    rows.extend([
        Run("自动合并(U)", AutoMerge),
        Line,
        Run("撤销(U)", Undo),
        Run("重作(R)", Redo),
        Line,
        Run("剪切(T)", Cut),
        Run("复制(C)", Copy),
        Run("粘贴(P)", Paste),
        Run("全选(A)", SelectAll),
        Line,
        Run("结束合并", EndMerge),
    ]);
    items(rows, store.app)
}

/// 合并结果保存时用哪种换行符。
pub fn result_eols(store: Store) -> Vec<MenuItem> {
    let rows = vec![
        Run("各行原来的换行符", ResultEol(None)),
        Line,
        Run("Windows (CRLF)", ResultEol(Some(Eol::CrLf))),
        Run("Unix (LF)", ResultEol(Some(Eol::Lf))),
        Run("Mac (CR)", ResultEol(Some(Eol::Cr))),
    ];
    items(rows, store.app)
}

/// 表格列标题的右键菜单。
pub fn column_context(store: Store, side: Side, column: u32) -> Vec<MenuItem> {
    let rows = vec![
        Run("第一行当作标题", TableHeaders),
        Run("各列恢复自动宽度", FitColumns),
        Line,
        More("不比较这一列", vec![
            Run("各栏都不比较", IgnoreColumn { side, column, only: false }),
            Run("只有这一栏不比较（别的文件没有这一列）", IgnoreColumn { side, column, only: true }),
            Line,
            Run("全部恢复", IgnoreNoColumns),
        ]),
        More("对齐时不看这一列", vec![
            Run("各栏都不看", UnalignColumn { side, column, only: false }),
            Run("只有这一栏不看（别的文件没有这一列）", UnalignColumn { side, column, only: true }),
            Line,
            Run("全部恢复", AlignAllColumns),
        ]),
        Line,
        More("按这一列筛选", vec![
            Run("文字...", FilterColumn { column, by: ColumnKind::Text }),
            Run("数字...", FilterColumn { column, by: ColumnKind::Number }),
            Run("日期...", FilterColumn { column, by: ColumnKind::Date }),
        ]),
    ];
    items(rows, store.app)
}

/// 工具栏按钮的下拉菜单。
pub fn dropdown(of: Command, app: App) -> Vec<MenuItem> {
    let rows = match of {
        New => {
            let mut rows = vec![Run("文本(T)", New), Run("表格(A)", NewTable(false)), Run("二进制(B)", NewBinary(false)), Run("图像(I)", NewImage(false))];
            rows.extend([Run("网页(W)", NewWeb(false)), Run("文件夹(F)", NewFolder(false))]);
            rows
        }
        Open => vec![
            Run("打开(O)...", Open),
            Run("打开左侧文件...", OpenSide(L)),
            Run("打开中间文件...", OpenSide(M)),
            Run("打开右侧文件...", OpenSide(R)),
            Line,
            More("最近的文件或文件夹(I)", vec![Recent]),
        ],
        Save => vec![
            Run("保存左侧(L)", SaveSide(L)),
            Run("保存中间(M)", SaveSide(M)),
            Run("保存右侧(R)", SaveSide(R)),
            Line,
            Run("左侧另存为(L)...", SaveAs(L)),
            Run("中间另存为(M)...", SaveAs(M)),
            Run("右侧另存为(R)...", SaveAs(R)),
            Line,
            Run("保存合并结果(S)", SaveResult),
            Run("另存合并结果(A)...", SaveResultAs),
        ],
        _ if matches!(app.doc(), Some(Doc::Folder(_))) => vec![Run("选项(O)...", Options)],
        _ => compare_options(),
    };
    items(rows, app)
}
