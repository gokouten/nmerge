//! 输出窗格：窗口最下面，记下比较、保存、复制这些做过的事和出过的错。

use nsh_base::{editor, editor::{EditorApi, EditorCommand, EditorContextMenuEvent, Editor}};
use nsh_core::{element::desktop::{MenuItem, popup_menu}, prelude::*};

use crate::{app::App, status::cell, ui::theme};
use nmerge_core::lang::tr;

/// 最多留这么多行，更早的丢掉。
const KEEP: usize = 2000;

impl App {
    /// 在输出窗格里加一行。
    pub fn log(&self, line: impl std::fmt::Display) {
        let time = chrono::Local::now().format("%H:%M:%S");
        // 一条消息可以有几行，后面的缩进去。
        let line = format!("{time}  {}", line.to_string().trim_end().replace('\n', "\n          "));
        self.log.update(|log| {
            let old = log.split('\n').count();
            let kept = if old >= KEEP { log.split_once('\n').map_or("", |(_, rest)| rest) } else { &**log };
            *log = if kept.is_empty() { line } else { format!("{kept}\n{line}") }.into();
        });
    }
}

pub fn log_pane(app: App) -> impl IntoElement {
    let content = component_ref::<Editor>();
    let api = move || content.api::<EditorApi>();
    // 新的一行加在末尾，跟着滚下去。
    effect(move || {
        let _ = app.log.get();
        drop(request_animation_frame(move |_| {
            if let Some(api) = api() {
                let last = app.log.with_untracked(|t| t.split('\n').count() as u32 - 1);
                api.reveal_position(editor::EditorPosition::new(last, 0), false);
            }
        }));
    });
    let start = stored((0.0_f32, 0.0_f32));
    let height = signal(110.0_f32);
    let menu = move || {
        let run = move |command: EditorCommand| move || {
            if let Some(api) = api() {
                api.run(command.clone());
            }
        };
        let _ = popup_menu(vec![
            MenuItem::new(tr("复制(C)")).on_select(run(EditorCommand::Copy)),
            MenuItem::new(tr("全选(A)")).on_select(run(EditorCommand::SelectAll)),
            MenuItem::separator(),
            MenuItem::new(tr("全部清除(L)")).on_select(move || app.log.set(SharedString::default())),
        ]);
    };
    view()
        .h(move || px(height.get()))
        .child(
            view()
                .h(px(4.0))
                .bg(theme::CHROME)
                .cursor(Cursor::RowResize)
                .claim_touches(TouchClaim::on_start())
                .on_responder_grant(move |e: &ResponderEvent| {
                    start.replace((e.page.y.0, height.get_untracked()));
                })
                .on_responder_move(move |e: &ResponderEvent| {
                    let (y, old) = start.get();
                    height.set((old + y - e.page.y.0).clamp(60.0, 600.0));
                }),
        )
        .child(
            view()
                .h(px(20.0))
                .px_1()
                .flex_row()
                .items_center()
                .justify_between()
                .bg(theme::INACTIVE_HEADER)
                .child(cell(|| SharedString::from(tr("输出窗格"))))
                .child(
                    nsh_base::button()
                        .accessibility_label(crate::lang::spoken("关闭输出窗格"))
                        .size(px(16.0))
                        .items_center()
                        .justify_center()
                        .hover(|s| s.bg(theme::CHROME_PRESSED))
                        .on_press(move || app.shared.view.update(|v| v.output_pane = false))
                        .child(text("×").text_size(px(13.0)).text_color(theme::LINE_NUMBER)),
                ),
        )
        .child(
            editor()
                .component_ref(&content)
                .accessibility_label(crate::lang::spoken("输出窗格"))
                .value(move || Some(app.log.get()))
                .read_only(true)
                .on_context_menu(move |_: &EditorContextMenuEvent| menu())
                .line_numbers(false)
                .folding(false)
                .highlighting(false)
                .indent_guides(false)
                .active_line(false)
                .scroll_beyond_last_line(false)
                .font_family(move || app.shared.font.get())
                .font_size(px(12.0))
                .line_height(px(17.0))
                .flex_1()
                .bg(theme::EDITOR),
        )
}
