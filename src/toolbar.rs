//! 工具栏：各种比较的按钮和顺序照 WinMerge。

use nmerge_core::Side;
use nsh_core::{element::desktop::popup_menu, prelude::*};

use crate::{
    app::{App, Doc},
    command::{Command::{self, *}, ToFile as To},
    folder,
    menu,
    ui::{icons::Icon, theme, tool_button::{ToolSize, tool_button}},
};
use nmerge_core::lang::tr;

/// 一个按钮，或者分隔线。
pub type Button = Option<(Icon, &'static str, Command)>;

/// 哪种比较，决定有哪些按钮。
#[derive(Clone, Copy, PartialEq)]
struct Kind {
    /// 文本和表格：有行内差异和“当前差异”。
    text: bool,
    /// 正在合并：复制换成了选取。
    merging: bool,
    three: bool,
    /// 从文件夹比较里打开的，可以换看别的文件。
    from_folder: bool,
}

/// 一组组按钮，组和组之间有分隔线。
fn buttons(kind: Kind) -> Vec<Button> {
    let Kind { text, merging, three, from_folder } = kind;
    let mut groups = vec![
        vec![(Icon::New, tr("新建 (Ctrl+N)"), New), (Icon::Open, tr("打开 (Ctrl+O)"), Open), (Icon::Save, tr("保存 (Ctrl+S)"), Save)],
        vec![(Icon::Undo, tr("撤销 (Ctrl+Z)"), Undo), (Icon::Redo, tr("重作 (Ctrl+Y)"), Redo)],
    ];
    if text {
        groups.push(vec![(Icon::LineDiff, tr("选取下一段行内差异 (F4)"), SelectLineDifference)]);
    }
    groups.push(vec![(Icon::Next, tr("下一处差异 (Alt+Down)"), Next), (Icon::Previous, tr("上一处差异 (Alt+Up)"), Previous)]);
    if three || merging {
        groups.push(vec![
            (Icon::NextConflict, tr("下一处冲突 (Alt+Shift+Down)"), NextConflict),
            (Icon::PreviousConflict, tr("上一处冲突 (Alt+Shift+Up)"), PreviousConflict),
        ]);
    }
    if merging {
        let choose = |side, label| (Icon::Choose(side, three), label, Choose(side));
        let mut all = vec![choose(Side::Left, tr("选取左侧 (Ctrl+Shift+1)"))];
        if three {
            all.push(choose(Side::Middle, tr("选取中间 (Ctrl+Shift+2)")));
        }
        all.push(choose(Side::Right, if three { tr("选取右侧 (Ctrl+Shift+3)") } else { tr("选取右侧 (Ctrl+Shift+2)") }));
        groups.push(all);
    }
    let mut jumps = vec![(Icon::First, tr("第一处差异 (Alt+Home)"), First)];
    if text {
        jumps.push((Icon::Current, tr("当前差异 (Alt+Enter)"), Current));
    }
    jumps.push((Icon::Last, tr("最后一处差异 (Alt+End)"), Last));
    groups.push(jumps);
    if !merging {
        groups.extend([
            vec![
                (Icon::ToRight, tr("复制到右侧 (Alt+Right)"), CopyFrom(Side::Left)),
                (Icon::ToLeft, tr("复制到左侧 (Alt+Left)"), CopyFrom(Side::Right)),
            ],
            vec![
                (Icon::ToRightNext, tr("复制到右侧，跳到下一处 (Ctrl+Alt+Right)"), CopyAndAdvance(Side::Left)),
                (Icon::ToLeftNext, tr("复制到左侧，跳到下一处 (Ctrl+Alt+Left)"), CopyAndAdvance(Side::Right)),
            ],
            vec![
                (Icon::AllRight, tr("全部复制到右侧"), CopyAll(Side::Left)),
                (Icon::AllLeft, tr("全部复制到左侧"), CopyAll(Side::Right)),
            ],
        ]);
    }
    if three {
        groups.push(vec![(Icon::AutoMerge, tr("自动合并 (Ctrl+Alt+M)"), AutoMerge)]);
    }
    if from_folder {
        groups.push(vec![
            (Icon::FirstFile, tr("第一个文件"), ToFile(To::First)),
            (Icon::PreviousFile, tr("看上一个文件 (Ctrl+F7)"), ToFile(To::Previous)),
            (Icon::NextFile, tr("看下一个文件 (Ctrl+F8)"), ToFile(To::Next)),
            (Icon::LastFile, tr("最后一个文件"), ToFile(To::Last)),
        ]);
    }
    groups.push(vec![(Icon::Options, tr("选项 (Ctrl+,)"), Options)]);
    groups.push(vec![(Icon::Refresh, tr("刷新 (F5)"), Refresh)]);
    let mut all = Vec::new();
    for group in groups {
        if !all.is_empty() {
            all.push(None);
        }
        all.extend(group.into_iter().map(Some));
    }
    all
}

/// 图像和二进制比较。
const OTHER: Kind = Kind { text: false, merging: false, three: false, from_folder: false };

pub fn toolbar(app: App) -> impl IntoElement {
    // 换标签但种类没变时，按钮不用重做。
    let kind = computed(move || match app.doc() {
        Some(Doc::Folder(_)) => None,
        Some(Doc::Text(store)) => Some(Kind {
            text: true,
            merging: store.session.get().is_some(),
            three: store.three,
            from_folder: store.origin.with(|o| o.is_some()),
        }),
        Some(Doc::Image(i)) => Some(Kind { three: i.files.three, from_folder: i.files.origin.with(|o| o.is_some()), ..OTHER }),
        Some(Doc::Binary(b)) => Some(Kind { three: b.files.three, from_folder: b.files.origin.with(|o| o.is_some()), ..OTHER }),
        Some(Doc::Web(w)) => Some(Kind { three: w.three, ..OTHER }),
        None => Some(Kind { text: true, ..OTHER }),
    });
    dynamic(move || {
        let size = app.shared.view.with(|v| v.toolbar);
        if size == ToolSize::Hidden {
            return nsh_core::prelude::view().into_element();
        }
        let buttons = kind.get().map_or_else(|| folder::BUTTONS.to_vec(), buttons);
        let buttons = buttons.iter().map(move |b| match b {
            None => view().w(px(1.0)).mx(px(3.0)).my(px(3.0)).bg(theme::LINE).into_element(),
            Some((icon, label, command)) => entry(app, size, *icon, label, *command).into_element(),
        });
        view()
            .role(AccessibilityRole::Toolbar)
            .flex_row()
            .px_1()
            .bg(theme::CHROME)
            .border_b_1()
            .border_color(theme::LINE)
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
        Icon::New => Some(tr("新建的更多选项")),
        Icon::Open => Some(tr("打开的更多选项")),
        Icon::Save => Some(tr("保存的更多选项")),
        Icon::Options => Some(tr("比较选项")),
        _ => None,
    };
    view()
        .flex_row()
        .child(tool_button(icon, label, size, move || command.enabled(app), main))
        .child(more.map(|label| tool_button(Icon::Caret, label, size, || true, drop)))
}
