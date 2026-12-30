//! 文件夹对比：列出两个或三个文件夹里的条目，逐个比较，并汇总到上级文件夹。
//!
//! 每侧一份的数据都按 [`Side::index`] 排，只有两个文件夹时中间的空着。

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    },
    thread,
    time::{Duration, SystemTime},
};

use crate::{Choice, Choices, CommentStyle, Comparison, Condition, Context, Facts, Filter, ImageError, ImageFile, Odd, Options, PluginKind, Plugins, Rules, Side, TextFile, properties::{self, Values}, renames::Renames};
use crate::lang::tr;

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
    /// 名字符合的按像素比较，后面是颜色相差多少以内算相同。
    pub images: Option<(Filter, f32)>,
    pub content: Options,
    pub rules: Arc<Rules>,
    /// 指定了编码的文件，其余的自动识别。
    pub encodings: BTreeMap<PathBuf, String>,
    /// 找出改了名或移了位置的文件。
    pub renames: Renames,
    /// 除了按方法比出来相同，还要符合这个条件才算相同，例如 `leftDate = rightDate`。
    pub also: Option<Condition>,
    /// 知道不同就行，不数有几处差异。
    pub stop_at_first: bool,
    /// 不看符号链接（Windows 上还有目录联接）。
    pub skip_links: bool,
    /// 同时用几个处理器核心，零是全部。
    pub threads: usize,
    /// 比较时顺便读出来的附加属性，是 [`crate::PROPERTIES`] 里的名字。
    pub properties: Vec<&'static str>,
    pub plugins: Arc<Plugins>,
    /// 单独指定了插件的文件，其余的看设置。
    pub choices: BTreeMap<PathBuf, Choices>,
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
            images: None,
            content: Options::default(),
            rules: Arc::default(),
            encodings: BTreeMap::new(),
            renames: Renames::default(),
            also: None,
            stop_at_first: false,
            skip_links: false,
            threads: 0,
            properties: Vec::new(),
            plugins: Arc::default(),
            choices: BTreeMap::new(),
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
    /// 三个文件夹里只有这一侧没有。
    Missing(Side),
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
    pub hidden: bool,
    /// Windows 的系统文件。
    pub system: bool,
}

impl Info {
    fn of(path: &Path) -> Option<Info> {
        let meta = fs::metadata(path).ok()?;
        #[cfg(windows)]
        let (hidden, system) = {
            use std::os::windows::fs::MetadataExt;
            (meta.file_attributes() & 2 != 0, meta.file_attributes() & 4 != 0)
        };
        #[cfg(not(windows))]
        let (hidden, system) = (path.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')), false);
        Some(Info {
            size: meta.is_file().then_some(meta.len()),
            modified: meta.modified().ok(),
            created: meta.created().ok(),
            read_only: meta.permissions().readonly(),
            hidden,
            system,
        })
    }
}

/// 比较内容时顺便知道的。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Details {
    pub binary: bool,
    /// 三个文件夹对比时，另外两侧相同，只有这一侧不一样。
    pub odd: Option<Side>,
    pub differences: Option<usize>,
    pub ignored: Option<usize>,
    pub encodings: [Option<String>; 3],
    pub eols: [Option<&'static str>; 3],
    pub properties: [Values; 3],
    /// 用了哪些插件：解包、预比较、对齐。
    pub plugins: [Option<String>; 3],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// 各侧相对于根文件夹的路径，用 `/` 分隔；一侧没有时是它应该在的位置。
    pub paths: [String; 3],
    pub is_folder: bool,
    pub parent: Option<usize>,
    pub depth: usize,
    pub info: [Option<Info>; 3],
    pub status: Status,
    pub details: Details,
    /// 改名或移动以后，在别的一侧叫什么（相对路径）。合成一条时没有。
    pub moved: [Option<String>; 3],
}

impl Item {
    /// 有它的各侧里最左边的那一侧的路径。
    fn path(&self) -> &str {
        let side = Side::all(true).iter().find(|s| self.exists(**s)).copied().unwrap_or(Side::Left);
        &self.paths[side.index()]
    }

    /// 名字；各侧大小写不同时取最左边的。
    pub fn name(&self) -> &str {
        name_of(self.path())
    }

    /// 所在的子文件夹，根下的是空的。
    pub fn folder(&self) -> &str {
        self.path().rsplit_once('/').map_or("", |(folder, _)| folder)
    }

    pub fn exists(&self, side: Side) -> bool {
        self.info[side.index()].is_some()
    }

    /// 合成一条的改名或移动：各侧的路径不一样。
    pub fn is_renamed(&self) -> bool {
        let mut there = Side::all(true).iter().filter(|s| self.exists(**s)).map(|s| self.paths[s.index()].to_lowercase());
        let first = there.next();
        there.any(|p| Some(p) != first)
    }

    /// “下一处差异”会停在它上面。
    pub fn is_difference(&self) -> bool {
        matches!(self.status, Status::Different | Status::Only(_) | Status::Missing(_))
    }

    /// 这两侧是不是已知一样，用不着互相复制。
    pub fn same_between(&self, a: Side, b: Side) -> bool {
        match self.status {
            Status::Identical => true,
            _ => self.details.odd.is_some_and(|odd| odd != a && odd != b),
        }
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
    pub(crate) fn stopped(&self) -> bool {
        while self.pause.load(Relaxed) && !self.stop.load(Relaxed) {
            thread::sleep(Duration::from_millis(50));
        }
        self.stop.load(Relaxed)
    }

    pub(crate) fn at(&self, path: &str) {
        path.clone_into(&mut self.current.lock().unwrap());
    }
}

/// 两个或三个文件夹的对比结果。条目按目录树先序排列：文件夹后面紧跟它的内容。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FolderComparison {
    /// 按 [`Side::index`] 排：左、右，有第三个时再加上中间。
    pub roots: Vec<PathBuf>,
    pub items: Vec<Item>,
}

impl FolderComparison {
    /// 列出条目并全部比较。中途停止时，没轮到的标为 [`Status::Aborted`]。
    pub fn run(roots: Vec<PathBuf>, options: &FolderOptions, progress: &Progress) -> io::Result<FolderComparison> {
        let mut found = FolderComparison { roots, items: Vec::new() };
        let mut walk = Walk { options, progress, folded: cfg!(any(windows, target_os = "macos")), ancestors: Vec::new() };
        walk.folder(&mut found, Default::default(), None, 0, [true; 3])?;
        found.find_renames(&options.renames, progress);
        let all: Vec<usize> = (0..found.items.len()).collect();
        found.compare(&all, options, progress);
        Ok(found)
    }

    /// 有哪几侧，按画面从左到右。
    pub fn sides(&self) -> &'static [Side] {
        Side::all(self.roots.len() > 2)
    }

    /// 条目在一侧的完整路径，不管存不存在。
    pub fn path(&self, item: usize, side: Side) -> PathBuf {
        join(&self.roots[side.index()], &self.items[item].paths[side.index()])
    }

    /// 过滤器的条件要问的东西。
    pub fn facts(&self, item: usize) -> Facts<'_> {
        let it = &self.items[item];
        let one = |&s: &Side| Some((s, it.paths[s.index()].as_str(), self.path(item, s), it.info[s.index()].as_ref()?));
        Facts { sides: self.sides().iter().filter_map(one).collect() }
    }

    /// 文件夹及其全部内容的范围；文件只有自己。
    pub fn subtree(&self, item: usize) -> std::ops::Range<usize> {
        let depth = self.items[item].depth;
        let rest = self.items[item + 1..].iter().take_while(|i| i.depth > depth).count();
        item..item + 1 + rest
    }

    /// 对调两侧，不用重新比较。
    pub fn swap(&mut self, a: Side, b: Side) {
        let (x, y) = (a.index(), b.index());
        let turn = |side: &mut Side| {
            if *side == a {
                *side = b;
            } else if *side == b {
                *side = a;
            }
        };
        self.roots.swap(x, y);
        for item in &mut self.items {
            item.paths.swap(x, y);
            item.info.swap(x, y);
            item.moved.swap(x, y);
            item.details.encodings.swap(x, y);
            item.details.eols.swap(x, y);
            item.details.properties.swap(x, y);
            item.details.odd.iter_mut().for_each(turn);
            if let Status::Only(side) | Status::Missing(side) = &mut item.status {
                turn(side);
            }
        }
    }

    /// 重新读取这些条目（连同文件夹里的）并比较。各侧都没有了的会被去掉，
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
            let mut info = [None, None, None];
            for &side in self.sides() {
                info[side.index()] = Info::of(&self.path(i, side));
            }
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

    pub(crate) fn remove_missing(&mut self) {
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
        let all = thread::available_parallelism().map_or(1, usize::from);
        let threads = if options.threads == 0 { all } else { options.threads.min(all) }.min(files.len());
        let work = || {
            while let Some(&i) = files.get(next.fetch_add(1, Relaxed)) {
                let done = if progress.stopped() {
                    (Status::Aborted, Details::default())
                } else {
                    progress.at(&self.items[i].paths[0]);
                    let (status, mut details) = self.judge(i, options);
                    if !options.properties.is_empty() {
                        for side in self.sides().iter().filter(|s| self.items[i].exists(**s)) {
                            details.properties[side.index()] = properties::read(&self.path(i, *side), &options.properties);
                        }
                    }
                    (status, details)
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

    /// 比较一个文件的各侧。
    fn judge(&self, item: usize, options: &FolderOptions) -> (Status, Details) {
        let mut details = Details::default();
        let here = &self.items[item];
        let present: Vec<Side> = self.sides().iter().copied().filter(|s| here.exists(*s)).collect();
        if let [only] = present[..] {
            return (Status::Only(only), details);
        }
        let info = |side: Side| here.info[side.index()].as_ref().expect("只看有的几侧");
        let same_size = |a, b| info(a).size == info(b).size;
        let same_date = |a, b| {
            let (Some(a), Some(b)) = (info(a).modified, info(b).modified) else { return false };
            let apart = a.duration_since(b).unwrap_or_else(|e| e.duration());
            apart.is_zero() || options.ignore_small_time_difference && apart < Duration::from_secs(3)
        };
        let largest = present.iter().filter_map(|s| info(*s).size).max().unwrap_or(0);
        let method = match options.method {
            Method::FullContents | Method::QuickContents if largest > options.binary_limit => Method::BinaryContents,
            Method::FullContents if largest > options.quick_limit => Method::QuickContents,
            method => method,
        };
        let path = |side| self.path(item, side);
        let image = options.images.as_ref().filter(|i| i.0.takes_file(here.name()));
        let done = match method {
            Method::FullContents | Method::QuickContents | Method::BinaryContents if image.is_some() => {
                details.binary = true;
                let threshold = image.map_or(0.0, |i| i.1);
                let same = |a: &Path, b: &Path| -> Result<bool, ImageError> {
                    Ok(same_bytes(a, b)? || ImageFile::load(a)?.0.looks_like(&ImageFile::load(b)?.0, threshold))
                };
                Verdict::of(&present, |a, b| same(&path(a), &path(b)).map_err(|e| std::io::Error::other(e.to_string())))
            }
            Method::Existence => Ok(Verdict::Same),
            Method::Size => Verdict::of(&present, |a, b| Ok(same_size(a, b))),
            Method::Date => Verdict::of(&present, |a, b| Ok(same_date(a, b))),
            Method::DateAndSize => Verdict::of(&present, |a, b| Ok(same_size(a, b) && same_date(a, b))),
            Method::BinaryContents => Verdict::of(&present, |a, b| Ok(same_size(a, b) && same_bytes(&path(a), &path(b))?)),
            Method::FullContents | Method::QuickContents => {
                let files: Vec<(Side, PathBuf)> = present.iter().map(|s| (*s, path(*s))).collect();
                compare_contents(&files, options, method == Method::FullContents && !options.stop_at_first, &mut details)
            }
        };
        let verdict = match done {
            Ok(verdict) => verdict,
            Err(e) => return (Status::Failed(e.to_string()), details),
        };
        let differs = || options.also.as_ref().is_some_and(|c| !c.holds(&self.facts(item)));
        if verdict == Verdict::Same && present.len() == self.sides().len() && differs() {
            return (Status::Different, details);
        }
        if let Verdict::Odd(side) = verdict {
            details.odd = Some(side);
        }
        let missing = self.sides().iter().find(|s| !here.exists(**s));
        let status = match (missing, verdict) {
            (Some(&side), _) => {
                // 剩下的两侧相同，不一样的就是没有的这一侧。
                details.odd = (verdict == Verdict::Same).then_some(side);
                Status::Missing(side)
            }
            (None, Verdict::Same) => Status::Identical,
            _ => Status::Different,
        };
        (status, details)
    }

    /// 由下往上得出文件夹的结果。
    fn sum_up(&mut self, options: &FolderOptions) {
        /// 下级汇总到上级的结果。
        #[derive(Clone)]
        struct Below {
            worst: Status,
            /// 见过的不同之处是不是都在这一侧。
            odd: Option<Side>,
        }
        let sides = self.sides();
        // 子文件夹排在上级后面，倒着走时下级已经有了结果。
        let mut below = vec![Below { worst: Status::Identical, odd: None }; self.items.len()];
        for i in (0..self.items.len()).rev() {
            let item = &mut self.items[i];
            if item.is_folder && item.status != Status::Skipped {
                let present: Vec<Side> = sides.iter().copied().filter(|s| item.info[s.index()].is_some()).collect();
                let missing = sides.iter().copied().find(|s| !present.contains(s));
                item.status = match (&present[..], missing) {
                    ([only], _) => Status::Only(*only),
                    (_, Some(side)) => Status::Missing(side),
                    _ if !options.include_subfolders => Status::Skipped,
                    _ => below[i].worst.clone(),
                };
                item.details.odd = match item.status {
                    // 里面有的两侧都一样，就只差没有它的这一侧。
                    Status::Missing(side) if below[i].worst == Status::Identical || below[i].odd == Some(side) => Some(side),
                    Status::Different => below[i].odd,
                    _ => None,
                };
            }
            let Some(parent) = item.parent else { continue };
            let up = match &item.status {
                Status::Different | Status::Only(_) | Status::Missing(_) | Status::Failed(_) => Status::Different,
                Status::Aborted => Status::Aborted,
                _ => continue,
            };
            let odd = match item.status {
                Status::Only(side) if sides.len() > 2 => Some(side),
                _ => item.details.odd,
            };
            let above = &mut below[parent];
            // 第一个不同的说了算，以后遇到不在同一侧的就作废。
            above.odd = if above.worst == Status::Different { above.odd.filter(|o| Some(*o) == odd) } else { odd };
            if above.worst != Status::Different {
                above.worst = up;
            }
        }
    }
}

/// 两份或三份放在一起比的结果。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Same,
    Different,
    /// 三份里只有这一份不同。
    Odd(Side),
}

impl Verdict {
    /// 两两比较得出结果。
    fn of(sides: &[Side], same: impl Fn(Side, Side) -> io::Result<bool>) -> io::Result<Verdict> {
        let [a, b, ref rest @ ..] = *sides else { return Ok(Verdict::Same) };
        let first = same(a, b)?;
        let &[c] = rest else {
            return Ok(if first { Verdict::Same } else { Verdict::Different });
        };
        Ok(match (first, same(b, c)?) {
            (true, true) => Verdict::Same,
            (true, false) => Verdict::Odd(c),
            (false, true) => Verdict::Odd(a),
            (false, false) if same(a, c)? => Verdict::Odd(b),
            _ => Verdict::Different,
        })
    }
}

fn join(root: &Path, relative: &str) -> PathBuf {
    relative.split('/').filter(|part| !part.is_empty()).fold(root.to_owned(), |path, part| path.join(part))
}

pub(crate) fn same_bytes(a: &Path, b: &Path) -> io::Result<bool> {
    use io::Read;
    let mut files = [fs::File::open(a)?, fs::File::open(b)?];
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

/// 比较两份或三份的内容，`files` 按画面从左到右。
fn compare_contents(
    files: &[(Side, PathBuf)],
    options: &FolderOptions,
    count: bool,
    details: &mut Details,
) -> io::Result<Verdict> {
    let sides: Vec<Side> = files.iter().map(|f| f.0).collect();
    let at = |side: Side| sides.iter().position(|s| *s == side).expect("只问比较的几侧");
    let bytes = files.iter().map(|f| fs::read(&f.1)).collect::<io::Result<Vec<_>>>()?;
    let same_bytes = |a, b| Ok(bytes[at(a)] == bytes[at(b)]);
    // 读字节已经成功，解码只会因为是二进制而失败。
    let named: Vec<Option<&str>> = files.iter().map(|f| options.encodings.get(&f.1).map(String::as_str)).collect();
    let names: Vec<_> = files.iter().filter_map(|f| f.1.file_name()).map(|n| n.to_string_lossy()).collect();
    let names: Vec<&str> = names.iter().map(|n| &**n).collect();
    let choices = files.iter().find_map(|f| options.choices.get(&f.1)).cloned().unwrap_or_default();
    let plugin = |kind| options.plugins.chosen(kind, choices.of(kind), &names);
    let wrong = |e: String| io::Error::other(e);
    let mut unpacked = None;
    if let Some(pipeline) = plugin(PluginKind::Unpack) {
        let texts = files.iter().map(|f| options.plugins.unpack(&pipeline, &f.1)).collect::<Result<Vec<_>, _>>();
        match texts {
            Ok(texts) => {
                details.plugins[0] = Some(pipeline);
                unpacked = Some(texts.iter().map(|t| TextFile::decode(t.as_bytes())).collect::<Result<Vec<_>, _>>());
            }
            // 自动找来的插件读不懂，就当没有它。
            Err(_) if choices.unpack == Choice::Automatic => {}
            Err(e) => return Err(wrong(e)),
        }
    }
    let decode = || bytes.iter().zip(&named).map(|(b, name)| TextFile::decode_as(b, *name)).collect::<Result<Vec<_>, _>>();
    let Ok(texts) = unpacked.unwrap_or_else(decode) else {
        details.binary = true;
        return Verdict::of(&sides, same_bytes);
    };
    for (side, file) in sides.iter().zip(&texts) {
        let eol = if file.is_mixed_eol() { tr("混合") } else { file.eol().as_str() };
        details.encodings[side.index()] = Some(file.encoding_name());
        details.eols[side.index()] = file.text.contains('\n').then_some(eol);
    }
    if bytes.windows(2).all(|b| b[0] == b[1]) && named.windows(2).all(|n| n[0] == n[1]) {
        if count {
            (details.differences, details.ignored) = (Some(0), Some(0));
        }
        return Ok(Verdict::Same);
    }
    let comments = files.iter().find_map(|(_, p)| CommentStyle::of_extension(&p.extension()?.to_string_lossy()));
    let content = Options { inline: false, ..options.content };
    let rules = options.rules.clone();
    let eols = |i: usize| texts[i].eols(&texts[i].text);
    let text = |i: usize| texts[i].text.as_str();
    let mut given = [""; 3];
    for (side, file) in sides.iter().zip(&texts) {
        given[side.index()] = &file.text;
    }
    let mut changed = |kind, place: usize| -> io::Result<Option<Arc<[String; 3]>>> {
        let Some(pipeline) = plugin(kind) else { return Ok(None) };
        match options.plugins.apply_all(kind, &pipeline, given, &sides) {
            Ok(texts) => {
                details.plugins[place] = Some(pipeline);
                Ok(Some(Arc::new(texts)))
            }
            Err(_) if *choices.of(kind) == Choice::Automatic => Ok(None),
            Err(e) => Err(wrong(e)),
        }
    };
    let (read_as, align_as) = (changed(PluginKind::Prediff, 1)?, changed(PluginKind::Align, 2)?);
    let compared = if texts.len() > 2 {
        let eols = (!content.ignore_eol).then(|| [eols(0), eols(1), eols(2)]);
        Comparison::three_way([text(0), text(1), text(2)], &content, eols, &[], &Context { comments, rules, read_as: read_as.clone(), align_as, ..Context::default() })
    } else {
        // 两侧不一定是左右，换成两两比较时的次序。
        let two = |all: &Option<Arc<[String; 3]>>| all.as_ref().map(|t| Arc::new([t[sides[0].index()].clone(), t[sides[1].index()].clone(), String::new()]));
        let eols = (!content.ignore_eol).then(|| [eols(0), eols(1)]);
        Comparison::with_context(text(0), text(1), &content, &Context { eols, comments, rules, read_as: two(&read_as), align_as: two(&align_as), ..Context::default() })
    };
    let differences = compared.significant();
    if count {
        details.differences = Some(differences);
        details.ignored = Some(compared.hunks.len() - differences);
    }
    Verdict::of(&sides, |a, b| {
        let (one, two) = (&texts[at(a)], &texts[at(b)]);
        let encodings = content.ignore_codepage || one.encoding() == two.encoding() && one.has_bom() == two.has_bom();
        // 每处差异都是第三侧和它们不同，这两侧的内容就相同。
        let apart = |odd: Odd| match odd {
            Odd::One(side) => side == a || side == b,
            Odd::All => true,
        };
        Ok(encodings && !compared.hunks.iter().any(|h| !h.ignored && apart(h.odd)))
    })
}

struct Walk<'a> {
    options: &'a FolderOptions,
    progress: &'a Progress,
    /// 文件名不分大小写。
    folded: bool,
    /// 正在走的各级文件夹的真实路径，用来识破绕回上级的链接。
    ancestors: Vec<PathBuf>,
}

/// 同一个名字在各侧的条目：原名和是不是文件夹。
type Names = [Option<(String, bool)>; 3];

impl Walk<'_> {
    fn folder(
        &mut self,
        found: &mut FolderComparison,
        paths: [String; 3],
        parent: Option<usize>,
        depth: usize,
        present: [bool; 3],
    ) -> io::Result<()> {
        // 一侧同名的文件和文件夹分开列，所以键里带着类型。文件夹排在前面。
        let sides = found.sides();
        let mut names: BTreeMap<(bool, String), Names> = BTreeMap::new();
        for side in sides.iter().map(|s| s.index()).filter(|&s| present[s]) {
            for entry in fs::read_dir(join(&found.roots[side], &paths[side]))? {
                let entry = entry?;
                // 不是合法 Unicode 的名字没法显示，也没法照原样找回来，跳过。
                let Ok(name) = entry.file_name().into_string() else { continue };
                if self.options.skip_links && fs::symlink_metadata(entry.path()).is_ok_and(|m| m.is_symlink()) {
                    continue;
                }
                let is_folder = fs::metadata(entry.path()).is_ok_and(|m| m.is_dir());
                let key = if self.folded { name.to_lowercase() } else { name.clone() };
                names.entry((!is_folder, key)).or_default()[side] = Some((name, is_folder));
            }
        }
        for ((is_file, _), each) in names {
            if self.progress.stopped() {
                return Ok(());
            }
            // 一侧没有时借用别的一侧的名字。
            let any = sides.iter().find_map(|s| each[s.index()].as_ref()).map_or("", |(name, _)| name);
            let mut here: [String; 3] = Default::default();
            let mut info = [None, None, None];
            for side in sides.iter().map(|s| s.index()) {
                let name = each[side].as_ref().map_or(any, |(name, _)| name);
                here[side] = if paths[side].is_empty() { name.to_owned() } else { format!("{}/{name}", paths[side]) };
                if each[side].is_some() {
                    info[side] = Info::of(&join(&found.roots[side], &here[side]));
                }
            }
            let any = any.to_owned();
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
                status: Status::Pending,
                details: Details::default(),
                moved: Default::default(),
            });
            let taken = self.options.filter.takes(&any, !is_file, &found.facts(index));
            if !taken {
                found.items[index].status = Status::Skipped;
            }
            let alone = present.iter().filter(|p| **p).count() == 1;
            if is_file || !taken || !self.options.include_subfolders || alone && !self.options.walk_unique_folders {
                continue;
            }
            let side = present.iter().position(|p| *p).unwrap_or(0);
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
