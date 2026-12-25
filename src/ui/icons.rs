//! 工具栏图标，全部为本项目自绘（未使用 WinMerge 的图标文件）。16 × 16。

use nmerge_core::Side;
use nsh_core::element::ImageSrc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    New,
    Open,
    Save,
    Undo,
    Redo,
    LineDiff,
    Next,
    Previous,
    First,
    Current,
    Last,
    NextConflict,
    PreviousConflict,
    AutoMerge,
    ToRight,
    ToLeft,
    ToRightNext,
    ToLeftNext,
    AllRight,
    AllLeft,
    /// 合并时选取一侧；后一项是一共几栏。
    Choose(Side, bool),
    Options,
    Refresh,
    Caret,
    FirstFile,
    PreviousFile,
    NextFile,
    LastFile,
    /// 文件夹对比里的条目。
    Entry { folder: bool, mark: Mark },
}

/// 条目图标上的记号，表示比较结果。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    Same,
    Different,
    Left,
    Middle,
    Right,
    /// 三个里只有这一侧没有。
    Missing(Side),
    Skipped,
    Pending,
    Failed,
}

const BLUE: &str = "#1f6fc4";
const GREEN: &str = "#2c8a3a";
const AMBER: &str = "#d99a00";

impl Icon {
    fn body(self) -> String {
        let doc = r##"<path d="M3.5 1.5h6l3 3v10h-9z" fill="#fff" stroke="#6b7682"/><path d="M9.5 1.5v3h3" fill="none" stroke="#6b7682"/>"##;
        let bar = |y: f32| format!(r#"<rect x="3" y="{y}" width="10" height="2" fill="{AMBER}"/>"#);
        let down = |y: f32| arrow(y, true);
        let up = |y: f32| arrow(y, false);
        // 文件按钮：一页纸上叠蓝色箭头。
        let page = |mark: &str| format!(r##"<path d="M4.5 1.5h5l2 2v11h-7z" fill="#fff" stroke="#6b7682"/><g fill="{BLUE}">{mark}</g>"##);
        match self {
            Icon::FirstFile => page(r#"<path d="M1 4h2v8H1zM10 4v8L4 8z"/>"#),
            Icon::PreviousFile => page(r#"<path d="M9 4v8L2 8z"/>"#),
            Icon::NextFile => page(r#"<path d="M7 4v8l7-4z"/>"#),
            Icon::LastFile => page(r#"<path d="M13 4h2v8h-2zM6 4v8l6-4z"/>"#),
            Icon::Entry { folder, mark } => entry(folder, mark),
            Icon::New => format!(r##"{doc}<path d="M12 9v6M9 12h6" stroke="{GREEN}" stroke-width="2"/>"##),
            Icon::Open => r##"<path d="M1.5 13.5v-10h4l1.5 2h6v2" fill="#f7d774" stroke="#a87900"/><path d="M1.5 13.5l2.5-6h11l-2.5 6z" fill="#ffe9a0" stroke="#a87900"/>"##.into(),
            Icon::Save => format!(r##"<path d="M1.5 1.5h11l2 2v11h-13z" fill="{BLUE}" stroke="#154c87"/><rect x="4" y="2" width="7" height="4" fill="#fff"/><rect x="3.5" y="8.5" width="9" height="6" fill="#fff"/>"##),
            Icon::Undo => format!(r##"<path d="M4 6h6a4 4 0 0 1 0 8H7" fill="none" stroke="{BLUE}" stroke-width="2"/><path d="M6 2v8L1 6z" fill="{BLUE}"/>"##),
            Icon::Redo => format!(r##"<path d="M12 6H6a4 4 0 0 0 0 8h3" fill="none" stroke="{BLUE}" stroke-width="2"/><path d="M10 2v8l5-4z" fill="{BLUE}"/>"##),
            Icon::LineDiff => format!(r##"<path d="M1 4h14M1 12h14" stroke="#6b7682"/><rect x="5" y="6" width="6" height="4" fill="{AMBER}"/><path d="M1 8h3M12 8h3" stroke="#6b7682"/>"##),
            Icon::Next => format!("{}{}", down(2.0), bar(12.5)),
            Icon::Previous => format!("{}{}", bar(1.5), up(4.5)),
            Icon::NextConflict => format!(r##"{}<path d="M4 11.5l8 4M12 11.5l-8 4" stroke="#cc2b1d" stroke-width="1.6"/>"##, down(1.0)),
            Icon::PreviousConflict => format!(r##"<path d="M4 .5l8 4M12 .5l-8 4" stroke="#cc2b1d" stroke-width="1.6"/>{}"##, up(5.5)),
            Icon::First => format!("{}{}{}", bar(0.5), bar(3.5), up(6.0)),
            Icon::Last => format!("{}{}{}", down(0.5), bar(10.5), bar(13.5)),
            Icon::Current => format!(r##"{}<path d="M1 3.5L5 8l-4 4.5z" fill="{BLUE}"/><path d="M15 3.5L11 8l4 4.5z" fill="{BLUE}"/>"##, r##"<rect x="6" y="5" width="4" height="6" fill="#d99a00"/>"##),
            // 左右两股并到下面一处。
            Icon::AutoMerge => format!(r##"<path d="M3 1v3l5 4M13 1v3L8 8" fill="none" stroke="{GREEN}" stroke-width="2"/><path d="M8 7v4" stroke="{BLUE}" stroke-width="2.5"/><path d="M3.5 10h9L8 15z" fill="{BLUE}"/>"##),
            Icon::ToRight => side(false, 0.0),
            Icon::ToLeft => side(true, 0.0),
            Icon::ToRightNext => format!(r##"{}<path d="M4 11h8l-4 4.5z" fill="{BLUE}"/>"##, side(false, -3.0)),
            Icon::ToLeftNext => format!(r##"{}<path d="M4 11h8l-4 4.5z" fill="{BLUE}"/>"##, side(true, -3.0)),
            Icon::AllRight => format!(r##"<path d="M1 3v10l6-5zM7 3v10l6-5z" fill="{GREEN}"/><path d="M14.5 2v12" stroke="{GREEN}" stroke-width="2"/>"##),
            Icon::AllLeft => format!(r##"<path d="M15 3v10l-6-5zM9 3v10L3 8z" fill="{GREEN}"/><path d="M1.5 2v12" stroke="{GREEN}" stroke-width="2"/>"##),
            Icon::Choose(side, three) => {
                let sides = Side::all(three);
                let width = 14.0 / sides.len() as f32;
                let column = |(i, s): (usize, &Side)| {
                    let fill = if *s == side { GREEN } else { "#fff" };
                    format!(r##"<rect x="{}" y="1.5" width="{}" height="8" fill="{fill}" stroke="#6b7682"/>"##, 1.0 + width * i as f32, width - 1.5)
                };
                let columns: String = sides.iter().enumerate().map(column).collect();
                format!(r##"{columns}<path d="M4 11.5h8l-4 4z" fill="{GREEN}"/>"##)
            }
            Icon::Options => r##"<circle cx="8" cy="8" r="4.5" fill="none" stroke="#5a6570" stroke-width="3"/><path d="M8 .5v3M8 12.5v3M.5 8h3M12.5 8h3M2.7 2.7l2 2M11.3 11.3l2 2M2.7 13.3l2-2M11.3 4.7l2-2" stroke="#5a6570" stroke-width="2"/>"##.into(),
            Icon::Refresh => format!(r##"<path d="M13 8a5 5 0 1 1-1.6-3.7" fill="none" stroke="{GREEN}" stroke-width="2"/><path d="M14.5 1v6h-6z" fill="{GREEN}"/>"##),
            Icon::Caret => r##"<path d="M4 6h8l-4 4.5z" fill="#404040"/>"##.into(),
        }
    }

    pub fn source(self) -> ImageSrc {
        ImageSrc::svg_markup(&format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">{}</svg>"#,
            self.body()
        ))
    }
}

/// 竖直箭头，占 9 点高。
fn arrow(y: f32, down: bool) -> String {
    let (stem, head) = if down {
        (y, format!("M3 {}h10l-5 5z", y + 4.0))
    } else {
        (y + 4.0, format!("M3 {}h10l-5-5z", y + 5.0))
    };
    format!(r#"<rect x="6.5" y="{stem}" width="3" height="5" fill="{BLUE}"/><path d="{head}" fill="{BLUE}"/>"#)
}

/// 指向一侧的箭头。
fn side(left: bool, dy: f32) -> String {
    let y = 8.0 + dy;
    let d = if left {
        format!("M1 {y}l6-5v3.5h8v3H7v3.5z")
    } else {
        format!("M15 {y}l-6-5v3.5H1v3h8v3.5z")
    };
    format!(r#"<path d="{d}" fill="{GREEN}"/>"#)
}

/// 条目：文件或文件夹的底图，加上比较结果的记号。只在一侧有的把那一侧涂实。
fn entry(folder: bool, mark: Mark) -> String {
    let faded = if mark == Mark::Skipped { 0.45 } else { 1.0 };
    let base = if folder {
        r##"<path d="M1.5 13.5v-10h4l1.5 2h7.5v8z" fill="#ffe08a" stroke="#a87900"/>"##
    } else {
        r##"<path d="M3.5 1.5h6l3 3v10h-9z" fill="#fff" stroke="#6b7682"/><path d="M9.5 1.5v3h3" fill="none" stroke="#6b7682"/>"##
    };
    let sign = match mark {
        Mark::Same => format!(r##"<path d="M5 8h6M5 11h6" stroke="{GREEN}" stroke-width="1.6"/>"##),
        Mark::Different => r##"<path d="M4.5 8h7M4.5 11h7M10 5.5L6 13.5" stroke="#cc2b1d" stroke-width="1.6"/>"##.into(),
        Mark::Left => format!(r##"<path d="M12 7v5L5 9.5z" fill="{BLUE}"/>"##),
        Mark::Right => r##"<path d="M4.5 7v5l7-2.5z" fill="#8a3fc0"/>"##.into(),
        Mark::Middle => r##"<path d="M8 6.5l3 3-3 3-3-3z" fill="#1e8f8a"/>"##.into(),
        // 三个小格代表左、中、右，空着的那格就是没有它的一侧。
        Mark::Missing(side) => {
            let cell = |(i, s): (usize, &Side)| {
                let fill = if *s == side { "#fff" } else { BLUE };
                format!(r##"<rect x="{}" y="8" width="2.5" height="4" fill="{fill}" stroke="{BLUE}" stroke-width=".8"/>"##, 4.0 + 2.9 * i as f32)
            };
            Side::all(true).iter().enumerate().map(cell).collect()
        }
        Mark::Skipped => r##"<path d="M5 9.5h6" stroke="#404040" stroke-width="1.6"/>"##.into(),
        Mark::Pending => r##"<path d="M5 10h1.5M7.3 10h1.5M9.6 10h1.5" stroke="#404040" stroke-width="1.6"/>"##.into(),
        Mark::Failed => r##"<path d="M5 6.5l6 6M11 6.5l-6 6" stroke="#cc2b1d" stroke-width="2"/>"##.into(),
    };
    format!(r#"<g opacity="{faded}">{base}{sign}</g>"#)
}
