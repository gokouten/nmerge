//! 对话框的控件。位置和大小用 Windows 的对话框单位，直接照 WinMerge 的数值摆放。

use std::rc::Rc;

use nsh_base::{SelectItem, SliderValue, button, checkbox, input, radio, select, slider};
use nsh_core::{
    desktop::{WindowAttributes, WindowKind, WindowPosition},
    element::desktop::{current_window, open_window, window},
    prelude::*,
};

use nmerge_core::lang::{tr, tr_or};

use super::{icons::Icon, theme};

/// 对话框单位换成点（9 磅 Segoe UI）。
pub const X: f32 = 1.5;
pub const Y: f32 = 1.625;

/// 一个控件的位置：左、上、宽、高。
pub type Place = (f32, f32, f32, f32);

fn at((x, y, w, h): Place) -> View {
    view().absolute().left(px(x * X)).top(px(y * Y)).w(px(w * X)).h(px(h * Y))
}

pub fn words(content: impl IntoReactive<SharedString>) -> Text {
    text(content).text_size(theme::UI_TEXT).text_color(theme::TEXT)
}

/// 一行字，放不下时缩小一些。控件的大小是照中文定的，别的语言常常长一截。
pub fn fitted(content: impl IntoReactive<SharedString>) -> Text {
    words(content).number_of_lines(1).shrink_to_fit(0.75)
}

/// 打开一个固定大小的对话框窗口；已经开着就切过去。Esc 关闭。
pub fn open_dialog<E: IntoElement + 'static>(
    id: &str,
    title: &str,
    (width, height): (f32, f32),
    content: impl Fn() -> E + 'static,
) {
    let mut attributes = WindowAttributes::default();
    attributes.title = Some(tr_or(title).to_owned());
    attributes.resizable = Some(false);
    let _ = open_window(
        window()
            .id(id)
            .kind(WindowKind::Dialog)
            .parent("main")
            .default_position(WindowPosition::ParentCenter)
            .default_size(size(px(width * X), px(height * Y)))
            .attributes(attributes)
            .content(move || {
                on_key_with("escape", KeyOptions { over_focused: true.into(), ..KeyOptions::default() }, |_| close());
                view().flex_1().bg(theme::CHROME).child(content())
            }),
    );
}

/// 关闭当前对话框。
pub fn close() {
    current_window().close();
}

pub fn label(place: Place, content: impl IntoReactive<SharedString>) -> impl IntoElement {
    at(place).justify_center().child(fitted(content))
}

pub fn icon(place: Place, icon: Icon) -> impl IntoElement {
    at(place).items_center().justify_center().child(svg(icon.source()).size(px(16.0)))
}

/// 分组框：细线和压在线上的标题。
pub fn group(place: Place, title: &'static str) -> impl IntoElement {
    at(place)
        .child(view().absolute().left_0().right_0().bottom_0().top(px(7.0)).border_1().border_color(theme::LINE))
        .child(
            view().absolute().left(px(8.0)).max_w(px(place.2 * X - 12.0)).top_0().px(px(3.0)).bg(theme::CHROME).child(fitted(move || tr(title))),
        )
}

pub fn check(
    place: Place,
    title: &'static str,
    get: impl Fn() -> bool + Copy + 'static,
    set: impl Fn(bool) + 'static,
) -> impl IntoElement {
    at(place).justify_center().child(
        checkbox()
            .accessibility_label(crate::lang::spoken(title))
            .checked(get)
            .on_change(move |on: &bool| set(*on))
            .flex_row()
            .items_center()
            .gap(px(5.0))
            .indicator_style(|s| {
                s.size(px(13.0)).items_center().justify_center().bg(theme::EDITOR).border_1().border_color(theme::BOX)
            })
            .indicator(when(get, || words("✓").text_size(px(10.0))))
            .child(fitted(move || tr(title)).flex_1().min_w(px(0.0))),
    )
}

pub fn choice(
    place: Place,
    title: &'static str,
    get: impl Fn() -> bool + Copy + 'static,
    set: impl Fn() + 'static,
) -> impl IntoElement {
    at(place).justify_center().child(
        radio()
            .checked(get)
            .on_change(move |_: &bool| set())
            .flex_row()
            .items_center()
            .gap(px(5.0))
            .child(
                view()
                    .size(px(13.0))
                    .rounded(px(7.0))
                    .items_center()
                    .justify_center()
                    .bg(theme::EDITOR)
                    .border_1()
                    .border_color(theme::BOX)
                    .child(when(get, || view().size(px(7.0)).rounded(px(4.0)).bg(theme::SELECTION))),
            )
            .child(fitted(move || tr(title)).flex_1().min_w(px(0.0))),
    )
}

/// 按钮。`default` 的按钮边框更深，回车由各对话框自己接到它的动作上。
pub fn push(place: Place, title: &'static str, default: bool, on_press: impl Fn() + 'static) -> impl IntoElement {
    let (x, y, w, h) = place;
    let on_press = Rc::new(on_press);
    if default {
        // 焦点不在输入框或按钮上时，回车也按默认按钮。
        let press = on_press.clone();
        on_key("enter", move |_| press());
    }
    button()
        .absolute()
        .left(px(x * X))
        .top(px(y * Y))
        .w(px(w * X))
        .h(px(h * Y))
        .items_center()
        .justify_center()
        .bg(theme::BUTTON)
        .border_1()
        .border_color(if default { theme::SELECTION } else { theme::BOX })
        .hover(|s| s.bg(theme::CHROME_HOVER))
        .active(|s| s.bg(theme::CHROME_PRESSED))
        .on_press(move || on_press())
        .child(fitted(move || tr(title)).max_w(px(w * X - 6.0)))
}

/// 单行输入框。`name` 给读屏软件。
pub fn field(
    place: Place,
    name: &'static str,
    value: Signal<String>,
    focus: bool,
    on_submit: impl Fn() + 'static,
) -> impl IntoElement {
    typed_field(place, name, value, focus, |_| {}, on_submit)
}

/// 单行输入框，每次输入后还做 `on_type`。
pub fn typed_field(
    place: Place,
    name: &'static str,
    value: Signal<String>,
    focus: bool,
    on_type: impl Fn(&str) + 'static,
    on_submit: impl Fn() + 'static,
) -> impl IntoElement {
    at(place).child(
        input()
            .label(move || tr(name))
            .value(move || value.get())
            .on_change(move |v: &str| {
                value.set(v.to_owned());
                on_type(v);
            })
            .submit_behavior(SubmitBehavior::Submit)
            .on_submit(move |_: &str| on_submit())
            .auto_focus(focus)
            .select_text_on_focus(true)
            .flex_1()
            .px(px(3.0))
            .bg(theme::EDITOR)
            .border_1()
            .border_color(theme::BOX)
            .text_size(theme::UI_TEXT)
            .text_color(theme::TEXT),
    )
}

/// 贴在输入框右端的小按钮，打开它的下拉列表。
pub fn drop_button(place: Place, name: &'static str, on_press: impl Fn() + 'static) -> impl IntoElement {
    at(place).child(
        button()
            .accessibility_label(crate::lang::spoken(name))
            .flex_1()
            .items_center()
            .justify_center()
            .bg(theme::EDITOR)
            .border_1()
            .border_color(theme::BOX)
            .hover(|s| s.bg(theme::CHROME_HOVER))
            .on_press(on_press)
            .child(words("▾")),
    )
}

/// 输入框下面的候选，按 `chosen` 标出一个；点一个就选它。盖在别的控件上，要放在最后。
pub fn candidates(
    (x, y, w): (f32, f32, f32),
    all: Vec<String>,
    chosen: impl Fn() -> Option<usize> + Copy + 'static,
    on_pick: impl Fn(String) + 'static,
) -> impl IntoElement {
    let on_pick = Rc::new(on_pick);
    view()
        .absolute()
        .left(px(x * X))
        .top(px(y * Y))
        .w(px(w * X))
        .bg(theme::EDITOR)
        .border_1()
        .border_color(theme::BOX)
        .children(all.into_iter().enumerate().map(move |(i, one)| {
            let (on_pick, shown) = (on_pick.clone(), one.clone());
            button()
                .h(px(20.0))
                .px(px(4.0))
                .justify_center()
                .bg(move || if chosen() == Some(i) { theme::CHROME_PRESSED } else { theme::EDITOR })
                .hover(|s| s.bg(theme::CHROME_HOVER))
                .on_press(move || on_pick(one.clone()))
                .child(words(shown).number_of_lines(1))
        }))
}

/// 下拉框。
pub fn list(
    place: Place,
    name: &'static str,
    items: Vec<(String, String)>,
    get: impl Fn() -> String + 'static,
    set: impl Fn(&str) + 'static,
) -> impl IntoElement {
    let get = Rc::new(get);
    let (titles, chosen) = (items.clone(), get.clone());
    let title = move || -> SharedString {
        let value = chosen();
        SharedString::from(titles.iter().find(|(v, _)| *v == value).map_or_else(|| value.clone(), |(_, t)| t.clone()))
    };
    let trigger = button()
        .flex_1()
        .flex_row()
        .items_center()
        .px(px(4.0))
        .bg(theme::EDITOR)
        .border_1()
        .border_color(theme::BOX)
        .child(fitted(title).flex_1().min_w(px(0.0)))
        .child(words("▾"));
    let items: Vec<SelectItem> = items.into_iter().map(|(v, t)| SelectItem::new(v, t)).collect();
    at(place).child(
        select()
            .accessibility_label(crate::lang::spoken(name))
            .items(items)
            .value(move || nsh_base::SelectValue::from(get()))
            .on_change(move |v: &Option<SharedString>| {
                if let Some(v) = v {
                    set(v);
                }
            })
            .trigger(trigger)
            .flex_1()
            .popup_class("bg-white dark:bg-[#2f2f2f] border border-[#adadad] dark:border-[#666666] shadow-md max-h-72")
            .item_class("px-1 h-[20px] flex-row items-center text-xs text-black dark:text-[#e4e4e4] hover:bg-[#d8e6f2] dark:hover:bg-[#3a4654] focus:bg-[#d8e6f2] dark:focus:bg-[#3a4654]"),
    )
}

/// 带白底细框的清单。`chosen` 是标出来的一项，点一项就调用 `pick`。
pub fn listing(
    place: Place,
    lines: Vec<String>,
    chosen: impl Fn() -> Option<usize> + Copy + 'static,
    pick: impl Fn(usize) + Copy + 'static,
) -> impl IntoElement {
    let line = move |(i, line): (usize, String)| {
        button()
            .px(px(3.0))
            .h(px(18.0))
            .justify_center()
            .bg(move || if chosen() == Some(i) { theme::CHROME_PRESSED } else { theme::EDITOR })
            .on_press(move || pick(i))
            .child(words(line).number_of_lines(1))
            .into_element()
    };
    let lines = lines.into_iter().enumerate().map(line).collect::<Vec<AnyElement>>();
    at(place)
        .bg(theme::EDITOR)
        .border_1()
        .border_color(theme::BOX)
        .child(scroll().flex_1().child(view().children(lines)))
}

/// 滑块。
pub fn slide(
    place: Place,
    name: &'static str,
    most: u32,
    get: impl Fn() -> u32 + 'static,
    set: impl Fn(u32) + 'static,
) -> impl IntoElement {
    let width = place.2 * X - 2.0;
    at(place).justify_center().child(
        slider()
            .accessibility_label(crate::lang::spoken(name))
            .max(f64::from(most))
            .value(move || SliderValue::Single(f64::from(get())))
            .on_change(move |v: &SliderValue| {
                if let SliderValue::Single(v) = v {
                    set(v.round() as u32);
                }
            })
            .track_style(move |s| s.w(px(width)).h(px(18.0)).justify_center())
            .indicator_style(|s| s.h(px(3.0)).bg(theme::LINE))
            .thumb_style(|s| s.w(px(8.0)).h(px(16.0)).bg(theme::SELECTION)),
    )
}
