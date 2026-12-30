//! 状态栏：每栏的光标、语言、编码、换行符、只读，以及总的差异计数。

use nmerge_core::{Eol, Side};
use nsh_base::button;
use nsh_core::{element::desktop::popup_menu, prelude::*};

use crate::{command::Command, dialogs, menu, store::Store, ui::theme};
use nmerge_core::lang::{fill, tr};

pub fn cell(content: impl IntoReactive<SharedString>) -> Text {
    text(content)
        .text_size(theme::UI_TEXT)
        .number_of_lines(1)
        .text_color(theme::TEXT)
}

/// 状态栏上最近的一句话；没有话说时是“就绪”。
pub fn said(message: Signal<SharedString>) -> Text {
    cell(move || message.with(|m| if m.is_empty() { SharedString::from(tr("就绪")) } else { m.clone() }))
}

pub fn divider() -> impl IntoElement {
    view().w(px(1.0)).h(px(13.0)).mx_1().bg(theme::LINE)
}

pub fn row() -> View {
    view()
        .flex_row()
        .items_center()
        .h(px(20.0))
        .px_1()
        .bg(theme::CHROME)
        .border_t_1()
        .border_color(theme::LINE)
}

pub fn eol_name(eol: Eol) -> &'static str {
    match eol {
        Eol::Lf => "LF",
        Eol::CrLf => "CRLF",
        Eol::Cr => "CR",
    }
}

/// 一栏下面的状态栏。
pub fn pane_status(store: Store, side: Side) -> impl IntoElement {
    let pane = store.pane(side);
    let caret = move || {
        let (line, column) = pane.caret.get();
        pane.text.with(|t| {
            let width = t.split('\n').nth(line as usize).map_or(0, |l| l.encode_utf16().count());
            SharedString::from(fill!("行：{0}  列：{1}/{2}", [line + 1, column + 1, width + 1]))
        })
    };
    let eol = move || {
        pane.document.with(|d| {
            SharedString::from(if d.file.is_mixed_eol() { tr("混合") } else { eol_name(d.file.eol()) })
        })
    };
    let kind = move || {
        if let Some(name) = pane.language.get() {
            return SharedString::from(name.to_uppercase());
        }
        pane.document.with(|d| {
            let extension = d.path.as_ref().and_then(|p| p.extension());
            SharedString::from(extension.map_or(tr("纯文本").to_owned(), |e| e.to_string_lossy().to_uppercase()))
        })
    };
    row()
        .min_w(px(0.0))
        .child(cell(caret).flex_1())
        .child(divider())
        .child(press("语法", cell(kind), move || {
            store.active.set(side);
            let _ = popup_menu(menu::languages(store, side));
        }))
        .child(divider())
        .child(press("编码", cell(move || SharedString::from(pane.document.with(|d| d.file.encoding_name()))), move || {
            store.active.set(side);
            dialogs::encoding(store);
        }))
        .child(divider())
        .child(press("换行符", cell(eol), move || {
            store.active.set(side);
            let _ = popup_menu(menu::line_endings(store));
        }))
        .child(divider())
        .child(press(
            "只读",
            cell(move || SharedString::from(if pane.read_only.get() { tr("只读") } else { "" })).w(px(28.0)),
            move || Command::ReadOnly(side).run(store.app),
        ))
}

/// 可以点的一格。
pub fn press(label: &'static str, content: Text, on_press: impl Fn() + 'static) -> impl IntoElement {
    button()
        .accessibility_label(crate::lang::spoken(label))
        .h(px(18.0))
        .justify_center()
        .hover(|s| s.bg(theme::CHROME_HOVER))
        .on_press(on_press)
        .child(content)
}

/// 差异计数；`current` 从 1 数起。
pub fn summary(current: Option<usize>, total: usize, none: &str) -> String {
    match current {
        Some(n) => fill!("第 {n} 处差异（共 {total} 处）", n, total),
        None if total > 0 => fill!("有 {total} 处差异", total),
        None => none.to_owned(),
    }
}

/// 窗口最下面的状态栏。
pub fn main_status(store: Store) -> impl IntoElement {
    let count = move || {
        let current = store.current.get();
        let text = store.compared.with(|c| {
            let current = current.and_then(|i| c.comparison.ordinal(i));
            let none = if store.encodings_differ() { tr("文本相同，编码不同") } else { tr("完全相同") };
            summary(current, c.comparison.significant(), none)
        });
        SharedString::from(text)
    };
    row()
        .child(said(store.message).flex_1())
        .child(cell(move || if store.merging.get() { tr("合并模式") } else { "" })).child(divider()).child(cell(count))
}
