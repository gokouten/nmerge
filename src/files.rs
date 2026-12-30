//! 图像比较和二进制比较共用的部分：几栏文件的打开、保存、撤销，和差异之间的跳转、复制。
//!
//! 文本比较的内容由编辑器管着，撤销和保存都绕不开它，所以仍在 `store` 里单独做。

use std::{path::{Path, PathBuf}, sync::Arc};

use nmerge_core::{Odd, Side, Stamp};
use nsh_base::alert_dialog;
use nsh_core::{access::file_url_path, prelude::*};

use crate::{
    app::{App, Doc, Origin, Shot},
    command::Command::{self, *},
    pane::{length, path_bar, splitter},
    path_menu::path_menu,
    status::{cell, divider, press, row, said, summary},
    store::{Reload, side_name, swap},
};
use nmerge_core::lang::{fill, tr};

/// 一种文件的内容，和怎么比较它。
pub trait Content: Default + Send + Sync + Sized + 'static {
    type Options: Clone + PartialEq + Default + Send + 'static;
    type Comparison: Default + Send + 'static;

    fn load(path: &Path) -> Result<(Self, Stamp), String>;
    /// 把 `side` 一栏写进 `path`；`same_file` 是写回原来的文件。
    fn save(&self, path: &Path, same_file: bool, side: Side, options: &Self::Options) -> Result<Stamp, String>;
    /// 各栏按 [`Side::index`] 排，两路时没有中间的。
    fn compare(contents: &[Arc<Self>], options: &Self::Options) -> Self::Comparison;
    /// 每处差异里谁和另外两栏不同。
    fn differences(comparison: &Self::Comparison) -> Vec<Odd>;
    /// 把几处差异从一栏复制到另一栏，返回后一栏的新内容。比较结果里要自己带着比较过的内容。
    fn copy(comparison: &Self::Comparison, chosen: &[usize], from: Side, to: (Side, &Self)) -> Self;
}

/// 按指针比较的内容。撤销回到存盘时的那一份，就算没改过。
pub struct Held<T>(pub Arc<T>);

impl<T> Clone for Held<T> {
    fn clone(&self) -> Self {
        Held(self.0.clone())
    }
}

impl<T> PartialEq for Held<T> {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl<T> std::ops::Deref for Held<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

/// 一栏。
pub struct Slot<T: 'static> {
    pub path: Signal<Option<PathBuf>>,
    pub content: Signal<Held<T>>,
    saved: Signal<Held<T>>,
    stamp: Stored<Option<Stamp>>,
    /// 外面改过、但用户说过不重新加载的那一次。
    declined: Stored<Option<Stamp>>,
    pub read_only: Signal<bool>,
    /// 代替路径显示的说明。
    pub caption: Signal<Option<SharedString>>,
}

impl<T> Clone for Slot<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> std::marker::Copy for Slot<T> {}

impl<T: Content> Slot<T> {
    fn new() -> Slot<T> {
        let empty = Held(Arc::new(T::default()));
        Slot {
            path: signal(None),
            content: signal(empty.clone()),
            saved: signal(empty),
            stamp: stored(None),
            declined: stored(None),
            read_only: signal(false),
            caption: signal(None),
        }
    }

    pub fn is_modified(&self) -> bool {
        self.content.get() != self.saved.get()
    }

    pub fn title(&self) -> String {
        if let Some(caption) = self.caption.get() {
            return caption.to_string();
        }
        self.path.with(|p| p.as_ref().map_or_else(|| tr("未命名").to_owned(), |p| p.display().to_string()))
    }

    pub fn name(&self) -> String {
        self.path.with(|p| match p.as_ref().and_then(|p| p.file_name()) {
            Some(name) => name.to_string_lossy().into_owned(),
            None => tr("未命名").to_owned(),
        })
    }
}

type Step<T> = (Side, Held<T>);

/// 并排的两个或三个文件。同一份才相等。
pub struct Files<T: Content> {
    pub app: App,
    pub three: bool,
    slots: [Slot<T>; 3],
    pub active: Signal<Side>,
    pub options: Signal<T::Options>,
    pub compared: Signal<Shot<T::Comparison>>,
    odds: Signal<Vec<Odd>>,
    /// 正在看第几处差异。
    pub current: Signal<Option<usize>>,
    /// 每次要把当前差异滚到眼前时加一。
    pub reveal: Signal<u32>,
    /// 改过之后重新比较完，要停在第几处。
    then: Stored<Option<usize>>,
    /// 改过之后还没比完。
    stale: Stored<bool>,
    undo: Signal<Vec<Step<T>>>,
    redo: Signal<Vec<Step<T>>>,
    pub message: Signal<SharedString>,
    /// 从哪个文件夹比较的哪个条目打开的。
    pub origin: Signal<Option<Origin>>,
    shares: Signal<[f32; 3]>,
    /// 各栏排开的方向上一共多长。
    length: Signal<f32>,
    owner: Owner,
    generation: Stored<u32>,
}

impl<T: Content> Clone for Files<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: Content> std::marker::Copy for Files<T> {}

impl<T: Content> PartialEq for Files<T> {
    fn eq(&self, other: &Self) -> bool {
        self.active == other.active
    }
}

impl<T: Content> Files<T> {
    pub fn new(app: App, three: bool, options: T::Options) -> Files<T> {
        let files = Files {
            app,
            three,
            slots: std::array::from_fn(|_| Slot::new()),
            active: signal(Side::Left),
            options: signal(options),
            compared: signal(Shot(Default::default())),
            odds: signal(Vec::new()),
            current: signal(None),
            reveal: signal(0),
            then: stored(None),
            stale: stored(false),
            undo: signal(Vec::new()),
            redo: signal(Vec::new()),
            message: signal(SharedString::default()),
            origin: signal(None),
            shares: signal(if three { [1.0 / 3.0; 3] } else { [0.5, 0.5, 0.0] }),
            length: signal(0.0),
            owner: Owner::current(),
            generation: stored(0),
        };
        effect(move || {
            let contents: Vec<_> = files.in_order().map(|s| files.slot(s).content.get().0).collect();
            let options = files.options.get();
            untracked(|| files.compare(contents, options));
        });
        files
    }

    pub fn sides(&self) -> &'static [Side] {
        Side::all(self.three)
    }

    /// 按 [`Side::index`] 排的各栏。
    fn in_order(&self) -> impl Iterator<Item = Side> + use<T> {
        [Side::Left, Side::Right, Side::Middle].into_iter().take(if self.three { 3 } else { 2 })
    }

    pub fn slot(&self, side: Side) -> Slot<T> {
        self.slots[side.index()]
    }

    fn beside(&self, side: Side, right: bool) -> Option<Side> {
        let at = self.sides().iter().position(|s| *s == side)?;
        self.sides().get(if right { at + 1 } else { at.checked_sub(1)? }).copied()
    }

    /// 与 `Store::route` 相同：三路时以活动窗格为准。
    fn route(&self, toward: Side) -> (Side, Side) {
        if !self.three {
            return (toward.other(), toward);
        }
        let (active, right) = (self.active.get(), toward == Side::Right);
        match self.beside(active, right) {
            Some(to) => (active, to),
            None => (self.beside(active, !right).unwrap_or(active), active),
        }
    }

    fn start(&self, task: impl Future<Output = ()> + 'static) {
        self.owner.run(|| drop(spawn(task)));
    }

    pub fn say(&self, message: impl Into<SharedString>) {
        self.message.set(message.into());
    }

    async fn fail(&self, title: &'static str, body: String) {
        self.say(title);
        self.app.tell(title, body).await;
    }

    // 比较

    fn compare(&self, contents: Vec<Arc<T>>, options: T::Options) {
        let mine = self.generation.get() + 1;
        self.generation.replace(mine);
        self.stale.replace(true);
        let this = *self;
        self.start(async move {
            let Ok(comparison) = blocking(move || T::compare(&contents, &options)).await else { return };
            // 比较期间又改过，等后面那次。
            if this.generation.get() != mine {
                return;
            }
            this.show(comparison);
        });
    }

    fn show(&self, comparison: T::Comparison) {
        self.stale.replace(false);
        batch(|| {
            let odds = T::differences(&comparison);
            let next = self.then.replace(None);
            let stay = next.or(self.current.get_untracked());
            self.current.set(stay.filter(|_| !odds.is_empty()).map(|i| i.min(odds.len() - 1)));
            self.odds.set(odds);
            self.compared.set(Shot(comparison.into()));
            if next.is_some() {
                self.reveal.update(|n| *n += 1);
            }
        });
    }

    fn contents(&self) -> Vec<Arc<T>> {
        self.in_order().map(|s| self.slot(s).content.get_untracked().0).collect()
    }

    /// 等不及后台时当场比完。复制要靠最新的结果。
    fn settle(&self) {
        if self.stale.get() {
            self.generation.replace(self.generation.get() + 1);
            self.show(T::compare(&self.contents(), &self.options.get_untracked()));
        }
    }

    pub fn differences(&self) -> usize {
        self.odds.with(|o| o.len())
    }

    pub fn go_to(&self, index: usize) {
        batch(|| {
            self.current.set(Some(index));
            self.reveal.update(|n| *n += 1);
        });
    }

    fn travel(&self, forward: bool, keep: impl Fn(Odd) -> bool) {
        let at = self.current.get_untracked();
        let found = self.odds.with_untracked(|odds| {
            let fits = |i: &usize| keep(odds[*i]);
            if forward {
                (at.map_or(0, |a| a + 1)..odds.len()).find(fits)
            } else {
                (0..at.unwrap_or(odds.len())).rev().find(fits)
            }
        });
        match found {
            Some(index) => self.go_to(index),
            None => self.say(if forward { tr("后面没有差异了") } else { tr("前面没有差异了") }),
        }
    }

    // 修改

    /// 换掉一栏的内容，可以撤销。
    pub fn change(&self, side: Side, content: T) {
        self.put_change(side, Held(Arc::new(content)));
    }

    fn put_change(&self, side: Side, content: Held<T>) {
        let slot = self.slot(side);
        if slot.read_only.get_untracked() {
            return self.say(fill!("{0}是只读的", [side_name(side)]));
        }
        batch(|| {
            self.undo.update(|u| u.push((side, slot.content.get_untracked())));
            self.redo.update(|r| r.clear());
            slot.content.set(content);
        });
    }

    fn step(&self, from: Signal<Vec<Step<T>>>, to: Signal<Vec<Step<T>>>) {
        let mut taken = None;
        from.update(|f| taken = f.pop());
        let Some((side, content)) = taken else { return };
        batch(|| {
            let slot = self.slot(side);
            to.update(|t| t.push((side, slot.content.get_untracked())));
            slot.content.set(content);
            self.active.set(side);
        });
    }

    /// 复制几处差异；`advance` 时停到下一处。
    fn copy(&self, chosen: &[usize], (from, to): (Side, Side), advance: bool) {
        if chosen.is_empty() {
            return;
        }
        let target = self.slot(to).content.get_untracked();
        let changed = self.compared.with_untracked(|c| T::copy(c, chosen, from, (to, &target)));
        // 复制过的那处消失以后，后一处就排在它的位置上。
        self.then.replace(chosen.first().copied().filter(|_| advance));
        if !advance {
            self.current.set(None);
        }
        self.change(to, changed);
    }

    /// 左、右哪一边单独改过，就把那一边的改动收进中间；两边都改过的留着。
    fn auto_merge(&self) {
        let mut contents = self.contents();
        let mut middle = self.slot(Side::Middle).content.get_untracked();
        let mut taken = 0;
        for from in [Side::Left, Side::Right] {
            // 收进一边以后，另一边的差异位置可能变了，要重新比。
            let comparison = T::compare(&contents, &self.options.get_untracked());
            let odds = T::differences(&comparison);
            // 只有中间不同，就是两边改得一样，取哪边都行。
            let fits = |o: &Odd| *o == Odd::One(from) || *o == Odd::One(Side::Middle);
            let chosen: Vec<usize> = (0..odds.len()).filter(|i| fits(&odds[*i])).collect();
            if !chosen.is_empty() {
                taken += chosen.len();
                middle = Held(Arc::new(T::copy(&comparison, &chosen, from, (Side::Middle, &middle))));
                contents[Side::Middle.index()] = middle.0.clone();
            }
        }
        if taken > 0 {
            self.put_change(Side::Middle, middle);
        }
        self.say(fill!("自动合并了 {taken} 处", taken));
    }

    fn copy_current(&self, route: (Side, Side), advance: bool) {
        match self.current.get_untracked() {
            Some(current) => self.copy(&[current], route, advance),
            None => self.travel(true, |_| true),
        }
    }

    // 打开

    /// 各栏一起打开；没有路径的一栏是空的。
    pub fn load(&self, all: Vec<(Side, Option<PathBuf>)>) {
        let this = *self;
        this.say(tr("正在打开文件"));
        this.start(async move {
            let read = |(side, path): (Side, Option<PathBuf>)| {
                let loaded = path.as_ref().map(|p| T::load(p));
                (side, path, loaded)
            };
            let all = match blocking(move || all.into_iter().map(read).collect::<Vec<_>>()).await {
                Ok(all) => all,
                Err(e) => return this.fail(tr("无法打开文件"), e.to_string()).await,
            };
            let mut failed = Vec::new();
            batch(|| {
                for (side, path, loaded) in all {
                    match loaded {
                        None => this.put(side, None, T::default(), None),
                        Some(Ok((content, stamp))) => this.put(side, path, content, Some(stamp)),
                        Some(Err(e)) => failed.push(format!("{}\n{e}", path.unwrap_or_default().display())),
                    }
                }
            });
            if !failed.is_empty() {
                return this.fail(tr("无法打开文件"), failed.join("\n")).await;
            }
            this.say("");
            let paths: Option<Vec<String>> =
                this.sides().iter().map(|s| Some(this.slot(*s).path.get_untracked()?.display().to_string())).collect();
            if let Some(paths) = paths {
                this.app.remember(paths);
            }
            this.settle();
            if let Some(doc) = untracked(|| this.app.doc()) {
                this.app.finished(this.odds.with_untracked(|o| o.is_empty()), doc).await;
            }
        });
    }

    fn put(&self, side: Side, path: Option<PathBuf>, content: T, stamp: Option<Stamp>) {
        let slot = self.slot(side);
        let content = Held(Arc::new(content));
        slot.path.set(path);
        slot.saved.set(content.clone());
        slot.content.set(content);
        slot.stamp.replace(stamp);
        self.current.set(None);
        self.forget();
    }

    fn forget(&self) {
        self.undo.set(Vec::new());
        self.redo.set(Vec::new());
    }

    pub fn paths(&self) -> Vec<Option<PathBuf>> {
        self.sides().iter().map(|s| self.slot(*s).path.get()).collect()
    }

    fn open(&self, side: Side) {
        let this = *self;
        self.start(async move {
            if !this.may_discard(&[side]).await {
                return;
            }
            match file_dialog().title(fill!("打开{0}文件", [side_name(side)])).open_file().await {
                Ok(Some(path)) => this.load(vec![(side, Some(path))]),
                Ok(None) => {}
                Err(e) => this.fail(tr("无法打开对话框"), e).await,
            }
        });
    }

    /// 拖进 `side` 的文件；一次拖的个数与栏数相同时，从左到右各一个。
    pub fn dropped(&self, side: Side, paths: Vec<PathBuf>) {
        let all = paths.len() == self.sides().len();
        if paths.iter().any(|p| p.is_dir()) || paths.len() > 1 && !all {
            return self.app.dropped(paths);
        }
        let targets: Vec<Side> = if all { self.sides().to_vec() } else { vec![side] };
        let this = *self;
        self.start(async move {
            if this.may_discard(&targets).await {
                this.load(targets.into_iter().zip(paths.into_iter().map(Some)).collect());
            }
        });
    }

    fn opened(&self) -> Vec<(Side, Option<PathBuf>)> {
        let sides = self.sides().iter().map(|s| (*s, self.slot(*s).path.get_untracked()));
        sides.filter(|(_, p)| p.is_some()).collect()
    }

    fn reload(&self) {
        let this = *self;
        self.start(async move {
            if this.may_discard(this.sides()).await {
                this.load(this.opened());
            }
        });
    }

    /// 重新加载别的程序改过的文件。
    pub fn reload_changed(&self) {
        let changed: Vec<_> = self
            .opened()
            .into_iter()
            .filter(|(side, path)| {
                let slot = self.slot(*side);
                let now = path.as_ref().and_then(|p| Stamp::of(p).ok());
                now.is_some() && slot.stamp.get() != now && slot.declined.replace(now) != now
            })
            .collect();
        let this = *self;
        self.start(async move {
            for (side, path) in changed {
                let modified = untracked(|| this.slot(side).is_modified());
                let ask = modified || this.app.shared.view.with_untracked(|v| v.reload == Reload::Ask);
                let body = fill!("{0}\n别的程序刚改过这个文件。", [path.as_deref().unwrap_or(Path::new("")).display()]);
                if !ask || this.app.ask(tr("重新加载文件？"), body, tr("重新加载")).await {
                    this.load(vec![(side, path)]);
                }
            }
        });
    }

    fn swap(&self, one: Side, two: Side) {
        let (a, b) = (self.slot(one), self.slot(two));
        batch(|| {
            swap(a.path, b.path);
            swap(a.content, b.content);
            swap(a.saved, b.saved);
            swap(a.read_only, b.read_only);
            a.stamp.replace(b.stamp.replace(a.stamp.get()));
            self.current.set(None);
            self.forget();
        });
    }

    // 保存

    async fn save_all(&self, sides: &[Side]) -> bool {
        for &side in sides {
            if untracked(|| self.slot(side).is_modified()) && !self.write(side, false).await {
                return false;
            }
        }
        true
    }

    fn save(&self, sides: &[Side], elsewhere: bool) {
        let (this, sides) = (*self, sides.to_vec());
        self.start(async move {
            if elsewhere {
                this.write(sides[0], true).await;
            } else {
                this.save_all(&sides).await;
            }
        });
    }

    async fn write(&self, side: Side, elsewhere: bool) -> bool {
        let slot = self.slot(side);
        let old = slot.path.get_untracked();
        let path = match old.clone().filter(|_| !elsewhere) {
            Some(path) => {
                let body = fill!("{0}\n继续保存会覆盖那些修改。", [path.display()]);
                let changed = Stamp::of(&path).ok() != slot.stamp.get();
                if changed && !self.app.ask(tr("文件已被其他程序修改"), body, tr("仍然覆盖")).await {
                    return false;
                }
                path
            }
            None => match file_dialog().title(tr("另存为")).file_name(untracked(|| slot.name())).save_file().await {
                Ok(Some(path)) => path,
                Ok(None) => return false,
                Err(e) => {
                    self.fail(tr("无法打开对话框"), e).await;
                    return false;
                }
            },
        };
        if !self.app.back_up(&path).await {
            return false;
        }
        let content = slot.content.get_untracked();
        let (to, writing, same) = (path.clone(), content.0.clone(), old.as_ref() == Some(&path));
        let keep = self.app.shared.files.with_untracked(|f| f.keep_times);
        let options = self.options.get_untracked();
        let written = blocking(move || {
            let time = keep.then(|| std::fs::metadata(&to).and_then(|m| m.modified()).ok()).flatten();
            let stamp = writing.save(&to, same, side, &options)?;
            let Some(time) = time else { return Ok(stamp) };
            let kept = std::fs::File::options().write(true).open(&to).and_then(|f| f.set_modified(time));
            if kept.is_ok() { Stamp::of(&to).map_err(|e| e.to_string()) } else { Ok(stamp) }
        });
        let why = match written.await {
            Ok(Ok(stamp)) => {
                self.say(fill!("已保存 {0}", [path.display()]));
                self.app.log(fill!("文件已保存：{0}", [path.display()]));
                batch(|| {
                    slot.path.set(Some(path));
                    slot.stamp.replace(Some(stamp));
                    slot.saved.set(content);
                });
                if let Some((folder, item)) = self.origin.get_untracked().filter(|_| !elsewhere) {
                    folder.file_saved(&item);
                }
                return true;
            }
            Ok(Err(e)) => format!("{}\n{e}", path.display()),
            Err(e) => e.to_string(),
        };
        self.fail(tr("保存失败"), why).await;
        false
    }

    pub fn has_changes(&self) -> bool {
        self.sides().iter().any(|s| self.slot(*s).is_modified())
    }

    /// 这几栏的修改可以丢掉吗：没改过，或用户已保存或放弃。
    pub async fn may_discard(&self, sides: &[Side]) -> bool {
        let modified: Vec<Side> = sides.iter().copied().filter(|s| untracked(|| self.slot(*s).is_modified())).collect();
        if modified.is_empty() {
            return true;
        }
        let names: Vec<String> = modified.iter().map(|s| untracked(|| self.slot(*s).title())).collect();
        let dialog = alert_dialog()
            .title(tr("保存修改？"))
            .description(names.join("\n"))
            .action("save", tr("保存"))
            .destructive("discard", tr("不保存"))
            .cancel("cancel", tr("取消"));
        match self.app.answer(dialog).await.as_deref() {
            Some("save") => self.save_all(&modified).await,
            Some("discard") => true,
            _ => false,
        }
    }

    // 命令

    pub fn enabled(&self, command: Command) -> bool {
        let any = || self.differences() > 0;
        let writable = |s: Side| any() && !self.slot(s).read_only.get();
        match command {
            // 两路时没有中间一栏。
            OpenSide(Side::Middle) | SaveSide(Side::Middle) | SaveAs(Side::Middle) | ReadOnly(Side::Middle)
            | NextOnly(_) | PreviousOnly(_) | NextBetween(..) | PreviousBetween(..) | NextConflict | PreviousConflict
            | AutoMerge | SwapPanes(Side::Middle, _) | SwapPanes(_, Side::Middle)
                if !self.three => false,
            OpenSide(_) | SaveAs(_) | ReadOnly(_) | SwapPanes(..) | NextPane | Refresh => true,
            Save => self.has_changes(),
            SaveSide(s) => self.slot(s).is_modified(),
            Undo => self.undo.with(|u| !u.is_empty()),
            Redo => self.redo.with(|r| !r.is_empty()),
            Reload => self.paths().iter().any(|p| p.is_some()),
            Next | Previous | First | Last | NextOnly(_) | PreviousOnly(_) | NextBetween(..) | PreviousBetween(..)
            | NextConflict | PreviousConflict => any(),
            Current => self.current.get().is_some(),
            CopyFrom(s) | CopyAndAdvance(s) | CopyAll(s) => writable(self.route(s.other()).1),
            CopyBetween(_, to) => writable(to),
            AutoMerge => writable(Side::Middle),
            CopyIntoActive(s) => {
                let active = self.active.get();
                self.beside(active, s == Side::Right).is_some() && writable(active)
            }
            OpenOutside { .. } => self.slot(self.active.get()).path.with(|p| p.is_some()),
            ToFile(_) => self.origin.with(|o| o.is_some()),
            _ => false,
        }
    }

    pub fn checked(&self, command: Command) -> Option<bool> {
        match command {
            ReadOnly(side) => Some(self.slot(side).read_only.get()),
            _ => None,
        }
    }

    pub fn run(&self, command: Command) {
        self.settle();
        let route = |s: Side| untracked(|| self.route(s.other()));
        let all: Vec<usize> = (0..self.odds.with_untracked(|o| o.len())).collect();
        let only = |s: Side| move |o: Odd| o == Odd::One(s);
        let between = |a: Side, b: Side| move |o: Odd| matches!(o, Odd::All) || o == Odd::One(a) || o == Odd::One(b);
        match command {
            OpenSide(side) => self.open(side),
            Save => self.save(self.sides(), false),
            SaveSide(side) => self.save(&[side], false),
            SaveAs(side) => self.save(&[side], true),
            ReadOnly(side) => self.slot(side).read_only.update(|r| *r = !*r),
            SwapPanes(a, b) => self.swap(a, b),
            NextPane => {
                let next = self.beside(self.active.get_untracked(), true).unwrap_or(Side::Left);
                self.active.set(next);
            }
            Refresh => self.compare(self.contents(), self.options.get_untracked()),
            AutoMerge => self.auto_merge(),
            Undo => self.step(self.undo, self.redo),
            Redo => self.step(self.redo, self.undo),
            Reload => self.reload(),
            Next => self.travel(true, |_| true),
            Previous => self.travel(false, |_| true),
            First => self.go_to(0),
            Last => self.go_to(all.len() - 1),
            Current => self.reveal.update(|n| *n += 1),
            NextOnly(s) => self.travel(true, only(s)),
            PreviousOnly(s) => self.travel(false, only(s)),
            NextBetween(a, b) => self.travel(true, between(a, b)),
            PreviousBetween(a, b) => self.travel(false, between(a, b)),
            NextConflict => self.travel(true, |o| o == Odd::All),
            PreviousConflict => self.travel(false, |o| o == Odd::All),
            CopyFrom(s) => self.copy_current(route(s), false),
            CopyAndAdvance(s) => self.copy_current(route(s), true),
            CopyBetween(from, to) => self.copy_current((from, to), false),
            CopyAll(s) => self.copy(&all, route(s), false),
            CopyIntoActive(s) => {
                let active = self.active.get_untracked();
                if let Some(from) = self.beside(active, s == Side::Right) {
                    self.copy_current((from, active), false);
                }
            }
            OpenOutside { folder } => {
                let Some(path) = self.slot(self.active.get_untracked()).path.get_untracked() else { return };
                let this = *self;
                self.start(async move {
                    if let Err(e) = if folder { reveal_path(path) } else { open_path(path) }.await {
                        this.fail(tr("无法打开"), e).await;
                    }
                });
            }
            ToFile(to) => self.app.to_file(to),
            _ => {}
        }
    }
}

/// 各栏从左到右排开：上面是路径，下面是这一栏的状态，`body` 是中间的内容。
pub fn columns<T: Content>(
    files: Files<T>,
    body: impl Fn(Side) -> AnyElement,
    status: impl Fn(Side) -> AnyElement,
) -> impl IntoElement {
    let mut all = Vec::new();
    for &side in files.sides() {
        if let Some(left) = files.beside(side, false) {
            all.push(splitter(files.app, files.shares, move || files.length.get_untracked(), left, side).into_element());
        }
        let slot = files.slot(side);
        let locked = cell(move || SharedString::from(if slot.read_only.get() { tr("只读") } else { "" })).w(px(28.0));
        all.push(
            view()
                .flex_1()
                .flex_grow(move || files.shares.with(|s| s[side.index()]))
                .min_w(px(0.0))
                .min_h(px(0.0))
                .on_file_drop(move |e: &FileDropEvent| {
                    files.dropped(side, e.uris.iter().filter_map(|u| file_url_path(u)).collect());
                })
                .child(path_bar(
                    side,
                    move || slot.title(),
                    move || slot.is_modified(),
                    move || files.active.get() == side,
                    move || files.open(side),
                    move || {
                        path_menu(files.app, side, |doc| match doc {
                            Doc::Image(i) => i.files.active == files.active,
                            Doc::Binary(b) => b.files.active == files.active,
                            _ => false,
                        });
                    },
                ))
                .child(body(side))
                .child(
                    row()
                        .child(view().flex_1().min_w(px(0.0)).child(status(side)))
                        .child(divider())
                        .child(press("只读", locked, move || ReadOnly(side).run(files.app))),
                )
                .into_element(),
        );
    }
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .style_when(move || !files.app.shared.view.with(|v| v.stacked), |s| s.flex_row())
        .on_layout(move |b: &Bounds<Points>| files.length.set(length(files.app, b)))
        .children(all)
}

/// 窗口最下面的状态栏。
pub fn main_status<T: Content>(files: Files<T>) -> impl IntoElement {
    let count = move || SharedString::from(summary(files.current.get().map(|i| i + 1), files.differences(), tr("完全相同")));
    when(
        move || files.app.shared.view.with(|v| v.status_bar),
        move || row().child(said(files.message).flex_1()).child(divider()).child(cell(count)),
    )
}
