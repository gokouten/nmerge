//! 颜色与尺寸。差异配色取自 WinMerge 默认配色方案的数值，界面底色取自 Windows
//! 经典控件；每种颜色另有一个深色外观用的。

use nmerge_core::{Hunk, Odd, Side};
use nsh_core::prelude::*;

/// 菜单栏、工具栏、状态栏的底色。
pub const CHROME: AdaptiveColor = AdaptiveColor::rgb(0xf0f0f0, 0x2b2b2b);
pub const CHROME_HOVER: AdaptiveColor = AdaptiveColor::rgb(0xd8e6f2, 0x3a4654);
pub const CHROME_PRESSED: AdaptiveColor = AdaptiveColor::rgb(0xc0dcf3, 0x2f5276);
/// 没有打开文件时的背景，和图像外面的空地。
pub const BEHIND: AdaptiveColor = AdaptiveColor::rgb(0xababab, 0x3a3a3a);
/// 报错的文字。
pub const ERROR: AdaptiveColor = AdaptiveColor::rgb(0xb01020, 0xff8080);
pub const LINE: AdaptiveColor = AdaptiveColor::rgb(0xd0d0d0, 0x454545);
/// 输入框、按钮的边框。
pub const BOX: AdaptiveColor = AdaptiveColor::rgb(0xadadad, 0x666666);
pub const BUTTON: AdaptiveColor = AdaptiveColor::rgb(0xe1e1e1, 0x3c3c3c);
/// 查找时正在看的匹配。
pub const MATCH: AdaptiveColor = AdaptiveColor::rgb(0xff8c32, 0xa85410);
pub const BOOKMARK: AdaptiveColor = AdaptiveColor::rgb(0x3a7bd5, 0x5a9bf0);
/// 同步点的竖条。
pub const SYNC: AdaptiveColor = AdaptiveColor::rgb(0xe0761a, 0xe08a3a);
pub const TEXT: AdaptiveColor = AdaptiveColor::rgb(0x000000, 0xe4e4e4);
pub const EDITOR: AdaptiveColor = AdaptiveColor::rgb(0xffffff, 0x1e1e1e);
pub const MARGIN: AdaptiveColor = AdaptiveColor::rgb(0xf0f0f0, 0x282828);
pub const LINE_NUMBER: AdaptiveColor = AdaptiveColor::rgb(0x606060, 0xa0a0a0);
/// 表格的竖线，和不参加比较的列的文字。
pub const GRID: AdaptiveColor = AdaptiveColor::rgb(0xa6a6a6, 0x5a5a5a);
pub const IGNORED_COLUMN: AdaptiveColor = AdaptiveColor::rgb(0x9a9a9a, 0x808080);
/// 换行符标记。
pub const EOL_MARK: AdaptiveColor = AdaptiveColor::rgb(0x909090, 0x7a7a7a);
pub const SELECTION: AdaptiveColor = AdaptiveColor::rgb(0x0078d7, 0x3a96dd);
/// 当前窗格的路径栏。
pub const ACTIVE_HEADER: AdaptiveColor = AdaptiveColor::rgb(0x99b4d1, 0x35506f);
pub const INACTIVE_HEADER: AdaptiveColor = AdaptiveColor::rgb(0xe1e1e1, 0x383838);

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
    /// 三路对比里，这一栏和另一栏相同，不同的是第三栏。放在最后，旧设置才读得对。
    Same,
    SelectedSame,
}

/// 差异的全部颜色，可以在选项里改。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Palette {
    pub shades: [Swatch; 9],
    /// 补齐的空行画上斜纹。
    pub hatch: bool,
    /// 颜色变了它就变，见 `pane::decorations`。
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
                swatch(0xfbfadf, 0xe9e9e9),
                swatch(0xefb7b4, 0xf0c0c0),
            ],
            hatch: false,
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
    /// `side` 一栏里这处差异整行用的颜色。
    pub fn line(&self, hunk: &Hunk, side: Side, selected: bool) -> Swatch {
        let same = matches!(hunk.odd, Odd::One(odd) if odd != side);
        self[match (selected, same) {
            _ if hunk.ignored => Shade::Ignored,
            (true, true) => Shade::SelectedSame,
            (true, false) => Shade::Selected,
            (false, true) => Shade::Same,
            (false, false) => Shade::Difference,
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

    /// 读回 [`Palette::describe`] 的结果；写坏的那一类保留 `palette` 原来的。
    pub fn parse(text: &str, mut palette: Palette) -> Palette {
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
