//! 应用状态和对它的全部修改。界面只读信号、调方法。

use std::{
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use nmerge_core::{
    CommentStyle, Comparison, Context, Edit, Eol, Eols, Hunk, Options, Side, Skip, Stamp, TextFile, copy_all, copy_hunk, copy_hunks, lines_of,
};
use nsh_base::{
    Editor,
    alert_dialog,
    editor::{EditorApi, EditorCommand, EditorEdit, EditorPosition, EditorRange, EditorSelection},
};
use nsh_core::prelude::*;

use crate::{
    app::App,
    folder::Folder,
    history::{EolStep, History},
    search::Find,
    settings,
    ui::{theme::{self, Palette}, tool_button::ToolSize},
};

pub const SIDES: [Side; 2] = [Side::Left, Side::Right];

pub fn side_name(side: Side) -> &'static str {
    match side {
        Side::Left => "左侧",
        Side::Right => "右侧",
    }
}

/// 一栏打开的文件。按指针比较，换一个 `Rc` 才算变化。
#[derive(Default)]
pub struct Document {
    /// 没有路径的是新建的未命名文本。
    pub path: Option<PathBuf>,
    pub file: Arc<TextFile>,
    pub stamp: Option<Stamp>,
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
            caret: signal((0, 0)),
            selection: signal(EditorSelection::default()),
            bookmarks: signal(Vec::new()),
            scroll_x: signal(0.0),
            language: signal(None),
            editor: component_ref::<Editor>(),
        }
    }

    pub fn api(&self) -> Option<Rc<EditorApi>> {
        self.editor.api::<EditorApi>()
    }

    /// 路径；未命名时为“未命名”。
    pub fn title(&self) -> String {
        self.document.with(|d| match &d.path {
            Some(p) => p.display().to_string(),
            None => "未命名".to_owned(),
        })
    }

    /// 文件名，用在标签和窗口标题里。
    pub fn name(&self) -> String {
        self.document.with(|d| {
            d.path
                .as_ref()
                .and_then(|p| p.file_name())
                .map_or_else(|| "未命名".to_owned(), |n| n.to_string_lossy().into_owned())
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
    pub texts: [SharedString; 2],
    /// 提供换行符。
    files: [Arc<TextFile>; 2],
    options: Options,
    comments: Option<CommentStyle>,
}

impl PartialEq for Source {
    fn eq(&self, other: &Self) -> bool {
        let same_files = self.files.iter().zip(&other.files).all(|(a, b)| Arc::ptr_eq(a, b));
        same_files && self.options == other.options && self.comments == other.comments && self.texts == other.texts
    }
}

impl Source {
    /// 每侧各个换行是哪种。
    pub fn eols(&self) -> [Eols; 2] {
        SIDES.map(|s| self.files[s.index()].eols(&self.texts[s.index()]))
    }
}

/// 一次对比及其依据。
#[derive(Clone, Default)]
pub struct Compared {
    pub comparison: Arc<Comparison>,
    pub source: Source,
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
    pub location_pane: bool,
    pub diff_pane: bool,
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
            location_pane: true,
            diff_pane: true,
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
    pub origin: Signal<Option<(Folder, String)>>,
    pub panes: [Pane; 2],
    pub active: Signal<Side>,
    pub options: Signal<Options>,
    pub view: Signal<ViewOptions>,
    pub compared: Signal<Compared>,
    /// 选中的差异。
    pub current: Signal<Option<usize>>,
    pub viewport: Signal<Viewport>,
    pub message: Signal<SharedString>,
    pub history: History,
    pub find: Find,
    pub font: Signal<SharedString>,
    pub palette: Signal<Palette>,
    /// 左栏占的宽度比例。
    pub split: Signal<f32>,
    pub panes_width: Signal<f32>,
    /// 合并模式（F9）：方向键不用按 Alt。
    pub merging: Signal<bool>,
    /// 每栏已知的滚动位置，用来分辨是用户滚的还是同步滚的。
    pub(crate) offsets: [Stored<Point<Points>>; 2],
    /// 正在带动另一栏滚动的是哪一栏，以及它上次滚动的时刻。
    pub(crate) leader: Stored<Option<(Side, Instant)>>,
    /// 已经约好稍后检查两栏是否对齐。
    pub(crate) settling: Stored<bool>,
    /// 现在藏起来的行，见“差异上下文”。
    pub skips: Signal<Vec<Skip>>,
    /// 所在的标签。后台任务归它管，见 [`Store::start`]。
    /// 用户说过不用重新加载的那一版。
    declined: [Stored<Option<Stamp>>; 2],
    pub(crate) owner: Owner,
    /// 后台对比的序号，旧结果作废。
    generation: Stored<u64>,
}

/// 两侧合计不超过这么多字节时，改动后立即对比；更大的放到后台。
const INSTANT: usize = 256 * 1024;

impl Store {
    pub fn new(app: App) -> Store {
        let store = Store {
            app,
            origin: signal(None),
            panes: [Pane::new(), Pane::new()],
            active: signal(Side::Left),
            options: app.shared.options,
            view: app.shared.view,
            compared: signal(Compared::default()),
            current: signal(None),
            viewport: signal(Viewport::default()),
            message: signal(SharedString::from("就绪")),
            history: History::new(),
            find: Find::new(),
            font: app.shared.font,
            palette: app.shared.palette,
            split: signal(0.5),
            panes_width: signal(0.0),
            merging: signal(false),
            offsets: [stored(Point::default()), stored(Point::default())],
            leader: stored(None),
            settling: stored(false),
            skips: signal(Vec::new()),
            declined: [stored(None), stored(None)],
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
            let context = store.view.with(|v| v.context);
            store.skips.set(store.compared.with(|c| context.map_or_else(Vec::new, |n| c.comparison.skips(n))));
        });
        store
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
        let documents = SIDES.map(|s| self.pane(s).document.get());
        let extension = |d: &DocumentRef| {
            let extension = d.path.as_ref()?.extension()?;
            CommentStyle::of_extension(&extension.to_string_lossy())
        };
        Source {
            texts: SIDES.map(|s| self.pane(s).text.get()),
            comments: documents.iter().find_map(extension),
            files: documents.map(|d| d.file.clone()),
            options: self.options.get(),
        }
    }

    fn recompare(&self, source: Source) {
        let generation = self.generation.get() + 1;
        self.generation.replace(generation);
        if source.texts[0].len() + source.texts[1].len() <= INSTANT {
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

    /// 选中第 `index` 处差异：两栏光标移到其首行，并滚动到可见处。
    pub fn go_to(&self, index: usize) {
        let compared = self.compared.get_untracked();
        let Some(hunk) = compared.comparison.hunks.get(index) else { return };
        self.current.set(Some(index));
        for side in SIDES {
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
    fn chosen(&self, compared: &Compared) -> Vec<usize> {
        let side = self.active.get_untracked();
        let comparison = &compared.comparison;
        let selection = self.pane(side).api().and_then(|a| a.selections().last().copied());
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

    /// 把选中的差异从 `from` 复制到另一侧；`advance` 时接着跳到下一处。
    pub fn copy(&self, from: Side, advance: bool) {
        let compared = self.fresh();
        let chosen = self.chosen(&compared);
        if chosen.is_empty() {
            self.say("先选中一处差异");
            return;
        }
        let texts = compared.source.texts.each_ref().map(|t| lines_of(t));
        let lines = [&texts[0][..], &texts[1][..]];
        let edits = match chosen.as_slice() {
            [one] => copy_hunk(&compared.comparison, lines, *one, from).into_iter().collect(),
            many => copy_hunks(&compared.comparison, lines, many.iter().copied(), from),
        };
        if self.apply(from.other(), edits) {
            self.copy_eols(&compared, &chosen, from);
            self.current.set(None);
            if advance {
                self.next(|_| true);
            }
        }
    }

    pub fn copy_everything(&self, from: Side) {
        let compared = self.fresh();
        let texts = compared.source.texts.each_ref().map(|t| lines_of(t));
        let chosen: Vec<usize> = (0..compared.comparison.hunks.len()).filter(|&i| !compared.comparison.hunks[i].ignored).collect();
        let edits = copy_all(&compared.comparison, [&texts[0], &texts[1]], from);
        if !edits.is_empty() && self.apply(from.other(), edits) {
            self.copy_eols(&compared, &chosen, from);
            self.current.set(None);
        }
    }

    /// 刚复制过去的行连换行符一起带过去，否则只差换行符的差异复制后还在。
    fn copy_eols(&self, compared: &Compared, chosen: &[usize], from: Side) {
        let eols = compared.source.eols();
        if compared.source.options.ignore_eol || eols[0] == eols[1] {
            return;
        }
        let to = from.other();
        let mut shift = 0;
        let copied: Vec<(u32, Vec<Eol>)> = chosen
            .iter()
            .map(|&i| {
                let h = &compared.comparison.hunks[i];
                let (source, target) = (h.range(from), h.range(to));
                let start = (target.start as i64 + shift) as u32;
                shift += source.len() as i64 - target.len() as i64;
                (start, source.map(|l| eols[from.index()].of_line(l as usize)).collect())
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
        pane.document.set(DocumentRef(Rc::new(Document { path: old.path.clone(), file: Arc::new(file), stamp: old.stamp })));
    }

    /// 在 `side` 的编辑器里执行编辑，一步撤销。
    fn apply(&self, side: Side, edits: Vec<Edit>) -> bool {
        let pane = self.pane(side);
        if pane.read_only.get_untracked() {
            self.say(format!("{}是只读的", side_name(side)));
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
        if let Some(api) = self.pane(self.active.get_untracked()).api() {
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

    /// 两栏一起换；没有路径的一栏清空成未命名文本。
    pub fn load_pair(&self, paths: [Option<PathBuf>; 2]) {
        let mut files = Vec::new();
        for (side, path) in SIDES.into_iter().zip(paths) {
            match path {
                Some(path) => files.push((side, path)),
                None => self.put(side, Document::default()),
            }
        }
        self.load(files);
    }

    pub fn load(&self, files: Vec<(Side, PathBuf)>) {
        let this = *self;
        this.say("正在打开文件");
        this.start(async move {
            let reads = blocking(move || {
                let read = |(side, path): (Side, PathBuf)| (side, TextFile::load(&path), path);
                files.into_iter().map(read).collect::<Vec<_>>()
            });
            let read = match reads.await {
                Ok(read) => read,
                Err(e) => return this.fail("无法打开文件", e.to_string()).await,
            };
            let mut failed = Vec::new();
            for (side, result, path) in read {
                match result {
                    Ok((file, stamp)) => {
                        this.put(side, Document { path: Some(path), file: Arc::new(file), stamp: Some(stamp) });
                    }
                    Err(e) => failed.push(format!("{}\n{e}", path.display())),
                }
            }
            this.focus();
            if failed.is_empty() {
                this.say("就绪");
                this.opened().await;
            } else {
                this.fail("无法打开文件", failed.join("\n")).await;
            }
        });
    }

    /// 两栏都打开后：记到最近的文件；换行符整个不同时问要不要忽略。
    async fn opened(&self) {
        let view = self.view.get_untracked();
        if view.scroll_to_first {
            self.first();
        }
        if view.scroll_to_first_inline {
            self.select_line_difference(false);
        }
        let documents = SIDES.map(|s| self.pane(s).document.get_untracked());
        let [Some(left), Some(right)] = documents.each_ref().map(|d| d.path.as_ref()) else { return };
        settings::remember(self.app.shared, [left, right].map(|p| p.display().to_string()));
        let [l, r] = &documents;
        let whole = !l.file.is_mixed_eol() && !r.file.is_mixed_eol() && l.file.eol() != r.file.eol();
        let lines = l.file.text.contains('\n') && r.file.text.contains('\n');
        if !whole || !lines || self.options.with_untracked(|o| o.ignore_eol) {
            return;
        }
        let dialog = alert_dialog()
            .title("两个文件的换行符不同")
            .description("每一行都会算作差异。这次比较要忽略换行符的不同吗？")
            .action("ignore", "忽略")
            .cancel("compare", "不忽略");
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
                        this.put(side, Document { path: Some(path), file: Arc::new(file), stamp: Some(stamp) });
                    }
                    Err(e) => return this.fail("无法打开文件", format!("{}\n{e}", path.display())).await,
                }
            }
            this.change_file(side, |file| file.set_encoding(&save, bom));
        });
    }

    /// 键盘回到活动窗格。
    pub fn focus(&self) {
        if let Some(api) = self.pane(self.active.get_untracked()).api() {
            api.focus();
        }
    }

    fn put(&self, side: Side, document: Document) {
        let pane = self.pane(side);
        batch(|| {
            // 有字节认不出来的文件只能看。
            pane.read_only.set(document.file.is_lossy() || pane.lock.get_untracked());
            pane.bookmarks.set(Vec::new());
            pane.language.set(None);
            pane.text.set(SharedString::from(document.file.text.clone()));
            pane.document.set(DocumentRef(Rc::new(document)));
            pane.caret.set((0, 0));
            self.current.set(None);
            self.history.forget();
        });
    }

    /// 选择文件打开。`None` 时依次选左、右两个。
    pub fn open(&self, side: Option<Side>) {
        let this = *self;
        self.start(async move {
            for side in side.map_or(SIDES.to_vec(), |s| vec![s]) {
                if !this.may_discard(&[side]).await {
                    return;
                }
                let picked = file_dialog().title(format!("打开{}文件", side_name(side))).open_file().await;
                match picked {
                    Ok(Some(path)) => this.load(vec![(side, path)]),
                    Ok(None) => return,
                    Err(e) => return this.fail("无法打开对话框", e).await,
                }
            }
        });
    }

    /// 拖进 `side` 的文件；一次拖两个就左右各一个。
    pub fn dropped(&self, side: Side, paths: Vec<PathBuf>) {
        if paths.iter().any(|p| p.is_dir()) {
            return self.app.dropped(paths);
        }
        let this = *self;
        self.start(async move {
            let targets: Vec<(Side, PathBuf)> = match <[PathBuf; 2]>::try_from(paths) {
                Ok([l, r]) => vec![(Side::Left, l), (Side::Right, r)],
                Err(paths) => paths.into_iter().take(1).map(|p| (side, p)).collect(),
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
            if !this.may_discard(&SIDES).await {
                return;
            }
            for side in SIDES {
                if let Some(path) = this.pane(side).document.with_untracked(|d| d.path.clone()) {
                    this.load(vec![(side, path)]);
                }
            }
        });
    }

    /// 重新加载别的程序改过的文件。
    pub fn reload_changed(&self) {
        let changed = SIDES.into_iter().filter_map(|side| {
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
                let body = format!("{}\n别的程序刚改过这个文件。", path.display());
                if !ask || this.confirm("重新加载文件？", body, "重新加载").await {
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

    pub fn swap(&self) {
        let [l, r] = self.panes;
        batch(|| {
            swap(l.document, r.document);
            swap(l.text, r.text);
            swap(l.read_only, r.read_only);
            swap(l.caret, r.caret);
            swap(l.lock, r.lock);
            swap(l.bookmarks, r.bookmarks);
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
                    "文件已被其他程序修改",
                    format!("{}\n继续保存会覆盖那些修改。", path.display()),
                    "仍然覆盖",
                ).await {
                    return false;
                }
                path
            }
            None => match file_dialog().title("另存为").file_name(pane.name()).save_file().await {
                Ok(Some(path)) => path,
                Ok(None) => return false,
                Err(e) => {
                    self.fail("无法打开对话框", e).await;
                    return false;
                }
            },
        };
        let settings = self.app.shared.files.get_untracked();
        if settings.backup_files {
            let (backup, original) = (settings.backup(), path.clone());
            let made = blocking(move || backup.make(&original)).await;
            let failed = match made {
                Ok(made) => made.err().map(|e| e.to_string()),
                Err(e) => Some(e.to_string()),
            };
            if let Some(e) = failed
                && !self.confirm("备份没有做成", format!("{}\n{e}", path.display()), "仍然保存").await
            {
                return false;
            }
        }
        let keep = settings.keep_times.then(|| std::fs::metadata(&path).and_then(|m| m.modified()).ok()).flatten();
        let mut file = TextFile::clone(&document.file);
        let (to, body) = (path.clone(), text.clone());
        let written = blocking(move || {
            let mut stamp = file.save(&to, &body)?;
            if let Some(time) = keep {
                let kept = std::fs::File::options().write(true).open(&to).and_then(|f| f.set_modified(time));
                if kept.is_ok() {
                    stamp = Stamp::of(&to).map_err(nmerge_core::SaveError::Io)?;
                }
            }
            file.saved(&body);
            Ok::<_, nmerge_core::SaveError>((file, stamp))
        })
        .await;
        match written {
            Ok(Ok((file, stamp))) => {
                self.say(format!("已保存 {}", path.display()));
                pane.document.set(DocumentRef(Rc::new(Document { path: Some(path), file: Arc::new(file), stamp: Some(stamp) })));
                if let Some((folder, item)) = self.origin.get_untracked().filter(|_| !elsewhere) {
                    folder.file_saved(&item);
                }
                true
            }
            Ok(Err(e)) => {
                self.fail("保存失败", format!("{}\n{e}", path.display())).await;
                false
            }
            Err(e) => {
                self.fail("保存失败", e.to_string()).await;
                false
            }
        }
    }

    pub fn convert_eol(&self, eol: Eol) {
        self.change_file(self.active.get_untracked(), |file| file.set_eol(eol));
    }

    // 剪贴板和外部程序

    /// 复制选中的行，每行前面加行号。没有选区时是光标所在的行。
    pub fn copy_with_line_numbers(&self) {
        let pane = self.pane(self.active.get_untracked());
        let Some(s) = pane.api().and_then(|a| a.selections().last().copied()) else { return };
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
            self.say("先选中一处差异");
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
                this.fail("无法打开", e).await;
            }
        });
    }

    /// 两个文件的编码不同，而且选项要求算作不同。
    pub fn encodings_differ(&self) -> bool {
        let [l, r] = SIDES.map(|s| self.pane(s).document.with(|d| d.file.encoding_name()));
        l != r && !self.options.with(|o| o.ignore_codepage)
    }

    // 询问

    /// 这几栏的修改可以丢掉吗：没改过，或用户已保存或放弃。
    pub async fn may_discard(&self, sides: &[Side]) -> bool {
        let modified: Vec<Side> =
            sides.iter().copied().filter(|s| self.pane(*s).modified.get_untracked()).collect();
        if modified.is_empty() {
            return true;
        }
        let names: Vec<String> = modified.iter().map(|s| untracked(|| self.pane(*s).title())).collect();
        let dialog = alert_dialog()
            .title("保存修改？")
            .description(names.join("\n"))
            .action("save", "保存")
            .destructive("discard", "不保存")
            .cancel("cancel", "取消");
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
            .cancel("cancel", "取消");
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

fn swap<T: Clone + PartialEq + 'static>(a: Signal<T>, b: Signal<T>) {
    let old = a.get_untracked();
    a.set(b.get_untracked());
    b.set(old);
}

fn compare(source: Source) -> Compared {
    let context = Context { eols: (!source.options.ignore_eol).then(|| source.eols()), comments: source.comments };
    let comparison = Comparison::with_context(&source.texts[0], &source.texts[1], &source.options, &context);
    Compared { comparison: Arc::new(comparison), source }
}
