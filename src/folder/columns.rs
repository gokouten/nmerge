//! 列表有哪些列、每列显示什么、怎样排序。名称、说明和默认显示与 WinMerge 相同。

use std::{cmp::Ordering, time::SystemTime};

use chrono::{DateTime, Local};
use nmerge_core::{Info, Item, Side, Status};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Name,
    Folder,
    Result,
    Modified(Side),
    Created(Side),
    Extension,
    Size(Side),
    ShortSize(Side),
    Newer,
    ShortResult,
    Binary,
    Attributes(Side),
    Encoding(Side),
    Differences,
    Ignored,
    Eol(Side),
    SideName(Side),
    /// 还填不出内容：文件版本和插件。
    Blank,
}

pub struct Column {
    /// 保存设置和认列用。
    pub key: &'static str,
    pub title: &'static str,
    pub about: &'static str,
    pub width: f32,
    /// 靠右对齐。
    pub right: bool,
    /// 默认显示。
    pub shown: bool,
    pub kind: Kind,
}

const fn column(key: &'static str, title: &'static str, about: &'static str, width: f32, kind: Kind) -> Column {
    let right = matches!(kind, Kind::Size(_) | Kind::ShortSize(_) | Kind::Differences | Kind::Ignored);
    let shown = matches!(kind, Kind::Name | Kind::Folder | Kind::Result | Kind::Modified(_) | Kind::Extension);
    Column { key, title, about, width, right, shown, kind }
}

use Side::{Left as L, Right as R};

pub static COLUMNS: [Column; 30] = [
    column("name", "文件名称", "条目的名称。", 220.0, Kind::Name),
    column("folder", "文件夹", "条目在哪个子文件夹里。", 140.0, Kind::Folder),
    column("result", "比较结果", "比较结果，写成一句话。", 210.0, Kind::Result),
    column("left_date", "左侧日期", "左边上次改动的时间。", 150.0, Kind::Modified(L)),
    column("right_date", "右侧日期", "右边上次改动的时间。", 150.0, Kind::Modified(R)),
    column("left_created", "左侧创建时间", "左边是何时创建的。", 150.0, Kind::Created(L)),
    column("right_created", "右侧创建时间", "右边是何时创建的。", 150.0, Kind::Created(R)),
    column("extension", "扩展名", "名称里最后一个点后面的部分。", 80.0, Kind::Extension),
    column("left_size", "左侧大小", "左边文件有多少字节。", 90.0, Kind::Size(L)),
    column("right_size", "右侧大小", "右边文件有多少字节。", 90.0, Kind::Size(R)),
    column("left_short_size", "左侧大小 (短)", "左边文件的大小，换算成 KB、MB。", 90.0, Kind::ShortSize(L)),
    column("right_short_size", "右侧大小 (短)", "右边文件的大小，换算成 KB、MB。", 90.0, Kind::ShortSize(R)),
    column("newer", "较新的文件", "哪一边改动得更晚。", 100.0, Kind::Newer),
    column("left_version", "左侧文件版本", "左边文件的版本号，不是每种文件都有。", 100.0, Kind::Blank),
    column("right_version", "右侧文件版本", "右边文件的版本号，不是每种文件都有。", 100.0, Kind::Blank),
    column("short_result", "简短结果", "比较结果，只写一两个词。", 90.0, Kind::ShortResult),
    column("binary", "二进制", "二进制文件标一个 *。", 60.0, Kind::Binary),
    column("left_attributes", "左侧属性", "左边的文件属性。", 80.0, Kind::Attributes(L)),
    column("right_attributes", "右侧属性", "右边的文件属性。", 80.0, Kind::Attributes(R)),
    column("left_encoding", "左侧文件编码", "左边文件的编码。", 110.0, Kind::Encoding(L)),
    column("right_encoding", "右侧文件编码", "右边文件的编码。", 110.0, Kind::Encoding(R)),
    column("differences", "差异", "有几处差异，被忽略的不算在内。", 60.0, Kind::Differences),
    column("ignored", "忽略的差异", "有几处差异因为选项设置而不计，也不能合并。", 80.0, Kind::Ignored),
    column("left_eol", "左侧换行符", "左边文件用哪种换行符。", 90.0, Kind::Eol(L)),
    column("right_eol", "右侧换行符", "右边文件用哪种换行符。", 90.0, Kind::Eol(R)),
    column("unpacker", "解包插件", "所用的解包插件。", 100.0, Kind::Blank),
    column("prediffer", "预比较插件", "所用的比较前处理插件。", 100.0, Kind::Blank),
    column("aligner", "对齐器", "所用的对齐插件。", 100.0, Kind::Blank),
    column("left_name", "左侧文件名", "左边的名称。", 160.0, Kind::SideName(L)),
    column("right_name", "右侧文件名", "右边的名称。", 160.0, Kind::SideName(R)),
];

pub fn find(key: &str) -> Option<&'static Column> {
    COLUMNS.iter().find(|c| c.key == key)
}

/// 默认的列序，`true` 是显示的。
pub fn default_order() -> Vec<(&'static str, bool)> {
    COLUMNS.iter().map(|c| (c.key, c.shown)).collect()
}

pub fn date(time: Option<SystemTime>) -> String {
    time.map_or(String::new(), |t| DateTime::<Local>::from(t).format("%Y/%m/%d %H:%M:%S").to_string())
}

/// 三位一组的字节数。
fn grouped(bytes: u64) -> String {
    let digits = bytes.to_string();
    let mut out = String::with_capacity(digits.len() * 4 / 3);
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

fn short(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut size = bytes as f64 / 1024.0;
    let mut unit = 0;
    while size >= 1024.0 && unit + 1 < UNITS.len() {
        size /= 1024.0;
        unit += 1;
    }
    format!("{size:.1} {}", UNITS[unit])
}

/// 长格式的比较结果。`roots` 是两侧的根文件夹。
pub fn result(item: &Item, roots: &[String; 2]) -> String {
    match &item.status {
        Status::Pending => String::new(),
        Status::Identical if item.is_folder => "完全相同".to_owned(),
        Status::Identical if item.details.binary => "二进制内容一致".to_owned(),
        // 只看了日期、大小时，不知道是不是文本。
        Status::Identical if item.details.eols == [None, None] && item.details.encodings == [None, None] => "完全相同".to_owned(),
        Status::Identical => "文本内容一致".to_owned(),
        Status::Different if item.is_folder => "文件夹不同".to_owned(),
        Status::Different if item.details.binary => "二进制内容不一致".to_owned(),
        Status::Different if item.details.encodings == [None, None] => "文件不同".to_owned(),
        Status::Different => "文本内容不一致".to_owned(),
        Status::Only(side) => {
            let place = match item.folder() {
                "" => roots[side.index()].clone(),
                folder => format!("{}{}{folder}", roots[side.index()], std::path::MAIN_SEPARATOR),
            };
            format!("仅在{}：{place}", crate::store::side_name(*side))
        }
        Status::Skipped if item.is_folder => "文件夹已跳过".to_owned(),
        Status::Skipped => "文件已跳过".to_owned(),
        Status::Aborted => "条目已取消".to_owned(),
        Status::Failed(why) => format!("没能比较：{why}"),
    }
}

fn short_result(status: &Status) -> &'static str {
    match status {
        Status::Pending | Status::Aborted => "",
        Status::Identical => "完全相同",
        Status::Different => "不同",
        Status::Only(Side::Left) => "只存在左侧",
        Status::Only(Side::Right) => "只存在右侧",
        Status::Skipped => "已跳过",
        Status::Failed(_) => "错误",
    }
}

fn extension(item: &Item) -> &str {
    match item.name().rsplit_once('.') {
        Some((name, extension)) if !item.is_folder && !name.is_empty() => extension,
        _ => "",
    }
}

fn newer(item: &Item) -> &'static str {
    let [Some(left), Some(right)] = item.info.each_ref().map(|i| i.as_ref().and_then(|i| i.modified)) else { return "" };
    match left.cmp(&right) {
        _ if item.is_folder => "",
        Ordering::Greater => "左侧",
        Ordering::Less => "右侧",
        Ordering::Equal => "",
    }
}

/// 一格的文字。
pub fn cell(kind: Kind, item: &Item, roots: &[String; 2]) -> String {
    let info = |side: Side| item.info[side.index()].as_ref();
    let on = |side: Side, f: &dyn Fn(&Info) -> String| info(side).map_or(String::new(), f);
    match kind {
        Kind::Name => item.name().to_owned(),
        Kind::Folder => item.folder().replace('/', std::path::MAIN_SEPARATOR_STR),
        Kind::Result => result(item, roots),
        Kind::Modified(s) => on(s, &|i| date(i.modified)),
        Kind::Created(s) => on(s, &|i| date(i.created)),
        Kind::Extension => extension(item).to_owned(),
        Kind::Size(s) => on(s, &|i| i.size.map_or(String::new(), grouped)),
        Kind::ShortSize(s) => on(s, &|i| i.size.map_or(String::new(), short)),
        Kind::Newer => newer(item).to_owned(),
        Kind::ShortResult => short_result(&item.status).to_owned(),
        Kind::Binary => if item.details.binary { "*" } else { "" }.to_owned(),
        Kind::Attributes(s) => on(s, &|i| if i.read_only { "R".to_owned() } else { String::new() }),
        Kind::Encoding(s) => item.details.encodings[s.index()].clone().unwrap_or_default(),
        Kind::Differences => item.details.differences.map_or(String::new(), |n| n.to_string()),
        Kind::Ignored => item.details.ignored.map_or(String::new(), |n| n.to_string()),
        Kind::Eol(s) => item.details.eols[s.index()].unwrap_or("").to_owned(),
        Kind::SideName(s) => match info(s) {
            Some(_) => nmerge_core::name_of(&item.paths[s.index()]).to_owned(),
            None => String::new(),
        },
        Kind::Blank => String::new(),
    }
}

/// 两个条目按一列比较。文字不分大小写，数字和日期按大小。
pub fn compare(kind: Kind, a: &Item, b: &Item, roots: &[String; 2]) -> Ordering {
    fn info(item: &Item, side: Side) -> Option<&Info> {
        item.info[side.index()].as_ref()
    }
    match kind {
        Kind::Modified(s) => info(a, s).map(|i| i.modified).cmp(&info(b, s).map(|i| i.modified)),
        Kind::Created(s) => info(a, s).map(|i| i.created).cmp(&info(b, s).map(|i| i.created)),
        Kind::Size(s) | Kind::ShortSize(s) => info(a, s).map(|i| i.size).cmp(&info(b, s).map(|i| i.size)),
        Kind::Differences => a.details.differences.cmp(&b.details.differences),
        Kind::Ignored => a.details.ignored.cmp(&b.details.ignored),
        _ => cell(kind, a, roots).to_lowercase().cmp(&cell(kind, b, roots).to_lowercase()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_grouped_and_shortened() {
        assert_eq!([0, 999, 1000, 1234567].map(grouped), ["0", "999", "1,000", "1,234,567"]);
        assert_eq!([1023, 1024, 1536, 5 << 20].map(short), ["1023 B", "1.0 KB", "1.5 KB", "5.0 MB"]);
    }
}
