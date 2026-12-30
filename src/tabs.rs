//! 标签栏，以及没有打开任何东西时的窗口。

use nsh_base::button;
use nsh_core::{access::file_url_path, prelude::*};

use crate::{app::App, ui::theme};
use nmerge_core::lang::tr;

/// 每个对比一个标签；中键或叉关闭。
pub fn tab_bar(app: App) -> impl IntoElement {
    scroll()
        .horizontal()
        .h(px(24.0))
        .flex_grow(0.0)
        .bg(theme::CHROME)
        .border_b_1()
        .border_color(theme::LINE)
        .child(view().flex_row().children([each(app.tabs, |tab| tab.id, move |tab, _| {
            let tab = tab.get_untracked();
            let active = move || app.active.get() == tab.id;
            view()
                .flex_row()
                .items_center()
                .h(px(23.0))
                .pr(px(4.0))
                .border_r_1()
                .border_color(theme::LINE)
                .bg(move || if active() { theme::EDITOR } else { theme::CHROME })
                .child(
                    button()
                        .role(AccessibilityRole::Tab)
                        .h(px(23.0))
                        .max_w(px(260.0))
                        .px(px(8.0))
                        .justify_center()
                        .on_press(move || app.active.set(tab.id))
                        .child(
                            text(move || SharedString::from(tab.title()))
                                .text_size(theme::UI_TEXT)
                                .number_of_lines(1)
                                .text_color(theme::TEXT),
                        ),
                )
                .child(
                    button()
                        .accessibility_label(crate::lang::spoken("关闭标签"))
                        .size(px(16.0))
                        .items_center()
                        .justify_center()
                        .hover(|s| s.bg(theme::CHROME_PRESSED))
                        .on_press(move || app.close(tab.id))
                        .child(text("×").text_size(px(13.0)).text_color(theme::LINE_NUMBER)),
                )
        })]))
}

/// 空窗口：可以把东西拖进来。
pub fn empty(app: App) -> impl IntoElement {
    view()
        .flex_1()
        .items_center()
        .justify_center()
        .bg(theme::BEHIND)
        .on_file_drop(move |e: &FileDropEvent| {
            app.dropped(e.uris.iter().filter_map(|u| file_url_path(u)).collect());
        })
        .child(
            text(|| crate::keys::keys_in(tr("把两个文件或两个文件夹拖到这里，或者按 Ctrl+O 选择")))
                .text_size(theme::UI_TEXT)
                .text_color(theme::TEXT),
        )
}
