//! 窗口 > 拆分：同一份对比在下面再开一排，各看各的位置，两排都能改。

use std::{ops::Range, time::{Duration, Instant}};

use nmerge_core::{Edit, Side};
use nsh_base::editor::{EditorApi, EditorEvent, EditorSelection};
use nsh_core::prelude::*;

use crate::{
    pane::{columns, editing, share},
    store::{Store, side_name},
    ui::theme,
};
use nmerge_core::lang::fill;

/// 换行符标记只标在看得见的地方上下这么多行里。
const AROUND: u32 = 100;
/// 一栏停下这么久以后，别的栏才能带动它。
const LEAD: Duration = Duration::from_millis(150);

impl Store {
    pub fn toggle_split(&self) {
        let on = !self.split.get_untracked();
        batch(|| {
            self.split.set(on);
            for &side in self.sides() {
                self.pane(side).below.set(false);
            }
        });
        self.focus();
    }
}

/// 下面那一排，和它上方的分隔条。
pub fn below(store: Store) -> impl IntoElement {
    let height = signal(0.0_f32);
    let start = stored((0.0_f32, 0.0_f32));
    let leader = stored(None::<(Side, Instant)>);
    view()
        .flex_1()
        .flex_grow(move || store.split_share.get())
        .min_h(px(0.0))
        .on_layout(move |b: &Bounds<Points>| height.set(b.size.height.0))
        .child(
            view()
                .h(px(5.0))
                .bg(theme::CHROME)
                .cursor(Cursor::RowResize)
                .label(|| nmerge_core::lang::tr("上下两排的分隔条"))
                .claim_touches(TouchClaim::on_start())
                .on_responder_grant(move |e: &ResponderEvent| {
                    start.replace((e.page.y.0, store.split_share.get_untracked()));
                })
                .on_responder_move(move |e: &ResponderEvent| {
                    // 上面占 1 份，下面占 `share` 份，合起来的高度不变。
                    let (y, share) = start.get();
                    let now = store.split_share.get_untracked();
                    let all = height.get_untracked() * (1.0 + now) / now;
                    let part = (share / (1.0 + share) - (e.page.y.0 - y) / all.max(1.0)).clamp(0.1, 0.9);
                    store.split_share.set(part / (1.0 - part));
                }),
        )
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .style_when(move || store.view.with(|v| !v.stacked), |s| s.flex_row())
                .children(columns(store, move || store.panes_length.get_untracked(), move |side| lower(store, side, leader))),
        )
}

fn lower(store: Store, side: Side, leader: Stored<Option<(Side, Instant)>>) -> impl IntoElement {
    let pane = store.pane(side);
    store.keep_folded(side, &pane.lower);
    let nearby = signal(0..2 * AROUND);
    let scrolled = move || {
        let Some(this) = pane.lower.api::<EditorApi>() else { return };
        let seen = this.visible_range();
        let (from, to) = (seen.start.line, seen.end.line + 1);
        if nearby.with_untracked(|n: &Range<u32>| from < n.start || to > n.end) {
            nearby.set(from.saturating_sub(AROUND)..to + AROUND);
        }
        let now = Instant::now();
        if leader.get().is_some_and(|(by, at)| by != side && now - at < LEAD) {
            return;
        }
        leader.replace(Some((side, now)));
        let offset = this.scroll_offset();
        for &other in store.sides().iter().filter(|s| **s != side) {
            let Some(api) = store.pane(other).lower.api::<EditorApi>() else { continue };
            if store.view.with_untracked(|v| v.wrap) {
                // 折行后各栏行高不同，对齐最上面的一行。
                api.reveal_line_at_top(store.compared.with_untracked(|c| c.comparison.line_at(other, c.comparison.row_of(side, from))));
            } else if api.scroll_offset() != offset {
                api.set_scroll_offset(offset);
            }
        }
    };
    view()
        .flex_1()
        .flex_grow(move || share(store, side))
        .min_w(px(0.0))
        .min_h(px(0.0))
        .child(
            editing(store, side, nearby)
                .component_ref(&pane.lower)
                .accessibility_label(move || Some(SharedString::from(fill!("下面的{0}", [side_name(side)]))))
                .on_change(move |text: &SharedString| {
                    // 改动转给上面的编辑器，撤销记录只在它那里。
                    let before = pane.text.get_untracked();
                    if let Some(edit) = difference(&before, text) {
                        store.apply(side, vec![edit]);
                    }
                })
                .on_focus(move || {
                    pane.below.set(true);
                    store.active.set(side);
                })
                .on_selection_change(move |all: &Vec<EditorSelection>| {
                    if let Some(s) = all.last().filter(|_| pane.below.get_untracked()) {
                        pane.caret.set((s.head.line, s.head.column));
                        pane.selection.set(*s);
                    }
                })
                .on_scroll(move |e: &EditorEvent| {
                    if let EditorEvent::Scroll(..) = e {
                        scrolled();
                    }
                }),
        )
}

/// 从 `old` 到 `new` 只改了中间的哪一段。
fn difference(old: &str, new: &str) -> Option<Edit> {
    if old == new {
        return None;
    }
    let head: usize = old.chars().zip(new.chars()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum();
    let (old_rest, new_rest) = (&old[head..], &new[head..]);
    let tail: usize =
        old_rest.chars().rev().zip(new_rest.chars().rev()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum();
    let at = |byte: usize| {
        let before = &old[..byte];
        let line = before.rfind('\n').map_or(0, |i| i + 1);
        (before.matches('\n').count() as u32, before[line..].encode_utf16().count() as u32)
    };
    Some(Edit { start: at(head), end: at(old.len() - tail), text: new_rest[..new_rest.len() - tail].to_owned() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_changed_part_is_replaced() {
        let edit = |start, end, text: &str| Some(Edit { start, end, text: text.to_owned() });
        assert_eq!(difference("a\nb", "a\nb"), None);
        assert_eq!(difference("a\n😀b\n", "a\n😀xb\n"), edit((1, 2), (1, 2), "x"));
        assert_eq!(difference("aa", "a"), edit((0, 1), (0, 2), ""));
        assert_eq!(difference("a\nb\nc", "a\nc"), edit((1, 0), (2, 0), ""));
    }
}
