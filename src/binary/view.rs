//! 十六进制的画面：只画看得见的几十行，再大的文件也一样快。

use nmerge_core::{Bytes, Side};
use nsh_core::{canvas::CanvasTextBaseline, element::desktop::popup_menu, prelude::*};

use super::{Binaries, command};
use crate::{
    command::Command::*,
    files::{columns, main_status},
    menu::{Row::{Line, More, Run}, items},
    status::cell,
    ui::{scrollbar::{THICK, scrollbar, wheel}, theme::{self, Shade}},
};
use nmerge_core::lang::{fill, tr};

/// 用这么多个字量出一个字的宽度。
const SAMPLE: usize = 64;
/// 滚轮一格滚几行。
const LINES: f32 = 3.0;

/// 位置那一列、十六进制、字符各从第几个字开始。
const HEX: usize = 10;

/// 每行 `row` 个字节时，字符从第几个字开始。
fn text_at(row: usize) -> usize {
    HEX + row * 3 + 2
}

/// 每行 `row` 个字节时一共多宽。
fn width(row: usize) -> usize {
    text_at(row) + row + 1
}

/// 第 `i` 个字节的十六进制从第几个字开始。中间多空一格。
fn hex_at(i: usize, row: usize) -> usize {
    HEX + i * 3 + usize::from(i >= row / 2)
}

pub fn binary_view(b: Binaries) -> impl IntoElement {
    let advance = signal(0.0_f32);
    view()
        .flex_1()
        .min_h(px(0.0))
        .child(
            text("0".repeat(SAMPLE))
                .absolute()
                .opacity(0.0)
                .number_of_lines(1)
                .font_family(move || b.app.shared.font.get())
                .text_size(move || px(b.font_size()))
                .on_layout(move |r: &Bounds<Points>| advance.set(r.size.width.0 / SAMPLE as f32)),
        )
        .child(columns(
            b.files,
            move |side| body(b, side, advance).into_element(),
            move |side| cell(move || status(b, side)).into_element(),
        ))
        .child(main_status(b.files))
}

fn body(b: Binaries, side: Side, advance: Signal<f32>) -> impl IntoElement {
    // 点在哪个字节上，是不是字符那一边。拖动时留在开始的那一边。
    let hit = move |p: Point<Points>, held: Option<bool>| {
        let per_row = untracked(|| b.row());
        let column = (p.x.0 + b.left.get_untracked()) / advance.get_untracked().max(1.0);
        let row = (b.top.get_untracked() + p.y.0 / untracked(|| b.line_height())).max(0.0) as usize;
        let in_text = held.unwrap_or(column >= text_at(per_row) as f32 - 1.0);
        let at = if in_text {
            (column - text_at(per_row) as f32).max(0.0) as usize
        } else {
            (0..per_row).rev().find(|i| column >= hex_at(*i, per_row) as f32 - 0.5).unwrap_or(0)
        };
        (row * per_row + at.min(per_row - 1), in_text)
    };
    let corner = stored((0.0_f32, 0.0_f32));
    let shown = stored(false);
    let area = view()
        .element_ref(&b.focus[side.index()])
        .flex_1()
        .min_w(px(0.0))
        .overflow_hidden()
        .bg(theme::EDITOR)
        .label(move || tr("十六进制"))
        .cursor(Cursor::Text)
        .focusable(true)
        .on_layout(move |r: &Bounds<Points>| {
            b.viewport.set((r.size.height.0 / untracked(|| b.line_height()), r.size.width.0));
            // 刚显示出来就能打字，不用先点一下。
            if !shown.replace(true) && b.files.active.get_untracked() == side {
                // 这一刻控件还没画出来，等一帧再要焦点。
                drop(request_animation_frame(move |_| b.take_focus()));
            }
        })
        .on_focus(move || b.files.active.set(side))
        .on_key_down(move |e: &KeyEvent| b.key(e))
        .on_text_input(move |typed: &str| b.typed(typed))
        .on_wheel(move |e: &WheelEvent| {
            let height = untracked(|| b.line_height());
            let (x, y) = wheel(e, LINES * height);
            b.scroll_to(b.top.get_untracked() + y / height);
            let most = width(untracked(|| b.row())) as f32 * advance.get_untracked() - b.viewport.get_untracked().1;
            b.left.update(|l| *l = (*l + x).min(most).max(0.0));
        })
        .on_context_menu(move |_: &ContextMenuEvent| {
            b.files.active.set(side);
            let _ = popup_menu(context(b, side));
        })
        .claim_touches(TouchClaim::on_start())
        .on_responder_grant(move |e: &ResponderEvent| {
            corner.replace((e.page.x.0 - e.location.x.0, e.page.y.0 - e.location.y.0));
            b.files.active.set(side);
            b.take_focus();
            let (at, in_text) = hit(e.location, None);
            b.in_text.set(in_text);
            b.move_to(at, e.modifiers.shift);
            let region = b.files.compared.with_untracked(|c| c.comparison.within(at..at + 1));
            b.files.current.set((!region.is_empty()).then_some(region.start));
        })
        .on_responder_move(move |e: &ResponderEvent| {
            let (x, y) = corner.get();
            let (at, _) = hit(point(px(e.page.x.0 - x), px(e.page.y.0 - y)), Some(b.in_text.get_untracked()));
            if at != b.caret.get_untracked() {
                b.move_to(at, true);
            }
        })
        .child(canvas(move || draw(b, side, advance.get())).flex_1());
    view()
        .flex_1()
        .min_h(px(0.0))
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .flex_row()
                .child(area)
                .child(scrollbar(true, b.top, move || b.rows() as f32, move || b.viewport.get().0.floor())),
        )
        .child(
            view()
                .flex_row()
                .child(view().flex_1().child(scrollbar(false, b.left, move || width(b.row()) as f32 * advance.get(), move || b.viewport.get().1)))
                .child(view().w(px(THICK)).bg(theme::CHROME)),
        )
}

fn draw(b: Binaries, side: Side, advance: f32) -> Painter {
    let height = b.line_height();
    let font = format!("{}px {}", b.font_size(), b.app.shared.font.get());
    let mut p = Painter::new().font(&font).text_baseline(CanvasTextBaseline::Middle);
    if advance <= 0.0 {
        return p;
    }
    let (bytes, per_row) = (b.bytes(side), b.row());
    let (top, left) = (b.top.get(), b.left.get());
    let first = top as usize;
    let last = (first + b.viewport.get().0 as usize + 2).min(b.rows());
    let x = |column: usize| column as f32 * advance - left;
    let y = |row: usize| (row as f32 - top) * height;
    let palette = b.app.shared.palette.get();
    let (current, caret, active) = (b.files.current.get(), b.caret.get(), b.files.active.get() == side);
    let selected = b.selection().unwrap_or(0..0);
    // 底色：连着的一段画成一整条。`hex` 和 `chars` 是两边各自的范围。
    let mark = |mut p: Painter, range: std::ops::Range<usize>, color: Hsla| {
        p = p.fill_color(color);
        for row in range.start.max(first * per_row) / per_row..range.end.min(last * per_row).div_ceil(per_row) {
            let (from, to) = (range.start.max(row * per_row) - row * per_row, range.end.min((row + 1) * per_row) - row * per_row);
            if from < to {
                p = p.fill_rect(x(hex_at(from, per_row)), y(row), (hex_at(to - 1, per_row) + 2 - hex_at(from, per_row)) as f32 * advance, height);
                p = p.fill_rect(x(text_at(per_row) + from), y(row), (to - from) as f32 * advance, height);
            }
        }
        p
    };
    p = b.files.compared.with(|c| {
        let mut p = std::mem::take(&mut p);
        for i in c.comparison.within(first * per_row..last * per_row) {
            let range = c.comparison.ranges[i].clone();
            let swatch = palette[if current == Some(i) { Shade::Selected } else { Shade::Difference }];
            // 这一栏已经结束的部分用空行的颜色。
            let end = bytes.len().clamp(range.start, range.end);
            p = mark(p, range.start..end, rgb(swatch.back).into());
            p = mark(p, end..range.end, rgb(swatch.ghost).into());
        }
        p
    });
    if !selected.is_empty() {
        p = mark(p, selected.start..selected.end.min(bytes.len()), color(theme::MATCH));
    }
    for row in first..last {
        let line = bytes.slice(row * per_row..(row + 1) * per_row);
        let middle = y(row) + height / 2.0;
        p = p.fill_color(color(theme::LINE_NUMBER)).fill_text(&format!("{:08X}", row * per_row), x(0) + 2.0, middle).fill_color(color(theme::TEXT));
        for (i, byte) in line.iter().enumerate() {
            p = p.fill_text(&format!("{byte:02X}"), x(hex_at(i, per_row)), middle);
        }
        let shown = |b: &u8| if (0x20..0x7F).contains(b) { char::from(*b) } else { '.' };
        for (i, byte) in line.iter().enumerate() {
            p = p.fill_text(shown(byte).encode_utf8(&mut [0; 4]), x(text_at(per_row) + i), middle);
        }
    }
    // 书签：两边的字节各画一个框。
    p = b.bookmarks.with(|all| {
        let mut p = std::mem::take(&mut p).stroke_color(color(theme::BOOKMARK)).line_width(1.5);
        let from = all.partition_point(|(at, _)| *at < first * per_row);
        for (at, _) in all[from..].iter().take_while(|(at, _)| *at < last * per_row) {
            let (row, i) = (at / per_row, at % per_row);
            for (column, wide) in [(hex_at(i, per_row), 2.0), (text_at(per_row) + i, 1.0)] {
                p = p.stroke_rect(bounds(point(px(x(column) - 1.0), px(y(row) + 0.5)), size(px(wide * advance + 2.0), px(height - 1.0))));
            }
        }
        p
    });
    // 光标：正在输入的一边画竖线，另一边画框。
    let (row, at) = (caret / per_row, caret % per_row);
    if active && (first..last).contains(&row) {
        let in_text = b.in_text.get();
        let hex = hex_at(at, per_row) + usize::from(b.half.get());
        let (own, other, wide) = if in_text { (text_at(per_row) + at, hex_at(at, per_row), 2.0) } else { (hex, text_at(per_row) + at, 1.0) };
        p = p
            .fill_color(color(theme::TEXT))
            .fill_rect(x(own), y(row), 2.0, height)
            .stroke_color(color(theme::LINE_NUMBER))
            .line_width(1.0)
            .stroke_rect(bounds(point(px(x(other)), px(y(row) + 0.5)), size(px(wide * advance), px(height - 1.0))));
    }
    p
}

fn status(b: Binaries, side: Side) -> SharedString {
    let bytes: crate::files::Held<Bytes> = b.bytes(side);
    let caret = b.caret.get();
    let value = bytes.get(caret).map_or_else(|| tr("末尾").to_owned(), |v| fill!("值 {0} ({v})", v, [format!("{v:02X}")]));
    let chosen = b.selection().map_or_else(String::new, |s| fill!("  选了 {0} 个字节", [s.len()]));
    let mode = if b.inserting.get() { tr("插入") } else { tr("改写") };
    let mark = b.bookmarks.with(|all| all.iter().find(|(at, _)| *at == caret).map_or_else(String::new, |(_, name)| fill!("  书签 {name}", name)));
    SharedString::from(fill!("位置 {0} ({caret})  {value}{chosen}{mark}  {mode}  共 {1} 字节", caret, value, chosen, mark, mode, [format!("{caret:X}"), bytes.len()]))
}

fn context(b: Binaries, side: Side) -> Vec<nsh_core::element::desktop::MenuItem> {
    let to = |s: Side| match s {
        Side::Left => tr("复制到左侧(L)"),
        Side::Middle => tr("复制到中间"),
        Side::Right => tr("复制到右侧(R)"),
    };
    let mut rows: Vec<_> = b.files.sides().iter().filter(|s| **s != side).map(|s| Run(to(*s), CopyBetween(side, *s))).collect();
    rows.extend([
        Line,
        Run("撤销(U)", Undo),
        Run("重作(R)", Redo),
        Line,
        Run("剪切(T)", Cut),
        Run("复制(C)", Copy),
        Run("粘贴(P)", Paste),
        Run("全选(A)", SelectAll),
        Line,
        More("编辑字节(E)", command::rows()),
        More("书签(B)", command::bookmark_rows()),
        Line,
        Run("查找(I)...", Find),
        Run("替换(E)...", Replace),
        Run("转到(G)...", GoTo),
    ]);
    items(rows, b.app)
}
