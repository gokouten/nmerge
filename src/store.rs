//! 应用状态和对它的全部修改。界面只读信号、调方法。

use std::{
    path::{Path, PathBuf},
    ops::Range,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use nmerge_core::{
    Choices, Columns, CommentStyle, Comparison, Context, Edit, Eol, Eols, Hunk, Odd, Options, Rules, Selected, Side, Skip, Stamp, TextFile, Unit, auto_merge, copy_hunks,
    copy_part, lines_of, Conflicts,
};
use nsh_base::{
    Editor,
    alert_dialog,
    editor::{EditorApi, EditorCommand, EditorEdit, EditorPosition, EditorRange, EditorSelection},
};
use nsh_core::prelude::*;

use crate::{
    app::{App, ChosenEncoding, Doc, Origin},
    history::{EolStep, History},
    merge_result::Session,
    plugins::InUse,
    search::Find,
    table::{Grid, Layout},
    ui::{theme::{self, Palette}, tool_button::ToolSize},
};
use nmerge_core::lang::{fill, tr};

/// 两路对比的两栏。文本和文件夹对比用各自的 `sides()`，它们可能是三栏。
pub const SIDES: [Side; 2] = [Side::Left, Side::Right];
/// 三栏按 [`Side::index`] 排。每栏一份的数据都照这个次序放。
const EVERY: [Side; 3] = [Side::Left, Side::Right, Side::Middle];

pub fn side_name(side: Side) -> &'static str {
    match side {
        Side::Left => tr("左侧"),
        Side::Right => tr("右侧"),
        Side::Middle => tr("中间"),
    }
}

/// 一栏打开的文件。按指针比较，换一个 `Rc` 才算变化。
#[derive(Default)]
pub struct Document {
    /// 没有路径的是新建的未命名文本。
    pub path: Option<PathBuf>,
    /// 没有路径时显示的名字，比如冲突文件里的一份。
    pub label: Option<String>,
    pub file: Arc<TextFile>,
    pub stamp: Option<Stamp>,
    /// 是解包得到的，写不回原来的文件。
    pub unpacked: bool,
}

impl Document {
    pub fn opened(path: PathBuf, file: TextFile, stamp: Stamp) -> Document {
        Document { path: Some(path), label: None, file: Arc::new(file), stamp: Some(stamp), unpacked: false }
    }
}

#[derive(Clone, Default)]
pub struct DocumentRef(pub Rc<Document>);

impl PartialEq for DocumentRef {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl std::ops::Deref for DocumentRef {
    type Target = Document;
    fn deref(&self) -> &Document {
        &self.0
    }
}

#[derive(Clone, Copy)]
pub struct Pane {
    pub document: Signal<DocumentRef>,
    pub text: Signal<SharedString>,
    pub modified: Memo<bool>,
    pub read_only: Signal<bool>,
    /// 打开时就要求只读。
    pub lock: Signal<bool>,
    /// 代替路径显示的说明。
    pub caption: Signal<Option<SharedString>>,
    /// 光标：行、UTF-16 列。
    pub caret: Signal<(u32, u32)>,
    pub selection: Signal<EditorSelection>,
    /// 有书签的行，从小到大。
    pub bookmarks: Signal<Vec<u32>>,
    /// 横向滚了多少，给标尺用。
    pub scroll_x: Signal<f32>,
    /// 手工选的语言；`None` 按文件名判断。
    pub language: Signal<Option<&'static str>>,
    pub editor: ComponentRef<Editor>,
    /// 窗口拆分后下面那个。
    pub lower: ComponentRef<Editor>,
    /// 键盘上次在下面那个里。
    pub below: Signal<bool>,
}

impl Pane {
    fn new() -> Pane {
        let document = signal(DocumentRef::default());
        let text = signal(SharedString::default());
        let modified = computed(move || {
            document.with(|d| text.with(|t| t.as_ref() as &str != d.file.text))
                || converted(document)
        });
        Pane {
            document,
            text,
            modified,
            read_only: signal(false),
            lock: signal(false),
            caption: signal(None),
            caret: signal((0, 0)),
            selection: signal(EditorSelection::default()),
            bookmarks: signal(Vec::new()),
            scroll_x: signal(0.0),
            language: signal(None),
            editor: component_ref::<Editor>(),
            lower: component_ref::<Editor>(),
            below: signal(false),
        }
    }

    pub fn api(&self) -> Option<Rc<EditorApi>> {
        self.editor.api::<EditorApi>()
    }

    /// 键盘所在的那个编辑器；没拆分时就是 [`Pane::api`]。
    pub fn focused(&self) -> Option<Rc<EditorApi>> {
        self.lower.api::<EditorApi>().filter(|_| self.below.get_untracked()).or_else(|| self.api())
    }

    /// 路径；未命名时为“未命名”。
    pub fn title(&self) -> String {
        if let Some(caption) = self.caption.get() {
            return caption.to_string();
        }
        self.document.with(|d| match &d.path {
            Some(p) => p.display().to_string(),
            None => d.label.clone().unwrap_or_else(|| tr("未命名").to_owned()),
        })
    }

    /// 文件名，用在标签和窗口标题里。
    pub fn name(&self) -> String {
        self.document.with(|d| {
            let file = d.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
            file.or_else(|| d.label.clone()).unwrap_or_else(|| tr("未命名").to_owned())
        })
    }
}

/// 换行符或编码转换过而没保存。
fn converted(document: Signal<DocumentRef>) -> bool {
    document.with(|d| d.stamp.is_some() && d.file.is_converted())
}

/// 对比所依据的全部内容。
#[derive(Clone, Default)]
pub struct Source {
    pub three: bool,
    /// 按 [`Side::index`] 排；两路时中间是空的。
    pub texts: [SharedString; 3],
    /// 提供换行符。
    files: [Arc<TextFile>; 3],
    pub options: Options,
    comments: Option<CommentStyle>,
    rules: Arc<Rules>,
    /// 同步点，按 [`Side::index`] 排。
    sync: Vec<[u32; 3]>,
    /// 按表格比较时，怎么分列、不看哪些列。
    columns: Option<Columns>,
    plugins: Option<InUse>,
}

impl PartialEq for Source {
    fn eq(&self, other: &Self) -> bool {
        let same_files = self.files.iter().zip(&other.files).all(|(a, b)| Arc::ptr_eq(a, b));
        same_files && self.three == other.three && self.options == other.options && self.comments == other.comments && self.rules == other.rules && self.sync == other.sync && self.columns == other.columns && self.plugins == other.plugins && self.texts == other.texts
    }
}

impl Source {
    pub fn file(&self, side: Side) -> &TextFile {
        &self.files[side.index()]
    }

    /// 每栏各个换行是哪种。
    pub fn eols(&self) -> [Eols; 3] {
        EVERY.map(|s| self.files[s.index()].eols(&self.texts[s.index()]))
    }
}

/// 一次对比及其依据。
#[derive(Clone, Default)]
pub struct Compared {
    pub comparison: Arc<Comparison>,
    pub source: Source,
    /// 插件没用上的原因。
    trouble: Option<String>,
}

impl PartialEq for Compared {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.comparison, &other.comparison)
    }
}

/// 视图开关，默认值与 WinMerge 相同。
#[derive(Clone, Copy, PartialEq)]
pub struct ViewOptions {
    pub toolbar: ToolSize,
    pub status_bar: bool,
    pub tab_bar: bool,
    /// Windows 和 Linux 上窗口里的菜单栏。
    pub menu_bar: bool,
    pub output_pane: bool,
    /// 各栏上下排，而不是左右排。
    pub stacked: bool,
    pub location_pane: bool,
    /// 定位窗格里用线连起移动过的行块。
    pub moved_shown: bool,
    /// 点定位窗格时光标也过去。
    pub location_moves_caret: bool,
    pub diff_pane: bool,
    /// 合并时显示合并结果窗格。
    pub result_pane: bool,
    /// 三路合并时结果另外拼一份，而不是直接改中间一栏。
    pub merge_apart: bool,
    pub whitespace: bool,
    pub line_numbers: bool,
    pub zoom: i32,
    pub base_size: f32,
    /// 书签所在的左边距。
    pub margins: bool,
    pub tab_size: u32,
    /// Tab 键插入空格。
    pub tab_spaces: bool,
    pub highlight: bool,
    /// 被忽略的差异不标色。
    pub hide_ignored: bool,
    /// 改动后自动重新对比。
    pub auto_rescan: bool,
    /// 不能拖动两栏之间的分隔条。
    pub lock_panes: bool,
    pub eol_marks: bool,
    /// 只显示差异和前后这么多行；`None` 显示全部。
    pub context: Option<u32>,
    /// 有选区时复制差异里的多少；`None` 是整处差异。
    pub copy_unit: Option<Unit>,
    /// 上次选的行数，切换时用。
    pub last_context: u32,
    /// 反过来，藏起不同的行。
    pub invert: bool,
    pub filter_bar: bool,
    /// 文本上方的列标尺。
    pub ruler: bool,
    pub wrap: bool,
    /// 打开后滚到第一处差异。
    pub scroll_to_first: bool,
    /// 打开后滚到第一处行内差异。
    pub scroll_to_first_inline: bool,
    pub esc: Esc,
    /// 回到窗口时发现别的程序改了文件，怎么办。
    pub reload: Reload,
}

/// 按 Esc 关闭什么。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Esc {
    Nothing,
    /// 标签，最后一个标签关掉后再按就关窗口。
    TabThenWindow,
    Tab,
    /// 只有一个标签时直接关窗口。
    Window,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reload {
    Ask,
    /// 直接重新加载；自己也改过就先问。
    OnReturn,
}

impl Default for ViewOptions {
    fn default() -> Self {
        ViewOptions {
            toolbar: ToolSize::Small,
            status_bar: true,
            tab_bar: true,
            menu_bar: true,
            output_pane: false,
            stacked: false,
            location_pane: true,
            moved_shown: true,
            location_moves_caret: true,
            diff_pane: true,
            result_pane: true,
            merge_apart: true,
            whitespace: false,
            line_numbers: false,
            zoom: 0,
            base_size: theme::FONT_SIZE,
            margins: false,
            tab_size: 4,
            tab_spaces: false,
            highlight: true,
            hide_ignored: false,
            auto_rescan: true,
            lock_panes: false,
            eol_marks: false,
            context: None,
            copy_unit: Some(Unit::Character),
            last_context: 0,
            invert: false,
            filter_bar: false,
            ruler: false,
            wrap: false,
            scroll_to_first: false,
            scroll_to_first_inline: false,
            esc: Esc::TabThenWindow,
            reload: Reload::OnReturn,
        }
    }
}

impl ViewOptions {
    pub fn font_size(&self) -> f32 {
        (self.base_size + self.zoom as f32).max(4.0)
    }

    pub fn line_height(&self) -> f32 {
        (self.font_size() * theme::LINE_HEIGHT / theme::FONT_SIZE).round()
    }
}

/// 两栏共同的滚动位置，供定位窗格画出视口。
#[derive(Clone, Copy, PartialEq, Default)]
pub struct Viewport {
    pub top: f32,
    pub height: f32,
}

#[derive(Clone, Copy)]
pub struct Store {
    pub app: App,
    /// 从文件夹对比里打开时，是哪个文件夹的哪个条目（左侧的相对路径）。
    pub origin: Signal<Option<Origin>>,
    /// 三路对比。开标签时就定了，不会再变。
    pub three: bool,
    /// 按 [`Side::index`] 排；两路时最后一个闲着。
    panes: [Pane; 3],
    pub active: Signal<Side>,
    pub options: Signal<Options>,
    /// 这几个文件用哪些插件。
    pub choices: Signal<Choices>,
    pub view: Signal<ViewOptions>,
    pub compared: Signal<Compared>,
    /// 选中的差异。
    pub current: Signal<Option<usize>>,
    pub viewport: Signal<Viewport>,
    /// 同步点：各栏从这一行切开，按 [`Side::index`] 排，两路时中间是 0。
    pub sync: Signal<Vec<[u32; 3]>>,
    /// 按表格显示时才有，见 `table`。
    pub grid: Signal<Option<Grid>>,
    /// `grid` 里影响比较的部分；拖列宽时不变，不用重新比较。
    columns: Memo<Option<Columns>>,
    pub layout: Layout,
    /// 按表格还是文本是用户选的，不再按文件名猜。
    pub(crate) kind_chosen: Stored<bool>,
    /// 正在合并时才有，见 `merge_result`。
    pub session: Signal<Option<Session>>,
    /// 合并结果窗格的高度。
    pub result_height: Signal<f32>,
    pub message: Signal<SharedString>,
    pub history: History,
    pub find: Find,
    pub font: Signal<SharedString>,
    pub palette: Memo<Palette>,
    /// 每栏占的宽度比例，按 [`Side::index`] 排，加起来是 1。
    pub shares: Signal<[f32; 3]>,
    /// 各栏排开的方向上一共多长。
    pub panes_length: Signal<f32>,
    /// 窗口拆成上下两排。
    pub split: Signal<bool>,
    /// 下面那排的高度是上面的几倍。
    pub split_share: Signal<f32>,
    /// 合并模式（F9）：方向键不用按 Alt。
    pub merging: Signal<bool>,
    /// 每栏已知的滚动位置，用来分辨是用户滚的还是同步滚的。
    pub(crate) offsets: [Stored<Point<Points>>; 3],
    /// 正在带动另一栏滚动的是哪一栏，以及它上次滚动的时刻。
    pub(crate) leader: Stored<Option<(Side, Instant)>>,
    /// 已经约好稍后检查两栏是否对齐。
    pub(crate) settling: Stored<bool>,
    /// 现在藏起来的行，见“差异上下文”。
    pub skips: Signal<Vec<Skip>>,
    /// 过滤器栏里应用了的条件；空的不过滤。
    pub filter: Signal<String>,
    /// 键盘在过滤器栏里。
    pub typing: Signal<bool>,
    /// 用户说过不用重新加载的那一版。
    declined: [Stored<Option<Stamp>>; 3],
    /// 所在的标签。后台任务归它管，见 [`Store::start`]。
    pub(crate) owner: Owner,
    /// 后台对比的序号，旧结果作废。
    generation: Stored<u64>,
}

/// 几栏合计不超过这么多字节时，改动后立即对比；更大的放到后台。
const INSTANT: usize = 256 * 1024;

impl Store {
    pub fn new(app: App, three: bool) -> Store {
        let panes = [Pane::new(), Pane::new(), Pane::new()];
        let grid = signal(None::<Grid>);
        let store = Store {
            app,
            grid,
            columns: computed(move || grid.with(|g| g.as_ref().map(|g| g.columns.clone()))),
            layout: Layout::new(grid, panes.map(|p| p.text)),
            kind_chosen: stored(false),
            origin: signal(None),
            three,
            panes,
            active: signal(Side::Left),
            options: app.shared.options,
            choices: signal(Choices::default()),
            view: app.shared.view,
            compared: signal(Compared::default()),
            current: signal(None),
            viewport: signal(Viewport::default()),
            sync: signal(Vec::new()),
            session: signal(None),
            result_height: signal(200.0),
            message: signal(SharedString::default()),
            history: History::new(),
            find: Find::new(),
            font: app.shared.font,
            palette: app.shared.palette,
            shares: signal(if three { [1.0 / 3.0; 3] } else { [0.5, 0.5, 0.0] }),
            panes_length: signal(0.0),
            split: signal(false),
            split_share: signal(1.0),
            merging: signal(false),
            offsets: std::array::from_fn(|_| stored(Point::default())),
            leader: stored(None),
            settling: stored(false),
            skips: signal(Vec::new()),
            filter: signal(String::new()),
            typing: signal(false),
            declined: std::array::from_fn(|_| stored(None)),
            owner: Owner::current(),
            generation: stored(0),
        };
        effect(move || {
            let source = store.source();
            untracked(|| {
                // 关掉自动重新扫描后，只有改字不触发对比；换文件、换选项仍然要。
                let typed = store.compared.with(|c| {
                    let mut old = c.source.clone();
                    old.texts = source.texts.clone();
                    old == source
                });
                if !typed || store.view.with(|v| v.auto_rescan) {
                    store.recompare(source);
                }
            });
        });
        effect(move || {
            store.skips.set(store.hidden_lines());
        });
        store
    }

    /// 画面上从左到右的各栏。
    pub fn sides(&self) -> &'static [Side] {
        Side::all(self.three)
    }

    /// 从左数第几栏。
    fn place(&self, side: Side) -> usize {
        self.sides().iter().position(|s| *s == side).unwrap_or(0)
    }

    /// `side` 左边或右边的那一栏。
    pub fn beside(&self, side: Side, right: bool) -> Option<Side> {
        let at = self.place(side);
        self.sides().get(if right { at + 1 } else { at.checked_sub(1)? }).copied()
    }

    /// 向右（`toward` 是右）或向左复制时，从哪一栏到哪一栏。三路时以活动窗格为准，
    /// 复制到它旁边的一栏；已经在最边上，就从旁边复制过来。
    pub fn route(&self, toward: Side) -> (Side, Side) {
        if !self.three {
            return (toward.other(), toward);
        }
        let (active, right) = (self.active.get(), toward == Side::Right);
        match self.beside(active, right) {
            Some(to) => (active, to),
            None => (self.beside(active, !right).unwrap_or(active), active),
        }
    }

    pub fn pane(&self, side: Side) -> Pane {
        self.panes[side.index()]
    }

    /// 运行一个后台任务。任务归标签，发起它的对话框关掉后仍会做完。
    pub fn start(&self, task: impl Future<Output = ()> + 'static) {
        self.owner.run(|| drop(spawn(task)));
    }

    // 对比

    /// 现在该对比的内容。
    fn source(&self) -> Source {
        let documents = EVERY.map(|s| self.pane(s).document.get());
        let extension = |d: &DocumentRef| {
            let extension = d.path.as_ref()?.extension()?;
            CommentStyle::of_extension(&extension.to_string_lossy())
        };
        Source {
            three: self.three,
            texts: EVERY.map(|s| self.pane(s).text.get()),
            rules: self.app.shared.rules.with(|r| r.ready()),
            comments: documents.iter().find_map(extension),
            files: documents.map(|d| d.file.clone()),
            options: self.options.get(),
            sync: self.sync.get(),
            columns: self.columns.get(),
            plugins: self.plugins_in_use(),
        }
    }

    fn recompare(&self, source: Source) {
        // 合并时对比结果是固定的，差异的序号不能变。
        if self.session_now().is_some() {
            return self.say(tr("比较的设置在合并结束后生效"));
        }
        let generation = self.generation.get() + 1;
        self.generation.replace(generation);
        // 插件可能要调别的程序，不在这里等它。
        if source.plugins.is_none() && source.texts.iter().map(|t| t.len()).sum::<usize>() <= INSTANT {
            self.show(compare(source));
            return;
        }
        let this = *self;
        self.start(async move {
            // 连续输入时只算最后一次。
            timer(Duration::from_millis(120)).await;
            if this.generation.get() != generation {
                return;
            }
            let Ok(done) = blocking(move || compare(source)).await else {
                return;
            };
            if this.generation.get() == generation {
                this.show(done);
            }
        });
    }

    fn show(&self, compared: Compared) {
        if let Some(trouble) = &compared.trouble {
            self.say(trouble.clone());
        }
        batch(|| {
            // 差异多了或少了，原来的序号就可能指着别处。
            let before = self.compared.with_untracked(|c| c.comparison.hunks.len());
            if before != compared.comparison.hunks.len() {
                self.current.set(None);
            }
            self.compared.set(compared);
        });
    }

    /// 与现有文本一致的对比结果；后台还没算完就现在算。
    pub fn fresh(&self) -> Compared {
        if let Some(session) = self.session_now() {
            return session.compared();
        }
        let source = untracked(|| self.source());
        let known = self.compared.get_untracked();
        if known.source == source {
            return known;
        }
        self.generation.replace(self.generation.get() + 1);
        let done = compare(source);
        self.show(done.clone());
        done
    }

    /// 重新对比（F5）。
    pub fn refresh(&self) {
        self.recompare(untracked(|| self.source()));
    }

    // 跳转

    /// 活动窗格的光标处或其后的第一处差异；都在前面时是总数。
    fn after_caret(&self, comparison: &Comparison) -> usize {
        let side = self.active.get_untracked();
        let (line, _) = self.pane(side).caret.get_untracked();
        comparison.hunks.partition_point(|h| h.range(side).start < line)
    }

    /// 下一处差异。没有选中的差异时从光标数起，所以复制完一处再按会接着往下走。
    pub fn next(&self, keep: impl Fn(&Hunk) -> bool) {
        let compared = self.fresh();
        let from = match self.current.get_untracked() {
            Some(i) => Some(i),
            None => self.after_caret(&compared.comparison).checked_sub(1),
        };
        if let Some(i) = compared.comparison.next(from, keep) {
            self.go_to(i);
        }
    }

    pub fn previous(&self, keep: impl Fn(&Hunk) -> bool) {
        let compared = self.fresh();
        let from = self.current.get_untracked().unwrap_or_else(|| self.after_caret(&compared.comparison));
        if let Some(i) = compared.comparison.previous(Some(from), keep) {
            self.go_to(i);
        }
    }

    pub fn first(&self) {
        if let Some(i) = self.fresh().comparison.next(None, |_| true) {
            self.go_to(i);
        }
    }

    pub fn last(&self) {
        if let Some(i) = self.fresh().comparison.previous(None, |_| true) {
            self.go_to(i);
        }
    }

    /// 选中光标所在的差异，或回到已选中的差异。
    pub fn current(&self) {
        let compared = self.fresh();
        let side = self.active.get_untracked();
        let (line, _) = self.pane(side).caret.get_untracked();
        let at = compared.comparison.hunk_at(side, line).filter(|&i| !compared.comparison.hunks[i].ignored);
        if let Some(i) = at.or(self.current.get_untracked()) {
            self.go_to(i);
        }
    }

    /// 选中第 `index` 处差异：各栏光标移到其首行，并滚动到可见处。
    pub fn go_to(&self, index: usize) {
        let compared = self.compared.get_untracked();
        let Some(hunk) = compared.comparison.hunks.get(index) else { return };
        self.current.set(Some(index));
        for &side in self.sides() {
            let last = compared.comparison.line_counts[side.index()].saturating_sub(1);
            let line = hunk.range(side).start.min(last);
            if let Some(api) = self.pane(side).api() {
                api.set_selections(vec![EditorSelection::caret(EditorPosition::new(line, 0))]);
            }
        }
        self.reveal_rows(hunk.row, hunk.rows());
    }

    // 合并

    /// 选区涉及的差异；没有选区时是选中的差异，再没有就是光标所在的差异。
    pub(crate) fn chosen(&self, compared: &Compared) -> Vec<usize> {
        let side = self.active.get_untracked();
        let comparison = &compared.comparison;
        let selection = self.pane(side).focused().and_then(|a| a.selections().last().copied());
        if let Some(s) = selection
            && s.anchor.line != s.head.line
        {
            let (from, to) = (s.anchor.line.min(s.head.line), s.anchor.line.max(s.head.line));
            let touched = |h: &Hunk| {
                let r = h.range(side);
                !h.ignored && r.start <= to && (r.end > from || r.is_empty() && r.start >= from)
            };
            let all: Vec<_> = (0..comparison.hunks.len()).filter(|&i| touched(&comparison.hunks[i])).collect();
            if !all.is_empty() {
                return all;
            }
        }
        let (line, _) = self.pane(side).caret.get_untracked();
        self.current.get_untracked().or_else(|| comparison.hunk_at(side, line)).into_iter().collect()
    }

    /// 把选中的差异从 `from` 复制到 `to`；`advance` 时接着跳到下一处。
    pub fn copy(&self, (from, to): (Side, Side), advance: bool) {
        let compared = self.fresh();
        if let Some(unit) = self.view.with_untracked(|v| v.copy_unit)
            && let Some(selected) = self.selected(false)
            && let Some(done) = self.copy_selected(&compared, selected, unit, from, to)
        {
            if done && advance {
                self.next(|_| true);
            }
            return;
        }
        let chosen = self.chosen(&compared);
        if chosen.is_empty() {
            self.say(tr("先选中一处差异"));
            return;
        }
        if self.copy_chosen(&compared, &chosen, from, to) && advance {
            self.next(|_| true);
        }
    }

    /// 只复制选中的整行；没有选区时是光标所在的一行。
    pub fn copy_lines(&self, (from, to): (Side, Side)) {
        let compared = self.fresh();
        let copied = self.selected(true).and_then(|s| self.copy_selected(&compared, s, Unit::Line, from, to));
        if copied.is_none() {
            self.say(tr("选中的行里没有差异"));
        }
    }

    /// 活动窗格的选区；`caret` 时没有选中文字也算。
    fn selected(&self, caret: bool) -> Option<Selected> {
        let side = self.active.get_untracked();
        let s = self.pane(side).focused()?.selections().last().copied()?;
        let (a, b) = ((s.anchor.line, s.anchor.column), (s.head.line, s.head.column));
        (caret || a != b).then_some(Selected { side, start: a.min(b), end: a.max(b) })
    }

    /// 返回复制成没有；选区没有碰到差异时是 `None`。
    fn copy_selected(&self, compared: &Compared, selected: Selected, unit: Unit, from: Side, to: Side) -> Option<bool> {
        let texts = compared.source.texts.each_ref().map(|t| lines_of(t));
        let lines = texts.each_ref().map(|t| &t[..]);
        let part = copy_part(&compared.comparison, &lines, &compared.source.options, selected, unit, from, to)?;
        if self.hides(compared, &self.chosen(compared)) {
            self.say(tr("差异里有藏起来的行，先清掉过滤条件再复制"));
            return Some(false);
        }
        let Some(edits) = self.rewrite_copied(part.edits) else { return Some(false) };
        if !self.apply(to, edits) {
            return Some(false);
        }
        self.copy_eols_of(compared, &part.lines.into_iter().map(|(source, target)| (from, source, target)).collect::<Vec<_>>(), to);
        self.current.set(None);
        Some(true)
    }

    pub fn copy_everything(&self, (from, to): (Side, Side)) {
        let compared = self.fresh();
        let hunks = &compared.comparison.hunks;
        let chosen: Vec<usize> = (0..hunks.len()).filter(|&i| !hunks[i].ignored).collect();
        self.copy_chosen(&compared, &chosen, from, to);
    }

    fn copy_chosen(&self, compared: &Compared, chosen: &[usize], from: Side, to: Side) -> bool {
        if self.hides(compared, chosen) {
            self.say(tr("差异里有藏起来的行，先清掉过滤条件再复制"));
            return false;
        }
        let texts = compared.source.texts.each_ref().map(|t| lines_of(t));
        let lines = texts.each_ref().map(|t| &t[..]);
        let edits = copy_hunks(&compared.comparison, &lines, chosen.iter().copied(), from, to);
        let Some(edits) = self.rewrite_copied(edits) else { return false };
        if edits.is_empty() || !self.apply(to, edits) {
            return false;
        }
        let taken: Vec<_> = chosen.iter().map(|&i| (i, from)).collect();
        self.copy_eols(compared, &taken, to);
        self.current.set(None);
        true
    }

    /// 自动合并到合并结果里，或直接合并到 `to` 那一栏（见 [`nmerge_core::auto_merge`]），然后停在第一处冲突上。
    pub fn auto_merge(&self, to: Side) {
        if to == Side::Middle && (self.session_now().is_some() || self.view.with_untracked(|v| v.merge_apart)) {
            return self.merge_into_result();
        }
        // 分清是谁改的，靠中间还是共同祖先；改过以后就分不清了，再合并会把合并好的又换回去。
        if self.pane(to).modified.get_untracked() {
            let place = if to == Side::Middle { tr("中间") } else { tr("这一栏") };
            return self.say(fill!("{place}已经改过，要重新自动合并请先撤销或重新加载", place));
        }
        let compared = self.fresh();
        let texts = compared.source.texts.each_ref().map(|t| lines_of(t));
        let (taken, edits) = auto_merge(&compared.comparison, &texts.each_ref().map(|t| &t[..]), to);
        if !taken.is_empty() {
            if !self.apply(to, edits) {
                return;
            }
            self.copy_eols(&compared, &taken, to);
            self.current.set(None);
        }
        // 合并过的地方仍是差异（中间和没改的那一侧不同），冲突另外数。
        let conflicts = compared.comparison.hunks.iter().filter(|h| conflict(h)).count();
        self.say(fill!("自动合并了 {0} 处，还有 {conflicts} 处冲突", conflicts, [taken.len()]));
        let first = self.fresh().comparison.next(None, conflict);
        if let Some(i) = first {
            self.go_to(i);
        }
    }

    /// 刚复制到 `to` 的行连换行符一起带过去，否则只差换行符的差异复制后还在。
    /// `taken` 是复制了哪几处、各取自哪一栏。
    fn copy_eols(&self, compared: &Compared, taken: &[(usize, Side)], to: Side) {
        let lines = |&(i, from): &(usize, Side)| {
            let h = &compared.comparison.hunks[i];
            (from, h.range(from), h.range(to))
        };
        self.copy_eols_of(compared, &taken.iter().map(lines).collect::<Vec<_>>(), to);
    }

    /// `taken` 的每一处是（来源那一栏、来源的行、目标里换掉的行）。
    fn copy_eols_of(&self, compared: &Compared, taken: &[(Side, Range<u32>, Range<u32>)], to: Side) {
        let eols = compared.source.eols();
        if compared.source.options.ignore_eol || taken.iter().all(|(from, ..)| eols[from.index()] == eols[to.index()]) {
            return;
        }
        let mut shift = 0;
        let copied: Vec<(u32, Vec<Eol>)> = taken
            .iter()
            .map(|(from, source, target)| {
                let start = (target.start as i64 + shift) as u32;
                shift += source.len() as i64 - target.len() as i64;
                (start, source.clone().map(|l| eols[from.index()].of_line(l as usize)).collect())
            })
            .collect();
        let pane = self.pane(to);
        let text = pane.text.get_untracked();
        let before = pane.document.get_untracked();
        self.change_file(to, |file| file.adopt_eols(&text, &copied));
        self.history.eols_copied(EolStep {
            side: to,
            texts: [compared.source.texts[to.index()].clone(), text],
            documents: [before, pane.document.get_untracked()],
        });
    }

    /// 改一栏文件的换行符或编码，文本不变。
    fn change_file(&self, side: Side, change: impl FnOnce(&mut TextFile)) {
        let pane = self.pane(side);
        let old = pane.document.get_untracked();
        let mut file = TextFile::clone(&old.file);
        change(&mut file);
        pane.document.set(DocumentRef(Rc::new(Document {
            path: old.path.clone(),
            label: old.label.clone(),
            file: Arc::new(file),
            stamp: old.stamp,
            unpacked: old.unpacked,
        })));
    }

    /// 在 `side` 的编辑器里执行编辑，一步撤销。
    pub(crate) fn apply(&self, side: Side, edits: Vec<Edit>) -> bool {
        let pane = self.pane(side);
        if pane.read_only.get_untracked() {
            self.say(fill!("{0}是只读的", [side_name(side)]));
            return false;
        }
        let Some(api) = pane.api() else { return false };
        let offset = api.scroll_offset();
        let edits = edits
            .into_iter()
            .map(|e| {
                let at = |(line, column)| EditorPosition::new(line, column);
                EditorEdit::new(EditorRange::new(at(e.start), at(e.end)), e.text)
            })
            .collect();
        api.edit(edits);
        // 编辑器可能为光标滚动，合并时画面应当不动。
        api.set_scroll_offset(offset);
        self.edited(side, api.value().into());
        true
    }

    pub fn can_copy_to(&self, side: Side) -> bool {
        self.significant() > 0 && !self.pane(side).read_only.get()
    }

    pub fn significant(&self) -> usize {
        self.compared.with(|c| c.comparison.significant())
    }

    /// 在活动窗格执行编辑器命令。
    pub fn edit_command(&self, command: EditorCommand) {
        if self.result_command(command.clone()) {
            return;
        }
        if let Some(api) = self.pane(self.active.get_untracked()).focused() {
            api.run(command);
        }
    }

    /// 选中当前差异里下一段行内不同（F4）。
    pub fn select_line_difference(&self, backwards: bool) {
        let compared = self.fresh();
        let side = self.active.get_untracked();
        let Some(api) = self.pane(side).api() else { return };
        let spans = compared.comparison.inline(side);
        let Some(selection) = api.selections().last().copied() else { return };
        let (a, b) = (selection.anchor, selection.head);
        let (start, end) = ((a.line, a.column).min((b.line, b.column)), (a.line, a.column).max((b.line, b.column)));
        let found = if backwards {
            spans.iter().rev().find(|s| (s.line, s.columns.end) <= start).or(spans.last())
        } else {
            spans.iter().find(|s| (s.line, s.columns.start) >= end && (s.line, s.columns.end) != end).or(spans.first())
        };
        let Some(s) = found else { return };
        self.current.set(Some(s.hunk));
        api.set_selections(vec![EditorSelection::new(
            EditorPosition::new(s.line, s.columns.start),
            EditorPosition::new(s.line, s.columns.end),
        )]);
        self.reveal_rows(compared.comparison.row_of(side, s.line), 1);
    }

    // 文件

    /// 各栏一起换；没有路径的一栏清空成未命名文本。
    pub fn load_all(&self, paths: Vec<(Side, Option<PathBuf>)>) {
        let mut files = Vec::new();
        for (side, path) in paths {
            match path {
                Some(path) => files.push((side, path)),
                None => self.put(side, Document::default()),
            }
        }
        self.load(files);
    }

    pub fn load(&self, files: Vec<(Side, PathBuf)>) {
        let this = *self;
        this.say(tr("正在打开文件"));
        let paths: Vec<&Path> = files.iter().map(|f| f.1.as_path()).collect();
        if let Some(known) = self.app.known_choices(&paths) {
            self.choices.set(known);
        }
        let unpacker = self.app.unpacker(&self.choices.get_untracked(), &paths);
        let plugins = self.app.shared.plugins.with_untracked(|s| s.plugins.clone());
        let files: Vec<_> = self.app.encodings.with(|all| files.into_iter().map(|(side, path)| (side, all.get(&path).cloned(), path)).collect());
        this.start(async move {
            let reads = blocking(move || {
                let read = |(side, chosen, path): (Side, Option<ChosenEncoding>, PathBuf)| {
                    if let Some((pipeline, asked)) = &unpacker {
                        let text = plugins.unpack(pipeline, &path).and_then(|t| TextFile::decode(t.as_bytes()).map_err(|e| e.to_string()));
                        match (text, Stamp::of(&path)) {
                            (Ok(file), Ok(stamp)) => return (side, Ok((file, stamp, true)), path),
                            (Err(e), _) if *asked => return (side, Err(e), path),
                            // 自动找来的插件读不懂，就照平常的读。
                            _ => {}
                        }
                    }
                    let mut read = TextFile::load_as(&path, chosen.as_ref().map(|c| c.load.as_str()));
                    if let (Some(c), Ok((file, _))) = (chosen, &mut read)
                        && (file.encoding() != c.save || file.has_bom() != c.bom)
                    {
                        file.set_encoding(&c.save, c.bom);
                    }
                    (side, read.map(|(file, stamp)| (file, stamp, false)).map_err(|e| e.to_string()), path)
                };
                files.into_iter().map(read).collect::<Vec<_>>()
            });
            let read = match reads.await {
                Ok(read) => read,
                Err(e) => return this.fail(tr("无法打开文件"), e.to_string()).await,
            };
            let mut failed = Vec::new();
            for (side, result, path) in read {
                match result {
                    Ok((file, stamp, unpacked)) => {
                        this.put(side, Document { unpacked, ..Document::opened(path, file, stamp) });
                    }
                    Err(e) => failed.push(format!("{}\n{e}", path.display())),
                }
            }
            this.guess_table();
            this.focus();
            if failed.is_empty() {
                this.say("");
                this.opened().await;
                let same = this.fresh().comparison.significant() == 0;
                this.app.finished(same, Doc::Text(this)).await;
            } else {
                this.fail(tr("无法打开文件"), failed.join("\n")).await;
            }
        });
    }

    /// 全都打开后：记到最近的文件；换行符整个不同时问要不要忽略。
    async fn opened(&self) {
        let view = self.view.get_untracked();
        if view.scroll_to_first {
            self.first();
        }
        if view.scroll_to_first_inline {
            self.select_line_difference(false);
        }
        let documents: Vec<_> = self.sides().iter().map(|s| self.pane(*s).document.get_untracked()).collect();
        let paths: Option<Vec<String>> = documents.iter().map(|d| Some(d.path.as_ref()?.display().to_string())).collect();
        let Some(paths) = paths else { return };
        self.app.remember(paths);
        let whole = documents.iter().all(|d| !d.file.is_mixed_eol() && d.file.text.contains('\n'));
        let same = documents.windows(2).all(|d| d[0].file.eol() == d[1].file.eol());
        if !whole || same || self.options.with_untracked(|o| o.ignore_eol) {
            return;
        }
        let dialog = alert_dialog()
            .title(tr("几个文件的换行符不同"))
            .description(tr("每一行都会算作差异。这次比较要忽略换行符的不同吗？"))
            .action("ignore", tr("忽略"))
            .cancel("compare", tr("不忽略"));
        let answer = self.app.answer(dialog).await;
        if answer.as_deref() == Some("ignore") {
            self.options.update(|o| o.ignore_eol = true);
        }
    }

    /// 按 `load` 编码重新打开（与现在的不同时），以后按 `save` 编码保存。
    pub fn set_encoding(&self, side: Side, load: &str, save: &str, bom: bool) {
        let document = self.pane(side).document.get_untracked();
        let this = *self;
        let (load, save) = (load.to_owned(), save.to_owned());
        self.start(async move {
            if let Some(path) = document.path.clone().filter(|_| document.file.encoding() != load) {
                if !this.may_discard(&[side]).await {
                    return;
                }
                match TextFile::load_as(&path, Some(&load)) {
                    Ok((file, stamp)) => {
                        this.put(side, Document::opened(path, file, stamp));
                    }
                    Err(e) => return this.fail(tr("无法打开文件"), format!("{}\n{e}", path.display())).await,
                }
            }
            this.change_file(side, |file| file.set_encoding(&save, bom));
        });
    }

    /// 键盘回到活动窗格。
    pub fn focus(&self) {
        if let Some(api) = self.pane(self.active.get_untracked()).focused() {
            api.focus();
        }
    }

    fn put(&self, side: Side, document: Document) {
        let pane = self.pane(side);
        batch(|| {
            // 有字节认不出来的文件只能看。
            pane.read_only.set(document.file.is_lossy() || document.unpacked || pane.lock.get_untracked());
            pane.bookmarks.set(Vec::new());
            self.clear_sync();
            pane.language.set(None);
            pane.text.set(SharedString::from(document.file.text.clone()));
            pane.document.set(DocumentRef(Rc::new(document)));
            pane.caret.set((0, 0));
            self.current.set(None);
            self.history.forget();
        });
    }

    /// 选择文件打开。`None` 时从左到右依次选。
    pub fn open(&self, side: Option<Side>) {
        let this = *self;
        self.start(async move {
            for side in side.map_or(this.sides().to_vec(), |s| vec![s]) {
                if !this.may_discard(&[side]).await {
                    return;
                }
                let picked = file_dialog().title(fill!("打开{0}文件", [side_name(side)])).open_file().await;
                match picked {
                    Ok(Some(path)) => this.load(vec![(side, path)]),
                    Ok(None) => return,
                    Err(e) => return this.fail(tr("无法打开对话框"), e).await,
                }
            }
        });
    }

    /// 拖进 `side` 的文件；一次拖的个数与栏数相同时，从左到右各一个。
    pub fn dropped(&self, side: Side, paths: Vec<PathBuf>) {
        if paths.iter().any(|p| p.is_dir()) || paths.len() > self.sides().len() {
            return self.app.dropped(paths);
        }
        let this = *self;
        self.start(async move {
            let targets: Vec<(Side, PathBuf)> = if paths.len() == this.sides().len() {
                this.sides().iter().copied().zip(paths).collect()
            } else {
                paths.into_iter().take(1).map(|p| (side, p)).collect()
            };
            let sides: Vec<Side> = targets.iter().map(|t| t.0).collect();
            if this.may_discard(&sides).await {
                this.load(targets);
            }
        });
    }

    pub fn reload(&self) {
        let this = *self;
        self.start(async move {
            if !this.may_discard(this.sides()).await {
                return;
            }
            for &side in this.sides() {
                if let Some(path) = this.pane(side).document.with_untracked(|d| d.path.clone()) {
                    this.load(vec![(side, path)]);
                }
            }
        });
    }

    /// 重新加载别的程序改过的文件。
    pub fn reload_changed(&self) {
        // 合并要靠固定的原文，结束以后再看。
        if self.session_now().is_some() {
            return;
        }
        let changed = self.sides().iter().filter_map(|&side| {
            let document = self.pane(side).document.get_untracked();
            let path = document.path.clone()?;
            let stamp = Stamp::of(&path).ok()?;
            // 已经说过不要的，文件再变才重新问。
            let news = document.stamp.is_some_and(|s| s != stamp) && self.declined[side.index()].replace(Some(stamp)) != Some(stamp);
            news.then_some((side, path))
        });
        let changed: Vec<(Side, PathBuf)> = changed.collect();
        let this = *self;
        self.start(async move {
            for (side, path) in changed {
                let ask = this.view.with_untracked(|v| v.reload == Reload::Ask) || this.pane(side).modified.get_untracked();
                let body = fill!("{0}\n别的程序刚改过这个文件。", [path.display()]);
                if !ask || this.confirm(tr("重新加载文件？"), body, tr("重新加载")).await {
                    this.load(vec![(side, path)]);
                }
            }
        });
    }

    /// 把一段文字放进一栏，作为新的未命名文本。
    pub fn fill(&self, side: Side, text: &str) {
        if let Ok(file) = TextFile::decode(text.as_bytes()) {
            self.put(side, Document { file: Arc::new(file), ..Document::default() });
        }
    }

    /// 把冲突文件拆成的几份放进各栏。结果另外拼一份时三栏都只看不改，结果写回原来的文件。
    pub fn put_conflict(&self, path: PathBuf, stamp: Stamp, file: TextFile, parts: Conflicts) {
        let named = |kind: &str, name: &str| Some(if name.is_empty() { kind.to_owned() } else { fill!("{kind}：{name}", kind, name) });
        let part = |text: String, label| {
            let mut own = file.clone();
            own.text = text;
            Document { path: None, label, file: Arc::new(own), stamp: None, unpacked: false }
        };
        let locked = [(Side::Left, tr("对方的"), Some(parts.theirs)), (Side::Middle, tr("共同祖先"), parts.base)];
        for (side, kind, one) in locked {
            if let Some((name, text)) = one {
                self.pane(side).lock.set(true);
                self.put(side, part(text, named(kind, &name)));
            }
        }
        if self.view.with_untracked(|v| v.merge_apart) {
            let (name, text) = parts.ours;
            self.put(Side::Right, part(text, named(tr("自己的"), &name)));
            if self.begin_merge(Some(path)).is_some() {
                self.next_conflict(true);
            }
            return;
        }
        // 右边保存时写回原来的文件，所以一打开就算改过。
        self.put(Side::Right, Document::opened(path, file, stamp));
        self.pane(Side::Right).text.set(parts.ours.1.into());
    }

    pub fn swap(&self, one: Side, two: Side) {
        let (l, r) = (self.pane(one), self.pane(two));
        batch(|| {
            swap(l.document, r.document);
            swap(l.text, r.text);
            swap(l.read_only, r.read_only);
            swap(l.caret, r.caret);
            swap(l.lock, r.lock);
            swap(l.bookmarks, r.bookmarks);
            self.sync.update(|s| s.iter_mut().for_each(|p| p.swap(one.index(), two.index())));
            swap(l.language, r.language);
            self.current.set(None);
            self.history.forget();
        });
    }

    /// 保存改过的几栏。
    pub fn save(&self, sides: &[Side]) {
        let this = *self;
        let sides = sides.to_vec();
        self.start(async move {
            this.save_all(&sides).await;
        });
    }

    async fn save_all(&self, sides: &[Side]) -> bool {
        for &side in sides {
            if self.pane(side).modified.get_untracked() && !self.write(side, false).await {
                return false;
            }
        }
        true
    }

    pub fn save_as(&self, side: Side) {
        let this = *self;
        self.start(async move {
            this.write(side, true).await;
        });
    }

    /// 写盘。没有路径或 `elsewhere` 时先选位置。返回是否已保存。
    async fn write(&self, side: Side, elsewhere: bool) -> bool {
        let pane = self.pane(side);
        let document = pane.document.get_untracked();
        let text = pane.text.get_untracked();
        let path = match document.path.clone().filter(|_| !elsewhere) {
            Some(path) => {
                let changed = document.stamp.is_some() && Stamp::of(&path).ok() != document.stamp;
                if changed && !self.confirm(
                    tr("文件已被其他程序修改"),
                    fill!("{0}\n继续保存会覆盖那些修改。", [path.display()]),
                    tr("仍然覆盖"),
                ).await {
                    return false;
                }
                path
            }
            None => match file_dialog().title(tr("另存为")).file_name(pane.name()).save_file().await {
                Ok(Some(path)) => path,
                Ok(None) => return false,
                Err(e) => {
                    self.fail(tr("无法打开对话框"), e).await;
                    return false;
                }
            },
        };
        let Some((file, stamp)) = self.write_file(path.clone(), TextFile::clone(&document.file), text).await else { return false };
        pane.document.set(DocumentRef(Rc::new(Document::opened(path, file, stamp))));
        if let Some((folder, item)) = self.origin.get_untracked().filter(|_| !elsewhere) {
            folder.file_saved(&item);
        }
        true
    }

    /// 按设置留好备份，再把 `text` 用 `file` 的编码和换行符写进 `path`。
    pub(crate) async fn write_file(&self, path: PathBuf, mut file: TextFile, text: SharedString) -> Option<(TextFile, Stamp)> {
        if !self.app.back_up(&path).await {
            return None;
        }
        let keep = self.app.shared.files.with_untracked(|f| f.keep_times).then(|| std::fs::metadata(&path).and_then(|m| m.modified()).ok()).flatten();
        let to = path.clone();
        let written = blocking(move || {
            let mut stamp = file.save(&to, &text)?;
            if let Some(time) = keep {
                let kept = std::fs::File::options().write(true).open(&to).and_then(|f| f.set_modified(time));
                if kept.is_ok() {
                    stamp = Stamp::of(&to).map_err(nmerge_core::SaveError::Io)?;
                }
            }
            file.saved(&text);
            Ok::<_, nmerge_core::SaveError>((file, stamp))
        });
        let why = match written.await {
            Ok(Ok(done)) => {
                self.say(fill!("已保存 {0}", [path.display()]));
                self.app.log(fill!("文件已保存：{0}", [path.display()]));
                return Some(done);
            }
            Ok(Err(e)) => format!("{}\n{e}", path.display()),
            Err(e) => e.to_string(),
        };
        self.fail(tr("保存失败"), why).await;
        None
    }

    pub fn convert_eol(&self, eol: Eol) {
        self.change_file(self.active.get_untracked(), |file| file.set_eol(eol));
    }

    // 剪贴板和外部程序

    /// 复制选中的行，每行前面加行号。没有选区时是光标所在的行。
    pub fn copy_with_line_numbers(&self) {
        let pane = self.pane(self.active.get_untracked());
        let Some(s) = pane.focused().and_then(|a| a.selections().last().copied()) else { return };
        let (from, to) = (s.anchor.line.min(s.head.line), s.anchor.line.max(s.head.line));
        let width = (to + 1).to_string().len();
        let text = pane.text.get_untracked();
        let lines = text.split('\n').enumerate().skip(from as usize).take((to - from + 1) as usize);
        let _ = set_clipboard_text(lines.map(|(i, l)| format!("{:>width$}: {l}\n", i + 1)).collect::<String>());
    }

    /// 把选中差异的一侧复制到剪贴板。
    pub fn copy_difference_text(&self, side: Side) {
        let compared = self.fresh();
        let chosen = self.chosen(&compared);
        let lines = lines_of(&compared.source.texts[side.index()]);
        let text: String = chosen
            .iter()
            .flat_map(|&i| compared.comparison.hunks[i].range(side))
            .map(|l| format!("{}\n", lines[l as usize]))
            .collect();
        if chosen.is_empty() {
            self.say(tr("先选中一处差异"));
        } else {
            let _ = set_clipboard_text(text);
        }
    }

    /// 用系统默认程序打开活动窗格的文件；`folder` 时打开它所在的文件夹。
    pub fn open_outside(&self, folder: bool) {
        let path = self.pane(self.active.get_untracked()).document.with_untracked(|d| d.path.clone());
        let Some(path) = path.map(|p| std::path::absolute(&p).unwrap_or(p)) else { return };
        let this = *self;
        self.start(async move {
            let answer = if folder { reveal_path(path) } else { open_path(path) }.await;
            if let Err(e) = answer {
                this.fail(tr("无法打开"), e).await;
            }
        });
    }

    /// 几个文件的编码不同，而且选项要求算作不同。
    pub fn encodings_differ(&self) -> bool {
        let mut names = self.sides().iter().map(|s| self.pane(*s).document.with(|d| d.file.encoding_name()));
        let first = names.next();
        names.any(|n| Some(n) != first) && !self.options.with(|o| o.ignore_codepage)
    }

    /// 有没保存的修改，包括合并结果。
    pub fn has_changes(&self) -> bool {
        self.sides().iter().any(|s| self.pane(*s).modified.get()) || self.session.get().is_some_and(|s| s.is_modified())
    }

    // 询问

    /// 这几栏的修改可以丢掉吗：没改过，或用户已保存或放弃。
    pub async fn may_discard(&self, sides: &[Side]) -> bool {
        if !self.end_merge().await {
            return false;
        }
        let modified: Vec<Side> =
            sides.iter().copied().filter(|s| self.pane(*s).modified.get_untracked()).collect();
        if modified.is_empty() {
            return true;
        }
        let names: Vec<String> = modified.iter().map(|s| untracked(|| self.pane(*s).title())).collect();
        let dialog = alert_dialog()
            .title(tr("保存修改？"))
            .description(names.join("\n"))
            .action("save", tr("保存"))
            .destructive("discard", tr("不保存"))
            .cancel("cancel", tr("取消"));
        let answer = self.app.answer(dialog).await;
        match answer.as_deref() {
            Some("save") => self.save_all(&modified).await,
            Some("discard") => true,
            _ => false,
        }
    }

    pub async fn confirm(&self, title: &str, body: String, go: &str) -> bool {
        let dialog = alert_dialog()
            .title(title.to_owned())
            .description(body)
            .destructive("go", go.to_owned())
            .cancel("cancel", tr("取消"));
        let answer = self.app.answer(dialog).await;
        answer.as_deref() == Some("go")
    }

    pub async fn fail(&self, title: &str, body: String) {
        self.say(title.to_owned());
        self.app.tell(title.to_owned(), body).await;
    }

    pub fn say(&self, message: impl Into<SharedString>) {
        self.message.set(message.into());
    }
}

pub fn swap<T: Clone + PartialEq + 'static>(a: Signal<T>, b: Signal<T>) {
    let old = a.get_untracked();
    a.set(b.get_untracked());
    b.set(old);
}

/// 三栏各不相同。
pub fn conflict(h: &Hunk) -> bool {
    h.odd == Odd::All && !h.ignored
}

fn compare(source: Source) -> Compared {
    let eols = (!source.options.ignore_eol).then(|| source.eols());
    let [left, right, middle] = &source.texts;
    let ([read_as, align_as], trouble) =
        source.plugins.as_ref().map(|p| p.apply(&source.texts, Side::all(source.three))).unwrap_or_default();
    let context = Context { read_as, align_as, comments: source.comments, rules: source.rules.clone(), columns: source.columns.clone(), ..Context::default() };
    let comparison = if source.three {
        let eols = eols.map(|[l, r, m]| [l, m, r]);
        Comparison::three_way([left, middle, right], &source.options, eols, &source.sync.iter().map(|&[l, r, m]| [l, m, r]).collect::<Vec<_>>(), &context)
    } else {
        let context = Context {
            eols: eols.map(|[l, r, _]| [l, r]),
            sync: source.sync.iter().map(|&[l, r, _]| [l, r]).collect(),
            ..context
        };
        Comparison::with_context(left, right, &source.options, &context)
    };
    Compared { comparison: Arc::new(comparison), source, trouble }
}
