//! 过滤器栏：文件夹对比和文本对比共用的那一条，和往里添条件的几个小窗口。

use nsh_base::{button, input};
use nsh_core::{element::desktop::{MenuItem, popup_menu}, prelude::{text as text_line, *}};

use crate::ui::{form::{X, Y, close, field, label, open_dialog, push, words}, theme};
use nmerge_core::lang::{fill, tr};

/// 栏里的控件照 WinMerge 的次序：掩码、菜单、应用、关闭。
///
/// `applied` 是现在的条件；`go` 应用，写错了说明原因；`typing` 是键盘在不在输入框里。
pub fn bar(
    (label, placeholder): (&'static str, &'static str),
    applied: Signal<String>,
    typing: Signal<bool>,
    go: impl Fn(String) -> Result<(), String> + Copy + 'static,
    menu: fn(Signal<String>) -> Vec<MenuItem>,
    close: impl Fn() + 'static,
) -> impl IntoElement {
    let text = signal(String::new());
    // 别处也能添条件，例如表格的列标题。
    effect(move || text.set(applied.get()));
    let wrong = signal(SharedString::from(""));
    let apply = move || {
        let error = go(text.get_untracked().trim().to_owned()).err();
        wrong.set(error.map_or("".into(), |e| fill!("过滤器：{e}", e).into()));
    };
    let tool = |title: &'static str, width: f32, on_press: Box<dyn Fn()>| {
        button()
            .w(px(width * X))
            .h(px(12.0 * Y))
            .items_center()
            .justify_center()
            .bg(theme::BUTTON)
            .border_1()
            .border_color(theme::BOX)
            .hover(|s| s.bg(theme::CHROME_HOVER))
            .on_press(on_press)
            .child(words(move || tr(title)))
    };
    view()
        .flex_row()
        .items_center()
        .gap(px(3.0))
        .px(px(6.0))
        .py(px(3.0))
        .bg(theme::CHROME)
        .border_b_1()
        .border_color(theme::LINE)
        .child(
            input()
                .label(label)
                .placeholder(placeholder)
                .value(move || text.get())
                .on_change(move |v: &str| text.set(v.to_owned()))
                .submit_behavior(SubmitBehavior::Submit)
                .on_submit(move |_: &str| apply())
                .on_focus(move || typing.set(true))
                .on_blur(move || typing.set(false))
                .auto_focus(true)
                .flex_1()
                .h(px(12.0 * Y))
                .px(px(3.0))
                .bg(theme::EDITOR)
                .border_1()
                .border_color(theme::BOX)
                .text_size(theme::UI_TEXT)
                .text_color(theme::TEXT),
        )
        .child(when(move || wrong.with(|w| !w.is_empty()), move || {
            text_line(move || wrong.get()).text_size(theme::UI_TEXT).text_color(theme::ERROR)
        }))
        .child(tool("=", 17.0, Box::new(move || drop(popup_menu(menu(text))))))
        .child(tool("应用", 65.0, Box::new(apply)))
        .child(tool("关闭", 65.0, Box::new(close)))
}

/// 问从多少到多少。日期用引号括起来，所以 `quote` 不空时当作日期。
pub fn range(title: &'static str, prefix: &'static str, name: &'static str, quote: &'static str, add: impl Fn(String) + Copy + 'static) -> MenuItem {
    MenuItem::new(title).on_select(move || ask_range(prefix, name.to_owned(), quote, add))
}

pub fn ask_range(prefix: &'static str, name: String, quote: &'static str, add: impl Fn(String) + Copy + 'static) {
    open_dialog("range", "范围", (200.0, 62.0), move || {
        let name = stored(name.clone());
        let (from, to) = (signal(String::new()), signal(String::new()));
        let go = move || {
            let bound = |value: Signal<String>, sign: &str| {
                let value = value.get_untracked().trim().replace('"', "");
                (!value.is_empty()).then(|| format!("{} {sign} {quote}{value}{quote}", name.get()))
            };
            // 日期只写到天，“到”那天整天都算。
            let last = if quote.is_empty() {
                bound(to, "<=")
            } else {
                let day = to.get_untracked().trim().replace('"', "");
                (!day.is_empty()).then(|| format!("{} < date(\"{day}\") + days(1)", name.get()))
            };
            let parts: Vec<String> = [bound(from, ">="), last].into_iter().flatten().collect();
            if !parts.is_empty() {
                add(format!("{prefix}{}", parts.join(" and ")));
            }
            close();
        };
        let about = if !quote.is_empty() {
            tr("日期写成 2026-01-31；不限的一头空着。")
        } else if name.with(|n| n.ends_with("Size")) {
            tr("可以写 10KB、1.5MB；不限的一头空着。")
        } else {
            tr("不限的一头空着。")
        };
        view()
            .flex_1()
            .child(label((7.0, 9.0, 14.0, 10.0), tr("从")))
            .child(field((22.0, 7.0, 74.0, 14.0), "从", from, true, go))
            .child(label((102.0, 9.0, 14.0, 10.0), tr("到")))
            .child(field((117.0, 7.0, 74.0, 14.0), "到", to, false, go))
            .child(label((7.0, 26.0, 186.0, 10.0), about))
            .child(push((88.0, 42.0, 50.0, 14.0), "确定", true, go))
            .child(push((143.0, 42.0, 50.0, 14.0), "取消", false, close))
    });
}

/// 问要找什么字。引号已经写成两个，可以直接放进条件的引号里。
pub fn ask_text(title: &'static str, add: impl Fn(String) + Copy + 'static) {
    open_dialog("contains", title, (200.0, 48.0), move || {
        let value = signal(String::new());
        let go = move || {
            let value = value.get_untracked().replace('"', "\"\"");
            if !value.is_empty() {
                add(value);
            }
            close();
        };
        view()
            .flex_1()
            .child(label((7.0, 9.0, 30.0, 10.0), tr("文字：")))
            .child(field((38.0, 7.0, 155.0, 14.0), "要找的文字", value, true, go))
            .child(push((88.0, 28.0, 50.0, 14.0), "确定", true, go))
            .child(push((143.0, 28.0, 50.0, 14.0), "取消", false, close))
    });
}
