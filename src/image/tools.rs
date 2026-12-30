//! 图像比较左边的工具条：高亮、叠加、缩放、翻页和差异缩略图。位置照 WinMerge。

use nsh_base::button;
use nsh_core::{element::ImageSrc, prelude::*};

use super::{Images, view::nothing, settings::{DETECTIONS, OVERLAYS, ZOOMS, chosen, named}};
use crate::ui::{form::{X, Y, check, field, group, label, list, slide}, theme};
use nmerge_core::lang::tr;

const WIDTH: f32 = 85.0 * X;
/// 方块边长只取 2 的幂。
const BLOCKS: u32 = 6;

pub fn tools(images: Images) -> impl IntoElement {
    let get = move |f: fn(&super::ImageSettings) -> u32| move || images.settings(f);
    let number = move |f: fn(&super::ImageSettings) -> u32| move || images.settings(f).to_string();
    let nearest = move || images.settings(|s| ZOOMS.iter().position(|z| *z >= s.zoom).unwrap_or(ZOOMS.len() - 1) as u32);
    scroll().w(px(WIDTH)).flex_grow(0.0).bg(theme::CHROME).border_r_1().border_color(theme::LINE).child(
        view()
            .relative()
            .h(px(272.0 * Y))
            .child(group((2.0, 0.0, 80.0, 120.0), "差异"))
            .child(check((5.0, 9.0, 70.0, 9.0), "标出来", move || images.settings(|s| s.highlight), move |on| images.set(|s| s.highlight = on)))
            .child(check((5.0, 19.0, 70.0, 9.0), "闪动", move || images.settings(|s| s.blink), move |on| images.set(|s| s.blink = on)))
            .child(label((5.0, 29.0, 45.0, 8.0), || tr("方块边长")))
            .child(label((50.0, 29.0, 26.0, 8.0), number(|s| s.block)))
            .child(slide((6.0, 37.0, 70.0, 13.0), "方块边长", BLOCKS, get(|s| s.block.ilog2()), move |v| images.set(|s| s.block = 1 << v)))
            .child(label((5.0, 51.0, 45.0, 8.0), || tr("标得多深")))
            .child(label((50.0, 51.0, 26.0, 8.0), move || format!("{}%", images.settings(|s| s.alpha))))
            .child(slide((6.0, 59.0, 70.0, 13.0), "标得多深", 100, get(|s| s.alpha), move |v| images.set(|s| s.alpha = v)))
            .child(label((5.0, 73.0, 45.0, 8.0), || tr("颜色容差")))
            .child(label((50.0, 73.0, 26.0, 8.0), number(|s| s.threshold)))
            .child(slide((6.0, 81.0, 70.0, 13.0), "颜色容差", 442, get(|s| s.threshold), move |v| images.set(|s| s.threshold = v)))
            .child(label((5.0, 94.0, 70.0, 8.0), || tr("检测插入、删掉")))
            .child(dynamic(move || list(
                (5.0, 103.0, 70.0, 13.0),
                "检测插入、删掉",
                titles(DETECTIONS.iter().map(|d| (d.1, tr(d.2)))),
                move || images.settings(|s| named(DETECTIONS, s.detection)).to_owned(),
                move |v| images.set(|s| s.detection = chosen(DETECTIONS, v, s.detection)),
            )))
            .child(group((2.0, 120.0, 80.0, 50.0), "叠加"))
            .child(dynamic(move || list(
                (5.0, 130.0, 70.0, 13.0),
                "叠加另一张图",
                titles(OVERLAYS.iter().map(|o| (o.1, tr(o.2)))),
                move || images.settings(|s| named(OVERLAYS, s.overlay)).to_owned(),
                move |v| images.set(|s| s.overlay = chosen(OVERLAYS, v, s.overlay)),
            )))
            .child(label((5.0, 145.0, 45.0, 8.0), || tr("另一张占")))
            .child(label((50.0, 145.0, 26.0, 8.0), move || format!("{}%", images.settings(|s| s.overlay_alpha))))
            .child(slide((6.0, 153.0, 70.0, 13.0), "另一张占", 100, get(|s| s.overlay_alpha), move |v| images.set(|s| s.overlay_alpha = v)))
            .child(group((2.0, 170.0, 80.0, 52.0), ""))
            .child(label((5.0, 177.0, 37.0, 8.0), || tr("缩放")))
            .child(label((42.0, 177.0, 34.0, 8.0), move || format!("{}%", images.settings(|s| s.zoom))))
            .child(slide((6.0, 185.0, 69.0, 13.0), "缩放", ZOOMS.len() as u32 - 1, nearest, move |v| images.zoom_to(ZOOMS[v as usize], None)))
            .child(label((5.0, 203.0, 20.0, 12.0), || tr("页")))
            .child(dynamic(move || page(images)))
            .child(map(images)),
    )
}

fn titles(all: impl Iterator<Item = (&'static str, &'static str)>) -> Vec<(String, String)> {
    all.map(|(value, title)| (value.to_owned(), title.to_owned())).collect()
}

/// 页码：可以填，也可以点上下。
fn page(images: Images) -> impl IntoElement {
    let now = images.pages.with(|p| *p.iter().max().unwrap_or(&0));
    let typed = signal((now + 1).to_string());
    let go = move || {
        if let Ok(page) = typed.get_untracked().trim().parse::<usize>() {
            images.page_to(page.saturating_sub(1));
        }
    };
    let step = move |top: f32, name: &'static str, mark: &'static str, forward: bool| {
        button()
            .accessibility_label(crate::lang::spoken(name))
            .absolute()
            .left(px(67.0 * X))
            .top(px(top * Y))
            .w(px(12.0 * X))
            .h(px(7.0 * Y))
            .items_center()
            .justify_center()
            .bg(theme::BUTTON)
            .border_1()
            .border_color(theme::BOX)
            .hover(|s| s.bg(theme::CHROME_HOVER))
            .on_press(move || images.page_to(if forward { now + 1 } else { now.saturating_sub(1) }))
            .child(text(mark).text_size(px(7.0)).text_color(theme::TEXT))
    };
    view()
        .absolute()
        .left_0()
        .top_0()
        .child(field((40.0, 202.0, 27.0, 14.0), "页码", typed, false, go))
        .child(step(202.0, "下一页", "▲", true))
        .child(step(209.0, "上一页", "▼", false))
}

/// 差异缩略图：每个方块一点，框出看得见的部分，点哪里就滚到哪里。
fn map(images: Images) -> impl IntoElement {
    const SIZE: (f32, f32) = (80.0 * X, 45.0 * Y);
    let files = images.files;
    // 画布缩成多大。
    let fitted = move || {
        let (w, h) = images.canvas.get();
        let fit = (SIZE.0 / (w as f32).max(1.0)).min(SIZE.1 / (h as f32).max(1.0));
        (w as f32 * fit, h as f32 * fit, fit)
    };
    let drawn = computed(move || {
        let colors = images.colors();
        files.compared.with(|c| {
            let small = c.comparison.map(files.current.get(), colors[0], colors[1], images.behind());
            (!small.is_empty()).then(|| ImageSrc::rgba(small.width, small.height, small.pixels))
        })
    });
    let seen = move || {
        let (w, h, fit) = fitted();
        let part = |at: f32, size: f32, most: f32| {
            let shrink = fit / images.scale.get();
            ((at * shrink).min(most), (size * shrink).min(most))
        };
        let (vw, vh) = images.viewport.get();
        (part(images.left.get(), vw, w), part(images.top.get(), vh, h))
    };
    let go = move |e: &ResponderEvent| {
        let fit = untracked(|| fitted().2);
        images.center(e.location.x.0 / fit, e.location.y.0 / fit);
    };
    view()
        .absolute()
        .left(px(2.0 * X))
        .top(px(223.0 * Y))
        .w(px(SIZE.0))
        .h(px(SIZE.1))
        .overflow_hidden()
        .label(move || tr("差异缩略图"))
        .claim_touches(TouchClaim::on_start())
        .on_responder_grant(go)
        .on_responder_move(go)
        .child(
            image(move || drawn.get().unwrap_or_else(nothing))
                .absolute()
                .left_0()
                .top_0()
                .w(move || Length::from(px(fitted().0)))
                .h(move || Length::from(px(fitted().1)))
                .pointer_events(PointerEvents::None),
        )
        .child(
            view()
                .absolute()
                .left(move || Length::from(px(seen().0.0)))
                .top(move || Length::from(px(seen().1.0)))
                .w(move || Length::from(px(seen().0.1)))
                .h(move || Length::from(px(seen().1.1)))
                .border_1()
                .border_color(theme::SELECTION)
                .pointer_events(PointerEvents::None),
        )
}
