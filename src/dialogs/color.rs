//! 选颜色。NSH 没有系统的颜色对话框，给一组常用色，也可以填十六进制。

use std::rc::Rc;

use nsh_base::button;
use nsh_core::prelude::*;

use crate::ui::{
    form::{Place, X, Y, close, field, label, open_dialog, push},
    theme,
};
use nmerge_core::lang::tr;

/// 每行八个：深浅不同的八种色相，最后一行是黑白灰。
const BASIC: [u32; 48] = [
    0xffc0c0, 0xffe0c0, 0xffffc0, 0xc0ffc0, 0xc0ffff, 0xc0d8ff, 0xc0c0ff, 0xffc0ff, //
    0xff8080, 0xffc080, 0xffff80, 0x80ff80, 0x80ffff, 0x80b0ff, 0x8080ff, 0xff80ff, //
    0xff0000, 0xff8000, 0xffff00, 0x00ff00, 0x00ffff, 0x0060ff, 0x0000ff, 0xff00ff, //
    0xc00000, 0xc06000, 0xc0c000, 0x00c000, 0x00c0c0, 0x0048c0, 0x0000c0, 0xc000c0, //
    0x800000, 0x804000, 0x808000, 0x008000, 0x008080, 0x003080, 0x000080, 0x800080, //
    0x000000, 0x404040, 0x606060, 0x808080, 0xa0a0a0, 0xc0c0c0, 0xe0e0e0, 0xffffff,
];

fn color(start: u32, done: impl Fn(u32) + 'static) {
    let done = Rc::new(done);
    open_dialog("color", "颜色", (190.0, 130.0), move || {
        let hex = signal(format!("{start:06X}"));
        let now = move || u32::from_str_radix(hex.get().trim().trim_start_matches('#'), 16).ok().filter(|c| *c <= 0xff_ffff);
        let done = done.clone();
        let ok = move || {
            if let Some(c) = untracked(now) {
                close();
                done(c);
            }
        };
        let cells = BASIC.iter().enumerate().map(|(i, &c)| {
            button()
                .accessibility_label(format!("#{c:06X}"))
                .absolute()
                .left(px((7.0 + (i % 8) as f32 * 14.0) * X))
                .top(px((7.0 + (i / 8) as f32 * 13.0) * Y))
                .w(px(11.0 * X))
                .h(px(10.0 * Y))
                .bg(rgb(c))
                .border_1()
                .border_color(move || if now() == Some(c) { theme::SELECTION } else { theme::BOX })
                .on_press(move || hex.set(format!("{c:06X}")))
                .into_element()
        });
        view().flex_1().children(cells).children([
            label((127.0, 7.0, 56.0, 10.0), tr("十六进制：")).into_element(),
            field((127.0, 19.0, 56.0, 14.0), "十六进制", hex, true, ok.clone()).into_element(),
            view()
                .absolute()
                .left(px(127.0 * X))
                .top(px(39.0 * Y))
                .w(px(56.0 * X))
                .h(px(20.0 * Y))
                .border_1()
                .border_color(theme::BOX)
                .bg(move || now().map_or(theme::EDITOR, |c| rgb(c).into()))
                .into_element(),
            push((79.0, 109.0, 50.0, 14.0), "确定", true, ok.clone()).into_element(),
            push((133.0, 109.0, 50.0, 14.0), "取消", false, close).into_element(),
        ])
    });
}

/// 显示一种颜色的按钮，按了可以换。
pub fn swatch((x, y, w, h): Place, name: &'static str, get: impl Fn() -> u32 + Copy + 'static, set: impl Fn(u32) + Clone + 'static) -> impl IntoElement {
    button()
        .accessibility_label(name)
        .absolute()
        .left(px(x * X))
        .top(px(y * Y))
        .w(px(w * X))
        .h(px(h * Y))
        .bg(move || rgb(get()))
        .border_1()
        .border_color(theme::BOX)
        .on_press(move || color(untracked(get), set.clone()))
}
