//! 对比窗格：窗口下方，单独列出选中的那处差异各栏的内容。

use nmerge_core::{Side, lines_of};
use nsh_base::{editor, editor::EditorDecoration};
use nsh_core::prelude::*;

use crate::{pane::{Look, blank, decorations, columns, share}, store::{Store, side_name}, ui::theme};
use nmerge_core::lang::{fill, tr};

pub fn diff_pane(store: Store) -> impl IntoElement {
    // 这里总是左右排，上下排的时候那边的长度对不上。
    let along = move || if store.view.with_untracked(|v| v.stacked) { 0.0 } else { store.panes_length.get_untracked() };
    view()
        .h(px(110.0))
        .border_t_1()
        .border_color(theme::LINE)
        .child(
            view()
                .h(px(20.0))
                .px_1()
                .justify_center()
                .bg(theme::INACTIVE_HEADER)
                .child(text(|| tr("对比窗格")).text_size(theme::UI_TEXT).text_color(theme::TEXT)),
        )
        .child(
            view()
                .flex_1()
                .flex_row()
                .children(columns(store, along, move |side| half(store, side))),
        )
}

fn half(store: Store, side: Side) -> impl IntoElement {
    // 只在选中的差异或对比结果变化时取这几行。
    let shown = computed(move || {
        let current = store.current.get();
        store.compared.with(|c| {
            let Some(h) = current.and_then(|i| c.comparison.hunks.get(i)) else {
                return SharedString::default();
            };
            let r = h.range(side);
            let lines = lines_of(&c.source.texts[side.index()]);
            lines[r.start as usize..r.end as usize].join("\n").into()
        })
    });
    editor()
        .accessibility_label(move || Some(SharedString::from(fill!("选中的差异，{0}", [side_name(side)]))))
        .value(move || Some(shown.get()))
        .read_only(true)
        .line_numbers(false)
        .folding(false)
        .highlighting(false)
        .indent_guides(false)
        .active_line(false)
        .scroll_beyond_last_line(false)
        .font_family(move || store.font.get())
        .font_size(move || px(store.view.with(|v| v.font_size())))
        .line_height(move || px(store.view.with(|v| v.line_height())))
        .decorations(move || excerpt(store, side))
        .flex_1()
        .flex_grow(move || share(store, side))
        .min_w(px(0.0))
        .bg(theme::EDITOR)
}

/// 选中那处差异的装饰，行号改从 0 数。
fn excerpt(store: Store, side: Side) -> Vec<EditorDecoration> {
    let Some(current) = store.current.get() else { return vec![blank()] };
    store.compared.with(|c| {
        let Some(h) = c.comparison.hunks.get(current) else { return vec![blank()] };
        let r = h.range(side);
        let look = Look { current: Some(current), hide_ignored: false, palette: store.palette.get() };
        let hunk = decorations(&c.comparison, side, &look, Vec::new())
            .into_iter()
            .filter(|d| r.contains(&d.range.start.line))
            .map(|mut d| {
                d.range.start.line -= r.start;
                d.range.end.line -= r.start;
                d
            });
        std::iter::once(blank()).chain(hunk).collect()
    })
}
