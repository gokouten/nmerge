//! 定位窗格：把每个文件整体缩成一根竖条，标出差异和当前视口，点击或拖动可跳转。

use nmerge_core::Side;
use nsh_base::editor::{EditorPosition, EditorSelection};
use nsh_core::{element::desktop::popup_menu, prelude::*};

use crate::{menu::location_context, store::Store, ui::theme::{self, Shade}};
use nmerge_core::lang::tr;

const WIDTH: f32 = 72.0;
/// 竖条上下的留白。
const MARGIN: f32 = 5.0;

pub fn location_pane(store: Store) -> impl IntoElement {
    let height = signal(0.0_f32);
    let this = element_ref();
    // 每行在竖条上占多高，短文件不超过 4 点。
    let scale = move || {
        let rows = store.compared.with(|c| c.comparison.rows).max(1) as f32;
        ((height.get() - 2.0 * MARGIN) / rows).clamp(0.0, 4.0)
    };
    let row = move |y: f32| ((y - MARGIN).max(0.0) / untracked(scale).max(f32::EPSILON)) as u32;
    let top = stored(0.0_f32);
    let follow = move |page_y: f32| {
        store.center_row((page_y - top.get() - MARGIN) / untracked(scale).max(f32::EPSILON));
    };
    view()
        .w(px(WIDTH))
        .bg(theme::CHROME)
        .border_r_1()
        .border_color(theme::LINE)
        .child(
            view()
                .h(px(20.0))
                .px_1()
                .justify_center()
                .bg(theme::INACTIVE_HEADER)
                .child(text(|| tr("定位窗格")).text_size(theme::UI_TEXT).text_color(theme::TEXT)),
        )
        .child(
            view()
                .element_ref(&this)
                .flex_1()
                .label(move || tr("定位窗格"))
                .on_layout(move |b: &Bounds<Points>| height.set(b.size.height.0))
                .claim_touches(TouchClaim::on_start())
                .on_responder_grant(move |e: &ResponderEvent| {
                    // 事件里有相对本视图的位置，由此得出竖条顶端。
                    top.replace(e.page.y.0 - e.location.y.0);
                    follow(e.page.y.0);
                    // 点在竖条之间也算最近的那一栏。
                    let sides = store.sides();
                    let at = (e.location.x.0 / WIDTH * sides.len() as f32).max(0.0) as usize;
                    let side = sides[at.min(sides.len() - 1)];
                    store.active.set(side);
                    if store.view.with_untracked(|v| v.location_moves_caret) {
                        let line = store.compared.with_untracked(|c| c.comparison.line_at(side, row(e.location.y.0)));
                        if let Some(api) = store.pane(side).api() {
                            api.set_selections(vec![EditorSelection::caret(EditorPosition::new(line, 0))]);
                        }
                    }
                    store.focus();
                })
                .on_context_menu(move |e: &ContextMenuEvent| {
                    let _ = popup_menu(location_context(store, row(e.position.y.0)));
                })
                .on_responder_move(move |e: &ResponderEvent| follow(e.page.y.0))
                .relative()
                .child(canvas(move || draw(store, scale())).flex_1())
                .child(viewport(store, scale)),
        )
}

/// 视口框。单独一个视图，滚动时只动它，不重画竖条。
fn viewport(store: Store, scale: impl Fn() -> f32 + Copy + 'static) -> impl IntoElement {
    let frame = computed(move || {
        let (first, last) = store.visible_rows();
        let all = store.compared.with(|c| c.comparison.rows) as f32 * scale();
        // 取整到点：大文件里滚几行还不到一个点，不用动。
        let top = (MARGIN + first * scale()).round();
        (top, ((last - first) * scale()).min(all).max(4.0).round())
    });
    view()
        .absolute()
        .left(px(2.0))
        .w(px(WIDTH - 5.0))
        .top(move || Length::from(px(frame.get().0)))
        .h(move || Length::from(px(frame.get().1)))
        .bg(rgba(0x0000_0030))
        .pointer_events(PointerEvents::None)
}

fn draw(store: Store, scale: f32) -> Painter {
    let sides = store.sides();
    let bar = WIDTH / (2.0 * sides.len() as f32);
    let gap = (WIDTH - sides.len() as f32 * bar) / (sides.len() as f32 + 1.0);
    let x = |side: Side| {
        let at = sides.iter().position(|s| *s == side).unwrap_or(0) as f32;
        gap + at * (gap + bar)
    };
    let current = store.current.get();
    let palette = store.palette.get();
    let connect = store.view.with(|v| v.moved_shown);
    store.compared.with(|c| {
        let comparison = &c.comparison;
        let all = comparison.rows as f32 * scale;
        let moves = || comparison.moves.iter().filter(|_| connect);
        let mut p = Painter::new();
        for &side in sides {
            p = p.fill_color(color(theme::EDITOR)).fill_rect(x(side), MARGIN, bar, all);
            // 大文件里许多差异落在同一像素上，画过的高度不再重画。
            let mut drawn = f32::MIN;
            for (i, h) in comparison.hunks.iter().enumerate() {
                let y = MARGIN + h.row as f32 * scale;
                let selected = current == Some(i);
                if y + 1.0 < drawn && !selected {
                    continue;
                }
                let colors = palette.line(h, side, selected);
                let own = h.range(side).len() as f32 * scale;
                let full = (h.rows() as f32 * scale).max(2.0);
                p = p.fill_color(rgb(colors.ghost)).fill_rect(x(side), y, bar, full);
                if own > 0.0 {
                    p = p.fill_color(rgb(colors.back)).fill_rect(x(side), y, bar, own.max(2.0));
                }
                drawn = drawn.max(y + full);
            }
            for r in moves().map(|m| m.range(side)).filter(|r| !r.is_empty()) {
                let y = MARGIN + comparison.row_of(side, r.start) as f32 * scale;
                p = p.fill_color(rgb(palette[Shade::Moved].back)).fill_rect(x(side), y, bar, (r.len() as f32 * scale).max(2.0));
            }
            p = p.stroke_color(rgb(0x808080)).line_width(1.0).stroke_rect(bounds(point(px(x(side)), px(MARGIN)), size(px(bar), px(all))));
        }
        // 移动的块在两侧的位置用线连起来。
        for m in moves() {
            let [from, to] = m.sides();
            let middle = |side: Side| {
                let r = m.range(side);
                MARGIN + (comparison.row_of(side, r.start) as f32 + r.len() as f32 / 2.0) * scale
            };
            p = p
                .begin_path()
                .move_to(x(from) + bar, middle(from))
                .line_to(x(to), middle(to))
                .stroke();
        }
        p
    })
}
