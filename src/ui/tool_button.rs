//! 工具栏按钮：平面，悬停时有浅蓝底，不可用时变淡。

use nsh_base::{button, tooltip};
use nsh_core::prelude::*;

use nmerge_core::lang::tr;

use super::{icons::Icon, theme};

/// 工具栏图标的大小（WinMerge 的“小、中、大、特大”）。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ToolSize {
    Hidden,
    #[default]
    Small,
    Medium,
    Big,
    Huge,
}

impl ToolSize {
    /// 保存设置用的名字。
    pub fn name(self) -> &'static str {
        match self {
            ToolSize::Hidden => "none",
            ToolSize::Small => "small",
            ToolSize::Medium => "medium",
            ToolSize::Big => "big",
            ToolSize::Huge => "huge",
        }
    }

    pub fn from_name(name: &str) -> ToolSize {
        let all = [ToolSize::Hidden, ToolSize::Medium, ToolSize::Big, ToolSize::Huge];
        all.into_iter().find(|s| s.name() == name).unwrap_or_default()
    }

    pub fn icon(self) -> Points {
        px(match self {
            ToolSize::Hidden => 0.0,
            ToolSize::Small => 16.0,
            ToolSize::Medium => 24.0,
            ToolSize::Big => 32.0,
            ToolSize::Huge => 40.0,
        })
    }
}

/// 图标按钮；`label` 是提示文字，也是读屏软件念的名字。
pub fn tool_button(
    icon: Icon,
    label: &'static str,
    size: ToolSize,
    enabled: impl Fn() -> bool + Copy + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let pad = if icon == Icon::Caret { px(1.0) } else { px(4.0) };
    let width = if icon == Icon::Caret { px(10.0) } else { size.icon() };
    button()
        .accessibility_label(move || Some(SharedString::from(tr(label))))
        .disabled(move || !enabled())
        .on_press(on_press)
        .py(px(4.0))
        .px(pad)
        .items_center()
        .justify_center()
        .hover(|s| s.bg(theme::CHROME_HOVER))
        .active(|s| s.bg(theme::CHROME_PRESSED))
        .focus_visible(|s| s.outline(px(1.0)).outline_color(theme::SELECTION))
        .disabled_style(|s| s.opacity(0.35))
        .child(svg(icon.source()).w(width).h(size.icon()))
        .tooltip(
            tooltip()
                .placement(Placement::Bottom)
                .px_2()
                .py_1()
                .bg(theme::EDITOR)
                .border_1()
                .border_color(theme::LINE)
                .child(text(move || crate::keys::keys_in(tr(label))).text_size(theme::UI_TEXT).text_color(theme::TEXT)),
        )
}
