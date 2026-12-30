//! 整个应用：共用的设置，和一个个标签（每个标签是一次对比）。

use std::{
    cell::Cell,
    collections::BTreeMap,
    io::Read,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{LazyLock, atomic::{AtomicU32, Ordering::Relaxed}},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use nmerge_core::{Backup, Choices, Marker, Options, Side, TextFile, conflicts, is_archive, is_project, unpack};
use nsh_base::{AlertDialogOptions, alert_dialog};
use nsh_core::{element::create_root, prelude::*};

use crate::{
    dialogs,
    binary::{Binaries, BinarySettings},
    codepage::CodepageSettings,
    keys::KeySettings,
    command::ToFile,
    files::Content,
    general::GeneralSettings,
    launch::Launch,
    frames::Frames,
    folder::{Folder, FolderSettings},
    image::{ImageSettings, Images, clipboard_picture},
    output::OutputSettings,
    plugins::PluginSettings,
    rules::RuleSettings,
    settings,
    store::{Store, ViewOptions, side_name},
    table::TableSettings,
    ui::{colors::{ColorMode, Colors}, theme::{self, Palette}},
    web::{Pages, WebSettings, is_url},
};
use nmerge_core::lang::{fill, tr};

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
    /// 放过滤器文件的文件夹；空的用默认的。
    pub filter_dir: String,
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
            filter_dir: String::new(),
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
    pub colors: Signal<Colors>,
    /// 现在画差异用的颜色，跟着外观换。
    pub palette: Memo<Palette>,
    pub markers: Signal<Markers>,
    pub rules: Signal<RuleSettings>,
    pub files: Signal<FileSettings>,
    pub table: Signal<TableSettings>,
    pub image: Signal<ImageSettings>,
    pub binary: Signal<BinarySettings>,
    pub web: Signal<WebSettings>,
    pub output: Signal<OutputSettings>,
    pub general: Signal<GeneralSettings>,
    pub plugins: Signal<PluginSettings>,
    pub codepage: Signal<CodepageSettings>,
    pub keys: Signal<KeySettings>,
    /// 最近比较过的文件或文件夹，每项从左到右是两个或三个路径。
    pub recent: Signal<Vec<Vec<String>>>,
    /// 最近打开或保存过的项目文件。
    pub projects: Signal<Vec<String>>,
}

/// 用哪种编码打开，又用哪种保存。
#[derive(Clone)]
pub struct ChosenEncoding {
    pub load: String,
    pub save: String,
    pub bom: bool,
}

#[derive(Clone, Copy)]
pub enum Doc {
    Text(Store),
    Folder(Folder),
    Image(Images),
    Binary(Binaries),
    Web(Pages),
}

/// 文件用哪种方式比较。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Text,
    Image,
    Binary,
    Web,
}

/// 从哪个文件夹比较的哪个条目打开的；条目用左侧的相对路径表示。
pub type Origin = (Folder, String);

/// 打开的文件：每一栏的路径和是否只读，从左到右。没有路径的一栏是空的。
type Given = Vec<(Option<PathBuf>, bool)>;

impl Doc {
    pub fn has_changes(&self) -> bool {
        match self {
            Doc::Text(store) => store.has_changes(),
            Doc::Image(i) => i.files.has_changes(),
            Doc::Binary(b) => b.files.has_changes(),
            Doc::Folder(_) | Doc::Web(_) => false,
        }
    }

    pub fn origin(&self) -> Option<Origin> {
        match self {
            Doc::Text(store) => store.origin.get(),
            Doc::Image(i) => i.files.origin.get(),
            Doc::Binary(b) => b.files.origin.get(),
            Doc::Folder(_) | Doc::Web(_) => None,
        }
    }

    /// 从左到右每一栏的路径和是否只读。
    pub fn files(&self) -> Given {
        fn of<T: Content>(files: crate::files::Files<T>) -> Given {
            files.sides().iter().map(|s| (files.slot(*s).path.get(), files.slot(*s).read_only.get())).collect()
        }
        match self {
            Doc::Text(store) => {
                let one = |s: &Side| (store.pane(*s).document.with(|d| d.path.clone()), store.pane(*s).read_only.get());
                store.sides().iter().map(one).collect()
            }
            Doc::Image(i) => of(i.files),
            Doc::Binary(b) => of(b.files),
            Doc::Web(w) => w.files(),
            Doc::Folder(folder) => {
                let names = folder.root_names();
                let path = |s: &Side| Some(PathBuf::from(&names[s.index()])).filter(|p| !p.as_os_str().is_empty());
                let one = |s: &Side| (path(s), folder.read_only[s.index()].get());
                folder.sides().iter().map(one).collect()
            }
        }
    }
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
                self.titled(names)
            }
            Doc::Folder(folder) => folder.title(),
            Doc::Image(i) => self.titled(i.files.sides().iter().map(|s| i.files.slot(*s).name()).collect()),
            Doc::Binary(b) => self.titled(b.files.sides().iter().map(|s| b.files.slot(*s).name()).collect()),
            Doc::Web(w) => self.titled(w.sides().iter().map(|s| w.slot(*s).name()).collect()),
        }
    }

    fn titled(&self, mut names: Vec<String>) -> String {
        // 几个文件同名时只写一次。
        if names.iter().all(|n| *n == names[0]) {
            names.truncate(1);
        }
        format!("{}{}", if self.doc.has_changes() { "* " } else { "" }, names.join(" - "))
    }

    async fn may_close(&self) -> bool {
        match self.doc {
            Doc::Text(store) => store.may_discard(store.sides()).await,
            Doc::Folder(folder) => {
                folder.stop();
                true
            }
            Doc::Image(i) => i.files.may_discard(i.files.sides()).await,
            Doc::Binary(b) => b.files.may_discard(b.files.sides()).await,
            Doc::Web(_) => true,
        }
    }
}

#[derive(Clone, Copy)]
pub struct App {
    pub shared: Shared,
    pub tabs: Signal<Vec<Tab>>,
    /// 主窗口开着。macOS 上关掉窗口后程序还在 Dock 里，见 [`App::put_away`]。
    pub shown: Signal<bool>,
    /// 正在看的标签的 id。
    pub active: Signal<u32>,
    /// 平铺和层叠时每个标签摆在哪里。
    pub frames: Signal<Frames>,
    /// 有几个消息框等着回答。这时快捷键都让给消息框。
    pub asking: Signal<u32>,
    /// 输出窗格里的文字。
    pub log: Signal<SharedString>,
    /// 在文件夹对比里给文件指定的编码，打开时照着读。
    pub encodings: Stored<BTreeMap<PathBuf, ChosenEncoding>>,
    /// 给文件指定的插件，和编码一样用。
    pub choices: Stored<BTreeMap<PathBuf, Choices>>,
    /// 命令行要求的事，第一次比较完时办剩下的。
    pub launch: Stored<Launch>,
    pub launched: Stored<bool>,
    /// 正常退出时的返回值。
    pub exit_code: Stored<i32>,
    owner: Owner,
    ids: Stored<u32>,
}

impl App {
    /// `fresh` 时用默认设置，也不保存；`file` 时设置存在那个文件里。
    pub fn new(fresh: bool, file: Option<PathBuf>) -> App {
        let colors = signal(Colors::default());
        let shared = Shared {
            options: signal(Options::default()),
            view: signal(ViewOptions::default()),
            folder: signal(FolderSettings::default()),
            font: signal(SharedString::from(theme::FONT)),
            colors,
            palette: computed(move || colors.with(|c| c.effective(dark()))),
            markers: signal(Markers::default()),
            rules: signal(RuleSettings::default()),
            files: signal(FileSettings::default()),
            output: signal(OutputSettings::default()),
            general: signal(GeneralSettings::default()),
            plugins: signal(PluginSettings::default()),
            codepage: signal(CodepageSettings::default()),
            keys: signal(KeySettings::default()),
            table: signal(TableSettings::default()),
            image: signal(ImageSettings::default()),
            binary: signal(BinarySettings::default()),
            web: signal(WebSettings::default()),
            recent: signal(Vec::new()),
            projects: signal(Vec::new()),
        };
        crate::keys::remember(shared.keys);
        let keeps = !fresh && file.is_none();
        settings::keep(shared, fresh, file);
        crate::lang::follow(shared.general, keeps);
        // 读文件的地方很多，由引擎统一记着。
        effect(move || shared.codepage.with(|c| TextFile::read_unknown_as(c.ready())));
        effect(move || {
            set_color_scheme(match colors.with(|c| c.mode) {
                ColorMode::Light => Appearance::Light,
                ColorMode::Dark => Appearance::Dark,
                ColorMode::System => Appearance::System,
            });
        });
        let plain = untracked(tokens);
        let inks = computed(move || colors.with(|c| c.inks));
        effect(move || {
            let _ = inks.get();
            let mut tokens = (*plain).clone();
            colors.with_untracked(|c| c.tint(&mut tokens));
            set_tokens(tokens);
        });
        App { launch: stored(Launch::default()), launched: stored(false), exit_code: stored(0), encodings: stored(BTreeMap::new()), choices: stored(BTreeMap::new()), shared, tabs: signal(Vec::new()), shown: signal(true), active: signal(0), frames: signal(Frames::default()), asking: signal(0), log: signal(SharedString::default()), owner: Owner::current(), ids: stored(0) }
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
        self.put_tab(None, make, doc)
    }

    /// 开一个标签并切过去；有 `instead` 时占那个标签的位置，原来的关掉。
    fn put_tab<T: Copy>(&self, instead: Option<u32>, make: impl FnOnce() -> T, doc: impl FnOnce(T) -> Doc) -> T {
        let id = self.ids.get() + 1;
        self.ids.replace(id);
        let (root, made) = self.owner.run(|| create_root(make));
        batch(|| {
            let tab = Tab { id, doc: doc(made), root };
            self.tabs.update(|tabs| match tabs.iter().position(|t| Some(t.id) == instead) {
                Some(at) => self.release(std::mem::replace(&mut tabs[at], tab)),
                None => tabs.push(tab),
            });
            self.active.set(id);
        });
        made
    }

    /// 界面拆掉之后再释放，免得还在用的信号先没了。
    fn release(&self, tab: Tab) {
        self.owner.run(|| drop(set_timeout(Duration::ZERO, move || tab.root.dispose())));
    }

    pub fn new_image(&self, three: bool) -> Images {
        let app = *self;
        self.add(move || Images::new(app, three), Doc::Image)
    }

    /// 空的文件夹比较，两侧点路径栏来选。
    pub fn new_folder(&self, three: bool) {
        let app = *self;
        let empty = vec![(PathBuf::new(), false); if three { 3 } else { 2 }];
        self.add(move || Folder::new(app, empty, Vec::new()), Doc::Folder);
    }

    pub fn new_binary(&self, three: bool) {
        let app = *self;
        self.add(move || Binaries::new(app, three), Doc::Binary);
    }

    pub fn new_web(&self, three: bool) {
        let app = *self;
        self.add(move || Pages::new(app, three), Doc::Web);
    }

    /// 这几个文件平常用哪种方式比较：先看名字，再看里面有没有空字节。
    fn kind_of(&self, given: &Given) -> Kind {
        let paths: Vec<&PathBuf> = given.iter().filter_map(|g| g.0.as_ref()).collect();
        let names = || paths.iter().filter_map(|p| p.file_name()).map(|n| n.to_string_lossy());
        let all: Vec<&Path> = paths.iter().map(|p| p.as_path()).collect();
        if paths.is_empty() || self.unpacker(&self.known_choices(&all).unwrap_or_default(), &all).is_some() {
            Kind::Text
        } else if self.shared.image.with_untracked(|s| names().all(|n| s.takes(&n))) {
            Kind::Image
        } else if self.shared.web.with_untracked(|s| paths.iter().all(|p| s.takes(&p.to_string_lossy()))) {
            Kind::Web
        } else if self.shared.binary.with_untracked(|s| names().any(|n| s.takes(&n))) || paths.iter().any(|p| is_binary(p)) {
            Kind::Binary
        } else {
            Kind::Text
        }
    }

    /// 用 `kind` 的方式打开几个文件，占 `instead` 的位置或者新开标签。
    pub fn show_files(&self, kind: Kind, given: Given, origin: Option<Origin>, instead: Option<u32>) {
        self.log_comparing(given.iter().filter_map(|(p, _)| p.as_deref()));
        fn fill<T: Content>(files: crate::files::Files<T>, given: Given, origin: Option<Origin>) {
            for (side, (_, read_only)) in files.sides().iter().zip(&given) {
                files.slot(*side).read_only.set(*read_only);
            }
            files.origin.set(origin);
            files.load(files.sides().iter().copied().zip(given.into_iter().map(|g| g.0)).collect());
        }
        let (app, three) = (*self, given.len() > 2);
        match kind {
            Kind::Text => {
                let store = self.put_tab(instead, move || Store::new(app, three), Doc::Text);
                self.fill_text(store, given, origin);
            }
            Kind::Image => fill(self.put_tab(instead, move || Images::new(app, three), Doc::Image).files, given, origin),
            Kind::Binary => fill(self.put_tab(instead, move || Binaries::new(app, three), Doc::Binary).files, given, origin),
            Kind::Web => self.put_tab(instead, move || Pages::new(app, three), Doc::Web).load_all(given),
        }
    }

    /// 在新标签里按表格打开文件夹比较里的一个文件。
    pub fn show_table(&self, given: Given, origin: Origin) {
        let (app, three) = (*self, given.len() > 2);
        let store = self.put_tab(None, move || Store::new(app, three), Doc::Text);
        // 文件名是读进来以后才有的，分隔符先按路径找。
        let names = given.iter().filter_map(|(p, _)| p.as_ref()?.file_name()).map(|n| n.to_string_lossy().into_owned());
        let known = self.shared.table.with_untracked(|t| names.into_iter().find_map(|n| t.of(&n)));
        self.fill_text(store, given, Some(origin));
        match known {
            Some(table) => store.show_as(Some(table)),
            None => dialogs::table(self.shared, move |table| store.show_as(Some(table))),
        }
    }

    fn log_comparing<'a>(&self, paths: impl Iterator<Item = &'a Path>) {
        let names: Vec<String> = paths.map(|p| p.display().to_string()).collect();
        if names.len() > 1 {
            self.log(fill!("比较 {0}", [names.join(tr(" 和 "))]));
        }
    }

    fn fill_text(&self, store: Store, given: Given, origin: Option<Origin>) {
        for (side, (_, read_only)) in store.sides().iter().zip(&given) {
            store.pane(*side).lock.set(*read_only);
        }
        store.origin.set(origin);
        store.load_all(store.sides().iter().copied().zip(given.into_iter().map(|g| g.0)).collect());
    }

    /// 在新标签里打开文件夹比较里的一个文件；没有它的一侧是空的。
    pub fn open_entry(&self, given: Given, origin: Origin) {
        self.show_files(self.kind_of(&given), given, Some(origin), None);
    }

    /// 把正在看的文件换成另一种方式比较。
    pub fn show_as(&self, kind: Kind) {
        let app = *self;
        self.start(async move {
            let Some(tab) = untracked(|| app.tab()) else { return };
            if tab.may_close().await {
                let (given, origin) = untracked(|| (tab.doc.files(), tab.doc.origin()));
                app.show_files(kind, given, origin, Some(tab.id));
            }
        });
    }

    /// 换看同一个文件夹里的另一个文件。
    pub fn to_file(&self, to: ToFile) {
        let Some(tab) = untracked(|| self.tab()) else { return };
        let Some((folder, path)) = untracked(|| tab.doc.origin()) else { return };
        let Some(next) = folder.neighbour(&path, to) else {
            let say = tr("没有别的文件了");
            return match tab.doc {
                Doc::Text(store) => store.say(say),
                Doc::Image(i) => i.files.say(say),
                Doc::Binary(b) => b.files.say(say),
                Doc::Folder(_) | Doc::Web(_) => {}
            };
        };
        let app = *self;
        self.start(async move {
            if !tab.may_close().await {
                return;
            }
            folder.jump(Some(next));
            let (given, origin) = folder.entry(next);
            match (app.kind_of(&given), tab.doc) {
                // 接着用同一个标签，分隔条、窗格大小都不变。
                (Kind::Text, Doc::Text(store)) => app.fill_text(store, given, Some(origin)),
                (kind, _) => app.show_files(kind, given, Some(origin), Some(tab.id)),
            }
        });
    }

    /// 按设置给要覆盖的文件留一份备份。没留成时问要不要继续。
    pub async fn back_up(self, path: &Path) -> bool {
        let settings = self.shared.files.get_untracked();
        if !settings.backup_files {
            return true;
        }
        let (backup, original) = (settings.backup(), path.to_owned());
        let failed = match blocking(move || backup.make(&original)).await {
            Ok(made) => made.err().map(|e| e.to_string()),
            Err(e) => Some(e.to_string()),
        };
        match failed {
            None => true,
            Some(e) => self.ask(tr("备份没有做成"), format!("{}\n{e}", path.display()), tr("仍然保存")).await,
        }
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
    /// 压缩包先解开，再当文件夹比较。
    pub fn compare(&self, all: Vec<(PathBuf, bool)>) {
        if all.iter().any(|(p, _)| is_url(&p.to_string_lossy())) {
            return self.show_files(Kind::Web, all.into_iter().map(|(p, lock)| (Some(p), lock)).collect(), None, None);
        }
        let archives = all.iter().filter(|(p, _)| is_archive(p) && p.is_file()).count();
        if archives > 0 && archives + all.iter().filter(|(p, _)| p.is_dir()).count() == all.len() {
            return self.start(self.compare_archives(all));
        }
        let folders = all.iter().filter(|(p, _)| p.is_dir()).count();
        if folders == 0 {
            let given: Given = all.into_iter().map(|(p, read_only)| (Some(p), read_only)).collect();
            self.show_files(self.kind_of(&given), given, None, None);
        } else if folders == all.len() {
            let app = *self;
            self.log_comparing(all.iter().map(|(p, _)| &**p));
            self.add(move || Folder::new(app, all, Vec::new()), Doc::Folder);
        } else {
            self.start(self.tell(tr("无法比较"), tr("文件和文件夹不能互相比较。").to_owned()));
        }
    }

    async fn compare_archives(self, all: Vec<(PathBuf, bool)>) {
        let unpacked = blocking(move || {
            let (mut roots, mut archives) = (Vec::new(), Vec::new());
            for (path, read_only) in all {
                if path.is_dir() {
                    roots.push((path, read_only));
                    continue;
                }
                let folder = scratch();
                let path = std::path::absolute(&path).unwrap_or(path);
                unpack(&path, &folder).map_err(|e| format!("{}\n{e}", path.display()))?;
                // 改了也写不回压缩包，所以只读。
                roots.push((folder.clone(), true));
                archives.push((folder, path));
            }
            Ok::<_, String>((roots, archives))
        });
        match unpacked.await {
            Ok(Ok((roots, archives))) => {
                self.log_comparing(archives.iter().map(|(_, p)| &**p));
                self.add(move || Folder::new(self, roots, archives), Doc::Folder);
            }
            Ok(Err(e)) => self.tell(tr("无法解开压缩包"), e).await,
            Err(e) => self.tell(tr("无法解开压缩包"), e.to_string()).await,
        }
    }

    /// 正在比较的几个压缩包，在新标签里解开来比较。
    pub fn open_as_archive(&self) {
        let Some(doc) = untracked(|| self.doc()) else { return };
        self.compare(untracked(|| doc.files()).into_iter().filter_map(|(path, lock)| Some((path?, lock))).collect());
    }

    /// 把正在比较的几个文件打成压缩包，各侧放在各自的文件夹里。
    pub fn generate_archive(&self) {
        let Some(doc) = untracked(|| self.doc()) else { return };
        let files = untracked(|| doc.files());
        let sides = Side::all(files.len() > 2);
        let one = |(side, (path, _)): (&Side, (Option<PathBuf>, bool))| {
            let path = path?;
            Some((format!("{}/{}", side_name(*side), path.file_name()?.to_string_lossy()), path))
        };
        let items = sides.iter().zip(files).filter_map(one).collect();
        let app = *self;
        self.start(async move {
            app.save_archive(items).await;
        });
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
            if is_project(&path) {
                return self.start(async move { app.show_project(path).await });
            }
            self.start(async move {
                let from = path.clone();
                let conflicted = blocking(move || TextFile::load(&from).is_ok_and(|(f, _)| conflicts(&f.text).is_some()));
                if matches!(conflicted.await, Ok(true)) {
                    app.show_conflict(path).await;
                } else {
                    let given = vec![(Some(path), false), (None, false)];
                    app.show_files(app.kind_of(&given), given, None, None);
                }
            });
        }
    }

    /// 选一个带冲突标记的文件打开。
    pub fn open_conflict(&self) {
        let app = *self;
        self.start(async move {
            match file_dialog().title(tr("打开带冲突的文件")).open_file().await {
                Ok(Some(path)) => app.show_conflict(path).await,
                Ok(None) => {}
                Err(e) => app.tell(tr("无法打开对话框"), e).await,
            }
        });
    }

    /// 把冲突文件拆开：对方的在左，自己的在右，有共同祖先时放中间。右边保存时写回这个文件。
    pub async fn show_conflict(self, path: PathBuf) {
        let from = path.clone();
        let (file, stamp) = match blocking(move || TextFile::load(&from)).await {
            Ok(Ok(read)) => read,
            Ok(Err(e)) => return self.tell(tr("无法打开文件"), format!("{}\n{e}", path.display())).await,
            Err(e) => return self.tell(tr("无法打开文件"), e.to_string()).await,
        };
        let Some(parts) = conflicts(&file.text) else {
            return self.tell(tr("没有冲突"), fill!("{0}\n里面没有完整的冲突标记。", [path.display()])).await;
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
            if text.is_empty() && let Some(picture) = clipboard_picture().await {
                app.new_image(false).fill(Side::Left, picture);
            } else if text.is_empty() {
                app.tell(tr("打开剪贴板"), tr("剪贴板里没有文字、图像或文件。").to_owned()).await;
            } else {
                app.new_text().fill(Side::Left, &text);
            }
        });
    }

    /// 回到窗口时，别的程序改过的文件重新加载。
    pub fn returned(&self) {
        for tab in self.tabs.get_untracked() {
            match tab.doc {
                Doc::Text(store) => store.reload_changed(),
                Doc::Image(i) => i.files.reload_changed(),
                Doc::Binary(b) => b.files.reload_changed(),
                Doc::Folder(_) | Doc::Web(_) => {}
            }
        }
    }

    /// 打开最近比较过的一组。
    pub fn open_recent(&self, index: usize) {
        let Some(paths) = self.shared.recent.with_untracked(|r| r.get(index).cloned()) else { return };
        let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
        match paths.iter().find(|p| !p.exists() && !is_url(&p.to_string_lossy())) {
            Some(missing) => self.start(self.tell(tr("已不存在"), missing.display().to_string())),
            None => self.compare(paths.into_iter().map(|p| (p, false)).collect()),
        }
    }

    pub fn open_recent_project(&self, index: usize) {
        let Some(path) = self.shared.projects.with_untracked(|p| p.get(index).map(PathBuf::from)) else { return };
        let app = *self;
        self.start(async move { app.show_project(path).await });
    }

    /// 最近的文件、文件夹和项目都不要了。
    pub fn forget_recent(&self) {
        batch(|| {
            self.shared.recent.set(Vec::new());
            self.shared.projects.set(Vec::new());
        });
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
                let back = untracked(|| tabs[at].doc.origin()).and_then(|(folder, _)| self.id_of(folder));
                let near = tabs.get(at + 1).or(at.checked_sub(1).map(|i| &tabs[i])).map_or(0, |t| t.id);
                self.active.set(back.unwrap_or(near));
            }
            self.tabs.update(|tabs| tabs.retain(|t| t.id != id));
        });
        self.release(tabs[at]);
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
            if app.may_close_many().await {
                app.close_every_tab().await;
            }
        });
    }

    /// 设置里要求时，关掉几个标签前先问。
    async fn may_close_many(self) -> bool {
        let count = self.tabs.with_untracked(Vec::len);
        count < 2
            || !self.shared.general.with_untracked(|g| g.ask_many)
            || self.launch.with(|l| l.quiet)
            || self.ask(tr("关闭多个标签"), fill!("要关掉全部 {count} 个标签吗？", count), tr("关闭")).await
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

    /// 关掉主窗口，标签也都关掉。程序留在 Dock 里时，再打开就和刚启动一样。
    pub fn put_away(&self) {
        let tabs = self.tabs.get_untracked();
        batch(|| {
            self.shown.set(false);
            self.tabs.update(Vec::clear);
            self.active.set(0);
        });
        tabs.into_iter().for_each(|tab| self.release(tab));
        self.launch.replace(Launch::default());
    }

    /// 全部标签都可以关时做 `finish`（关窗口或退出）。提问还没答完时不重复问。
    pub fn leave(&self, finish: impl FnOnce() + 'static) {
        thread_local!(static ASKING: Cell<bool> = const { Cell::new(false) });
        if ASKING.replace(true) {
            return;
        }
        let app = *self;
        self.start(async move {
            let mut free = app.may_close_many().await;
            for tab in app.tabs.get_untracked() {
                if !free {
                    break;
                }
                if untracked(|| tab.doc.has_changes()) {
                    app.active.set(tab.id);
                }
                free = tab.may_close().await;
            }
            ASKING.set(false);
            if free {
                clean_up();
                match app.exit_code.get() {
                    0 => finish(),
                    code => app.exit(code),
                }
            }
        });
    }

    /// 显示消息框，等用户回答；返回按下的按钮。
    pub async fn answer(self, dialog: AlertDialogOptions) -> Option<String> {
        /// 标签关掉时，等着的任务会半路消失，计数也得还回去。
        struct Asking(App);
        impl Drop for Asking {
            fn drop(&mut self) {
                // 程序结束时任务最后才丢掉，那时信号已经没有了。
                if try_os().is_some() && self.0.owner.is_live() {
                    self.0.asking.update(|n| *n -= 1);
                }
            }
        }
        // 没有人回答，按取消算。
        if self.launch.with(|l| l.quiet) {
            return None;
        }
        self.asking.update(|n| *n += 1);
        let _asking = Asking(self);
        dialog.show().await.ok()?.action.map(|a| a.to_string())
    }

    /// 只有“确定”的消息框。
    pub async fn tell(self, title: impl Into<SharedString>, body: String) {
        let title = title.into();
        self.log(format!("{title}\n{body}"));
        if self.launch.with(|l| l.quiet) {
            eprintln!("{title}\n{body}");
            self.exit(2);
        }
        self.answer(alert_dialog().title(title).description(body).cancel("ok", tr("确定"))).await;
    }

    /// 问要不要继续；`go` 是继续的按钮。
    pub async fn ask(self, title: &'static str, body: String, go: &'static str) -> bool {
        let dialog = alert_dialog().title(title).description(body).action("go", go).cancel("cancel", tr("取消"));
        self.answer(dialog).await.as_deref() == Some("go")
    }

    /// 记到最近比较过的里。
    pub fn remember(&self, paths: Vec<String>) {
        let skip = self.launch.with(|l| l.forget) && !self.launched.get();
        if !skip {
            // 命令行里可以写相对的，下次启动时就不在这个文件夹里了。
            let whole = |p: String| match std::path::absolute(&p) {
                Ok(path) if !is_url(&p) => path.display().to_string(),
                _ => p,
            };
            settings::remember(self.shared, paths.into_iter().map(whole).collect());
        }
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

/// 压缩包解到这里，退出时删掉。
/// 退出前删掉临时文件。
pub fn clean_up() {
    let _ = std::fs::remove_dir_all(unpacked_root());
}

/// 一个新的临时文件夹（还没有建），退出时删掉。
pub fn scratch() -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    unpacked_root().join(NEXT.fetch_add(1, Relaxed).to_string())
}

fn unpacked_root() -> &'static Path {
    static ROOT: LazyLock<PathBuf> = LazyLock::new(|| {
        let time = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_nanos());
        std::env::temp_dir().join(format!("nmerge-{}-{time}", std::process::id()))
    });
    &ROOT
}

/// 开头有没有空字节。带 BOM 的 UTF-16 也有，那是文本。
fn is_binary(path: &Path) -> bool {
    let mut start = Vec::new();
    let read = std::fs::File::open(path).and_then(|f| f.take(1 << 16).read_to_end(&mut start));
    read.is_ok() && start.contains(&0) && !start.starts_with(&[0xFF, 0xFE]) && !start.starts_with(&[0xFE, 0xFF])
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
