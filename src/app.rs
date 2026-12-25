//! 整个应用：共用的设置，和一个个标签（每个标签是一次对比）。

use std::{cell::Cell, path::PathBuf, rc::Rc, time::Duration};

use nmerge_core::{Backup, Marker, Options, Side, TextFile, conflicts};
use nsh_base::{AlertDialogOptions, alert_dialog};
use nsh_core::{element::create_root, prelude::*};

use crate::{
    dialogs,
    folder::{Folder, FolderSettings},
    output::OutputSettings,
    settings,
    store::{Store, ViewOptions},
    table::TableSettings,
    ui::theme::{self, Palette},
};

/// “标记”对话框里的内容。
#[derive(Clone, PartialEq, Debug)]
pub struct Markers {
    pub enabled: bool,
    pub list: Vec<Marker>,
}

impl Default for Markers {
    fn default() -> Markers {
        Markers { enabled: true, list: Vec::new() }
    }
}

/// 保存文件和外部程序的设置。
#[derive(Clone, PartialEq, Debug)]
pub struct FileSettings {
    /// 保存文件前先留一份备份。
    pub backup_files: bool,
    /// 文件夹对比里覆盖文件前先留一份备份。
    pub backup_folders: bool,
    /// 备份放进 `backup_dir`，而不是原文件旁边。
    pub backup_elsewhere: bool,
    pub backup_dir: String,
    pub backup_bak: bool,
    pub backup_time: bool,
    /// 保存后文件的修改时间不变。
    pub keep_times: bool,
    /// 外部编辑器的命令；空的用系统默认程序。
    pub editor: String,
}

impl Default for FileSettings {
    fn default() -> FileSettings {
        FileSettings {
            backup_files: true,
            backup_folders: false,
            backup_elsewhere: false,
            backup_dir: String::new(),
            backup_bak: true,
            backup_time: false,
            keep_times: false,
            editor: if cfg!(windows) { "notepad.exe".to_owned() } else { String::new() },
        }
    }
}

impl FileSettings {
    pub fn backup(&self) -> Backup {
        let folder = PathBuf::from(self.backup_dir.trim());
        Backup {
            // 没填备份文件夹时仍放在原处。
            folder: (self.backup_elsewhere && !folder.as_os_str().is_empty()).then_some(folder),
            time: self.backup_time.then(|| chrono::Local::now().format("%Y%m%d%H%M%S").to_string()),
            bak: self.backup_bak,
        }
    }
}

/// 所有标签共用的设置，会保存。
#[derive(Clone, Copy)]
pub struct Shared {
    pub options: Signal<Options>,
    pub view: Signal<ViewOptions>,
    pub folder: Signal<FolderSettings>,
    pub font: Signal<SharedString>,
    pub palette: Signal<Palette>,
    pub markers: Signal<Markers>,
    pub files: Signal<FileSettings>,
    pub table: Signal<TableSettings>,
    pub output: Signal<OutputSettings>,
    /// 最近比较过的文件或文件夹，每项从左到右是两个或三个路径。
    pub recent: Signal<Vec<Vec<String>>>,
}

#[derive(Clone, Copy)]
pub enum Doc {
    Text(Store),
    Folder(Folder),
}

#[derive(Clone, Copy)]
pub struct Tab {
    pub id: u32,
    pub doc: Doc,
    /// 标签里的信号和任务都归它，关闭时一起释放。
    root: Owner,
}

impl PartialEq for Tab {
    fn eq(&self, other: &Tab) -> bool {
        self.id == other.id
    }
}

impl Tab {
    pub fn title(&self) -> String {
        match self.doc {
            Doc::Text(store) => {
                let mut names: Vec<String> = store.sides().iter().map(|s| store.pane(*s).name()).collect();
                // 解冲突时，结果写回哪个文件就叫哪个名字。
                if let Some(name) = store.session.get().and_then(|s| s.file_name()) {
                    names = vec![name];
                }
                let changed = store.has_changes();
                // 几个文件同名时只写一次。
                if names.iter().all(|n| *n == names[0]) {
                    names.truncate(1);
                }
                let names = names.join(" - ");
                format!("{}{names}", if changed { "* " } else { "" })
            }
            Doc::Folder(folder) => folder.title(),
        }
    }

    async fn may_close(&self) -> bool {
        match self.doc {
            Doc::Text(store) => store.may_discard(store.sides()).await,
            Doc::Folder(folder) => {
                folder.stop();
                true
            }
        }
    }
}

#[derive(Clone, Copy)]
pub struct App {
    pub shared: Shared,
    pub tabs: Signal<Vec<Tab>>,
    /// 正在看的标签的 id。
    pub active: Signal<u32>,
    /// 有几个消息框等着回答。这时快捷键都让给消息框。
    pub asking: Signal<u32>,
    owner: Owner,
    ids: Stored<u32>,
}

impl App {
    pub fn new() -> App {
        let shared = Shared {
            options: signal(Options::default()),
            view: signal(ViewOptions::default()),
            folder: signal(FolderSettings::default()),
            font: signal(SharedString::from(theme::FONT)),
            palette: signal(Palette::default()),
            markers: signal(Markers::default()),
            files: signal(FileSettings::default()),
            output: signal(OutputSettings::default()),
            table: signal(TableSettings::default()),
            recent: signal(Vec::new()),
        };
        settings::keep(shared);
        App { shared, tabs: signal(Vec::new()), active: signal(0), asking: signal(0), owner: Owner::current(), ids: stored(0) }
    }

    /// 运行一个后台任务。任务归主窗口，发起它的对话框或标签关掉后仍会做完。
    pub fn start(&self, task: impl Future<Output = ()> + 'static) {
        self.owner.run(|| drop(spawn(task)));
    }

    /// 正在看的标签。
    pub fn tab(&self) -> Option<Tab> {
        let id = self.active.get();
        self.tabs.with(|tabs| tabs.iter().find(|t| t.id == id).copied())
    }

    pub fn doc(&self) -> Option<Doc> {
        self.tab().map(|t| t.doc)
    }

    /// 开一个新标签并切过去。
    fn add<T: Copy>(&self, make: impl FnOnce() -> T, doc: impl FnOnce(T) -> Doc) -> T {
        let id = self.ids.get() + 1;
        self.ids.replace(id);
        let (root, made) = self.owner.run(|| create_root(make));
        batch(|| {
            self.tabs.update(|tabs| tabs.push(Tab { id, doc: doc(made), root }));
            self.active.set(id);
        });
        made
    }

    pub fn new_text(&self) -> Store {
        self.new_store(false)
    }

    /// 新开一个三栏的文本对比。
    pub fn new_three(&self) -> Store {
        self.new_store(true)
    }

    /// 问过哪种表格以后，新开一个空的表格比较。
    pub fn new_table(&self, three: bool) {
        let app = *self;
        dialogs::table(self.shared, move |table| app.new_store(three).show_as(Some(table)));
    }

    pub fn new_store(&self, three: bool) -> Store {
        let app = *self;
        self.add(move || Store::new(app, three), Doc::Text)
    }

    /// 在新标签里对比两个或三个（左、中、右）文件，或两个或三个文件夹。
    /// 每项是路径和是否只读。
    pub fn compare(&self, all: Vec<(PathBuf, bool)>) {
        let folders = all.iter().filter(|(p, _)| p.is_dir()).count();
        if folders == 0 {
            self.compare_texts(self.new_store(all.len() > 2), all);
        } else if folders == all.len() {
            let app = *self;
            self.add(move || Folder::new(app, all), Doc::Folder);
        } else {
            self.start(self.tell("无法比较", "文件和文件夹不能互相比较。".to_owned()));
        }
    }

    fn compare_texts(&self, store: Store, files: Vec<(PathBuf, bool)>) {
        for (side, (_, read_only)) in store.sides().iter().zip(&files) {
            store.pane(*side).lock.set(*read_only);
        }
        store.load(store.sides().iter().copied().zip(files.into_iter().map(|f| f.0)).collect());
    }

    /// 拖到空白处或文件夹对比上的东西：两个或三个就开始对比。只有一个文件时，
    /// 里面有冲突标记就拆开，没有就放在左侧。
    pub fn dropped(&self, mut paths: Vec<PathBuf>) {
        paths.truncate(3);
        if paths.len() > 1 {
            return self.compare(paths.into_iter().map(|p| (p, false)).collect());
        }
        if let Some(path) = paths.pop().filter(|p| p.is_file()) {
            let app = *self;
            self.start(async move {
                let from = path.clone();
                let conflicted = blocking(move || TextFile::load(&from).is_ok_and(|(f, _)| conflicts(&f.text).is_some()));
                if matches!(conflicted.await, Ok(true)) {
                    app.show_conflict(path).await;
                } else {
                    app.new_text().load(vec![(Side::Left, path)]);
                }
            });
        }
    }

    /// 选一个带冲突标记的文件打开。
    pub fn open_conflict(&self) {
        let app = *self;
        self.start(async move {
            match file_dialog().title("打开带冲突的文件").open_file().await {
                Ok(Some(path)) => app.show_conflict(path).await,
                Ok(None) => {}
                Err(e) => app.tell("无法打开对话框", e).await,
            }
        });
    }

    /// 把冲突文件拆开：对方的在左，自己的在右，有共同祖先时放中间。右边保存时写回这个文件。
    pub async fn show_conflict(self, path: PathBuf) {
        let from = path.clone();
        let (file, stamp) = match blocking(move || TextFile::load(&from)).await {
            Ok(Ok(read)) => read,
            Ok(Err(e)) => return self.tell("无法打开文件", format!("{}\n{e}", path.display())).await,
            Err(e) => return self.tell("无法打开文件", e.to_string()).await,
        };
        let Some(parts) = conflicts(&file.text) else {
            return self.tell("没有冲突", format!("{}\n里面没有完整的冲突标记。", path.display())).await;
        };
        let store = if parts.base.is_some() { self.new_three() } else { self.new_text() };
        store.put_conflict(path, stamp, file, parts);
    }

    /// 对比剪贴板里的内容：两个文件就直接对比，文字放进新标签的左侧。
    pub fn open_clipboard(&self) {
        let app = *self;
        self.start(async move {
            let files = clipboard_files().await;
            if !files.is_empty() {
                return app.dropped(files.into_iter().map(PathBuf::from).collect());
            }
            let text = clipboard_text().await;
            if text.is_empty() {
                app.tell("打开剪贴板", "剪贴板里没有文字或文件。".to_owned()).await;
            } else {
                app.new_text().fill(Side::Left, &text);
            }
        });
    }

    /// 回到窗口时，别的程序改过的文件重新加载。
    pub fn returned(&self) {
        for tab in self.tabs.get_untracked() {
            if let Doc::Text(store) = tab.doc {
                store.reload_changed();
            }
        }
    }

    /// 打开最近比较过的一组。
    pub fn open_recent(&self, index: usize) {
        let Some(paths) = self.shared.recent.with_untracked(|r| r.get(index).cloned()) else { return };
        let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
        match paths.iter().find(|p| !p.exists()) {
            Some(missing) => self.start(self.tell("已不存在", missing.display().to_string())),
            None => self.compare(paths.into_iter().map(|p| (p, false)).collect()),
        }
    }

    /// 关闭标签；有没保存的修改时先问。
    pub fn close(&self, id: u32) {
        let app = *self;
        self.start(async move {
            app.close_now(id).await;
        });
    }

    async fn close_now(&self, id: u32) -> bool {
        let tabs = self.tabs.get_untracked();
        let Some(at) = tabs.iter().position(|t| t.id == id) else { return true };
        if !tabs[at].may_close().await {
            return false;
        }
        batch(|| {
            if self.active.get_untracked() == id {
                // 从文件夹里打开的文件，关闭后回到那个文件夹。
                let back = match tabs[at].doc {
                    Doc::Text(store) => store.origin.get_untracked().and_then(|(folder, _)| self.id_of(folder)),
                    Doc::Folder(_) => None,
                };
                let near = tabs.get(at + 1).or(at.checked_sub(1).map(|i| &tabs[i])).map_or(0, |t| t.id);
                self.active.set(back.unwrap_or(near));
            }
            self.tabs.update(|tabs| tabs.retain(|t| t.id != id));
        });
        // 界面拆掉之后再释放，免得还在用的信号先没了。
        let root = tabs[at].root;
        self.owner.run(|| drop(set_timeout(Duration::ZERO, move || root.dispose())));
        true
    }

    fn id_of(&self, folder: Folder) -> Option<u32> {
        self.tabs.with_untracked(|tabs| {
            tabs.iter().find(|t| matches!(t.doc, Doc::Folder(f) if f == folder)).map(|t| t.id)
        })
    }

    pub fn close_all(&self) {
        let app = *self;
        self.start(async move {
            app.close_every_tab().await;
        });
    }

    /// 逐个关闭。用户取消时停下，返回 `false`。
    async fn close_every_tab(&self) -> bool {
        for tab in self.tabs.get_untracked().iter().rev() {
            if !self.close_now(tab.id).await {
                return false;
            }
        }
        true
    }

    /// 全部标签都可以关时做 `finish`（关窗口或退出）。提问还没答完时不重复问。
    pub fn leave(&self, finish: impl FnOnce() + 'static) {
        thread_local!(static ASKING: Cell<bool> = const { Cell::new(false) });
        if ASKING.replace(true) {
            return;
        }
        let app = *self;
        self.start(async move {
            let mut free = true;
            for tab in app.tabs.get_untracked() {
                if matches!(tab.doc, Doc::Text(s) if untracked(|| s.has_changes())) {
                    app.active.set(tab.id);
                }
                if !tab.may_close().await {
                    free = false;
                    break;
                }
            }
            ASKING.set(false);
            if free {
                finish();
            }
        });
    }

    /// 显示消息框，等用户回答；返回按下的按钮。
    pub async fn answer(self, dialog: AlertDialogOptions) -> Option<String> {
        /// 标签关掉时，等着的任务会半路消失，计数也得还回去。
        struct Asking(App);
        impl Drop for Asking {
            fn drop(&mut self) {
                if self.0.owner.is_live() {
                    self.0.asking.update(|n| *n -= 1);
                }
            }
        }
        self.asking.update(|n| *n += 1);
        let _asking = Asking(self);
        dialog.show().await.ok()?.action.map(|a| a.to_string())
    }

    /// 只有“确定”的消息框。
    pub async fn tell(self, title: impl Into<SharedString>, body: String) {
        self.answer(alert_dialog().title(title).description(body).cancel("ok", "确定")).await;
    }

    /// 问要不要继续；`go` 是继续的按钮。
    pub async fn ask(self, title: &'static str, body: String, go: &'static str) -> bool {
        let dialog = alert_dialog().title(title).description(body).action("go", go).cancel("cancel", "取消");
        self.answer(dialog).await.as_deref() == Some("go")
    }

    /// 切到后一个或前一个标签，到头后绕回来。
    pub fn cycle(&self, forward: bool) {
        self.tabs.with_untracked(|tabs| {
            let id = self.active.get_untracked();
            if let Some(at) = tabs.iter().position(|t| t.id == id) {
                let n = tabs.len();
                self.active.set(tabs[(at + if forward { 1 } else { n - 1 }) % n].id);
            }
        });
    }
}

/// 大块只读数据，按指针比较，这样放进信号里不用逐项比对。
pub struct Shot<T>(pub Rc<T>);

impl<T> Clone for Shot<T> {
    fn clone(&self) -> Self {
        Shot(self.0.clone())
    }
}

impl<T> PartialEq for Shot<T> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl<T> std::ops::Deref for Shot<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}
