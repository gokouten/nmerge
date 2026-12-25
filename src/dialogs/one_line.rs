use std::rc::Rc;

use nsh_core::{element::desktop::current_window, prelude::*};

use crate::ui::form::{close, field, label, open_dialog, push};

/// 填一行字。`on_ok` 返回 `false` 时对话框不关。
pub fn one_line(title: &'static str, prompt: &'static str, value: String, on_ok: impl Fn(&str) -> bool + 'static) {
    let on_ok = Rc::new(on_ok);
    open_dialog("one-line", title, (330.0, 62.0), move || {
        let text = signal(value.clone());
        let (on_ok, window) = (on_ok.clone(), current_window());
        let go = move || {
            if on_ok(&text.get_untracked()) {
                window.close();
            }
        };
        view().flex_1().children([
            label((7.0, 5.0, 316.0, 10.0), prompt).into_element(),
            field((7.0, 17.0, 316.0, 14.0), title, text, true, go.clone()).into_element(),
            push((219.0, 40.0, 50.0, 14.0), "确定", true, go).into_element(),
            push((273.0, 40.0, 50.0, 14.0), "取消", false, close).into_element(),
        ])
    });
}
