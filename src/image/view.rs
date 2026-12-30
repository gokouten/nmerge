//! 图像比较的画面。每栏叠三层：自己的图、叠上来的另一张、差异底色。

use nmerge_core::{Picture, Side, distance};
use nsh_core::{element::{ImageSrc, desktop::popup_menu}, prelude::*};

use super::{Drag, Frame, Images, Overlay, channels, command::{context, focus}, tools};
use crate::{
    files::{columns, main_status},
    status::cell,
    ui::{scrollbar::{THICK, scrollbar, wheel}, theme},
};
use nmerge_core::lang::{fill, tr};

/// 没有图的地方。
const EMPTY: u32 = 0xa0_a0a0;
/// 不垫底色时，透明处的颜色。
const CLEAR: u32 = 0xc8_c8c8;
/// 放大后的像素不超过这么多时先放大好，边缘才清楚；再大就交给显卡放大，会有些模糊。
const SHARP: u64 = 48 << 20;
/// 滚轮一格滚这么远。
const LINE: f32 = 48.0;

pub fn image_view(images: Images) -> impl IntoElement {
    let all: [Layers; 3] = std::array::from_fn(|_| Layers::new());
    prepare(images, all);
    view()
        .flex_1()
        .min_h(px(0.0))
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .flex_row()
                .child(when(move || images.app.shared.view.with(|v| v.location_pane), move || tools::tools(images)))
                .child(columns(
                    images.files,
                    move |side| body(images, side, all[side.index()]).into_element(),
                    move |side| cell(move || status(images, side)).into_element(),
                )),
        )
        .child(main_status(images.files))
}

/// 没有图时垫一个透明的点，空的来源会报错。
pub fn nothing() -> ImageSrc {
    ImageSrc::rgba(1, 1, [0_u8; 4])
}

/// 一栏的几层，算好了放在这里。空的不显示。
#[derive(Clone, Copy)]
struct Layers {
    own: Signal<Option<ImageSrc>>,
    other: Signal<Option<ImageSrc>>,
    marks: Signal<Option<ImageSrc>>,
}

impl Layers {
    fn new() -> Layers {
        Layers { own: signal(None), other: signal(None), marks: signal(None) }
    }
}

/// 图、设置变了就在后台重画各层，`all` 按 [`Side::index`] 排。大图画一遍要几十毫秒，不能占着界面。
fn prepare(images: Images, all: [Layers; 3]) {
    let settings = images.app.shared.image;
    let look = computed(move || {
        settings.with(|s| (if s.back { s.back_color } else { CLEAR }, s.overlay == Overlay::Xor))
    });
    let other = computed(move || settings.with(|s| s.overlay != Overlay::None) || images.wipe.with(|w| w.is_some()));
    let times = computed(move || {
        let (w, h) = images.canvas.get();
        let zoom = settings.with(|s| s.zoom);
        let times = zoom.div_ceil(100);
        let sharp = u64::from(w) * u64::from(h) * u64::from(times) * u64::from(times) <= SHARP;
        if zoom >= 200 && sharp { times } else { 1 }
    });
    let ready = move |p: &Picture| (!p.is_empty()).then(|| p.enlarged(times.get_untracked()));
    let source = |p: Option<Picture>| p.map(|p| ImageSrc::rgba(p.width, p.height, p.pixels));
    let turn = stored(0_u32);
    effect(move || {
        let (matched, (back, xor), needed, times) = (images.files.compared.get(), look.get(), other.get(), times.get());
        let mine = turn.get() + 1;
        turn.replace(mine);
        let (comparison, pictures) = (matched.comparison.clone(), matched.pictures.clone());
        let sides = images.files.sides();
        spawn(async move {
            let drawn = blocking(move || {
                if pictures.is_empty() {
                    return Vec::new();
                }
                let flat = |s: Side| comparison.flat(s, &pictures[s.index()], channels(back), channels(EMPTY));
                let flats: Vec<Picture> = sides.iter().map(|s| flat(*s)).collect();
                let at = |s: Side| sides.iter().position(|o| *o == s).unwrap_or(0);
                let big = |p: &Picture| (!p.is_empty()).then(|| p.enlarged(times));
                let one = |s: &Side| {
                    let (own, near) = (&flats[at(*s)], &flats[at(comparison.neighbour(*s))]);
                    (big(&if xor { comparison.xor(own, near) } else { own.clone() }), needed.then(|| big(near)).flatten())
                };
                sides.iter().map(one).collect::<Vec<_>>()
            });
            let Ok(drawn) = drawn.await else { return };
            if turn.get() != mine {
                return;
            }
            batch(|| {
                for (side, (own, other)) in sides.iter().zip(drawn) {
                    let layers = all[side.index()];
                    layers.own.set(source(own));
                    layers.other.set(source(other));
                }
            });
        });
    });
    // 差异底色几栏一样，跳到另一处时只重画它。
    effect(move || {
        let matched = images.files.compared.get();
        let (current, colors) = (images.files.current.get(), images.colors());
        let (shown, alpha) = settings.with(|s| (s.highlight, s.alpha));
        times.get();
        let marks = (shown && !matched.comparison.regions.is_empty())
            .then(|| matched.comparison.highlight(current, colors[0], colors[1], alpha as f32 / 100.0));
        let src = source(marks.as_ref().and_then(ready));
        batch(|| all.iter().for_each(|l| l.marks.set(src.clone())));
    });
}

fn body(images: Images, side: Side, layers: Layers) -> impl IntoElement {
    let settings = images.app.shared.image;
    let width = move || Length::from(px(images.content().0));
    let height = move || Length::from(px(images.content().1));
    let layer = move |src: Signal<Option<ImageSrc>>| {
        image(move || src.get().unwrap_or_else(nothing))
            .absolute()
            .left_0()
            .top_0()
            .w(width)
            .h(height)
            .style_when(move || src.with(|s| s.is_none()), |s| s.hidden())
    };
    // 叠上来的一张：半透明，或只露出擦除线后面的一半。
    let overlay = move || {
        if images.wipe.with(|w| w.is_some()) {
            return 1.0_f32;
        }
        settings.with(|s| match s.overlay {
            Overlay::Blend => s.overlay_alpha as f32 / 100.0,
            Overlay::Fade => images.fade.get(),
            Overlay::None | Overlay::Xor => 0.0,
        })
    };
    let from = move |down: bool| match images.wipe.get() {
        Some((d, at)) if d == down => at as f32 * images.scale.get(),
        _ => 0.0,
    };
    let selected = move || images.selection.get().filter(|(s, _)| *s == side).map(|(_, f)| f);
    let edge = move |pick: fn(Frame) -> (u32, u32)| {
        move || {
            let (from, to) = selected().map_or((0, 0), pick);
            (from as f32 * images.scale.get(), (to - from) as f32 * images.scale.get())
        }
    };
    let (across, down) = (edge(|f| (f.0, f.2)), edge(|f| (f.1, f.3)));
    let picture = view()
        .absolute()
        .left(move || Length::from(px(-images.left.get())))
        .top(move || Length::from(px(-images.top.get())))
        .w(width)
        .h(height)
        .pointer_events(PointerEvents::None)
        .child(layer(layers.own))
        .child(
            view()
                .absolute()
                .overflow_hidden()
                .left(move || Length::from(px(from(false))))
                .top(move || Length::from(px(from(true))))
                .right_0()
                .bottom_0()
                .opacity(overlay)
                .child(
                    layer(layers.other)
                        .left(move || Length::from(px(-from(false))))
                        .top(move || Length::from(px(-from(true)))),
                ),
        )
        .child(view().absolute().left_0().top_0().w(width).h(height).opacity(move || if images.lit.get() { 1.0_f32 } else { 0.0 }).child(layer(layers.marks)))
        .child(
            view()
                .absolute()
                .left(move || Length::from(px(across().0)))
                .top(move || Length::from(px(down().0)))
                .w(move || Length::from(px(across().1)))
                .h(move || Length::from(px(down().1)))
                .border_1()
                .border_color(theme::SELECTION)
                .bg(rgba(0x0078_d730))
                .style_when(move || selected().is_none(), |s| s.hidden()),
        );
    let start = stored(Start::default());
    let point = move |x: f32, y: f32| {
        let scale = images.scale.get_untracked();
        ((images.left.get_untracked() + x) / scale, (images.top.get_untracked() + y) / scale)
    };
    let cursor = move || match settings.with(|s| s.drag) {
        Drag::Scroll => Cursor::Grab,
        Drag::Offset => Cursor::Move,
        Drag::WipeDown => Cursor::RowResize,
        Drag::WipeAcross => Cursor::ColResize,
        Drag::Select => Cursor::Crosshair,
        Drag::None => Cursor::Default,
    };
    let area = view()
        .flex_1()
        .min_w(px(0.0))
        .relative()
        .overflow_hidden()
        .bg(theme::BEHIND)
        .label(move || tr("图像"))
        .cursor(cursor)
        .on_layout(move |b: &Bounds<Points>| {
            images.viewport.set((b.size.width.0, b.size.height.0));
            images.scroll_by((0.0, 0.0));
        })
        .on_wheel(move |e: &WheelEvent| {
            let by = wheel(e, LINE);
            if e.modifiers.ctrl || e.modifiers.cmd {
                if by.1 != 0.0 {
                    images.zoom_step(by.1 < 0.0, Some((e.position.x.0, e.position.y.0)));
                }
            } else {
                images.scroll_by(by);
            }
        })
        .on_mouse_move(move |e: &MouseEvent| {
            let (x, y) = point(e.position.x.0, e.position.y.0);
            images.pointed.set((x >= 0.0 && y >= 0.0).then_some((x as u32, y as u32)));
        })
        .on_mouse_leave(move |_: &MouseEvent| images.pointed.set(None))
        .on_context_menu(move |_: &ContextMenuEvent| {
            focus(images, side);
            let _ = popup_menu(context(images));
        })
        .claim_touches(TouchClaim::on_start())
        .on_responder_grant(move |e: &ResponderEvent| {
            focus(images, side);
            let at = point(e.location.x.0, e.location.y.0);
            start.replace(Start {
                page: (e.page.x.0, e.page.y.0),
                scroll: (images.left.get_untracked(), images.top.get_untracked()),
                at,
                offsets: images.offsets.get_untracked(),
                moved: false,
            });
            images.selection.set(None);
            match settings.with_untracked(|s| s.drag) {
                Drag::WipeDown => images.wipe.set(Some((true, at.1.max(0.0) as u32))),
                Drag::WipeAcross => images.wipe.set(Some((false, at.0.max(0.0) as u32))),
                _ => {}
            }
        })
        .on_responder_move(move |e: &ResponderEvent| {
            let mut s = start.get();
            let by = (e.page.x.0 - s.page.0, e.page.y.0 - s.page.1);
            s.moved |= by.0.abs() + by.1.abs() > 3.0;
            start.replace(s);
            if s.moved {
                drag(images, side, s, by);
            }
        })
        .on_responder_release(move |_: &ResponderEvent| {
            images.wipe.set(None);
            let s = start.get();
            // 只是点了一下：选中那里的差异。
            if !s.moved && s.at.0 >= 0.0 && s.at.1 >= 0.0 {
                let region = images.files.compared.with_untracked(|c| c.comparison.region_at(s.at.0 as u32, s.at.1 as u32));
                if region.is_some() {
                    images.files.current.set(region);
                }
            }
        })
        .child(picture);
    let (wide, tall) = (move || images.content().0, move || images.content().1);
    let (seen_wide, seen_tall) = (move || images.viewport.get().0, move || images.viewport.get().1);
    view()
        .flex_1()
        .min_h(px(0.0))
        .child(view().flex_1().min_h(px(0.0)).flex_row().child(area).child(scrollbar(true, images.top, tall, seen_tall)))
        .child(
            view()
                .flex_row()
                .child(view().flex_1().child(scrollbar(false, images.left, wide, seen_wide)))
                .child(view().w(px(THICK)).bg(theme::CHROME)),
        )
}

/// 按下时的样子。
#[derive(Clone, Copy, Default)]
struct Start {
    page: (f32, f32),
    scroll: (f32, f32),
    /// 按在画布上哪里。
    at: (f32, f32),
    offsets: [(u32, u32); 3],
    moved: bool,
}

fn drag(images: Images, side: Side, start: Start, by: (f32, f32)) {
    let scale = images.scale.get_untracked();
    let (dx, dy) = (by.0 / scale, by.1 / scale);
    let (w, h) = images.canvas.get_untracked();
    let within = |v: f32, most: u32| v.round().clamp(0.0, most as f32) as u32;
    let (x, y) = (start.at.0 + dx, start.at.1 + dy);
    match untracked(|| images.settings(|s| s.drag)) {
        Drag::None => {}
        Drag::Scroll => images.scroll_to(start.scroll.0 - by.0, start.scroll.1 - by.1),
        Drag::Offset => {
            let mut all = start.offsets.map(|(x, y)| (i64::from(x), i64::from(y)));
            all[side.index()].0 += dx.round() as i64;
            all[side.index()].1 += dy.round() as i64;
            // 往左上挪过了头，就等于把别的图往右下挪。
            let used = || images.files.sides().iter().map(|s| all[s.index()]);
            let (left, top) = (used().map(|o| o.0).min().unwrap_or(0), used().map(|o| o.1).min().unwrap_or(0));
            images.offsets.set(all.map(|(x, y)| ((x - left).max(0) as u32, (y - top).max(0) as u32)));
        }
        Drag::WipeDown => images.wipe.set(Some((true, within(y, h)))),
        Drag::WipeAcross => images.wipe.set(Some((false, within(x, w)))),
        Drag::Select => {
            let order = |a: f32, b: f32, most: u32| (within(a.min(b).floor(), most), within(a.max(b).ceil(), most));
            let ((left, right), (top, bottom)) = (order(start.at.0, x, w), order(start.at.1, y, h));
            images.selection.set((left < right && top < bottom).then_some((side, (left, top, right, bottom))));
        }
    }
}

/// 一栏的状态：指着的像素、页、缩放和图的大小。
fn status(images: Images, side: Side) -> SharedString {
    let zoom = images.settings(|s| s.zoom);
    let pointed = images.pointed.get();
    let depth = images.files.slot(side).content.with(|c| c.depth);
    images.files.compared.with(|c| {
        let Some(picture) = c.pictures.get(side.index()).filter(|p| !p.is_empty()) else { return SharedString::default() };
        let of = |s: Side| {
            let (x, y) = pointed?;
            let (x, y) = c.comparison.source(s, x, y)?;
            Some((x, y, c.pictures[s.index()].pixel(x, y)))
        };
        let mut parts = Vec::new();
        if let Some((x, y, own)) = of(side) {
            parts.push(fill!("({x}, {y})  颜色 {0}", x, y, [format!("{own:?}")]));
            if let Some((.., near)) = of(c.comparison.neighbour(side)) {
                parts.push(fill!("相差 {0}", [distance(own, near).round()]));
            }
        }
        let pages = images.page_count(side);
        if pages > 1 {
            parts.push(fill!("第 {0}/{pages} 页", pages, [images.page_of(side) + 1]));
        }
        parts.push(format!("{zoom}%"));
        parts.push(fill!("{0}×{1} 像素，{depth} 位", depth, [picture.width, picture.height]));
        SharedString::from(parts.join("  "))
    })
}
