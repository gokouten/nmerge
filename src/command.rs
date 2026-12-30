//! 命令：菜单、工具栏和快捷键共用的一份定义。

use std::path::PathBuf;

use nmerge_core::{Eol, Hunk, Odd, Side, Whitespace, is_archive, lang::Lang};
use nsh_base::editor::EditorCommand;
use nsh_core::{
    element::{desktop::{on_quit_request, quit}, os},
    keymap::When,
    platform::Os,
    prelude::*,
};

use crate::{
    binary::HexCommand,
    web::WebCommand,
    frames::Arrange,
    app::{App, Doc, Kind},
    dialogs,
    folder::FolderCommand,
    image::ImageCommand,
    plugins::PluginCommand,
    store::{Esc, Store, ViewOptions, conflict},
    ui::{theme, tool_button::ToolSize},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Command {
    New,
    New3,
    Open,
    /// 打开带冲突标记的文件。
    OpenConflict,
    OpenProject,
    SaveProject,
    OpenSide(Side),
    Save,
    SaveSide(Side),
    SaveAs(Side),
    ReadOnly(Side),
    ConvertEol(Eol),
    Reload,
    Exit,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    SelectLineDifference,
    SelectPreviousLineDifference,
    ZoomIn,
    ZoomOut,
    ZoomNormal,
    ViewWhitespace,
    ViewLineDifferences,
    ViewLineNumbers,
    ViewEol,
    /// 只显示差异和前后几行；`None` 显示全部。
    Context(Option<u32>),
    /// 反过来，藏起不同的行。
    InvertContext,
    /// 在全部显示和上次选的行数之间来回换。
    ToggleContext,
    /// 按表格的一列过滤。
    FilterColumn { column: u32, by: ColumnKind },
    FilterBar,
    Ruler,
    Wrap,
    /// 交换两栏。
    SwapPanes(Side, Side),
    Toolbar(ToolSize),
    StatusBar,
    DiffPane,
    LocationPane,
    Refresh,
    Next,
    Previous,
    First,
    Current,
    Last,
    NextOnly(Side),
    PreviousOnly(Side),
    /// 下一处这两栏互不相同的差异，三路对比才有。
    NextBetween(Side, Side),
    PreviousBetween(Side, Side),
    NextConflict,
    PreviousConflict,
    AutoMerge,
    StartMerge,
    EndMerge,
    /// 合并时选取或取消一侧。
    Choose(Side),
    /// 没解决的冲突都取一侧。
    ChooseAll(Side),
    ResultPane,
    SaveResult,
    SaveResultAs,
    /// 合并结果的换行符；`None` 是每行保持原样。
    ResultEol(Option<Eol>),
    /// 向右或向左复制：从 `Side` 往对面，三路时见 [`Store::route`]。
    CopyFrom(Side),
    /// 从活动窗格左边或右边的一栏复制过来。
    CopyIntoActive(Side),
    /// 只复制选中的整行，从哪一栏到哪一栏。
    CopyLines(Side, Side),
    /// 行过滤器和置换过滤器。
    LineRules,
    AddToDisplayFilter,
    AddToLineFilters,
    AddToReplacements,
    /// 从一栏复制到另一栏。
    CopyBetween(Side, Side),
    CopyAndAdvance(Side),
    CopyAll(Side),
    NextPane,
    CompareWhitespace(Whitespace),
    IgnoreCase,
    IgnoreBlankLines,
    IgnoreNumbers,
    IgnoreComments,
    IgnoreEol,
    IgnoreCodepage,
    IgnoreTrailingEol,
    IgnoreLineBreaks,
    Find,
    FindAgain(bool),
    Replace,
    Markers,
    GoTo,
    GoToDefinition,
    /// 光标所在的行移到了旁边哪一行。`true` 是中间和右侧之间，否则是左侧和旁边那栏之间。
    GoToMoved(bool),
    /// 对齐后这一行上的差异；没有就是最近的一处。
    GoToNearest(u32),
    LocationMovesCaret,
    ShowMoved(bool),
    ToggleBookmark,
    NextBookmark,
    PreviousBookmark,
    ClearBookmarks,
    ToggleSync,
    ClearSync,
    /// 按普通文本或按表格重新比较。
    AsText,
    AsTable,
    /// 关掉现在的比较，按图像或二进制打开同样的文件。
    AsImage,
    AsBinary,
    AsWeb,
    /// 把正在比较的压缩包解开来比较。
    AsArchive,
    /// 把正在比较的文件打成压缩包。
    GenerateArchive,
    /// 新的空表格；`true` 是三栏。
    NewTable(bool),
    NewImage(bool),
    NewBinary(bool),
    NewWeb(bool),
    NewFolder(bool),
    Plugin(PluginCommand),
    TableHeaders,
    FitColumns,
    IgnoreColumn { side: Side, column: u32, only: bool },
    IgnoreNoColumns,
    /// 对齐时不看表格的一列，同上。
    UnalignColumn { side: Side, column: u32, only: bool },
    AlignAllColumns,
    CopyWithLineNumbers,
    CopyDifferenceText(Side),
    Options,
    Encoding,
    /// 打开最近的第几对文件。
    Recent(usize),
    RecentProject(usize),
    /// 忘掉最近的文件和项目。
    ForgetRecent,
    Highlight,
    /// 指定一栏的语言；`None` 按文件名判断。
    Language(Side, Option<&'static str>),
    LockPanes,
    /// 各栏左右排，否则上下排。
    SplitVertically,
    Margins,
    SelectFont,
    DefaultFont,
    OpenOutside { folder: bool },
    OpenInEditor,
    OpenWith,
    /// 对比剪贴板里的内容。
    OpenClipboard,
    GeneratePatch,
    GenerateReport,
    Print,
    PageSetup,
    PrintPreview,
    MergeMode,
    /// 用浏览器打开项目里的一页。
    Website(&'static str),
    /// 界面语言；`None` 跟随系统。
    Interface(Option<Lang>),
    /// 把版本、系统和设置写进新的一页，报告问题时用。
    ShowConfiguration,
    About,
    /// 从文件夹里打开的文件：换看文件夹里的另一个文件。
    ToFile(ToFile),
    CloseTab,
    CloseAllTabs,
    /// 平铺或层叠。
    Arrange(Arrange),
    /// 文本对比拆成上下两排。
    SplitWindow,
    /// 后一个标签，或前一个。
    SwitchTab(bool),
    TabBar,
    MenuBar,
    OutputPane,
    /// 只有图像比较才有的命令。
    Image(ImageCommand),
    /// 二进制比较里成段修改字节。
    Hex(HexCommand),
    Web(WebCommand),
    /// 只有文件夹对比才有的命令。
    Folder(FolderCommand),
}

/// 表格的一格当成什么来看。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ColumnKind {
    Text,
    Number,
    Date,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ToFile {
    First,
    Previous,
    Next,
    Last,
}

use Command::*;

/// 哪种标签都有的快捷键。
const SHARED: &[(&str, Command)] = &[
    ("mod+n", New),
    ("mod+o", Open),
    ("mod+j", OpenProject),
    ("mod+,", Options),
    ("mod+w", CloseTab),
    ("ctrl+tab", SwitchTab(true)),
    ("ctrl+shift+tab", SwitchTab(false)),
    ("mod+pagedown", SwitchTab(true)),
    ("mod+pageup", SwitchTab(false)),
    // 菜单栏藏起来以后靠它找回来。
    ("f10", MenuBar),
];

/// 文件夹对比的快捷键。
const IN_FOLDER: &[(&str, Command)] = &[
    ("f5", Refresh),
    ("mod+f5", Folder(FolderCommand::RefreshSelected)),
    ("mod+shift+l", Folder(FolderCommand::FilterBar)),
    ("alt+down", Next),
    ("alt+up", Previous),
    ("f8", Next),
    ("f7", Previous),
    ("alt+home", First),
    ("alt+enter", Current),
    ("alt+end", Last),
    ("alt+right", CopyFrom(Side::Left)),
    ("alt+left", CopyFrom(Side::Right)),
];

/// 键盘在列表里时才有的快捷键；在改名的输入框里要留给输入框。
const IN_LIST: &[(&str, Command)] = &[
    ("mod+a", SelectAll),
    ("enter", Folder(FolderCommand::Open)),
    ("delete", Folder(FolderCommand::DeleteAll)),
    ("f2", Folder(FolderCommand::Rename)),
    ("backspace", Folder(FolderCommand::Up)),
    ("left", Folder(FolderCommand::Fold(false))),
    ("right", Folder(FolderCommand::Fold(true))),
    ("shift+down", Folder(FolderCommand::Extend(1))),
    ("shift+up", Folder(FolderCommand::Extend(-1))),
];

/// 文本对比的快捷键。都与 WinMerge 相同，macOS 上见 [`crate::keys`]。
const IN_TEXT: &[(&str, Command)] = &[
    ("mod+s", Save),
    ("mod+shift+l", FilterBar),
    ("mod+d", ToggleContext),
    ("mod+f5", Reload),
    ("f5", Refresh),
    ("mod+z", Undo),
    ("mod+y", Redo),
    ("mod+x", Cut),
    ("mod+c", Copy),
    ("mod+v", Paste),
    ("mod+a", SelectAll),
    ("f4", SelectLineDifference),
    ("shift+f4", SelectPreviousLineDifference),
    ("mod+plus", ZoomIn),
    ("mod+minus", ZoomOut),
    ("mod+0", ZoomNormal),
    ("alt+down", Next),
    ("alt+up", Previous),
    ("f8", Next),
    ("f7", Previous),
    ("alt+home", First),
    ("alt+enter", Current),
    ("alt+end", Last),
    ("alt+shift+down", NextConflict),
    ("shift+f8", NextConflict),
    ("alt+shift+up", PreviousConflict),
    ("shift+f7", PreviousConflict),
    ("ctrl+alt+m", AutoMerge),
    ("mod+shift+1", Choose(Side::Left)),
    // 两路时第二栏就是右侧，与 `CopyDifferenceText` 一样。
    ("mod+shift+2", Choose(Side::Middle)),
    ("mod+shift+3", Choose(Side::Right)),
    ("alt+1", NextBetween(Side::Left, Side::Middle)),
    ("alt+shift+1", PreviousBetween(Side::Left, Side::Middle)),
    ("alt+2", NextBetween(Side::Left, Side::Right)),
    ("alt+shift+2", PreviousBetween(Side::Left, Side::Right)),
    ("alt+3", NextBetween(Side::Middle, Side::Right)),
    ("alt+shift+3", PreviousBetween(Side::Middle, Side::Right)),
    ("alt+8", NextOnly(Side::Middle)),
    ("alt+shift+8", PreviousOnly(Side::Middle)),
    ("alt+7", NextOnly(Side::Left)),
    ("alt+shift+7", PreviousOnly(Side::Left)),
    ("alt+9", NextOnly(Side::Right)),
    ("alt+shift+9", PreviousOnly(Side::Right)),
    ("alt+right", CopyFrom(Side::Left)),
    ("alt+left", CopyFrom(Side::Right)),
    ("alt+shift+right", CopyIntoActive(Side::Left)),
    ("alt+shift+left", CopyIntoActive(Side::Right)),
    ("ctrl+alt+right", CopyAndAdvance(Side::Left)),
    ("ctrl+alt+left", CopyAndAdvance(Side::Right)),
    ("f6", NextPane),
    ("mod+f", Find),
    ("f3", FindAgain(true)),
    ("shift+f3", FindAgain(false)),
    ("mod+h", Replace),
    ("mod+g", GoTo),
    ("f12", GoToDefinition),
    ("mod+shift+g", GoToMoved(false)),
    ("ctrl+alt+g", GoToMoved(true)),
    ("mod+shift+m", Markers),
    ("mod+p", Print),
    ("mod+f2", ToggleBookmark),
    ("alt+s", ToggleSync),
    ("f2", NextBookmark),
    ("shift+f2", PreviousBookmark),
    ("mod+shift+f2", ClearBookmarks),
    ("mod+shift+c", CopyWithLineNumbers),
    ("mod+1", CopyDifferenceText(Side::Left)),
    // 两路时第二栏就是右侧，见 `CopyDifferenceText` 的执行。
    ("mod+2", CopyDifferenceText(Side::Middle)),
    ("mod+3", CopyDifferenceText(Side::Right)),
    ("mod+shift+z", Redo),
    ("f9", MergeMode),
    ("mod+f7", ToFile(self::ToFile::Previous)),
    ("mod+f8", ToFile(self::ToFile::Next)),
];

impl Command {
    /// 菜单里显示的快捷键：第一个。
    pub fn shortcut(self, app: App) -> Option<String> {
        let own: &[&[(&'static str, Command)]] = match app.doc() {
            Some(Doc::Text(_) | Doc::Image(_) | Doc::Binary(_) | Doc::Web(_)) => &[IN_TEXT],
            Some(Doc::Folder(_)) => &[IN_FOLDER, IN_LIST],
            None => &[],
        };
        own.iter().copied().chain([SHARED]).flatten().find(|(_, c)| *c == self).and_then(|(k, _)| app.shared.keys.with(|s| s.in_menu(k, os()))).map(|k| k.to_string())
    }

    pub fn enabled(self, app: App) -> bool {
        // 菜单也会替带快捷键的项目接键盘，消息框开着时要一起停下。
        if app.asking.get() > 0 {
            return false;
        }
        match self {
            Plugin(command) => command.enabled(app),
            ForgetRecent => app.shared.recent.with(|r| !r.is_empty()) || app.shared.projects.with(|p| !p.is_empty()),
            New | New3 | NewTable(_) | NewImage(_) | NewBinary(_) | NewWeb(_) | NewFolder(_) | Open | OpenConflict | OpenProject | OpenClipboard | GeneratePatch | Exit | Options | Recent(_) | RecentProject(_) | SelectFont | DefaultFont | Website(_) | Interface(_) | ShowConfiguration | About | Toolbar(_) | StatusBar | TabBar | OutputPane => true,
            // macOS 的菜单栏归系统管。
            MenuBar => os() != Os::MacOs,
            CloseTab | CloseAllTabs | Arrange(_) => app.doc().is_some(),
            SplitVertically => app.doc().is_some_and(|d| !matches!(d, Doc::Folder(_))),
            SaveProject => app.doc().is_some_and(|d| d.files().iter().all(|(path, _)| path.is_some())),
            SwitchTab(_) => app.tabs.with(|t| t.len() > 1),
            // 没有存过盘的内容换不了。
            AsText | AsImage | AsBinary | AsWeb if self.kind() != app.doc().map(|d| kind(&d)) => app.doc().is_some_and(|d| {
                // 网上的网页没有文件，要从“比较”菜单里换。
                let some = |path: &Option<PathBuf>| path.as_ref().is_some_and(|p| !matches!(d, Doc::Web(_)) || p.is_file());
                !matches!(d, Doc::Folder(_)) && d.files().iter().any(|(path, _)| some(path))
            }),
            AsArchive => app.doc().is_some_and(|d| {
                !matches!(d, Doc::Folder(_)) && d.files().iter().all(|(path, _)| path.as_ref().is_some_and(|p| is_archive(p)))
            }),
            GenerateArchive => app.doc().is_some_and(|d| d.files().iter().any(|(path, _)| path.is_some())),
            _ => match app.doc() {
                Some(Doc::Text(store)) => !matches!(self, Folder(_) | Image(_) | Hex(_) | Web(_) | AsImage | AsBinary | AsWeb) && self.enabled_in_text(&store),
                Some(Doc::Folder(folder)) => folder.enabled(self),
                Some(Doc::Image(images)) => images.enabled(self),
                Some(Doc::Binary(binaries)) => binaries.enabled(self),
                Some(Doc::Web(pages)) => pages.enabled(self),
                None => false,
            },
        }
    }

    /// 可勾选的命令现在是否勾选。
    pub fn checked(self, app: App) -> Option<bool> {
        let shown = |f: fn(&ViewOptions) -> bool| Some(app.shared.view.with(f));
        match self {
            Toolbar(size) => Some(app.shared.view.with(|v| v.toolbar == size)),
            StatusBar => shown(|v| v.status_bar),
            TabBar => shown(|v| v.tab_bar),
            MenuBar => shown(|v| v.menu_bar),
            OutputPane => shown(|v| v.output_pane),
            Interface(language) => Some(app.shared.general.with(|g| g.language == language)),
            SplitVertically => shown(|v| !v.stacked),
            Plugin(command) => command.checked(app),
            _ => match app.doc() {
                Some(Doc::Text(store)) => self.checked_in_text(&store),
                Some(Doc::Folder(folder)) => folder.checked(self),
                Some(Doc::Image(images)) => images.checked(self),
                Some(Doc::Binary(binaries)) => binaries.checked(self),
                Some(Doc::Web(pages)) => pages.checked(self),
                None => None,
            },
        }
    }

    pub fn run(self, app: App) {
        if !untracked(|| self.enabled(app)) {
            return;
        }
        // macOS 的菜单在窗口关掉后还能用。
        if self != Exit {
            app.shown.set(true);
        }
        let view = |f: &dyn Fn(&mut ViewOptions)| app.shared.view.update(|v| f(v));
        match self {
            New => {
                app.new_text();
            }
            New3 => {
                app.new_three();
            }
            NewTable(three) => app.new_table(three),
            NewImage(three) => drop(app.new_image(three)),
            NewBinary(three) => app.new_binary(three),
            NewWeb(three) => app.new_web(three),
            NewFolder(three) => app.new_folder(three),
            Plugin(command) => command.run(app),
            AsText | AsImage | AsBinary | AsWeb if self.kind() != untracked(|| app.doc()).map(|d| kind(&d)) => {
                if let Some(kind) = self.kind() {
                    app.show_as(kind);
                }
            }
            AsArchive => app.open_as_archive(),
            GenerateArchive => app.generate_archive(),
            OpenConflict => app.open_conflict(),
            OpenProject => app.open_project(),
            SaveProject => app.save_project(),
            Open => dialogs::open(app),
            OpenClipboard => app.open_clipboard(),
            GeneratePatch => dialogs::patch(app),
            Exit => app.leave(quit),
            Options => dialogs::options(app),
            Recent(i) => app.open_recent(i),
            RecentProject(i) => app.open_recent_project(i),
            ForgetRecent => app.forget_recent(),
            SelectFont => dialogs::font(app.shared),
            DefaultFont => {
                app.shared.font.set(theme::FONT.into());
                view(&|v| v.base_size = theme::FONT_SIZE);
            }
            Website(page) => app.visit(page),
            Interface(language) => app.shared.general.update(|g| g.language = language),
            ShowConfiguration => app.show_configuration(),
            About => dialogs::about(),
            Toolbar(size) => view(&|v| v.toolbar = size),
            StatusBar => view(&|v| v.status_bar = !v.status_bar),
            TabBar => view(&|v| v.tab_bar = !v.tab_bar),
            MenuBar => view(&|v| v.menu_bar = !v.menu_bar),
            OutputPane => view(&|v| v.output_pane = !v.output_pane),
            SplitVertically => view(&|v| v.stacked = !v.stacked),
            CloseTab => app.close(app.active.get_untracked()),
            CloseAllTabs => app.close_all(),
            Arrange(how) => app.arrange(how),
            SwitchTab(forward) => app.cycle(forward),
            _ => match untracked(|| app.doc()) {
                Some(Doc::Text(store)) => self.run_in_text(store),
                Some(Doc::Folder(folder)) => folder.run(self),
                Some(Doc::Image(images)) => images.run(self),
                Some(Doc::Binary(binaries)) => binaries.run(self),
                Some(Doc::Web(pages)) => pages.run(self),
                None => {}
            },
        }
    }

    /// 换成哪种方式比较。
    fn kind(self) -> Option<Kind> {
        match self {
            AsText => Some(Kind::Text),
            AsImage => Some(Kind::Image),
            AsBinary => Some(Kind::Binary),
            AsWeb => Some(Kind::Web),
            _ => None,
        }
    }

    fn enabled_in_text(self, store: &Store) -> bool {
        let modified = |s: Side| store.pane(s).modified.get();
        let merging = store.session.get().is_some();
        match self {
            StartMerge => !merging && store.significant() > 0,
            EndMerge | Choose(_) | ChooseAll(_) | ResultPane | SaveResult | SaveResultAs | ResultEol(_) | Undo | Redo if merging => true,
            EndMerge | Choose(_) | ChooseAll(_) | ResultPane | SaveResult | SaveResultAs | ResultEol(_) => false,
            // 合并时几份原文不能动。
            SaveSide(_) | ReadOnly(_) | SwapPanes(..) | ConvertEol(_) | Encoding | ToggleSync | ClearSync | AsText | AsTable | IgnoreColumn { .. } | IgnoreNoColumns | UnalignColumn { .. } | AlignAllColumns if merging => false,
            Save if merging => true,
            ClearSync => store.sync.with(|s| !s.is_empty()),
            AsText => store.is_table(),
            AsTable => !store.is_table(),
            IgnoreNoColumns => store.grid.with(|g| g.as_ref().is_some_and(|g| g.columns.ignored.iter().any(|i| !i.is_empty()))),
            AlignAllColumns => store.grid.with(|g| g.as_ref().is_some_and(|g| g.columns.unaligned.iter().any(|i| !i.is_empty()))),
            AutoMerge if merging => store.three,
            Cut | Paste if merging && store.session.with(|s| s.is_some_and(|s| s.focused.get())) => true,
            // 两路对比没有中间一栏，但 Ctrl+2 在两路时指右侧。
            OpenSide(Side::Middle) | SaveSide(Side::Middle) | SaveAs(Side::Middle) | ReadOnly(Side::Middle)
            | NextOnly(Side::Middle) | PreviousOnly(Side::Middle) | NextBetween(..) | PreviousBetween(..)
            | SwapPanes(Side::Middle, _) | SwapPanes(_, Side::Middle)
                if !store.three => false,
            GoToMoved(later) => store.moved_from_caret(later).is_some(),
            NextConflict | PreviousConflict => store.compared.with(|c| (store.three || merging) && c.comparison.hunks.iter().any(conflict)),
            AutoMerge => {
                let apart = store.view.with(|v| v.merge_apart);
                store.three && store.significant() > 0 && (apart || !store.pane(Side::Middle).read_only.get())
            }
            Save => store.sides().iter().copied().any(modified),
            SaveSide(s) => modified(s),
            CopyDifferenceText(_) | AddToReplacements => store.significant() > 0,
            OpenOutside { .. } => store.pane(store.active.get()).document.with(|d| d.path.is_some()),
            OpenInEditor | OpenWith => store.pane(store.active.get()).document.with(|d| d.path.is_some()),
            Reload => store.sides().iter().any(|s| store.pane(*s).document.with(|d| d.path.is_some())),
            Undo => store.history.can_undo(),
            Redo => store.history.can_redo(),
            Cut | Paste => !store.pane(store.active.get()).read_only.get(),
            Next | Previous | First | Current | Last | SelectLineDifference | SelectPreviousLineDifference
            | NextOnly(_) | PreviousOnly(_) | NextBetween(..) | PreviousBetween(..) | GoToNearest(_) => store.significant() > 0,
            CopyFrom(s) | CopyAndAdvance(s) | CopyAll(s) => store.can_copy_to(store.route(s.other()).1),
            CopyBetween(from, to) | CopyLines(from, to) => {
                (store.three || from != Side::Middle && to != Side::Middle) && store.can_copy_to(to)
            }
            ToFile(_) => store.origin.with(|o| o.is_some()),
            CopyIntoActive(s) => {
                let active = store.active.get();
                store.beside(active, s == Side::Right).is_some() && store.can_copy_to(active)
            }
            _ => true,
        }
    }

    fn checked_in_text(self, store: &Store) -> Option<bool> {
        let view = |f: fn(&ViewOptions) -> bool| Some(store.view.with(f));
        let options = store.options.get();
        match self {
            ReadOnly(s) => Some(store.pane(s).read_only.get()),
            SplitWindow => Some(store.split.get()),
            ViewWhitespace => view(|v| v.whitespace),
            ViewLineNumbers => view(|v| v.line_numbers),
            ViewEol => view(|v| v.eol_marks),
            Context(lines) => Some(store.view.with(|v| v.context == lines)),
            InvertContext => Some(store.view.with(|v| v.invert)),
            FilterBar => Some(store.view.with(|v| v.filter_bar)),
            Ruler => view(|v| v.ruler),
            Wrap => view(|v| v.wrap),
            ViewLineDifferences => Some(options.inline),
            DiffPane => view(|v| v.diff_pane),
            TableHeaders => Some(store.grid.with(|g| g.as_ref().is_some_and(|g| g.headers))),
            IgnoreColumn { side, column, only: false } => {
                Some(store.grid.with(|g| g.as_ref().is_some_and(|g| g.columns.ignored[side.index()].contains(&column))))
            }
            UnalignColumn { side, column, only: false } => {
                Some(store.grid.with(|g| g.as_ref().is_some_and(|g| g.columns.unaligned[side.index()].contains(&column))))
            }
            ResultPane => Some(store.session.get().is_some() && store.view.with(|v| v.result_pane)),
            ResultEol(eol) => store.session.get().map(|s| s.eol.get() == eol),
            LocationPane => view(|v| v.location_pane),
            LocationMovesCaret => view(|v| v.location_moves_caret),
            ShowMoved(on) => Some(store.view.with(|v| v.moved_shown == on)),
            CompareWhitespace(w) => Some(options.whitespace == w),
            IgnoreCase => Some(options.ignore_case),
            IgnoreBlankLines => Some(options.ignore_blank_lines),
            IgnoreNumbers => Some(options.ignore_numbers),
            IgnoreComments => Some(options.ignore_comments),
            IgnoreEol => Some(options.ignore_eol),
            IgnoreCodepage => Some(options.ignore_codepage),
            IgnoreTrailingEol => Some(options.ignore_missing_trailing_eol),
            IgnoreLineBreaks => Some(options.ignore_line_breaks),
            Highlight => view(|v| v.highlight),
            Language(s, name) => Some(store.pane(s).language.get() == name),
            LockPanes => view(|v| v.lock_panes),
            Margins => view(|v| v.margins),
            MergeMode => Some(store.merging.get()),
            _ => None,
        }
    }

    fn run_in_text(self, store: Store) {
        let view = |f: &dyn Fn(&mut ViewOptions)| store.view.update(|v| f(v));
        match self {
            OpenSide(s) => store.open(Some(s)),
            Save if store.session_now().is_some() => store.save_result(false),
            Save => store.save(store.sides()),
            SaveSide(s) => store.save(&[s]),
            SaveAs(s) => store.save_as(s),
            ReadOnly(s) => {
                let pane = store.pane(s);
                // 有认不出来的字节时，编辑了也存不了。
                if !pane.document.with_untracked(|d| d.file.is_lossy()) {
                    pane.read_only.update(|r| *r = !*r);
                }
            }
            ConvertEol(eol) => store.convert_eol(eol),
            Reload => store.reload(),
            SplitWindow => store.toggle_split(),
            Undo => store.undo(),
            Redo => store.redo(),
            Cut => store.edit_command(EditorCommand::Cut),
            Copy => store.edit_command(EditorCommand::Copy),
            Paste => store.edit_command(EditorCommand::Paste),
            SelectAll => store.edit_command(EditorCommand::SelectAll),
            SelectLineDifference => store.select_line_difference(false),
            SelectPreviousLineDifference => store.select_line_difference(true),
            ZoomIn => view(&|v| v.zoom = (v.zoom + 1).min(24)),
            ZoomOut => view(&|v| v.zoom = (v.zoom - 1).max(-6)),
            ZoomNormal => view(&|v| v.zoom = 0),
            ViewWhitespace => view(&|v| v.whitespace = !v.whitespace),
            ViewLineNumbers => view(&|v| v.line_numbers = !v.line_numbers),
            ViewEol => view(&|v| v.eol_marks = !v.eol_marks),
            Context(lines) => view(&|v| {
                v.last_context = lines.or(v.context).unwrap_or(v.last_context);
                v.context = lines;
            }),
            ToggleContext => view(&|v| match v.context.take() {
                Some(lines) => v.last_context = lines,
                None => v.context = Some(v.last_context),
            }),
            InvertContext => view(&|v| v.invert = !v.invert),
            FilterBar if store.view.with_untracked(|v| v.filter_bar) => store.close_filter_bar(),
            FilterBar => view(&|v| v.filter_bar = true),
            FilterColumn { column, by } => store.filter_column(column, by),
            Ruler => view(&|v| v.ruler = !v.ruler),
            Wrap => view(&|v| v.wrap = !v.wrap),
            ViewLineDifferences => store.options.update(|o| o.inline = !o.inline),
            SwapPanes(a, b) => store.swap(a, b),
            DiffPane => view(&|v| v.diff_pane = !v.diff_pane),
            LocationPane => view(&|v| v.location_pane = !v.location_pane),
            LocationMovesCaret => view(&|v| v.location_moves_caret = !v.location_moves_caret),
            ShowMoved(on) => view(&|v| v.moved_shown = on),
            Refresh => store.refresh(),
            Next => store.next(|_| true),
            Previous => store.previous(|_| true),
            First => store.first(),
            Current => store.current(),
            Last => store.last(),
            NextOnly(s) => store.next(only(store, s)),
            PreviousOnly(s) => store.previous(only(store, s)),
            NextBetween(a, b) => store.next(between(a, b)),
            PreviousBetween(a, b) => store.previous(between(a, b)),
            NextConflict => store.next_conflict(true),
            PreviousConflict => store.next_conflict(false),
            AutoMerge => store.auto_merge(Side::Middle),
            StartMerge => {
                if store.begin_merge(None).is_some() {
                    store.first();
                }
            }
            EndMerge => store.start(async move {
                store.end_merge().await;
            }),
            Choose(s) => store.choose(if s == Side::Middle && !store.three { Side::Right } else { s }),
            ChooseAll(s) => store.choose_all(s),
            ResultPane => view(&|v| v.result_pane = !v.result_pane),
            SaveResult => store.save_result(false),
            SaveResultAs => store.save_result(true),
            ResultEol(eol) => {
                if let Some(session) = store.session_now() {
                    session.eol.set(eol);
                }
            }
            CopyFrom(s) => store.copy(untracked(|| store.route(s.other())), false),
            CopyAndAdvance(s) => store.copy(untracked(|| store.route(s.other())), true),
            CopyAll(s) => store.copy_everything(untracked(|| store.route(s.other()))),
            CopyBetween(from, to) => store.copy((from, to), false),
            CopyLines(from, to) => store.copy_lines((from, to)),
            CopyIntoActive(s) => {
                let active = store.active.get_untracked();
                if let Some(from) = store.beside(active, s == Side::Right) {
                    store.copy((from, active), false);
                }
            }
            NextPane => {
                let next = store.beside(store.active.get_untracked(), true).unwrap_or(Side::Left);
                // 焦点的消息晚一步才到，连按两次时不能等它。
                store.active.set(next);
                if let Some(session) = store.session_now() {
                    session.focused.set(false);
                }
                if let Some(api) = store.pane(next).api() {
                    api.focus();
                }
            }
            CompareWhitespace(w) => store.options.update(|o| o.whitespace = w),
            IgnoreCase => store.options.update(|o| o.ignore_case = !o.ignore_case),
            IgnoreBlankLines => store.options.update(|o| o.ignore_blank_lines = !o.ignore_blank_lines),
            IgnoreNumbers => store.options.update(|o| o.ignore_numbers = !o.ignore_numbers),
            IgnoreComments => store.options.update(|o| o.ignore_comments = !o.ignore_comments),
            IgnoreEol => store.options.update(|o| o.ignore_eol = !o.ignore_eol),
            IgnoreCodepage => store.options.update(|o| o.ignore_codepage = !o.ignore_codepage),
            IgnoreTrailingEol => {
                store.options.update(|o| o.ignore_missing_trailing_eol = !o.ignore_missing_trailing_eol);
            }
            IgnoreLineBreaks => store.options.update(|o| o.ignore_line_breaks = !o.ignore_line_breaks),
            Find => dialogs::find(store),
            FindAgain(forward) => {
                if store.find.query.with_untracked(|q| q.is_empty()) {
                    dialogs::find(store);
                } else {
                    store.find_next(forward);
                }
            }
            Replace => dialogs::replace(store),
            Markers => dialogs::markers(store),
            LineRules => dialogs::filters(store.app, dialogs::LINES),
            AddToDisplayFilter => store.add_to_display_filter(),
            AddToLineFilters => store.add_to_line_filters(),
            AddToReplacements => store.add_to_replacements(),
            GoTo => dialogs::go_to(store),
            GoToDefinition => store.go_to_definition(),
            GoToMoved(later) => store.go_to_moved(later),
            GoToNearest(row) => store.go_to_nearest(row),
            GenerateReport => dialogs::report(store.app),
            Print => store.print(true),
            PageSetup => dialogs::page(store.app.shared),
            PrintPreview => store.print(false),
            OpenInEditor => store.open_in_editor(),
            OpenWith => store.open_with(),
            ToggleBookmark => store.toggle_bookmark(),
            NextBookmark => store.next_bookmark(true),
            PreviousBookmark => store.next_bookmark(false),
            ClearBookmarks => store.clear_bookmarks(),
            ToggleSync => store.toggle_sync(),
            AsText => store.show_as(None),
            AsTable => store.show_as_table(),
            TableHeaders => store.toggle_headers(),
            FitColumns => store.fit_columns(),
            IgnoreColumn { side, column, only } => store.ignore_column(side, column, only),
            IgnoreNoColumns => store.ignore_no_columns(),
            UnalignColumn { side, column, only } => store.unalign_column(side, column, only),
            AlignAllColumns => store.align_all_columns(),
            ClearSync => store.clear_sync(),
            CopyWithLineNumbers => store.copy_with_line_numbers(),
            CopyDifferenceText(s) => store.copy_difference_text(if s == Side::Middle && !store.three { Side::Right } else { s }),
            Encoding => dialogs::encoding(store),
            Highlight => view(&|v| v.highlight = !v.highlight),
            Language(s, name) => store.pane(s).language.set(name),
            LockPanes => view(&|v| v.lock_panes = !v.lock_panes),
            Margins => view(&|v| v.margins = !v.margins),
            OpenOutside { folder } => store.open_outside(folder),
            MergeMode => store.merging.update(|m| *m = !*m),
            ToFile(to) => store.app.to_file(to),
            // 其余的在 `run` 里做完了。
            _ => {}
        }
    }
}

/// 只有 `side` 与别的栏不同的差异。两路时是只有这一侧才有的行。
fn only(store: Store, side: Side) -> impl Fn(&Hunk) -> bool {
    move |h| if store.three { h.odd == Odd::One(side) } else { h.range(side.other()).is_empty() }
}

/// 这两栏互不相同的差异。
fn between(a: Side, b: Side) -> impl Fn(&Hunk) -> bool {
    move |h| match h.odd {
        Odd::All => true,
        Odd::One(side) => side == a || side == b,
    }
}

fn kind(doc: &Doc) -> Kind {
    match doc {
        Doc::Image(_) => Kind::Image,
        Doc::Binary(_) => Kind::Binary,
        Doc::Web(_) => Kind::Web,
        Doc::Text(_) | Doc::Folder(_) => Kind::Text,
    }
}

/// 关窗口；有没保存的修改时先问。
pub fn close_window(app: App) {
    app.leave(move || app.put_away());
}

/// 退出（Ctrl+Q、macOS 的 Command+Q）同样先问。没有这个，NSH 会直接退出，丢掉修改。
pub fn ask_before_quitting(app: App) {
    on_quit_request(move || app.leave(quit));
}

/// 合并模式下直接用方向键跳转和复制，与 WinMerge 的 F9 相同。
const MERGE_KEYS: &[(&str, Command)] =
    &[("down", Next), ("up", Previous), ("right", CopyFrom(Side::Left)), ("left", CopyFrom(Side::Right))];

/// 键盘在合并结果里时，这几个键用来选取，不用来跳转。
const RESULT_KEYS: &[(&str, Command)] =
    &[("alt+1", Choose(Side::Left)), ("alt+2", Choose(Side::Middle)), ("alt+3", Choose(Side::Right))];

/// 登记全部快捷键。编辑器自己也用其中几个（Alt+上下移动行），这里优先。
pub fn bind_shortcuts(app: App) {
    let kind = computed(move || match app.doc() {
        Some(Doc::Text(store)) => {
            (true, false, store.merging.get(), store.session.get().is_some_and(|s| s.focused.get()))
        }
        Some(Doc::Image(_) | Doc::Binary(_) | Doc::Web(_)) => (true, false, false, false),
        Some(Doc::Folder(folder)) => (false, !folder.typing.get() && folder.renaming.with(|r| r.is_none()), false, false),
        None => (false, false, false, false),
    });
    // 换标签时重跑，上一种标签的键随之取消。退出合并模式时，方向键也这样还给编辑器。
    effect(move || {
        // 编辑器会吃掉 Esc，所以要抢在它前面。
        let first = KeyOptions { over_focused: true.into(), ..KeyOptions::default() };
        if app.asking.get() == 0 {
            on_key_with("escape", first, move |_| escape(app));
        }
        let (text, list, merging, choosing) = kind.get();
        // 消息框开着时，回车、Esc 这些都是给它的，不能落到底下的列表上。
        if app.asking.get() > 0 {
            return;
        }
        bind(app, SHARED);
        // 过滤器栏的输入框要用回车、全选、复制这些键。
        if matches!(app.doc(), Some(Doc::Text(store)) if store.typing.get()) {
            return bind(app, &[("mod+shift+l", FilterBar)]);
        }
        if app.tab().is_none() {
            return;
        }
        let own: Vec<_> = if text { IN_TEXT } else { IN_FOLDER }.to_vec();
        if choosing {
            bind(app, RESULT_KEYS);
        }
        bind(app, &own.into_iter().filter(|(k, _)| !choosing || !RESULT_KEYS.iter().any(|r| r.0 == *k)).collect::<Vec<_>>());
        if list {
            bind(app, IN_LIST);
        }
        if merging {
            bind(app, MERGE_KEYS);
        }
    });
}

/// Esc 关什么由选项决定。
fn escape(app: App) {
    // 在过滤器栏里时只收起它。
    match untracked(|| app.doc()) {
        Some(Doc::Folder(folder)) if folder.typing.get_untracked() => return Folder(FolderCommand::FilterBar).run(app),
        Some(Doc::Text(store)) if store.typing.get_untracked() => return store.close_filter_bar(),
        _ => {}
    }
    if app.launch.with(|l| l.esc_quits) {
        return close_window(app);
    }
    let tabs = app.tabs.with_untracked(|t| t.len());
    match app.shared.view.with_untracked(|v| v.esc) {
        Esc::TabThenWindow if tabs == 0 => close_window(app),
        Esc::Window if tabs == 1 => close_window(app),
        Esc::Nothing => {}
        _ => CloseTab.run(app),
    }
}

fn bind(app: App, keys: &[(&'static str, Command)]) {
    for &(keys, command) in keys {
        let repeat = matches!(
            command,
            Undo | Redo | Next | Previous | ZoomIn | ZoomOut | Paste | Folder(FolderCommand::Extend(_))
        );
        let options = KeyOptions { when: When::Always, repeat, over_focused: true.into(), ..KeyOptions::default() };
        for keys in app.shared.keys.with(|k| k.all(keys, os())) {
            on_key_with(&keys.to_string(), options.clone(), move |_| command.run(app));
        }
    }
}

#[cfg(test)]
mod tests {
    use nsh_core::keymap::Key;

    use crate::keys::{KeySettings, NAMES};

    use super::*;

    /// 登记系统留着自己用的键会让后面的快捷键全都登记不上。
    #[test]
    fn no_shortcut_is_taken_by_the_system() {
        let all = [SHARED, IN_TEXT, IN_FOLDER, IN_LIST, MERGE_KEYS, RESULT_KEYS];
        for os in [Os::Windows, Os::Linux, Os::MacOs] {
            for (keys, _) in all.iter().copied().flatten() {
                let now = KeySettings::default().now(keys, os).unwrap();
                assert_eq!(now.reserved(os), None, "{keys} {os:?}");
                // 单独的方向键、回车这些不给改。
                let plain = now.modifiers.holds_shortcut() || matches!(now.key, Key::F(_));
                assert!(!plain || *keys == "f10" || NAMES.iter().any(|n| n.0 == *keys), "{keys}");
            }
        }
    }
}
