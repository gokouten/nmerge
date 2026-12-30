//! 列表有哪些列、每列显示什么、怎样排序。名称、说明和默认显示与 WinMerge 相同。

use std::{cmp::Ordering, sync::LazyLock, time::SystemTime};

use chrono::{DateTime, Local};
use nmerge_core::{Info, Item, PROPERTIES, Side, Status, VERSION};

use crate::store::side_name;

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
    /// 比较时另外读出来的属性，按名字。
    Property(Side, &'static str),
    /// 用了哪个插件：解包、预比较、对齐。
    Plugin(usize),
}

pub struct Column {
    /// 保存设置和认列用。
    pub key: &'static str,
    title: &'static str,
    about: &'static str,
    pub width: f32,
    /// 靠右对齐。
    pub right: bool,
    /// 默认显示。
    pub shown: bool,
    pub kind: Kind,
}

impl Column {
    /// 列标题。附加属性的由“哪一侧”和“哪个属性”拼成。
    pub fn title(&self) -> String {
        match self.kind {
            Kind::Property(side, key) if key != VERSION => fill!("{0}{1}", [side_name(side), tr(self.title)]),
            _ => tr(self.title).to_owned(),
        }
    }

    pub fn about(&self) -> String {
        match self.kind {
            Kind::Property(side, key) if key != VERSION => {
                fill!("{0}文件的{1}，比较时从文件里读出来。", [side_name(side), tr(self.title)])
            }
            _ => tr(self.about).to_owned(),
        }
    }

    /// 只在比较三个文件夹时才有。
    pub fn is_middle(&self) -> bool {
        self.key.starts_with("middle_")
    }
}

const fn column(key: &'static str, title: &'static str, about: &'static str, width: f32, kind: Kind) -> Column {
    let right = matches!(kind, Kind::Size(_) | Kind::ShortSize(_) | Kind::Differences | Kind::Ignored);
    let shown = matches!(kind, Kind::Name | Kind::Folder | Kind::Result | Kind::Modified(_) | Kind::Extension);
    Column { key, title, about, width, right, shown, kind }
}

use Side::{Left as L, Middle as M, Right as R};
use nmerge_core::lang::{fill, tr};

pub static COLUMNS: [Column; 39] = [
    column("name", "文件名称", "条目的名称。", 220.0, Kind::Name),
    column("folder", "文件夹", "条目在哪个子文件夹里。", 140.0, Kind::Folder),
    column("result", "比较结果", "比较结果，写成一句话。", 210.0, Kind::Result),
    column("left_date", "左侧日期", "左边上次改动的时间。", 150.0, Kind::Modified(L)),
    column("middle_date", "中间日期", "中间上次改动的时间。", 150.0, Kind::Modified(M)),
    column("right_date", "右侧日期", "右边上次改动的时间。", 150.0, Kind::Modified(R)),
    column("left_created", "左侧创建时间", "左边是何时创建的。", 150.0, Kind::Created(L)),
    column("middle_created", "中间创建时间", "中间是何时创建的。", 150.0, Kind::Created(M)),
    column("right_created", "右侧创建时间", "右边是何时创建的。", 150.0, Kind::Created(R)),
    column("extension", "扩展名", "名称里最后一个点后面的部分。", 80.0, Kind::Extension),
    column("left_size", "左侧大小", "左边文件有多少字节。", 90.0, Kind::Size(L)),
    column("middle_size", "中间大小", "中间文件有多少字节。", 90.0, Kind::Size(M)),
    column("right_size", "右侧大小", "右边文件有多少字节。", 90.0, Kind::Size(R)),
    column("left_short_size", "左侧大小 (短)", "左边文件的大小，换算成 KB、MB。", 90.0, Kind::ShortSize(L)),
    column("middle_short_size", "中间大小 (短)", "中间文件的大小，换算成 KB、MB。", 90.0, Kind::ShortSize(M)),
    column("right_short_size", "右侧大小 (短)", "右边文件的大小，换算成 KB、MB。", 90.0, Kind::ShortSize(R)),
    column("newer", "较新的文件", "哪一边改动得更晚。", 100.0, Kind::Newer),
    column("left_version", "左侧文件版本", "左边文件的版本号，不是每种文件都有。", 100.0, Kind::Property(L, VERSION)),
    column("middle_version", "中间文件版本", "中间文件的版本号，不是每种文件都有。", 100.0, Kind::Property(M, VERSION)),
    column("right_version", "右侧文件版本", "右边文件的版本号，不是每种文件都有。", 100.0, Kind::Property(R, VERSION)),
    column("short_result", "简短结果", "比较结果，只写一两个词。", 90.0, Kind::ShortResult),
    column("binary", "二进制", "二进制文件标一个 *。", 60.0, Kind::Binary),
    column("left_attributes", "左侧属性", "左边的文件属性。", 80.0, Kind::Attributes(L)),
    column("middle_attributes", "中间属性", "中间的文件属性。", 80.0, Kind::Attributes(M)),
    column("right_attributes", "右侧属性", "右边的文件属性。", 80.0, Kind::Attributes(R)),
    column("left_encoding", "左侧文件编码", "左边文件的编码。", 110.0, Kind::Encoding(L)),
    column("middle_encoding", "中间文件编码", "中间文件的编码。", 110.0, Kind::Encoding(M)),
    column("right_encoding", "右侧文件编码", "右边文件的编码。", 110.0, Kind::Encoding(R)),
    column("differences", "差异", "有几处差异，被忽略的不算在内。", 60.0, Kind::Differences),
    column("ignored", "忽略的差异", "有几处差异因为选项设置而不计，也不能合并。", 80.0, Kind::Ignored),
    column("left_eol", "左侧换行符", "左边文件用哪种换行符。", 90.0, Kind::Eol(L)),
    column("middle_eol", "中间换行符", "中间文件用哪种换行符。", 90.0, Kind::Eol(M)),
    column("right_eol", "右侧换行符", "右边文件用哪种换行符。", 90.0, Kind::Eol(R)),
    column("unpacker", "解包插件", "所用的解包插件。", 100.0, Kind::Plugin(0)),
    column("prediffer", "预比较插件", "所用的比较前处理插件。", 100.0, Kind::Plugin(1)),
    column("aligner", "对齐器", "所用的对齐插件。", 100.0, Kind::Plugin(2)),
    column("left_name", "左侧文件名", "左边的名称。", 160.0, Kind::SideName(L)),
    column("middle_name", "中间文件名", "中间的名称。", 160.0, Kind::SideName(M)),
    column("right_name", "右侧文件名", "右边的名称。", 160.0, Kind::SideName(R)),
];

/// 附加属性的列，每个属性三侧各一列，选了才有。
static EXTRA: LazyLock<Vec<Column>> = LazyLock::new(|| {
    let sides = [("left", L), ("middle", M), ("right", R)];
    let all = PROPERTIES.iter().flat_map(|p| sides.map(|side| (p, side)));
    all.map(|(p, (name, side))| {
        column(format!("{name}_prop_{}", p.key).leak(), p.title, "", 120.0, Kind::Property(side, p.key))
    })
    .collect()
});

pub fn find(key: &str) -> Option<&'static Column> {
    COLUMNS.iter().chain(EXTRA.iter()).find(|c| c.key == key)
}

/// 选了哪些附加属性，按列的先后。
pub fn properties(order: &[(&'static str, bool)]) -> Vec<&'static str> {
    let mut all = Vec::new();
    for (key, _) in order {
        if let Some(Column { kind: Kind::Property(_, name), .. }) = EXTRA.iter().find(|c| c.key == *key)
            && !all.contains(name)
        {
            all.push(*name);
        }
    }
    all
}

/// 换一批附加属性：不要的列去掉，新添的排在最后。
pub fn with_properties(order: &mut Vec<(&'static str, bool)>, three: bool, chosen: &[&'static str]) {
    let wanted = |c: &Column| matches!(c.kind, Kind::Property(_, name) if chosen.contains(&name));
    order.retain(|(key, _)| EXTRA.iter().find(|c| c.key == *key).is_none_or(wanted));
    for name in chosen {
        let new = EXTRA.iter().filter(|c| matches!(c.kind, Kind::Property(_, n) if n == *name) && (three || !c.is_middle()));
        for c in new {
            if !order.iter().any(|(key, _)| *key == c.key) {
                order.push((c.key, true));
            }
        }
    }
}

/// 两个或三个文件夹对比时默认的列序，`true` 是显示的。
pub fn default_order(three: bool) -> Vec<(&'static str, bool)> {
    COLUMNS.iter().filter(|c| three || !c.is_middle()).map(|c| (c.key, c.shown)).collect()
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

/// 长格式的比较结果。`roots` 是各侧的根文件夹，按 [`Side::index`] 排。
pub fn result(item: &Item, roots: &[String]) -> String {
    let place = |side: Side| match item.folder() {
        "" => roots[side.index()].clone(),
        folder => format!("{}{}{folder}", roots[side.index()], std::path::MAIN_SEPARATOR),
    };
    // 三个里有两个一样时说明是哪两个。
    let rest = match item.details.odd {
        Some(Side::Left) => tr("（中间与右侧一致）"),
        Some(Side::Middle) => tr("（左侧与右侧一致）"),
        Some(Side::Right) => tr("（左侧与中间一致）"),
        None => "",
    };
    let text = match &item.status {
        Status::Pending => String::new(),
        Status::Identical if item.is_folder => tr("完全相同").to_owned(),
        Status::Identical if item.details.binary => tr("二进制内容一致").to_owned(),
        // 只看了日期、大小时，不知道是不是文本。
        Status::Identical if item.details.eols == [const { None }; 3] && item.details.encodings == [const { None }; 3] => tr("完全相同").to_owned(),
        Status::Identical => tr("文本内容一致").to_owned(),
        Status::Different if item.is_folder => tr("文件夹不同").to_owned(),
        Status::Different if item.details.binary => tr("二进制内容不一致").to_owned(),
        Status::Different if item.details.encodings == [const { None }; 3] => tr("文件不同").to_owned(),
        Status::Different => tr("文本内容不一致").to_owned(),
        Status::Only(side) => fill!("仅在{0}：{1}", [side_name(*side), place(*side)]),
        Status::Missing(side) => fill!("{0}没有：{1}", [side_name(*side), place(*side)]),
        Status::Skipped if item.is_folder => tr("文件夹已跳过").to_owned(),
        Status::Skipped => tr("文件已跳过").to_owned(),
        Status::Aborted => tr("条目已取消").to_owned(),
        Status::Failed(why) => fill!("没能比较：{why}", why),
    };
    // 改过名的另一个在哪里。
    let there = Side::all(true).iter().find_map(|s| Some((*s, item.moved[s.index()].as_deref()?)));
    let moved = match there {
        Some((side, path)) => fill!("（{0}改成了 {1}）", [side_name(side), super::shown_path(path)]),
        None if item.is_renamed() => tr("（改过名或移动过）").to_owned(),
        None => String::new(),
    };
    text + rest + &moved
}

fn short_result(status: &Status) -> &'static str {
    match status {
        Status::Pending | Status::Aborted => "",
        Status::Identical => tr("完全相同"),
        Status::Different => tr("不同"),
        Status::Only(Side::Left) => tr("只存在左侧"),
        Status::Only(Side::Middle) => tr("只存在中间"),
        Status::Only(Side::Right) => tr("只存在右侧"),
        Status::Missing(Side::Left) => tr("左侧没有"),
        Status::Missing(Side::Middle) => tr("中间没有"),
        Status::Missing(Side::Right) => tr("右侧没有"),
        Status::Skipped => tr("已跳过"),
        Status::Failed(_) => tr("错误"),
    }
}

fn extension(item: &Item) -> &str {
    match item.name().rsplit_once('.') {
        Some((name, extension)) if !item.is_folder && !name.is_empty() => extension,
        _ => "",
    }
}

fn newer(item: &Item) -> &'static str {
    let mut times: Vec<(SystemTime, Side)> =
        Side::all(true).iter().filter_map(|&s| Some((item.info[s.index()].as_ref()?.modified?, s))).collect();
    times.sort_by_key(|t| t.0);
    match times[..] {
        [.., (before, _), (last, side)] if !item.is_folder && before < last => side_name(side),
        _ => "",
    }
}

/// 一格的文字。
pub fn cell(kind: Kind, item: &Item, roots: &[String]) -> String {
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
        Kind::Property(s, name) => item.details.properties[s.index()].get(name).cloned().unwrap_or_default(),
        Kind::Plugin(i) => item.details.plugins[i].clone().unwrap_or_default(),
    }
}

/// 两个条目按一列比较。文字不分大小写，数字和日期按大小。
pub fn compare(kind: Kind, a: &Item, b: &Item, roots: &[String]) -> Ordering {
    fn info(item: &Item, side: Side) -> Option<&Info> {
        item.info[side.index()].as_ref()
    }
    match kind {
        Kind::Modified(s) => info(a, s).map(|i| i.modified).cmp(&info(b, s).map(|i| i.modified)),
        Kind::Created(s) => info(a, s).map(|i| i.created).cmp(&info(b, s).map(|i| i.created)),
        Kind::Size(s) | Kind::ShortSize(s) => info(a, s).map(|i| i.size).cmp(&info(b, s).map(|i| i.size)),
        Kind::Differences => a.details.differences.cmp(&b.details.differences),
        Kind::Ignored => a.details.ignored.cmp(&b.details.ignored),
        Kind::Property(..) => {
            // “1920”“44100 Hz”“1.10.0.2”按数字的大小，不按字，排在别的前面。
            let key = |item: &Item| {
                let text = cell(kind, item, roots).to_lowercase();
                let measured = text.starts_with(|c: char| c.is_ascii_digit()) && text.chars().filter(|c| c.is_alphabetic()).count() < 5;
                let numbers = text.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse::<u64>().ok());
                (!measured, if measured { numbers.collect() } else { Vec::new() }, text)
            };
            key(a).cmp(&key(b))
        }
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
