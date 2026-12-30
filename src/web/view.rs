//! 网页比较的画面：上面一条设置，每栏有自己的地址栏。

use nmerge_core::Side;
use nsh_base::{button, checkbox, input};
use nsh_core::{access::file_url_path, element::{AnyElement, desktop::popup_menu}, prelude::*};

use super::{PAGE, Pages, SETTLE, command::{WebCommand as W, compare_rows, rows, sync_rows}, settings::{side as side_of, zoom as zoom_of}};
use crate::{
    command::Command::Web,
    menu::items,
    pane::{length, splitter},
    status::{cell, said, divider, row, summary},
    ui::{form::words, scrollbar::scrollbar, theme},
};
use nmerge_core::lang::{fill, tr};

pub fn web_view(pages: Pages) -> impl IntoElement {
    let mut all = Vec::new();
    for (n, &side) in pages.sides().iter().enumerate() {
        if n > 0 {
            let left = pages.sides()[n - 1];
            all.push(splitter(pages.app, pages.shares, move || pages.length.get_untracked(), left, side).into_element());
        }
        all.push(
            view()
                .flex_1()
                .flex_grow(move || pages.shares.with(|s| s[side.index()]))
                .min_w(px(0.0))
                .min_h(px(0.0))
                .on_file_drop(move |e: &FileDropEvent| {
                    if let Some(path) = e.uris.iter().find_map(|u| file_url_path(u)) {
                        pages.load(side, &path.display().to_string());
                    }
                })
                .child(address_bar(pages, side))
                .child(body(pages, side))
                .child(row().child(cell(move || status(pages, side)).flex_1()))
                .into_element(),
        );
    }
    let count = move || {
        if !pages.all_read() {
            return tr("正在等网页打开").into();
        }
        let current = pages.current.get().and_then(|i| pages.compared.with(|c| c.0.ordinal(i)));
        SharedString::from(summary(current, pages.differences(), tr("文字完全相同")))
    };
    view()
        .flex_1()
        .min_h(px(0.0))
        .child(bar(pages))
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .style_when(move || !pages.app.shared.view.with(|v| v.stacked), |s| s.flex_row())
                .on_layout(move |b: &Bounds<Points>| pages.length.set(length(pages.app, b)))
                .children(all),
        )
        .child(when(
            move || pages.app.shared.view.with(|v| v.status_bar),
            move || row().child(said(pages.message).flex_1()).child(divider()).child(cell(count)),
        ))
}

fn status(pages: Pages, side: Side) -> SharedString {
    let slot = pages.slot(side);
    let title = slot.title.get();
    SharedString::from(if slot.loading.get() { fill!("正在打开……  {title}", title) } else { title })
}

/// 小按钮，字或符号。
fn small(name: &'static str, shown: &'static str, enabled: impl Fn() -> bool + 'static, on_press: impl Fn() + 'static) -> AnyElement {
    button()
        .accessibility_label(crate::lang::spoken(name))
        .h(px(20.0))
        .px(px(6.0))
        .justify_center()
        .hover(|s| s.bg(theme::CHROME_HOVER))
        .on_press(on_press)
        .child(words(move || tr(shown)).opacity(move || if enabled() { 1.0 } else { 0.4_f32 }))
        .into_element()
}

/// 一行里的输入框，回车或离开时才算数。
fn entry(name: &'static str, width: Option<f32>, value: Signal<String>, done: impl Fn(&str) + Clone + 'static) -> AnyElement {
    let leave = done.clone();
    let field = input()
        .label(move || tr(name))
        .value(move || value.get())
        .on_change(move |v: &str| value.set(v.to_owned()))
        .submit_behavior(SubmitBehavior::Submit)
        .on_submit(move |v: &str| done(v))
        .on_blur(move || {
            if width.is_some() {
                leave(&value.get_untracked());
            }
        })
        .select_text_on_focus(true)
        .h(px(20.0))
        .px(px(3.0))
        .bg(theme::EDITOR)
        .border_1()
        .border_color(theme::BOX)
        .text_size(theme::UI_TEXT)
        .text_color(theme::TEXT);
    match width {
        Some(width) => field.w(px(width)),
        None => field.flex_1().min_w(px(0.0)),
    }
    .into_element()
}

fn tick(title: &'static str, on: impl Fn() -> bool + Copy + 'static, command: W, pages: Pages) -> AnyElement {
    checkbox()
        .checked(on)
        .on_change(move |_: &bool| Web(command).run(pages.app))
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .px(px(4.0))
        .child(
            view()
                .size(px(13.0))
                .items_center()
                .justify_center()
                .bg(theme::EDITOR)
                .border_1()
                .border_color(theme::BOX)
                .child(text(move || if on() { "✓" } else { "" }).text_size(px(10.0)).text_color(theme::TEXT)),
        )
        .child(words(move || tr(title)))
        .into_element()
}

/// 最上面那条：比较什么、网页多大、一起做什么。
fn bar(pages: Pages) -> impl IntoElement {
    let web = pages.app.shared.web;
    let show = |f: fn(&super::WebSettings) -> String| {
        let value = signal(String::new());
        effect(move || value.set(web.with(f)));
        value
    };
    let (width, height) = (show(|w| w.width.to_string()), show(|w| w.height.to_string()));
    let (zoom, agent) = (show(|w| format!("{}%", w.zoom)), show(|w| w.agent.clone()));
    let popup = move |rows: fn() -> Vec<crate::menu::Row>| move || drop(popup_menu(items(rows(), pages.app)));
    row_of(vec![
        small("比较", "比较 ▾", || true, popup(compare_rows)),
        tick("适应窗格", move || web.with(|w| w.fit), W::Fit, pages),
        entry("宽", Some(44.0), width, move |v| match side_of(v) {
            Some(n) => web.update(|w| w.width = n),
            None => width.set(web.with_untracked(|w| w.width.to_string())),
        }),
        words("×").into_element(),
        entry("高", Some(44.0), height, move |v| match side_of(v) {
            Some(n) => web.update(|w| w.height = n),
            None => height.set(web.with_untracked(|w| w.height.to_string())),
        }),
        words(|| tr("缩放：")).into_element(),
        entry("缩放", Some(48.0), zoom, move |v| match zoom_of(v) {
            Some(n) => web.update(|w| w.zoom = n),
            None => zoom.set(web.with_untracked(|w| format!("{}%", w.zoom))),
        }),
        words(|| tr("浏览器标识：")).into_element(),
        entry("浏览器标识", Some(160.0), agent, move |v| {
            let v = v.trim().to_owned();
            if web.with_untracked(|w| w.agent != v) {
                web.update(|w| w.agent = v);
                pages.round.update(|r| *r += 1);
            }
        }),
        small("同步动作", "同步动作 ▾", || true, popup(sync_rows)),
        tick("标出差异", move || web.with(|w| w.highlight), W::Highlight, pages),
    ])
}

fn row_of(all: Vec<AnyElement>) -> impl IntoElement {
    view().flex_row().items_center().gap(px(4.0)).px(px(4.0)).py(px(2.0)).bg(theme::CHROME).children(all)
}

/// 后退、前进、重新打开和地址。
fn address_bar(pages: Pages, side: Side) -> impl IntoElement {
    let slot = pages.slot(side);
    let travel = move |forward: bool| {
        move || {
            pages.active.set(side);
            pages.travel(forward);
        }
    };
    let name = match side {
        Side::Left => "左侧的地址",
        Side::Middle => "中间的地址",
        Side::Right => "右侧的地址",
    };
    view()
        .flex_row()
        .items_center()
        .gap(px(2.0))
        .p(px(2.0))
        .bg(move || if pages.active.get() == side { theme::ACTIVE_HEADER } else { theme::INACTIVE_HEADER })
        .on_context_menu(move |_: &ContextMenuEvent| {
            pages.active.set(side);
            let _ = popup_menu(items(rows(), pages.app));
        })
        .child(small("后退", "←", move || slot.can_back.get(), travel(false)))
        .child(small("前进", "→", move || slot.can_forward.get(), travel(true)))
        .child(small("重新打开", "⟳", || true, move || {
            pages.active.set(side);
            slot.page.reload();
        }))
        .child(entry(name, None, slot.typed, move |v| {
            pages.active.set(side);
            pages.load(side, v);
        }))
}

fn body(pages: Pages, side: Side) -> impl IntoElement {
    let slot = pages.slot(side);
    let web = pages.app.shared.web;
    let room = signal((0.0_f32, 0.0_f32));
    let fixed = move || web.with(|w| !w.fit);
    let made = computed(move || (pages.round.get(), web.with(|w| w.apart)));
    dynamic(move || {
        let (_, apart) = made.get();
        // 换了浏览器标识要重做网页，所以只在做的时候读一次。
        let agent = web.with_untracked(|w| w.agent.clone());
        let page = nsh_core::prelude::web_view(move || slot.source.get())
            .element_ref(&slot.page)
            .incognito(apart)
            .injected_java_script(PAGE)
            .on_message(move |m: &str| pages.heard(side, m))
            .on_navigation_state_change(move |now: &WebNavigation| pages.moved(side, now))
            .on_load(move |now: &WebNavigation| {
                pages.moved(side, now);
                drop(set_timeout(SETTLE, move || pages.collect(side)));
            })
            .on_error(move |e: &str| pages.say(fill!("网页打不开：{e}", e)))
            .on_unavailable(move |e: &str| pages.say(fill!("这台电脑上没有能显示网页的组件：{e}", e)))
            .flex_1();
        let page = if agent.is_empty() { page } else { page.user_agent(agent) };
        // 不适应窗格时，网页比窗格大的部分滚动着看。换来换去网页不用重做。
        let size = move |own: fn(&super::WebSettings) -> u32, whole: f32| px(web.with(|w| if w.fit { whole } else { own(w) as f32 }));
        let shifted = move |by: Signal<f32>, seen: f32, whole: fn(&super::WebSettings) -> u32| {
            px(web.with(|w| if w.fit { 0.0 } else { -by.get().min(whole(w) as f32 - seen).max(0.0) }))
        };
        let sized = view()
            .absolute()
            .left(move || shifted(pages.shift.0, room.get().0, |w| w.width))
            .top(move || shifted(pages.shift.1, room.get().1, |w| w.height))
            .w(move || size(|w| w.width, room.get().0))
            .h(move || size(|w| w.height, room.get().1))
            // 没有写底色的网页，浏览器里是白的。
            .bg(rgb(0xff_ffff))
            .child(page);
        let area = view()
            .flex_1()
            .min_w(px(0.0))
            .min_h(px(0.0))
            .overflow_hidden()
            .bg(theme::BEHIND)
            .on_layout(move |b: &Bounds<Points>| room.set((b.size.width.0, b.size.height.0)))
            .child(sized);
        // 网页自己吃掉了滚轮，露在外面的部分靠滚动条。
        view()
            .flex_1()
            .min_h(px(0.0))
            .child(view().flex_1().min_h(px(0.0)).flex_row().child(area).child(when(fixed, move || {
                scrollbar(true, pages.shift.1, move || web.with(|w| w.height as f32), move || room.get().1)
            })))
            .child(when(fixed, move || scrollbar(false, pages.shift.0, move || web.with(|w| w.width as f32), move || room.get().0)))
            .into_element()
    })
}
