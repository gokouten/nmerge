//! 文件夹对比：状态和操作。界面在 `view`，对磁盘的改动在 `actions`。

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{MAIN_SEPARATOR_STR, PathBuf},
    sync::{Arc, atomic::Ordering::Relaxed},
    time::{Duration, Instant},
};

use nmerge_core::{Filter, FolderComparison, Item, Progress, Side, Status};
use nsh_base::{DataTable, data_table::DataTableApi};
use nsh_core::prelude::*;

use crate::{
    filter_files,
    app::{App, Doc, Kind, Origin, Shot},
    command::ToFile,
    store::{SIDES, side_name},
};

mod actions;
mod archive;
pub mod columns;
mod command;
pub mod filter;
mod menu;
mod rows;
pub mod settings;
mod view;

pub use archive::Pack;
pub use command::{BUTTONS, FolderCommand};
pub use menu::menu_bar;
use actions::Counts;
use nmerge_core::lang::{fill, tr};
pub use settings::{Expand, FolderSettings, Show};
pub use view::folder_view;

/// 认出同一个条目：重新比较后序号会变，这个不变。
/// 左侧的相对路径，加上是不是文件夹（各侧可能一个是文件、一个是同名文件夹）。
pub type Key = (String, bool);

pub fn key(item: &Item) -> Key {
    (item.paths[0].clone(), item.is_folder)
}

/// 正在比较时给界面看的数字。
#[derive(Clone, PartialEq, Default)]
pub struct Running {
    pub total: usize,
    pub done: usize,
    pub per_second: usize,
    pub current: String,
    pub paused: bool,
}

#[derive(Clone, Copy)]
pub struct Folder {
    pub app: App,
    /// 比较三个文件夹。
    pub three: bool,
    /// 按 [`Side::index`] 排，`read_only` 也是。
    pub roots: Signal<Vec<PathBuf>>,
    pub read_only: [Signal<bool>; 3],
    /// 代替路径显示的说明。
    pub captions: Signal<[Option<SharedString>; 3]>,
    pub result: Signal<Shot<FolderComparison>>,
    /// 列表里从上到下是哪些条目。
    pub rows: Memo<Shot<Vec<usize>>>,
    /// 展开的文件夹，按左侧相对路径。
    pub expanded: Signal<BTreeSet<String>>,
    /// 用户手工隐藏的条目。
    pub hidden: Signal<BTreeSet<Key>>,
    /// 过滤器栏里用着的条件，空的是全都要。
    pub wanted: Signal<String>,
    /// 正在过滤器栏里打字，列表的快捷键要让开。
    pub typing: Signal<bool>,
    /// 按它算出来不要的条目；`true` 是写明了排除的。
    unwanted: Signal<Option<Shot<BTreeMap<Key, bool>>>>,
    narrowing: Stored<u64>,
    /// 解开压缩包的文件夹，和它们原来的压缩包。
    archives: Stored<Vec<(PathBuf, PathBuf)>>,
    /// 选中的条目。
    pub selected: Signal<BTreeSet<usize>>,
    /// 键盘所在的条目。
    pub lead: Signal<Option<usize>>,
    /// 按住 Shift 选一段时的起点。
    anchor: Stored<Option<usize>>,
    /// 正在改名的条目。
    pub renaming: Signal<Option<usize>>,
    pub running: Signal<Option<Running>>,
    /// 正在动磁盘上的文件，这时不接受别的操作。
    pub busy: Signal<bool>,
    pub message: Signal<SharedString>,
    pub counts: Memo<Counts>,
    pub table: ComponentRef<DataTable>,
    owner: Owner,
    progress: Stored<Arc<Progress>>,
    generation: Stored<u64>,
    /// 等着重新读取的条目，和是不是已经有任务在处理。
    stale: Stored<BTreeSet<Key>>,
    updating: Stored<bool>,
}

impl PartialEq for Folder {
    fn eq(&self, other: &Folder) -> bool {
        self.result == other.result
    }
}

impl Folder {
    /// `all` 是两个或三个文件夹和是否只读，按画面从左到右。
    /// `archives` 是其中从压缩包解开来的文件夹，和原来的压缩包。
    pub fn new(app: App, all: Vec<(PathBuf, bool)>, archives: Vec<(PathBuf, PathBuf)>) -> Folder {
        let three = all.len() > 2;
        let mut roots = vec![PathBuf::new(); all.len()];
        let read_only = [false; 3].map(signal);
        for (side, (root, lock)) in Side::all(three).iter().zip(all) {
            roots[side.index()] = std::path::absolute(&root).unwrap_or(root);
            read_only[side.index()].set(lock);
        }
        let result = signal(Shot(Default::default()));
        let (expanded, hidden) = (signal(BTreeSet::new()), signal(BTreeSet::new()));
        let (wanted, unwanted) = (signal(String::new()), signal(None));
        let mut folder = Folder {
            app,
            three,
            roots: signal(roots),
            read_only,
            result,
            counts: computed(|| Counts::default()),
            rows: computed(move || {
                let result = result.get();
                let unwanted = unwanted.get();
                let unwanted = unwanted.as_ref().map(|u: &Shot<BTreeMap<Key, bool>>| &*u.0);
                Shot(app.shared.folder.with(|s| hidden.with(|h| expanded.with(|e| rows::rows(&result, s, e, h, unwanted)))).into())
            }),
            expanded,
            hidden,
            wanted,
            typing: signal(false),
            unwanted,
            narrowing: stored(0),
            archives: stored(archives),
            selected: signal(BTreeSet::new()),
            lead: signal(None),
            anchor: stored(None),
            renaming: signal(None),
            running: signal(None),
            busy: signal(false),
            message: signal(SharedString::default()),
            table: component_ref::<DataTable>(),
            captions: signal(Default::default()),
            owner: Owner::current(),
            progress: stored(Arc::default()),
            generation: stored(0),
            stale: stored(BTreeSet::new()),
            updating: stored(false),
        };
        folder.keep_narrowed();
        let counted = folder;
        folder.counts = computed(move || counted.count());
        // 选项变了，已有的结果就不对了。显示方面的设置不算。
        let options = computed(move || options(app, three));
        effect(move || {
            options.with(|_| ());
            untracked(|| folder.refresh());
        });
        folder
    }

    fn start(&self, task: impl Future<Output = ()> + 'static) {
        self.owner.run(|| drop(spawn(task)));
    }

    pub fn title(&self) -> String {
        let name = |r: &PathBuf| {
            let shown = self.shown_root(r);
            let name = shown.file_name().map_or_else(|| shown.display().to_string(), |name| name.to_string_lossy().into_owned());
            if name.is_empty() { tr("未命名").to_owned() } else { name }
        };
        let mut names: Vec<String> = self.roots.with(|r| self.sides().iter().map(|s| name(&r[s.index()])).collect());
        // 几个文件夹同名时只写一次。
        if names.iter().all(|n| *n == names[0]) {
            names.truncate(1);
        }
        names.join(" - ")
    }

    /// 有哪几侧，按画面从左到右。
    pub fn sides(&self) -> &'static [Side] {
        Side::all(self.three)
    }

    /// 各侧根文件夹的路径，按 [`Side::index`] 排。
    /// 路径栏上显示的。
    pub fn shown_title(&self, side: Side) -> String {
        if let Some(caption) = self.captions.with(|c| c[side.index()].clone()) {
            return caption.to_string();
        }
        Some(self.root_names()[side.index()].clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| tr("点这里选文件夹").to_owned())
    }

    /// 点路径栏：选一侧的文件夹。
    pub fn pick_root(&self, side: Side) {
        let this = *self;
        self.start(async move {
            match file_dialog().title(fill!("打开{0}文件夹", [side_name(side)])).open_folder().await {
                Ok(Some(path)) => this.change_root(side, path),
                Ok(None) => {}
                Err(e) => this.fail(tr("无法打开对话框"), e.to_string()).await,
            }
        });
    }

    /// 一侧换成别的文件夹，重新比较。
    pub fn change_root(&self, side: Side, root: PathBuf) {
        self.roots.update(|r| r[side.index()] = root);
        self.refresh();
    }

    pub fn root_names(&self) -> Vec<String> {
        self.roots.with(|r| r.iter().map(|r| self.shown_root(r).display().to_string()).collect())
    }

    /// 从压缩包解开的，写成压缩包的路径加上里面的位置。
    fn shown_root(&self, root: &PathBuf) -> PathBuf {
        let inside = |(folder, archive): &(PathBuf, PathBuf)| {
            let rest = root.strip_prefix(folder).ok()?;
            Some(if rest.as_os_str().is_empty() { archive.clone() } else { archive.join(rest) })
        };
        self.archives.with(|a| a.iter().find_map(inside)).unwrap_or_else(|| root.clone())
    }

    /// 列表里全部展开时从上到下有哪些条目。
    pub fn listed(&self) -> Vec<usize> {
        let result = self.result.get_untracked();
        let all: BTreeSet<String> = result.items.iter().filter(|i| i.is_folder).map(|i| i.paths[0].clone()).collect();
        let unwanted = self.unwanted.get_untracked();
        let unwanted = unwanted.as_ref().map(|u| &*u.0);
        self.app.shared.folder.with_untracked(|s| self.hidden.with_untracked(|h| rows::rows(&result, s, &all, h, unwanted)))
    }

    // 比较

    fn options(&self) -> nmerge_core::FolderOptions {
        untracked(|| options(self.app, self.three))
    }

    /// 从头比较（F5）。展开、选中和隐藏的条目都保留。
    pub fn refresh(&self) {
        self.stop();
        // 新建的比较还没有选好文件夹。
        if self.roots.with_untracked(|r| r.iter().any(|r| r.as_os_str().is_empty())) {
            return self.message.set(tr("请点上面的路径栏，选要比较的文件夹").into());
        }
        let generation = self.generation.get() + 1;
        self.generation.replace(generation);
        let progress = Arc::new(Progress::default());
        self.progress.replace(progress.clone());
        let (roots, options) = (self.roots.get_untracked(), self.options());
        let first = self.result.with_untracked(|r| r.items.is_empty());
        let started = Instant::now();
        let this = *self;
        batch(|| {
            self.running.set(Some(Running::default()));
            self.renaming.set(None);
            self.message.set(tr("正在比较").into());
        });
        self.watch(progress.clone(), generation, started);
        self.start(async move {
            let compared = blocking(move || FolderComparison::run(roots, &options, &progress)).await;
            if this.generation.get() != generation {
                return;
            }
            this.running.set(None);
            let compared = match compared {
                Ok(Ok(compared)) => compared,
                Ok(Err(e)) => return this.fail(tr("无法读取文件夹"), e.to_string()).await,
                Err(e) => return this.fail(tr("无法比较文件夹"), e.to_string()).await,
            };
            let names = untracked(|| this.root_names());
            let names = this.sides().iter().map(|s| names[s.index()].clone()).collect();
            batch(|| {
                this.show(compared);
                if first {
                    this.expand(this.app.shared.folder.with_untracked(|s| s.expand));
                }
                this.message.set(fill!("用时 {0} 毫秒", [started.elapsed().as_millis()]).into());
            });
            this.app.log(fill!("比较已完成，用时 {0} 毫秒", [started.elapsed().as_millis()]));
            this.app.remember(names);
            let same = this.result.with_untracked(|r| !r.items.iter().any(|i| i.is_difference()));
            this.app.finished(same, Doc::Folder(this)).await;
        });
    }

    /// 比较期间每隔一会儿把进度搬到界面上。
    fn watch(&self, progress: Arc<Progress>, generation: u64, started: Instant) {
        let this = *self;
        self.start(async move {
            loop {
                timer(Duration::from_millis(100)).await;
                if this.generation.get() != generation || this.running.with_untracked(|r| r.is_none()) {
                    return;
                }
                let done = progress.done.load(Relaxed);
                this.running.set(Some(Running {
                    total: progress.total.load(Relaxed),
                    done,
                    per_second: (done as f64 / started.elapsed().as_secs_f64().max(0.001)) as usize,
                    current: progress.current.lock().map(|c| c.clone()).unwrap_or_default(),
                    paused: progress.pause.load(Relaxed),
                }));
            }
        });
    }

    /// 停下正在进行的比较，已经比完的保留。
    pub fn stop(&self) {
        self.progress.with(|p| p.stop.store(true, Relaxed));
    }

    pub fn pause(&self, on: bool) {
        self.progress.with(|p| p.pause.store(on, Relaxed));
        self.running.update(|r| {
            if let Some(r) = r {
                r.paused = on;
            }
        });
    }

    /// 换上新的结果，选中的条目按路径找回来。
    fn show(&self, compared: FolderComparison) {
        let old = self.result.get_untracked();
        let keys = |set: Vec<usize>| -> BTreeSet<Key> { set.into_iter().filter_map(|i| old.items.get(i)).map(key).collect() };
        let selected = keys(self.selected.with_untracked(|s| s.iter().copied().collect()));
        let lead = keys(self.lead.get_untracked().into_iter().collect());
        let find = |keys: BTreeSet<Key>| -> BTreeSet<usize> {
            if keys.is_empty() {
                return BTreeSet::new();
            }
            (0..compared.items.len()).filter(|&i| keys.contains(&key(&compared.items[i]))).collect()
        };
        let row = self.lead.get_untracked().and_then(|i| self.row_of(i));
        let (selected, lead) = (find(selected), find(lead).first().copied());
        batch(|| {
            self.selected.set(selected);
            self.lead.set(lead);
            self.anchor.replace(lead);
            self.renaming.set(None);
            self.result.set(Shot(compared.into()));
        });
        // 原来那个没有了（删掉或改了名），键盘停在同一行，好接着往下处理。
        if let Some(row) = row.filter(|_| lead.is_none()) {
            let last = self.rows.with_untracked(|r| r.len()).saturating_sub(1);
            if let Some(item) = self.item_at(row.min(last)) {
                self.select(item);
            }
        }
        self.follow();
    }

    /// 重新读取并比较这些条目；磁盘上没有了的从列表里去掉。
    pub fn update(&self, items: impl IntoIterator<Item = Key>) {
        self.stale.with(|s| s.extend(items));
        if self.updating.replace(true) {
            return;
        }
        let this = *self;
        self.start(async move {
            loop {
                let keys = this.stale.with(std::mem::take);
                if keys.is_empty() {
                    break;
                }
                // 正在从头比较时不用管，它读到的就是新的内容。
                let mut compared = FolderComparison::clone(&this.result.get_untracked().0);
                let (options, generation) = (this.options(), this.generation.get());
                let updated = blocking(move || {
                    let items: Vec<usize> = (0..compared.items.len()).filter(|&i| keys.contains(&key(&compared.items[i]))).collect();
                    compared.update(&items, &options, &Progress::default());
                    compared
                });
                if let Ok(compared) = updated.await
                    && this.generation.get() == generation
                {
                    this.show(compared);
                }
            }
            this.updating.replace(false);
        });
    }

    /// 从这里打开的文件存盘了。
    pub fn file_saved(&self, path: &str) {
        self.update([(path.to_owned(), false)]);
    }

    pub fn swap(&self, a: Side, b: Side) {
        // 正在比较时结果还是旧方向的，换过来以后重新比。
        let running = self.running.with_untracked(|r| r.is_some());
        let mut compared = FolderComparison::clone(&self.result.get_untracked().0);
        compared.swap(a, b);
        let (l, r) = (self.read_only[a.index()], self.read_only[b.index()]);
        batch(|| {
            self.roots.update(|r| r.swap(a.index(), b.index()));
            let locked = l.get_untracked();
            l.set(r.get_untracked());
            r.set(locked);
            // 只在右侧的条目，左侧路径没变，选中和展开的都还对得上。
            self.result.set(Shot(compared.into()));
        });
        if running {
            self.refresh();
        }
    }

    // 选中和移动

    /// 键盘移到 `lead` 所在的行，列表滚过去。
    fn follow(&self) {
        let row = self.lead.get_untracked().and_then(|i| self.row_of(i));
        if let Some(api) = self.table.api::<DataTableApi>() {
            let selection = row.map(|row| {
                let mut s = nsh_base::data_table::DataTableSelection::default();
                s.row = Some(row as u32);
                s
            });
            api.select(selection);
        }
    }

    pub fn focus(&self) {
        if let Some(api) = self.table.api::<DataTableApi>() {
            api.focus();
        }
    }

    pub fn row_of(&self, item: usize) -> Option<usize> {
        self.rows.with_untracked(|r| r.iter().position(|&i| i == item))
    }

    pub fn item_at(&self, row: usize) -> Option<usize> {
        self.rows.with_untracked(|r| r.get(row).copied())
    }

    /// 只选中一个条目。
    pub fn select(&self, item: usize) {
        batch(|| {
            self.selected.set(BTreeSet::from([item]));
            self.lead.set(Some(item));
        });
        self.anchor.replace(Some(item));
    }

    /// 按住 Ctrl 点：加进来或去掉。
    pub fn toggle(&self, item: usize) {
        batch(|| {
            self.selected.update(|s| {
                if !s.remove(&item) {
                    s.insert(item);
                }
            });
            self.lead.set(Some(item));
        });
        self.anchor.replace(Some(item));
        self.follow();
    }

    /// 按住 Shift 点：从起点选到这里。
    pub fn select_to(&self, item: usize) {
        let from = self.anchor.get().and_then(|a| self.row_of(a)).unwrap_or(0);
        let Some(to) = self.row_of(item) else { return };
        let range = from.min(to)..=from.max(to);
        batch(|| {
            self.selected.set(self.rows.with_untracked(|r| r[range].iter().copied().collect()));
            self.lead.set(Some(item));
        });
        self.follow();
    }

    /// Shift+上下键：多选或少选一行。
    fn extend(&self, by: isize) {
        let row = self.lead.get_untracked().and_then(|i| self.row_of(i)).unwrap_or(0);
        if let Some(item) = row.checked_add_signed(by).and_then(|r| self.item_at(r)) {
            self.select_to(item);
        }
    }

    fn select_all(&self) {
        self.selected.set(self.rows.with_untracked(|r| r.iter().copied().collect()));
    }

    /// 跳到符合条件的条目并选中，必要时展开它的上级。
    pub fn jump(&self, item: Option<usize>) {
        let Some(item) = item else { return };
        let result = self.result.get_untracked();
        self.expanded.update(|e| {
            let mut at = result.items[item].parent;
            while let Some(p) = at {
                e.insert(result.items[p].paths[0].clone());
                at = result.items[p].parent;
            }
        });
        self.select(item);
        self.follow();
    }

    /// “下一处差异”会停下的条目，从上到下。收起的文件夹里的也算，文件夹本身不算，
    /// 除非里面没有列出别的（只有一侧才有而且没有往里看）。
    fn differences(&self) -> Vec<usize> {
        let result = self.result.get_untracked();
        let rows = self.listed();
        let stops = |&i: &usize| {
            let item = &result.items[i];
            item.is_difference() && (!item.is_folder || result.subtree(i).len() == 1)
        };
        rows.into_iter().filter(stops).collect()
    }

    /// `all` 里排在当前条目后面（或前面）的第一个。
    fn beside(&self, all: &[usize], forward: bool) -> Option<usize> {
        let Some(lead) = self.lead.get_untracked() else {
            return if forward { all.first() } else { all.last() }.copied();
        };
        if let Some(at) = all.iter().position(|&i| i == lead) {
            return if forward { all.get(at + 1) } else { at.checked_sub(1).map(|a| &all[a]) }.copied();
        }
        // 当前条目不在其中：按列表里的先后找。收起来的没有行号，用它露在外面的上级。
        let result = self.result.get_untracked();
        let row = |mut i: usize| loop {
            match (self.row_of(i), result.items[i].parent) {
                (Some(row), _) => break row,
                (None, Some(parent)) => i = parent,
                (None, None) => break 0,
            }
        };
        let here = row(lead);
        if forward {
            all.iter().copied().find(|&i| row(i) >= here)
        } else {
            all.iter().rev().copied().find(|&i| row(i) < here)
        }
    }

    // 展开

    pub fn is_expanded(&self, item: usize) -> bool {
        self.result.with(|r| r.items.get(item).is_some_and(|i| self.expanded.with(|e| e.contains(&i.paths[0]))))
    }

    pub fn fold(&self, item: usize, open: bool) {
        let path = self.result.with_untracked(|r| r.items[item].paths[0].clone());
        self.expanded.update(|e| {
            if open {
                e.insert(path);
            } else {
                e.remove(&path);
            }
        });
        self.follow();
    }

    /// 左右方向键：左收起，已经收起时到上级；右展开，已经展开时到第一个下级。
    fn fold_lead(&self, open: bool) {
        let Some(lead) = self.lead.get_untracked() else { return };
        let result = self.result.get_untracked();
        let item = &result.items[lead];
        let tree = self.app.shared.folder.with_untracked(|s| s.tree);
        let is_open = untracked(|| self.is_expanded(lead));
        if !tree {
            return;
        }
        if item.is_folder && open != is_open {
            self.fold(lead, open);
        } else if open {
            let below = self.row_of(lead).and_then(|r| self.item_at(r + 1));
            if let Some(child) = below.filter(|&i| result.items[i].parent == Some(lead)) {
                self.select(child);
                self.follow();
            }
        } else if let Some(parent) = item.parent {
            self.select(parent);
            self.follow();
        }
    }

    fn expand(&self, which: Expand) {
        let wanted = |i: &&Item| {
            i.is_folder
                && match which {
                    Expand::None => false,
                    Expand::All => true,
                    Expand::Different => i.is_difference(),
                    Expand::Identical => i.status == Status::Identical,
                }
        };
        self.expanded.set(self.result.with_untracked(|r| r.items.iter().filter(wanted).map(|i| i.paths[0].clone()).collect()));
        self.follow();
    }

    // 打开

    /// 双击或回车：文件夹展开或进入，文件在新标签里比较。各侧各选一个时互相比较。
    pub fn open(&self) {
        let chosen: Vec<usize> = self.selected.with_untracked(|s| s.iter().copied().collect());
        match chosen[..] {
            [one] => self.open_item(one),
            ref several if several.len() == self.sides().len() => match self.line_up(several) {
                Some(paths) => self.app.compare(paths),
                None => self.start(self.app.tell(tr("无法比较"), tr("请在每一侧各选一个，而且都是文件或都是文件夹。").to_owned())),
            },
            _ => {}
        }
    }

    /// 选中的几个条目怎样摆到各侧：每侧要有自己的那一个，而且同是文件或文件夹。
    fn line_up(&self, chosen: &[usize]) -> Option<Vec<(PathBuf, bool)>> {
        /// 依次给每一侧挑一个还没用过的，走不通就换一个。
        fn place(sides: &[Side], left: &[usize], fits: &impl Fn(usize, Side) -> bool) -> Option<Vec<usize>> {
            let [side, rest @ ..] = sides else { return Some(Vec::new()) };
            left.iter().filter(|&&i| fits(i, *side)).find_map(|&i| {
                let others: Vec<usize> = left.iter().copied().filter(|o| *o != i).collect();
                let mut found = place(rest, &others, fits)?;
                found.insert(0, i);
                Some(found)
            })
        }
        let result = self.result.get_untracked();
        if chosen.iter().any(|&i| result.items[i].is_folder != result.items[chosen[0]].is_folder) {
            return None;
        }
        let placed = place(self.sides(), chosen, &|i, side| result.items[i].exists(side))?;
        let one = |(&side, i): (&Side, usize)| (result.path(i, side), self.read_only[side.index()].get_untracked());
        Some(self.sides().iter().zip(placed).map(one).collect())
    }

    /// 选中的一个和它改名或移动以后的那个比较。
    fn open_moved(&self) {
        let Some(index) = self.selected.with_untracked(|s| s.first().copied()) else { return };
        let result = self.result.get_untracked();
        let item = &result.items[index];
        let one = |&side: &Side| {
            let path = match &item.moved[side.index()] {
                Some(moved) => Some(result.roots[side.index()].join(shown_path(moved))),
                None => item.exists(side).then(|| result.path(index, side)),
            };
            (path, self.read_only[side.index()].get_untracked())
        };
        self.app.open_entry(self.sides().iter().map(one).collect(), (*self, item.paths[0].clone()));
    }

    /// 选中的两个条目，同一侧的互相比较。
    fn open_crosswise(&self, side: Side) {
        let result = self.result.get_untracked();
        let locked = self.read_only[side.index()].get_untracked();
        self.app.compare(self.crosswise(side).into_iter().map(|i| (result.path(i, side), locked)).collect());
    }

    /// 能这样比较时是那两个条目，按列表里的先后。
    fn crosswise(&self, side: Side) -> Vec<usize> {
        let result = self.result.get_untracked();
        let chosen = untracked(|| self.chosen_in_order());
        match chosen[..] {
            [a, b] if [a, b].iter().all(|&i| result.items[i].exists(side)) && result.items[a].is_folder == result.items[b].is_folder => chosen,
            _ => Vec::new(),
        }
    }

    /// 选中的条目另开一个程序窗口比较。
    fn open_window(&self) {
        let result = self.result.get_untracked();
        let Some(index) = self.selected.with_untracked(|s| s.first().copied()) else { return };
        let paths: Vec<PathBuf> = self.sides().iter().filter(|s| result.items[index].exists(**s)).map(|s| result.path(index, *s)).collect();
        let started = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).args(paths).spawn());
        if let Err(e) = started {
            let this = *self;
            self.start(async move { this.fail(tr("无法打开新窗口"), e.to_string()).await });
        }
    }

    /// 用指定的方式比较选中的文件。
    pub fn open_as(&self, kind: Kind) {
        for index in self.selected.get_untracked() {
            if !self.result.with_untracked(|r| r.items[index].is_folder) {
                let (given, origin) = self.entry(index);
                self.app.show_files(kind, given, Some(origin), None);
            }
        }
    }

    /// 选中的文件按表格比较。看不出分隔符时各问各的。
    fn open_as_table(&self) {
        for index in self.selected.get_untracked() {
            if !self.result.with_untracked(|r| r.items[index].is_folder) {
                let (given, origin) = self.entry(index);
                self.app.show_table(given, origin);
            }
        }
    }

    pub fn open_item(&self, index: usize) {
        let result = self.result.get_untracked();
        let item = &result.items[index];
        if !item.is_folder {
            let (given, origin) = self.entry(index);
            self.app.open_entry(given, origin);
            return;
        }
        if self.app.shared.folder.with_untracked(|s| s.tree && s.include_subfolders) {
            self.fold(index, !untracked(|| self.is_expanded(index)));
            return;
        }
        let mut paths = result.roots.clone();
        for &side in self.sides() {
            paths[side.index()] = result.path(index, side);
        }
        let missing: Vec<Side> = self.sides().iter().copied().filter(|s| !item.exists(*s)).collect();
        let this = *self;
        self.start(async move {
            for side in missing {
                let path = &paths[side.index()];
                let body = fill!(
                    "{0}没有这个文件夹。要先建一个空的再打开吗？\n{1}",
                    [side_name(side),
                    path.display()]
                );
                if this.read_only[side.index()].get_untracked() || !this.app.ask(tr("创建文件夹？"), body, tr("创建")).await {
                    return;
                }
                if let Err(e) = std::fs::create_dir_all(path) {
                    return this.fail(tr("无法创建文件夹"), e.to_string()).await;
                }
            }
            this.enter(paths);
        });
    }

    /// 在这个标签里换成比较另外几个文件夹。
    fn enter(&self, roots: Vec<PathBuf>) {
        self.stop();
        batch(|| {
            self.roots.set(roots);
            self.result.set(Shot(Default::default()));
            self.selected.set(BTreeSet::new());
            self.lead.set(None);
            self.expanded.set(BTreeSet::new());
            self.hidden.set(BTreeSet::new());
        });
        self.refresh();
    }

    /// 退到上一级文件夹（Backspace）。
    fn up(&self) {
        // 压缩包的最上一层再往上，是压缩包所在的文件夹。
        let parent = |r: &PathBuf| self.shown_root(r).is_file().then(|| self.shown_root(r)).as_ref().unwrap_or(r).parent().map(PathBuf::from);
        let parents: Option<Vec<PathBuf>> = self.roots.with_untracked(|r| r.iter().map(parent).collect());
        if let Some(parents) = parents {
            self.enter(parents);
        }
    }

    /// 从文件夹里打开的文件要看的下一个。`path` 是现在这个的左侧相对路径。
    pub fn neighbour(&self, path: &str, to: ToFile) -> Option<usize> {
        let result = self.result.get_untracked();
        let rows = self.listed();
        let files: Vec<usize> = rows.into_iter().filter(|&i| !result.items[i].is_folder).collect();
        let at = files.iter().position(|&i| result.items[i].paths[0] == path);
        match to {
            ToFile::First => files.first(),
            ToFile::Last => files.last(),
            ToFile::Next => at.and_then(|a| files.get(a + 1)),
            ToFile::Previous => at.and_then(|a| files.get(a.checked_sub(1)?)),
        }
        .copied()
        .filter(|&i| result.items[i].paths[0] != path)
    }

    // 剪贴板

    /// 复制所有显示的列，制表符分隔。
    fn copy_columns(&self) {
        let roots = untracked(|| self.root_names());
        let shown = self.app.shared.folder.with_untracked(|s| s.shown_columns(self.three));
        let line = |cells: Vec<String>| cells.join("\t") + "\n";
        let mut text = line(shown.iter().map(|c| c.title()).collect());
        let result = self.result.get_untracked();
        for i in self.chosen_in_order() {
            text += &line(shown.iter().map(|c| columns::cell(c.kind, &result.items[i], &roots)).collect());
        }
        let _ = set_clipboard_text(text);
    }

    /// 选中的文件，每个是左右两个路径，没有的一侧是 `None`。补丁只比左右两侧。
    pub fn selected_files(&self) -> Vec<[Option<PathBuf>; 2]> {
        let result = self.result.get_untracked();
        let chosen = self.chosen_in_order().into_iter().filter(|&i| !result.items[i].is_folder);
        chosen.map(|i| SIDES.map(|s| result.items[i].exists(s).then(|| result.path(i, s)))).collect()
    }

    /// 选中的文件，连同选中的文件夹里的，每侧各有哪些。
    pub fn selected_texts(&self) -> [Vec<PathBuf>; 3] {
        let result = self.result.get_untracked();
        let chosen: BTreeSet<usize> = self.selected.with_untracked(|s| s.iter().flat_map(|&i| result.subtree(i)).collect());
        [Side::Left, Side::Right, Side::Middle].map(|s| {
            let files = chosen.iter().filter(|&&i| !result.items[i].is_folder && result.items[i].exists(s));
            files.map(|&i| result.path(i, s)).collect()
        })
    }

    pub fn update_selected(&self) {
        self.update(self.selected_keys());
    }

    /// 选中的条目，按列表里的先后；收起来的排在最后。
    fn chosen_in_order(&self) -> Vec<usize> {
        let mut chosen: Vec<usize> = self.selected.with_untracked(|s| s.iter().copied().collect());
        chosen.sort_by_key(|&i| self.row_of(i).unwrap_or(usize::MAX));
        chosen
    }

    /// 一个文件条目每侧的路径和是否只读，以及它从哪里来。
    pub fn entry(&self, index: usize) -> (Vec<(Option<PathBuf>, bool)>, Origin) {
        let result = self.result.get_untracked();
        let item = &result.items[index];
        let one = |s: &Side| (item.exists(*s).then(|| result.path(index, *s)), self.read_only[s.index()].get_untracked());
        (self.sides().iter().map(one).collect(), (*self, item.paths[0].clone()))
    }

    /// 选中的条目在这几侧的完整路径，按列表里的先后。
    fn chosen_paths(&self, sides: &[Side]) -> Vec<PathBuf> {
        let result = self.result.get_untracked();
        let mut paths = Vec::new();
        for i in self.chosen_in_order() {
            paths.extend(sides.iter().filter(|s| result.items[i].exists(**s)).map(|s| result.path(i, *s)));
        }
        paths
    }

    fn copy_paths(&self, sides: &[Side]) {
        let paths: Vec<String> = self.chosen_paths(sides).iter().map(|p| p.display().to_string()).collect();
        let _ = set_clipboard_text(paths.join("\n"));
    }

    fn copy_names(&self) {
        let result = self.result.get_untracked();
        let names: Vec<&str> = self.chosen_in_order().into_iter().map(|i| result.items[i].name()).collect();
        let _ = set_clipboard_text(names.join("\n"));
    }

    /// 用系统默认程序打开选中的那个，或打开它所在的文件夹。
    fn open_outside(&self, side: Side, folder: bool) {
        let Some(item) = self.selected.with_untracked(|s| s.first().copied()) else { return };
        let path = self.result.with_untracked(|r| r.path(item, side));
        let this = *self;
        self.start(async move {
            if let Err(e) = if folder { reveal_path(path) } else { open_path(path) }.await {
                this.fail(tr("无法打开"), e).await;
            }
        });
    }

    async fn fail(&self, title: &'static str, body: String) {
        self.message.set(title.into());
        self.app.tell(title, body).await;
    }
}

/// 比较用的全部选项。
fn options(app: App, three: bool) -> nmerge_core::FolderOptions {
    let mut options = app.shared.folder.with(|s| s.options(app.shared.options.get(), &filter_files::used_by(app.shared, &s.filter)));
    options.properties = app.shared.folder.with(|s| s.wanted_properties(three));
    options.plugins = app.shared.plugins.with(|p| p.plugins.clone());
    options.choices = app.choices.with(|all| all.clone());
    options.encodings = app.encodings.with(|all| all.iter().map(|(path, e)| (path.clone(), e.load.clone())).collect());
    options.rules = app.shared.rules.with(|r| r.ready());
    options.images = app.shared.image.with(|i| i.in_folders.then(|| (Filter::new(&i.patterns), i.threshold as f32)));
    options
}

/// 界面上显示的相对路径，用系统的分隔符。
pub fn shown_path(path: &str) -> String {
    path.replace('/', MAIN_SEPARATOR_STR)
}
