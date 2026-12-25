//! 工具栏：按钮和顺序照 WinMerge 的双文件对比。

use nmerge_core::Side;
use nsh_core::{element::desktop::popup_menu, prelude::*};

use crate::{
    app::{App, Doc},
    command::{Command::{self, *}, ToFile as To},
    folder,
    menu,
    ui::{icons::Icon, theme, tool_button::{ToolSize, tool_button}},
};

/// 一个按钮，或者分隔线。
pub type Button = Option<(Icon, &'static str, Command)>;

const BUTTONS: &[Button] = &[
    Some((Icon::New, "新建 (Ctrl+N)", New)),
    Some((Icon::Open, "打开 (Ctrl+O)", Open)),
    Some((Icon::Save, "保存 (Ctrl+S)", Save)),
    None,
    Some((Icon::Undo, "撤销 (Ctrl+Z)", Undo)),
    Some((Icon::Redo, "重作 (Ctrl+Y)", Redo)),
    None,
    Some((Icon::LineDiff, "选取下一段行内差异 (F4)", SelectLineDifference)),
    None,
    Some((Icon::Next, "下一处差异 (Alt+Down)", Next)),
    Some((Icon::Previous, "上一处差异 (Alt+Up)", Previous)),
    None,
    Some((Icon::First, "第一处差异 (Alt+Home)", First)),
    Some((Icon::Current, "当前差异 (Alt+Enter)", Current)),
    Some((Icon::Last, "最后一处差异 (Alt+End)", Last)),
    None,
    Some((Icon::ToRight, "复制到右侧 (Alt+Right)", CopyFrom(Side::Left))),
    Some((Icon::ToLeft, "复制到左侧 (Alt+Left)", CopyFrom(Side::Right))),
    None,
    Some((Icon::ToRightNext, "复制到右侧，跳到下一处 (Ctrl+Alt+Right)", CopyAndAdvance(Side::Left))),
    Some((Icon::ToLeftNext, "复制到左侧，跳到下一处 (Ctrl+Alt+Left)", CopyAndAdvance(Side::Right))),
    None,
    Some((Icon::AllRight, "全部复制到右侧", CopyAll(Side::Left))),
    Some((Icon::AllLeft, "全部复制到左侧", CopyAll(Side::Right))),
    None,
    Some((Icon::FirstFile, "第一个文件", ToFile(To::First))),
    Some((Icon::PreviousFile, "看上一个文件 (Ctrl+F7)", ToFile(To::Previous))),
    Some((Icon::NextFile, "看下一个文件 (Ctrl+F8)", ToFile(To::Next))),
    Some((Icon::LastFile, "最后一个文件", ToFile(To::Last))),
    None,
    Some((Icon::Options, "选项 (Ctrl+,)", Options)),
    None,
    Some((Icon::Refresh, "刷新 (F5)", Refresh)),
];

pub fn toolbar(app: App) -> impl IntoElement {
    let in_folder = computed(move || matches!(app.doc(), Some(Doc::Folder(_))));
    dynamic(move || {
        let size = app.shared.view.with(|v| v.toolbar);
        if size == ToolSize::Hidden {
            return nsh_core::prelude::view().into_element();
        }
        // 换标签但种类没变时，按钮不用重做。
        let buttons = if in_folder.get() { folder::BUTTONS } else { BUTTONS };
        let buttons = buttons.iter().map(move |b| match b {
            None => view().w(px(1.0)).mx(px(3.0)).my(px(3.0)).bg(rgb(theme::LINE)).into_element(),
            Some((icon, label, command)) => entry(app, size, *icon, label, *command).into_element(),
        });
        view()
            .role(AccessibilityRole::Toolbar)
            .flex_row()
            .px_1()
            .bg(rgb(theme::CHROME))
            .border_b_1()
            .border_color(rgb(theme::LINE))
            .children(buttons)
            .into_element()
    })
}

fn entry(app: App, size: ToolSize, icon: Icon, label: &'static str, command: Command) -> impl IntoElement {
    let drop = move || {
        let _ = popup_menu(menu::dropdown(command, app));
    };
    let main = move || command.run(app);
    let more: Option<&'static str> = match icon {
        Icon::New => Some("新建的更多选项"),
        Icon::Open => Some("打开的更多选项"),
        Icon::Save => Some("保存的更多选项"),
        Icon::Options => Some("比较选项"),
        _ => None,
    };
    view()
        .flex_row()
        .child(tool_button(icon, label, size, move || command.enabled(app), main))
        .child(more.map(|label| tool_button(Icon::Caret, label, size, || true, drop)))
}
