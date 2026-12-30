//! 标记：把找到的字都涂上底色，几种标记各用一种颜色。

use nmerge_core::Marker;
use nsh_base::{button, checkbox};
use nsh_core::prelude::*;

use super::color::swatch;
use crate::{
    app::Markers,
    store::Store,
    ui::{
        form::{X, Y, check, close, field, label, open_dialog, push, words},
        theme,
    },
};
use nmerge_core::lang::{fill, tr};

/// 新标记依次用这些颜色。
const COLORS: [u32; 6] = [0xffff66, 0x99ff99, 0x99ffff, 0xff99ff, 0xffcc66, 0xccccff];

pub fn markers(store: Store) {
    let word = untracked(|| store.pane(store.active.get()).focused().map(|a| a.selected_text()).unwrap_or_default());
    open_dialog("markers", "标记", (296.0, 174.0), move || {
        let shared = store.app.shared.markers;
        let mut now = shared.get_untracked();
        // 选中了文字就为它新建一个。
        if !word.is_empty() && !word.contains('\n') && now.list.iter().all(|m| m.text != word) {
            now.list.push(fresh(now.list.len(), word.clone()));
        }
        let draft = signal(now);
        let chosen = signal(draft.with_untracked(|d| d.list.len().saturating_sub(1)));
        let at = move |f: fn(&Marker) -> bool| draft.with(|d| d.list.get(chosen.get()).is_some_and(f));
        let edit = move |f: &dyn Fn(&mut Marker)| {
            draft.update(|d| {
                if let Some(m) = d.list.get_mut(chosen.get_untracked()) {
                    f(m);
                }
            });
        };
        // 输入框和选中的那一条互相跟着变。
        let text = signal(String::new());
        effect(move || {
            let now = draft.with(|d| d.list.get(chosen.get()).map_or_else(String::new, |m| m.text.clone()));
            text.set(now);
        });
        effect(move || {
            let typed = text.get();
            // 清单还空着就直接打字，等于按了“新建”。
            if !typed.is_empty() && draft.with_untracked(|d| d.list.is_empty()) {
                draft.update(|d| d.list.push(fresh(0, typed.clone())));
                return;
            }
            if draft.with_untracked(|d| d.list.get(chosen.get_untracked()).is_some_and(|m| m.text != typed)) {
                edit(&|m| m.text = typed.clone());
            }
        });
        let apply = move || {
            let mut new = draft.get_untracked();
            new.list.retain(|m| !m.text.is_empty());
            shared.set(new);
        };
        let ok = move || {
            apply();
            close();
        };
        let add = move || {
            draft.update(|d| d.list.push(fresh(d.list.len(), String::new())));
            chosen.set(draft.with_untracked(|d| d.list.len()) - 1);
        };
        let remove = move || {
            let i = chosen.get_untracked();
            draft.update(|d| {
                if i < d.list.len() {
                    d.list.remove(i);
                }
            });
            chosen.set(i.min(draft.with_untracked(|d| d.list.len()).saturating_sub(1)));
        };
        let wrong = move || at(|m| m.pattern().is_none());
        view().flex_1().children([
            check((6.0, 4.0, 135.0, 10.0), "启用标记", move || draft.with(|d| d.enabled), move |v| draft.update(|d| d.enabled = v)).into_element(),
            rows(draft, chosen).into_element(),
            push((240.0, 15.0, 50.0, 14.0), "新建", false, add).into_element(),
            push((240.0, 30.0, 50.0, 14.0), "删除", false, remove).into_element(),
            label((7.0, 87.0, 88.0, 12.0), tr("查找内容：")).into_element(),
            field((98.0, 86.0, 140.0, 13.0), "查找内容", text, true, ok).into_element(),
            label((7.0, 102.0, 88.0, 12.0), tr("背景颜色：")).into_element(),
            swatch((98.0, 101.0, 140.0, 13.0), tr("背景颜色"), move || draft.with(|d| d.list.get(chosen.get()).map_or(0xffffff, |m| m.color)), move |c| edit(&|m| m.color = c))
                .into_element(),
            check((7.0, 116.0, 170.0, 10.0), "全字匹配", move || at(|m| m.whole_word), move |v| edit(&|m| m.whole_word = v)).into_element(),
            check((7.0, 126.0, 170.0, 10.0), "区分大小写", move || at(|m| m.match_case), move |v| edit(&|m| m.match_case = v)).into_element(),
            check((7.0, 136.0, 170.0, 10.0), "正则表达式", move || at(|m| m.regex), move |v| edit(&|m| m.regex = v)).into_element(),
            label((7.0, 155.0, 128.0, 12.0), move || if wrong() { tr("正则表达式有误") } else { "" }).into_element(),
            push((138.0, 154.0, 50.0, 14.0), "确定", true, ok).into_element(),
            push((189.0, 154.0, 50.0, 14.0), "应用", false, apply).into_element(),
            push((240.0, 154.0, 50.0, 14.0), "取消", false, close).into_element(),
        ])
    });
}

fn fresh(index: usize, text: String) -> Marker {
    Marker { text, color: COLORS[index % COLORS.len()], enabled: true, ..Marker::default() }
}

/// 标记的清单：每条前面有勾选框，文字用它自己的底色。
fn rows(draft: Signal<Markers>, chosen: Signal<usize>) -> impl IntoElement {
    let count = computed(move || draft.with(|d| (0..d.list.len()).collect::<Vec<_>>()));
    let row = move |i: usize| {
        let on = move || draft.with(|d| d.list.get(i).is_some_and(|m| m.enabled));
        let name = move || SharedString::from(draft.with(|d| d.list.get(i).map_or_else(String::new, |m| m.text.clone())));
        view()
            .flex_row()
            .items_center()
            .h(px(20.0))
            .px(px(4.0))
            .gap(px(5.0))
            .bg(move || if chosen.get() == i { theme::CHROME_PRESSED } else { theme::EDITOR })
            .child(
                checkbox()
                    .accessibility_label(move || Some(SharedString::from(fill!("启用 {0}", [name()]))))
                    .checked(on)
                    .on_change(move |v: &bool| {
                        let v = *v;
                        draft.update(|d| {
                            if let Some(m) = d.list.get_mut(i) {
                                m.enabled = v;
                            }
                        });
                    })
                    .indicator_style(|s| {
                        s.size(px(13.0)).items_center().justify_center().bg(theme::EDITOR).border_1().border_color(theme::BOX)
                    })
                    .indicator(when(on, || words("✓").text_size(px(10.0)))),
            )
            .child(
                button().flex_1().h(px(20.0)).justify_center().on_press(move || chosen.set(i)).child(
                    view()
                        .self_start()
                        .px(px(3.0))
                        .bg(move || draft.with(|d| d.list.get(i).map_or(theme::EDITOR, |m| rgb(m.color).into())))
                        .child(words(name).number_of_lines(1)),
                ),
            )
    };
    view()
        .absolute()
        .left(px(6.0 * X))
        .top(px(15.0 * Y))
        .w(px(231.0 * X))
        .h(px(66.0 * Y))
        .bg(theme::EDITOR)
        .border_1()
        .border_color(theme::BOX)
        .child(scroll().flex_1().child(each(count, |i| *i, move |i, _| row(i.get_untracked()))))
}
