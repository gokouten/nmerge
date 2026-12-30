//! 文件夹对比的设置：比较方法、列表里显示什么、列的样子。全部标签共用，会保存。

use std::collections::BTreeMap;

use nmerge_core::{Condition, Filter, FilterFile, FolderOptions, Item, Method, Options, RenameKey, Renames, Side, Status};

use nmerge_core::lang::tr;

use super::columns;

/// 比较后自动展开哪些子文件夹。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Expand {
    #[default]
    None,
    All,
    Different,
    Identical,
}

/// 菜单“视图”里决定列出哪些条目的开关。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Show {
    Identical,
    Different,
    /// 只有这一侧才有的。
    Only(Side),
    /// 三个文件夹对比：只有这一侧不同的。
    Odd(Side),
    /// 三个文件夹对比：只有这一侧没有的。
    Missing(Side),
    Skipped,
    Binaries,
    /// 手工隐藏的条目。
    Hidden,
    EmptyFolders,
    Tree,
}

#[derive(Clone, PartialEq)]
pub struct FolderSettings {
    pub method: Method,
    pub ignore_small_time_difference: bool,
    pub include_subfolders: bool,
    pub expand: Expand,
    pub walk_unique_folders: bool,
    /// 单位 MB。
    pub quick_limit: u64,
    pub binary_limit: u64,
    pub filter: String,
    pub identical: bool,
    pub different: bool,
    /// 每侧一个的开关，按 [`Side::index`] 排。
    pub only: [bool; 3],
    pub odd: [bool; 3],
    pub missing: [bool; 3],
    pub skipped: bool,
    pub binaries: bool,
    pub hidden: bool,
    pub empty_folders: bool,
    pub tree: bool,
    pub filter_bar: bool,
    /// 找改了名的、移了位置的文件。
    pub renamed: bool,
    pub moved: bool,
    /// 凭什么找，写成 `Name;Size`。
    pub rename_keys: String,
    pub merge_renames: bool,
    /// 附加的比较条件，空的没有。
    pub also: String,
    pub stop_at_first: bool,
    pub skip_links: bool,
    /// 零是全部核心。
    pub threads: usize,
    /// 删除时放进回收站。
    pub recycle: bool,
    pub confirm_copy: bool,
    pub confirm_move: bool,
    /// 全部列的次序和是否显示：两个文件夹的，和三个文件夹的。
    pub columns: [Vec<(&'static str, bool)>; 2],
    /// 用户拖过的列宽。
    pub widths: BTreeMap<&'static str, f32>,
    /// 按哪一列排序、是否升序；`None` 是文件夹在前、按名字。
    pub sort: Option<(&'static str, bool)>,
}

impl Default for FolderSettings {
    fn default() -> FolderSettings {
        FolderSettings {
            method: Method::FullContents,
            ignore_small_time_difference: false,
            include_subfolders: true,
            expand: Expand::None,
            walk_unique_folders: true,
            quick_limit: 4,
            binary_limit: 64,
            filter: "*.*".to_owned(),
            identical: true,
            different: true,
            only: [true; 3],
            odd: [true; 3],
            missing: [true; 3],
            skipped: false,
            binaries: true,
            hidden: false,
            empty_folders: true,
            tree: true,
            filter_bar: false,
            renamed: false,
            moved: false,
            rename_keys: String::new(),
            merge_renames: false,
            also: String::new(),
            stop_at_first: false,
            skip_links: false,
            threads: 0,
            recycle: true,
            confirm_copy: true,
            confirm_move: true,
            columns: [false, true].map(columns::default_order),
            widths: BTreeMap::new(),
            sort: None,
        }
    }
}

pub const METHODS: [(Method, &str, &str); 7] = [
    (Method::FullContents, "contents", "全部内容"),
    (Method::QuickContents, "quick", "快速内容"),
    (Method::BinaryContents, "binary", "二进制内容"),
    (Method::Date, "date", "修改日期"),
    (Method::DateAndSize, "date_size", "日期加大小"),
    (Method::Size, "size", "文件大小"),
    (Method::Existence, "existence", "存在性"),
];

pub const EXPANDS: [(Expand, &str, &str); 4] = [
    (Expand::None, "none", "不展开"),
    (Expand::All, "all", "展开全部子文件夹"),
    (Expand::Different, "different", "展开不同的子目录"),
    (Expand::Identical, "identical", "展开相同的子目录"),
];

/// 改名检测可以看的东西：设置里的写法和菜单里的名字。
pub const RENAME_KEYS: [(RenameKey, &str, &str); 6] = [
    (RenameKey::Name, "Name", "名字"),
    (RenameKey::BaseName, "BaseName", "名字，不管扩展名"),
    (RenameKey::RelativePath, "RelativePath", "相对路径"),
    (RenameKey::Size, "Size", "大小"),
    (RenameKey::Date, "Date", "修改日期"),
    (RenameKey::Content, "Content", "内容"),
];

/// 改名检测的几种：找改名的、找移动的。
pub const DETECTIONS: [((bool, bool), &str, &str); 4] = [
    ((false, false), "none", "不找"),
    ((true, false), "renamed", "只找改了名的"),
    ((false, true), "moved", "只找换了文件夹的"),
    ((true, true), "both", "改名的和换了文件夹的都找"),
];

impl FolderSettings {
    fn renames(&self) -> Renames {
        let key = |word: &str| RENAME_KEYS.iter().find(|k| k.1.eq_ignore_ascii_case(word)).map(|k| k.0);
        Renames {
            renamed: self.renamed,
            moved: self.moved,
            keys: self.rename_keys.split([';', ',', ' ']).filter_map(key).collect(),
            merge: self.merge_renames,
        }
    }

    pub fn detection(&self) -> &'static str {
        DETECTIONS.iter().find(|d| d.0 == (self.renamed, self.moved)).map_or("", |d| d.1)
    }

    pub fn show(&mut self, what: Show) -> &mut bool {
        match what {
            Show::Identical => &mut self.identical,
            Show::Different => &mut self.different,
            Show::Only(side) => &mut self.only[side.index()],
            Show::Odd(side) => &mut self.odd[side.index()],
            Show::Missing(side) => &mut self.missing[side.index()],
            Show::Skipped => &mut self.skipped,
            Show::Binaries => &mut self.binaries,
            Show::Hidden => &mut self.hidden,
            Show::EmptyFolders => &mut self.empty_folders,
            Show::Tree => &mut self.tree,
        }
    }

    /// 两个或三个文件夹对比时的列。
    pub fn columns(&self, three: bool) -> &Vec<(&'static str, bool)> {
        &self.columns[usize::from(three)]
    }

    /// 现在显示的列，按次序。
    pub fn shown_columns(&self, three: bool) -> Vec<&'static columns::Column> {
        self.columns(three).iter().filter(|(_, on)| *on).filter_map(|(key, _)| columns::find(key)).collect()
    }

    /// 显示的列里有哪些要另外从文件里读，次序固定。
    pub fn wanted_properties(&self, three: bool) -> Vec<&'static str> {
        let name = |c: &&columns::Column| match c.kind {
            columns::Kind::Property(_, name) => Some(name),
            _ => None,
        };
        let mut all: Vec<_> = self.shown_columns(three).iter().filter_map(name).collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    pub fn method_name(&self) -> &'static str {
        METHODS.iter().find(|m| m.0 == self.method).map_or("", |m| tr(m.2))
    }

    /// 交给引擎的部分。内容怎样算相同，与文本对比用同一份选项。
    pub fn options(&self, content: Options, files: &[FilterFile]) -> FolderOptions {
        FolderOptions {
            method: self.method,
            include_subfolders: self.include_subfolders,
            walk_unique_folders: self.walk_unique_folders,
            ignore_small_time_difference: self.ignore_small_time_difference,
            quick_limit: self.quick_limit << 20,
            binary_limit: self.binary_limit << 20,
            filter: Filter::with(&self.filter, files),
            images: None,
            content,
            rules: Default::default(),
            encodings: BTreeMap::new(),
            renames: self.renames(),
            also: Condition::of_files(&self.also).ok(),
            stop_at_first: self.stop_at_first,
            skip_links: self.skip_links,
            threads: self.threads,
            properties: Vec::new(),
            plugins: Default::default(),
            choices: BTreeMap::new(),
        }
    }

    /// 条目按自己的结果该不该列出来。
    pub fn lists(&self, item: &Item) -> bool {
        if item.details.binary && !self.binaries {
            return false;
        }
        match item.status {
            Status::Identical => self.identical,
            Status::Only(side) => self.only[side.index()],
            Status::Missing(side) => self.missing[side.index()],
            // 不包含子目录时，两侧都有的文件夹没有比较，但还要能点进去。
            Status::Skipped => self.skipped || item.is_folder && !self.include_subfolders,
            Status::Different if !item.details.odd.is_none_or(|side| self.odd[side.index()]) => false,
            Status::Different | Status::Failed(_) | Status::Aborted | Status::Pending => self.different,
        }
    }

    /// 存成“名字、值”。
    pub fn describe(&self) -> Vec<(&'static str, String)> {
        let method = METHODS.iter().find(|m| m.0 == self.method).map_or("", |m| m.1);
        let expand = EXPANDS.iter().find(|e| e.0 == self.expand).map_or("", |e| e.1);
        let columns = self.columns.each_ref().map(|c| {
            let all: Vec<String> = c.iter().map(|(k, on)| format!("{}{k}", if *on { "+" } else { "-" })).collect();
            all.join(",")
        });
        let [columns, columns3] = columns;
        let sides = |on: &[bool; 3]| on.map(|on| if on { "1" } else { "0" }).concat();
        let widths: Vec<String> = self.widths.iter().map(|(k, w)| format!("{k}:{w}")).collect();
        let sort = self.sort.map_or(String::new(), |(k, up)| format!("{}{k}", if up { "+" } else { "-" }));
        vec![
            ("folder_method", method.to_owned()),
            ("folder_small_time", self.ignore_small_time_difference.to_string()),
            ("folder_subfolders", self.include_subfolders.to_string()),
            ("folder_expand", expand.to_owned()),
            ("folder_walk_unique", self.walk_unique_folders.to_string()),
            ("folder_quick_limit", self.quick_limit.to_string()),
            ("folder_binary_limit", self.binary_limit.to_string()),
            ("folder_filter", self.filter.clone()),
            ("folder_show_identical", self.identical.to_string()),
            ("folder_show_different", self.different.to_string()),
            ("folder_show_only", sides(&self.only)),
            ("folder_show_odd", sides(&self.odd)),
            ("folder_show_missing", sides(&self.missing)),
            ("folder_show_skipped", self.skipped.to_string()),
            ("folder_show_binaries", self.binaries.to_string()),
            ("folder_show_empty", self.empty_folders.to_string()),
            ("folder_tree", self.tree.to_string()),
            ("folder_filter_bar", self.filter_bar.to_string()),
            ("folder_detection", self.detection().to_owned()),
            ("folder_rename_keys", self.rename_keys.clone()),
            ("folder_merge_renames", self.merge_renames.to_string()),
            ("folder_also", self.also.clone()),
            ("folder_stop_at_first", self.stop_at_first.to_string()),
            ("folder_skip_links", self.skip_links.to_string()),
            ("folder_threads", self.threads.to_string()),
            ("folder_recycle", self.recycle.to_string()),
            ("folder_confirm_copy", self.confirm_copy.to_string()),
            ("folder_confirm_move", self.confirm_move.to_string()),
            ("folder_columns", columns),
            ("folder_columns3", columns3),
            ("folder_widths", widths.join(",")),
            ("folder_sort", sort),
        ]
    }

    /// 读回一项。认不出的名字和值跳过。
    pub fn restore(&mut self, name: &str, value: &str) {
        let on = value == "true";
        let sides = |now: [bool; 3]| {
            let read: Vec<bool> = value.chars().map(|c| c == '1').collect();
            read.try_into().unwrap_or(now)
        };
        match name {
            "folder_method" => self.method = METHODS.iter().find(|m| m.1 == value).map_or(self.method, |m| m.0),
            "folder_small_time" => self.ignore_small_time_difference = on,
            "folder_subfolders" => self.include_subfolders = on,
            "folder_expand" => self.expand = EXPANDS.iter().find(|e| e.1 == value).map_or(self.expand, |e| e.0),
            "folder_walk_unique" => self.walk_unique_folders = on,
            "folder_quick_limit" => self.quick_limit = value.parse().unwrap_or(self.quick_limit),
            "folder_binary_limit" => self.binary_limit = value.parse().unwrap_or(self.binary_limit),
            "folder_filter" => self.filter = value.to_owned(),
            "folder_show_identical" => self.identical = on,
            "folder_show_different" => self.different = on,
            "folder_show_only" => self.only = sides(self.only),
            "folder_show_odd" => self.odd = sides(self.odd),
            "folder_show_missing" => self.missing = sides(self.missing),
            "folder_show_skipped" => self.skipped = on,
            "folder_show_binaries" => self.binaries = on,
            "folder_show_empty" => self.empty_folders = on,
            "folder_tree" => self.tree = on,
            "folder_filter_bar" => self.filter_bar = on,
            "folder_detection" => {
                (self.renamed, self.moved) = DETECTIONS.iter().find(|d| d.1 == value).map_or((self.renamed, self.moved), |d| d.0);
            }
            "folder_rename_keys" => self.rename_keys = value.to_owned(),
            "folder_merge_renames" => self.merge_renames = on,
            "folder_also" => self.also = value.to_owned(),
            "folder_stop_at_first" => self.stop_at_first = on,
            "folder_skip_links" => self.skip_links = on,
            "folder_threads" => self.threads = value.parse().unwrap_or(0),
            "folder_recycle" => self.recycle = on,
            "folder_confirm_copy" => self.confirm_copy = on,
            "folder_confirm_move" => self.confirm_move = on,
            "folder_columns" | "folder_columns3" => {
                let three = name == "folder_columns3";
                let signed = |w: &str| {
                    let column = columns::find(w.get(1..)?).filter(|c| three || !c.is_middle())?;
                    Some((column.key, w.starts_with('+')))
                };
                let mut order: Vec<_> = value.split(',').filter_map(signed).collect();
                // 新版本加的列排在最后。
                for (key, _) in columns::default_order(three) {
                    if !order.iter().any(|(k, _)| *k == key) {
                        order.push((key, false));
                    }
                }
                self.columns[usize::from(three)] = order;
            }
            "folder_widths" => {
                let one = |w: &str| {
                    let (key, width) = w.split_once(':')?;
                    Some((columns::find(key)?.key, width.parse().ok()?))
                };
                self.widths = value.split(',').filter_map(one).collect();
            }
            "folder_sort" => self.sort = value.get(1..).and_then(columns::find).map(|c| (c.key, value.starts_with('+'))),
            _ => {}
        }
    }
}
