//! 文本上方的列标尺。

use std::time::Duration;

use nmerge_core::Side;
use nsh_base::editor::{EditorPosition, EditorRange};
use nsh_core::prelude::*;

use crate::{store::Store, ui::theme};
use nmerge_core::lang::tr;

const HEIGHT: f32 = 18.0;
/// 用这么多个字量出一个字的宽度，免得取整误差。
const SAMPLE: usize = 100;

pub fn ruler(store: Store, side: Side) -> impl IntoElement {
    let advance = signal(0.0_f32);
    let width = signal(0.0_f32);
    // 第 0 列在哪里，随横向滚动、行号和页边距变。
    let start = signal(0.0_f32);
    effect(move || {
        store.view.with(|_| {});
        store.compared.with(|_| {});
        store.font.with(|_| {});
        store.pane(side).scroll_x.get();
        // 等编辑器按新的设置排好再量。
        set_timeout(Duration::from_millis(16), move || {
            let Some(api) = store.pane(side).api() else { return };
            let line = api.visible_range().start.line;
            let zero = EditorPosition::new(line, 0);
            if let Some(place) = api.range_bounds(EditorRange::new(zero, zero)).first() {
                start.set(place.bounds.origin.x.0);
            }
        });
    });
    view()
        .h(px(HEIGHT))
        .overflow_hidden()
        .bg(theme::MARGIN)
        .label(move || tr("标尺"))
        .on_layout(move |b: &Bounds<Points>| width.set(b.size.width.0))
        .child(
            text("0".repeat(SAMPLE))
                .absolute()
                .opacity(0.0)
                .number_of_lines(1)
                .font_family(move || store.font.get())
                .text_size(move || px(store.view.with(|v| v.font_size())))
                .on_layout(move |b: &Bounds<Points>| advance.set(b.size.width.0 / SAMPLE as f32)),
        )
        .child(canvas(move || draw(start.get(), advance.get(), width.get())).flex_1())
}

/// 每列一条短线，逢五长些，逢十写数字。
fn draw(start: f32, advance: f32, width: f32) -> Painter {
    let mut p = Painter::new().fill_color(color(theme::LINE_NUMBER)).font("9px sans-serif");
    if advance < 1.0 {
        return p;
    }
    let first = ((-start / advance).floor().max(0.0)) as u32;
    for column in first.. {
        let x = start + column as f32 * advance;
        if x > width {
            break;
        }
        let tall = match column % 10 {
            0 => 8.0,
            5 => 6.0,
            _ => 3.0,
        };
        p = p.fill_rect(x, HEIGHT - tall, 1.0, tall);
        if column % 10 == 0 {
            p = p.fill_text(&column.to_string(), x + 2.0, HEIGHT - 8.0);
        }
    }
    p
}
