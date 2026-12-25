//! 文件夹对比：列出两边的条目，逐个比较，并汇总到上级文件夹。

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    },
    thread,
    time::{Duration, SystemTime},
};

use crate::{CommentStyle, Comparison, Context, Filter, Options, Side, TextFile};

/// 怎样判断两个文件是否相同，与 WinMerge 的“比较方法”一致。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Method {
    #[default]
    FullContents,
    /// 只判断是否相同，不数差异。
    QuickContents,
    BinaryContents,
    Date,
    DateAndSize,
    Size,
    Existence,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FolderOptions {
    pub method: Method,
    pub include_subfolders: bool,
    /// 只有一侧才有的文件夹也列出里面的内容。
    pub walk_unique_folders: bool,
    /// 差 3 秒以内的修改时间算相同。
    pub ignore_small_time_difference: bool,
    /// 超过这么多字节就改用快速比较、二进制比较。
    pub quick_limit: u64,
    pub binary_limit: u64,
    pub filter: Filter,
    pub content: Options,
}

impl Default for FolderOptions {
    fn default() -> FolderOptions {
        FolderOptions {
            method: Method::default(),
            include_subfolders: true,
            walk_unique_folders: true,
            ignore_small_time_difference: false,
            quick_limit: 4 << 20,
            binary_limit: 64 << 20,
            filter: Filter::default(),
            content: Options::default(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Status {
    /// 还没比较。
    #[default]
    Pending,
    Identical,
    Different,
    Only(Side),
    /// 被过滤器排除，或没有要求比较。
    Skipped,
    /// 用户中途停止。
    Aborted,
    Failed(String),
}

/// 一侧的文件信息。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Info {
    /// 文件夹没有大小。
    pub size: Option<u64>,
    pub modified: Option<SystemTime>,
    pub created: Option<SystemTime>,
    pub read_only: bool,
}

impl Info {
    fn of(path: &Path) -> Option<Info> {
        let meta = fs::metadata(path).ok()?;
        Some(Info {
            size: meta.is_file().then_some(meta.len()),
            modified: meta.modified().ok(),
            created: meta.created().ok(),
            read_only: meta.permissions().readonly(),
        })
    }
}

/// 比较内容时顺便知道的。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Details {
    pub binary: bool,
    pub differences: Option<usize>,
    pub ignored: Option<usize>,
    pub encodings: [Option<String>; 2],
    pub eols: [Option<&'static str>; 2],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// 两侧相对于根文件夹的路径，用 `/` 分隔；一侧没有时是它应该在的位置。
    pub paths: [String; 2],
    pub is_folder: bool,
    pub parent: Option<usize>,
    pub depth: usize,
    pub info: [Option<Info>; 2],
    pub status: Status,
    pub details: Details,
}

impl Item {
    /// 名字；两侧大小写不同时取左侧的。
    pub fn name(&self) -> &str {
        let side = if self.info[0].is_some() { 0 } else { 1 };
        name_of(&self.paths[side])
    }

    /// 所在的子文件夹，根下的是空的。
    pub fn folder(&self) -> &str {
        let side = if self.info[0].is_some() { 0 } else { 1 };
        self.paths[side].rsplit_once('/').map_or("", |(folder, _)| folder)
    }

    pub fn exists(&self, side: Side) -> bool {
        self.info[side.index()].is_some()
    }

    /// “下一处差异”会停在它上面。
    pub fn is_difference(&self) -> bool {
        matches!(self.status, Status::Different | Status::Only(_))
    }
}

/// 路径的最后一段。
pub fn name_of(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

/// 后台任务和界面共用的进度。
#[derive(Debug, Default)]
pub struct Progress {
    pub total: AtomicUsize,
    pub done: AtomicUsize,
    pub stop: AtomicBool,
    pub pause: AtomicBool,
    /// 正在处理的条目。
    pub current: Mutex<String>,
}

impl Progress {
    /// 暂停时在这里等。返回该不该停下。
    fn stopped(&self) -> bool {
        while self.pause.load(Relaxed) && !self.stop.load(Relaxed) {
            thread::sleep(Duration::from_millis(50));
        }
        self.stop.load(Relaxed)
    }

    fn at(&self, path: &str) {
        path.clone_into(&mut self.current.lock().unwrap());
    }
}

/// 两个文件夹的对比结果。条目按目录树先序排列：文件夹后面紧跟它的内容。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FolderComparison {
    pub roots: [PathBuf; 2],
    pub items: Vec<Item>,
}

impl FolderComparison {
    /// 列出条目并全部比较。中途停止时，没轮到的标为 [`Status::Aborted`]。
    pub fn run(roots: [PathBuf; 2], options: &FolderOptions, progress: &Progress) -> io::Result<FolderComparison> {
        let mut found = FolderComparison { roots, items: Vec::new() };
        let mut walk = Walk { options, progress, folded: cfg!(any(windows, target_os = "macos")), ancestors: Vec::new() };
        walk.folder(&mut found, [String::new(), String::new()], None, 0, [true, true])?;
        let all: Vec<usize> = (0..found.items.len()).collect();
        found.compare(&all, options, progress);
        Ok(found)
    }

    /// 条目在一侧的完整路径，不管存不存在。
    pub fn path(&self, item: usize, side: Side) -> PathBuf {
        join(&self.roots[side.index()], &self.items[item].paths[side.index()])
    }

    /// 文件夹及其全部内容的范围；文件只有自己。
    pub fn subtree(&self, item: usize) -> std::ops::Range<usize> {
        let depth = self.items[item].depth;
        let rest = self.items[item + 1..].iter().take_while(|i| i.depth > depth).count();
        item..item + 1 + rest
    }

    /// 左右对调，不用重新比较。
    pub fn swap(&mut self) {
        self.roots.swap(0, 1);
        for item in &mut self.items {
            item.paths.swap(0, 1);
            item.info.swap(0, 1);
            item.details.encodings.swap(0, 1);
            item.details.eols.swap(0, 1);
            if let Status::Only(side) = &mut item.status {
                *side = side.other();
            }
        }
    }

    /// 重新读取这些条目（连同文件夹里的）并比较。两侧都没有了的会被去掉，
    /// 所以调用后序号可能变化。磁盘上新增的条目不会出现，要重新对比才有。
    pub fn update(&mut self, items: &[usize], options: &FolderOptions, progress: &Progress) {
        let mut chosen: Vec<usize> = items.iter().flat_map(|&i| self.subtree(i)).collect();
        // 上级文件夹可能刚被创建。
        for &i in items {
            let mut at = self.items[i].parent;
            while let Some(p) = at {
                chosen.push(p);
                at = self.items[p].parent;
            }
        }
        chosen.sort_unstable();
        chosen.dedup();
        for &i in &chosen {
            let info = [Side::Left, Side::Right].map(|s| Info::of(&self.path(i, s)));
            let item = &mut self.items[i];
            item.info = info;
            if item.status != Status::Skipped || item.is_folder {
                item.status = Status::Pending;
            }
            item.details = Details::default();
        }
        self.compare(&chosen, options, progress);
        self.remove_missing();
    }

    fn remove_missing(&mut self) {
        let mut places = vec![None; self.items.len()];
        let mut kept: Vec<Item> = Vec::with_capacity(self.items.len());
        for (i, mut item) in std::mem::take(&mut self.items).into_iter().enumerate() {
            let orphan = item.parent.is_some_and(|p| places[p].is_none());
            if orphan || item.info.iter().all(Option::is_none) {
                continue;
            }
            item.parent = item.parent.and_then(|p| places[p]);
            places[i] = Some(kept.len());
            kept.push(item);
        }
        self.items = kept;
    }

    fn compare(&mut self, chosen: &[usize], options: &FolderOptions, progress: &Progress) {
        let files: Vec<usize> = chosen
            .iter()
            .copied()
            .filter(|&i| self.items[i].status == Status::Pending && !self.items[i].is_folder)
            .collect();
        progress.total.store(files.len(), Relaxed);
        progress.done.store(0, Relaxed);
        let next = AtomicUsize::new(0);
        let results: Mutex<Vec<(usize, Status, Details)>> = Mutex::new(Vec::with_capacity(files.len()));
        let threads = thread::available_parallelism().map_or(1, usize::from).min(files.len());
        let work = || {
            while let Some(&i) = files.get(next.fetch_add(1, Relaxed)) {
                let done = if progress.stopped() {
                    (Status::Aborted, Details::default())
                } else {
                    progress.at(&self.items[i].paths[0]);
                    self.judge(i, options)
                };
                results.lock().unwrap().push((i, done.0, done.1));
                progress.done.fetch_add(1, Relaxed);
            }
        };
        thread::scope(|scope| {
            for _ in 0..threads {
                scope.spawn(work);
            }
        });
        for (i, status, details) in results.into_inner().unwrap() {
            self.items[i].status = status;
            self.items[i].details = details;
        }
        self.sum_up(options);
    }

    /// 比较一对文件。
    fn judge(&self, item: usize, options: &FolderOptions) -> (Status, Details) {
        let mut details = Details::default();
        let (left, right) = match &self.items[item].info {
            [Some(left), Some(right)] => (left, right),
            [Some(_), None] => return (Status::Only(Side::Left), details),
            _ => return (Status::Only(Side::Right), details),
        };
        let status = |same: bool| if same { Status::Identical } else { Status::Different };
        let same_date = || {
            let (Some(l), Some(r)) = (left.modified, right.modified) else { return false };
            let apart = l.duration_since(r).unwrap_or_else(|e| e.duration());
            apart.is_zero() || options.ignore_small_time_difference && apart < Duration::from_secs(3)
        };
        let largest = left.size.max(right.size).unwrap_or(0);
        let method = match options.method {
            Method::FullContents | Method::QuickContents if largest > options.binary_limit => Method::BinaryContents,
            Method::FullContents if largest > options.quick_limit => Method::QuickContents,
            method => method,
        };
        let paths = [Side::Left, Side::Right].map(|s| self.path(item, s));
        let done = match method {
            Method::Existence => Ok(status(true)),
            Method::Size => Ok(status(left.size == right.size)),
            Method::Date => Ok(status(same_date())),
            Method::DateAndSize => Ok(status(left.size == right.size && same_date())),
            Method::BinaryContents if left.size != right.size => Ok(status(false)),
            Method::BinaryContents => same_bytes(&paths).map(status),
            Method::FullContents | Method::QuickContents => {
                compare_contents(&paths, options, method == Method::FullContents, &mut details).map(status)
            }
        };
        (done.unwrap_or_else(|e| Status::Failed(e.to_string())), details)
    }

    /// 由下往上得出文件夹的结果。
    fn sum_up(&mut self, options: &FolderOptions) {
        // 子文件夹排在上级后面，倒着走时下级已经有了结果。
        let mut worst: Vec<Status> = vec![Status::Identical; self.items.len()];
        for i in (0..self.items.len()).rev() {
            let item = &mut self.items[i];
            if item.is_folder && item.status != Status::Skipped {
                item.status = match (&item.info[0], &item.info[1]) {
                    (Some(_), None) => Status::Only(Side::Left),
                    (None, _) => Status::Only(Side::Right),
                    _ if !options.include_subfolders => Status::Skipped,
                    _ => worst[i].clone(),
                };
            }
            let Some(parent) = item.parent else { continue };
            let up = match &item.status {
                Status::Different | Status::Only(_) | Status::Failed(_) => Status::Different,
                Status::Aborted => Status::Aborted,
                _ => continue,
            };
            if worst[parent] != Status::Different {
                worst[parent] = up;
            }
        }
    }
}

fn join(root: &Path, relative: &str) -> PathBuf {
    relative.split('/').filter(|part| !part.is_empty()).fold(root.to_owned(), |path, part| path.join(part))
}

fn same_bytes(paths: &[PathBuf; 2]) -> io::Result<bool> {
    use io::Read;
    let mut files = [fs::File::open(&paths[0])?, fs::File::open(&paths[1])?];
    let mut buffers = [vec![0; 1 << 16], vec![0; 1 << 16]];
    loop {
        let mut read = [0; 2];
        for i in 0..2 {
            while read[i] < buffers[i].len() {
                match files[i].read(&mut buffers[i][read[i]..])? {
                    0 => break,
                    n => read[i] += n,
                }
            }
        }
        if buffers[0][..read[0]] != buffers[1][..read[1]] {
            return Ok(false);
        }
        if read[0] < buffers[0].len() {
            return Ok(true);
        }
    }
}

fn compare_contents(
    paths: &[PathBuf; 2],
    options: &FolderOptions,
    count: bool,
    details: &mut Details,
) -> io::Result<bool> {
    let bytes = [fs::read(&paths[0])?, fs::read(&paths[1])?];
    let files = match [TextFile::decode(&bytes[0]), TextFile::decode(&bytes[1])] {
        [Ok(left), Ok(right)] => [left, right],
        // 读字节已经成功，解码只会因为是二进制而失败。
        _ => {
            details.binary = true;
            return Ok(bytes[0] == bytes[1]);
        }
    };
    details.encodings = files.each_ref().map(|f| Some(f.encoding_name()));
    details.eols = files.each_ref().map(|f| {
        let none = !f.text.contains('\n');
        (!none).then(|| if f.is_mixed_eol() { "混合" } else { f.eol().as_str() })
    });
    if bytes[0] == bytes[1] {
        if count {
            (details.differences, details.ignored) = (Some(0), Some(0));
        }
        return Ok(true);
    }
    let comments = paths.iter().find_map(|p| CommentStyle::of_extension(&p.extension()?.to_string_lossy()));
    let content = Options { inline: false, ..options.content.clone() };
    let eols = (!content.ignore_eol).then(|| files.each_ref().map(|f| f.eols(&f.text)));
    let compared = Comparison::with_context(&files[0].text, &files[1].text, &content, &Context { eols, comments });
    let differences = compared.significant();
    if count {
        details.differences = Some(differences);
        details.ignored = Some(compared.hunks.len() - differences);
    }
    let encodings = content.ignore_codepage
        || files[0].encoding() == files[1].encoding() && files[0].has_bom() == files[1].has_bom();
    Ok(differences == 0 && encodings)
}

struct Walk<'a> {
    options: &'a FolderOptions,
    progress: &'a Progress,
    /// 文件名不分大小写。
    folded: bool,
    /// 正在走的各级文件夹的真实路径，用来识破绕回上级的链接。
    ancestors: Vec<PathBuf>,
}

/// 同一个名字在两侧的条目：原名和是不是文件夹。
type Pair = [Option<(String, bool)>; 2];

impl Walk<'_> {
    fn folder(
        &mut self,
        found: &mut FolderComparison,
        paths: [String; 2],
        parent: Option<usize>,
        depth: usize,
        present: [bool; 2],
    ) -> io::Result<()> {
        // 一侧同名的文件和文件夹分开列，所以键里带着类型。文件夹排在前面。
        let mut names: BTreeMap<(bool, String), Pair> = BTreeMap::new();
        for side in (0..2).filter(|&s| present[s]) {
            for entry in fs::read_dir(join(&found.roots[side], &paths[side]))? {
                let entry = entry?;
                // 不是合法 Unicode 的名字没法显示，也没法照原样找回来，跳过。
                let Ok(name) = entry.file_name().into_string() else { continue };
                let is_folder = fs::metadata(entry.path()).is_ok_and(|m| m.is_dir());
                let key = if self.folded { name.to_lowercase() } else { name.clone() };
                names.entry((!is_folder, key)).or_default()[side] = Some((name, is_folder));
            }
        }
        for ((is_file, _), pair) in names {
            if self.progress.stopped() {
                return Ok(());
            }
            let name = |side: usize| pair[side].as_ref().or(pair[1 - side].as_ref()).map_or("", |(n, _)| n);
            let below = |side: usize| match paths[side].as_str() {
                "" => name(side).to_owned(),
                folder => format!("{folder}/{}", name(side)),
            };
            let here = [below(0), below(1)];
            let taken = if is_file {
                self.options.filter.takes_file(name(0))
            } else {
                self.options.filter.takes_folder(name(0))
            };
            let info = [0, 1].map(|s| pair[s].as_ref().and_then(|_| Info::of(&join(&found.roots[s], &here[s]))));
            if info.iter().all(Option::is_none) {
                // 断掉的链接，或刚刚被删掉。
                continue;
            }
            self.progress.at(&here[0]);
            self.progress.total.fetch_add(1, Relaxed);
            let present = info.each_ref().map(Option::is_some);
            let index = found.items.len();
            found.items.push(Item {
                paths: here.clone(),
                is_folder: !is_file,
                parent,
                depth,
                info,
                status: if taken { Status::Pending } else { Status::Skipped },
                details: Details::default(),
            });
            let both = present == [true, true];
            if is_file || !taken || !self.options.include_subfolders || !both && !self.options.walk_unique_folders {
                continue;
            }
            let side = if present[0] { 0 } else { 1 };
            let real = fs::canonicalize(join(&found.roots[side], &here[side])).unwrap_or_default();
            if self.ancestors.contains(&real) {
                found.items[index].status = Status::Skipped;
                continue;
            }
            self.ancestors.push(real);
            // 没有权限的文件夹不该让整个对比失败。
            if let Err(e) = self.folder(found, here, Some(index), depth + 1, present) {
                found.items[index].status = Status::Failed(e.to_string());
            }
            self.ancestors.pop();
        }
        Ok(())
    }
}
