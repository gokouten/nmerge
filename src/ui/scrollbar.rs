//! 滚动条。图像和十六进制的内容自己管滚动位置，几栏共用一个，所以滚动条也自己画。

use nsh_core::prelude::*;

use super::theme;
use nmerge_core::lang::tr;

pub const THICK: f32 = 14.0;
/// 滑块至少这么长，不然按不住。
const SHORTEST: f32 = 24.0;

/// `offset` 与 `content`、`viewport` 用同样的单位；`viewport` 也是翻一页的量。
pub fn scrollbar(
    vertical: bool,
    offset: Signal<f32>,
    content: impl Fn() -> f32 + Copy + 'static,
    viewport: impl Fn() -> f32 + Copy + 'static,
) -> impl IntoElement {
    let length = signal(0.0_f32);
    let start = stored((0.0_f32, 0.0_f32));
    let most = move || (content() - viewport()).max(0.0);
    let thumb = move || (length.get() * viewport() / content().max(1.0)).clamp(SHORTEST, length.get().max(SHORTEST));
    // 滑块能走的长度。
    let track = move || (length.get() - thumb()).max(1.0);
    let at = move || offset.get().min(most()) / most().max(f32::EPSILON) * track();
    let along = move |p: Point<Points>| if vertical { p.y.0 } else { p.x.0 };
    let base = view()
        .bg(theme::CHROME)
        .relative()
        .label(move || if vertical { tr("垂直滚动条") } else { tr("水平滚动条") })
        .on_layout(move |b: &Bounds<Points>| length.set(if vertical { b.size.height.0 } else { b.size.width.0 }))
        .claim_touches(TouchClaim::on_start())
        .on_responder_grant(move |e: &ResponderEvent| {
            let pressed = along(e.location);
            // 按在滑块外面翻一页。
            untracked(|| {
                if pressed < at() {
                    offset.set((offset.get() - viewport()).max(0.0));
                } else if pressed > at() + thumb() {
                    offset.set((offset.get() + viewport()).min(most()));
                }
            });
            start.replace((along(e.page), offset.get_untracked()));
        })
        .on_responder_move(move |e: &ResponderEvent| {
            let (from, was) = start.get();
            untracked(|| offset.set((was + (along(e.page) - from) / track() * most()).clamp(0.0, most())));
        });
    let knob = view().absolute().bg(theme::BOX).pointer_events(PointerEvents::None).style_when(move || most() <= 0.0, |s| s.hidden());
    if vertical {
        base.w(px(THICK)).child(
            knob.left(px(3.0)).w(px(THICK - 6.0)).top(move || Length::from(px(at()))).h(move || Length::from(px(thumb()))),
        )
    } else {
        base.h(px(THICK)).child(
            knob.top(px(3.0)).h(px(THICK - 6.0)).left(move || Length::from(px(at()))).w(move || Length::from(px(thumb()))),
        )
    }
}

/// 滚轮转动的距离；`line` 是一格滚多远。
pub fn wheel(e: &WheelEvent, line: f32) -> (f32, f32) {
    let (x, y) = match e.delta {
        WheelDelta::Points(p) => (p.x.0, p.y.0),
        WheelDelta::Lines(p) => (p.x * line, p.y * line),
    };
    // 鼠标只有一个滚轮，按住 Shift 横着滚。
    if e.modifiers.shift && x == 0.0 { (y, 0.0) } else { (x, y) }
}
