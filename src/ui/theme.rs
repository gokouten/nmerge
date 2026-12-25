//! 颜色与尺寸。差异配色取自 WinMerge 默认配色方案的数值，界面底色取自 Windows
//! 经典控件。第一版只有浅色，与 WinMerge 默认外观一致。

use nsh_core::prelude::*;

/// 菜单栏、工具栏、状态栏的底色。
pub const CHROME: u32 = 0xf0f0f0;
pub const CHROME_HOVER: u32 = 0xd8e6f2;
pub const CHROME_PRESSED: u32 = 0xc0dcf3;
pub const LINE: u32 = 0xd0d0d0;
/// 输入框、按钮的边框。
pub const BOX: u32 = 0xadadad;
pub const BUTTON: u32 = 0xe1e1e1;
/// 查找时正在看的匹配。
pub const MATCH: u32 = 0xff8c32;
pub const BOOKMARK: u32 = 0x3a7bd5;
/// 同步点的竖条。
pub const SYNC: u32 = 0xe0761a;
pub const TEXT: u32 = 0x000000;
pub const EDITOR: u32 = 0xffffff;
pub const MARGIN: u32 = 0xf0f0f0;
pub const LINE_NUMBER: u32 = 0x606060;
/// 表格的竖线，和不参加比较的列的文字。
pub const GRID: u32 = 0xa6a6a6;
pub const IGNORED_COLUMN: u32 = 0x9a9a9a;
/// 换行符标记。
pub const EOL_MARK: u32 = 0x909090;
pub const SELECTION: u32 = 0x0078d7;
/// 当前窗格的路径栏。
pub const ACTIVE_HEADER: u32 = 0x99b4d1;
pub const INACTIVE_HEADER: u32 = 0xe1e1e1;

/// 一类行的颜色。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Swatch {
    pub back: u32,
    /// 对面多出来、这边没有的行，以及为对齐而补的空行。
    pub ghost: u32,
    /// 不设就沿用语法高亮的颜色。
    pub text: Option<u32>,
}

/// 颜色分几类，次序与 WinMerge 的“颜色”设置页相同。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shade {
    Difference,
    Selected,
    /// 被选项忽略的差异。
    Ignored,
    Moved,
    SelectedMoved,
    Word,
    SelectedWord,
}

/// 差异的全部颜色，可以在选项里改。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Palette {
    pub shades: [Swatch; 7],
    /// 改一次加一，见 `pane::decorations`。
    pub version: u32,
}

impl Default for Palette {
    fn default() -> Palette {
        let swatch = |back, ghost| Swatch { back, ghost, text: None };
        Palette {
            shades: [
                swatch(0xefcb05, 0xc0c0c0),
                swatch(0xef7774, 0xf0c0c0),
                swatch(0xfbf2bf, 0xe9e9e9),
                swatch(0xe49b52, 0xc0c0c0),
                swatch(0xf8704e, 0xfcb5a3),
                swatch(0xf1e2ad, 0xffaaaa),
                swatch(0xffa0a0, 0xc88181),
            ],
            version: 0,
        }
    }
}

impl std::ops::Index<Shade> for Palette {
    type Output = Swatch;
    fn index(&self, shade: Shade) -> &Swatch {
        &self.shades[shade as usize]
    }
}

impl Palette {
    /// 整行用的颜色。
    pub fn line(&self, selected: bool, ignored: bool) -> Swatch {
        self[match (selected, ignored) {
            (_, true) => Shade::Ignored,
            (true, _) => Shade::Selected,
            _ => Shade::Difference,
        }]
    }

    /// 设置里的写法：每类“底色,空行,文字”，文字不设时写 `-`。
    pub fn describe(&self) -> String {
        let one = |s: &Swatch| {
            let text = s.text.map_or_else(|| "-".to_owned(), |t| format!("{t:06x}"));
            format!("{:06x},{:06x},{text}", s.back, s.ghost)
        };
        self.shades.iter().map(one).collect::<Vec<_>>().join(";")
    }

    /// 读回 [`Palette::describe`] 的结果；写坏的那一类保留默认。
    pub fn parse(text: &str) -> Palette {
        let mut palette = Palette::default();
        let hex = |t: &str| u32::from_str_radix(t, 16).ok().filter(|c| *c <= 0xff_ffff);
        for (swatch, saved) in palette.shades.iter_mut().zip(text.split(';')) {
            let mut parts = saved.split(',');
            let (Some(back), Some(ghost), Some(text)) = (parts.next().and_then(hex), parts.next().and_then(hex), parts.next()) else {
                continue;
            };
            *swatch = Swatch { back, ghost, text: hex(text) };
        }
        palette
    }
}

pub const FONT: &str = "Courier New, Menlo, DejaVu Sans Mono, monospace";
pub const FONT_SIZE: f32 = 13.0;
pub const LINE_HEIGHT: f32 = 16.0;
/// 界面文字：Windows 的 9 磅。
pub const UI_TEXT: Points = px(12.0);
