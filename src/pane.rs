//! 一栏文本：路径栏和编辑器。差异底色用编辑器的装饰画，补的空行用编辑器的块占位。

use std::{ops::Range, time::Duration};

use nmerge_core::{Comparison, Eol, Eols, InlineSpan, Marker, Side, Skip};
use nsh_base::{
    button, editor,
    editor::{EditorBlock, EditorElement, EditorContextMenuEvent, EditorDecoration, EditorEvent, EditorFoldRange, EditorGutterMark, EditorPosition, EditorRange, EditorSearchResult, EditorSelection, EditorStyles},
};

use nsh_core::{access::file_url_path, element::{Style, StyleRefinement, desktop::popup_menu}, prelude::*};

use crate::{
    app::{App, Doc},
    menu,
    path_menu::path_menu,
    ruler::ruler,
    table,
    store::{Compared, Store, side_name},
    ui::theme::{self, Palette, Shade, Swatch},
};
use nmerge_core::lang::fill;

/// 这一栏占的宽度比例，由分隔条决定。
pub fn share(store: Store, side: Side) -> f32 {
    store.shares.with(|s| s[side.index()])
}

/// 各栏排开的方向上有多长。
pub fn length(app: App, bounds: &Bounds<Points>) -> f32 {
    if app.shared.view.with_untracked(|v| v.stacked) { bounds.size.height.0 } else { bounds.size.width.0 }
}

/// 各栏依次排开，中间是分隔条。`length` 见 [`splitter`]。
pub fn columns<E: IntoElement>(store: Store, length: impl Fn() -> f32 + Copy + 'static, one: impl Fn(Side) -> E) -> Vec<AnyElement> {
    let mut all = Vec::new();
    for &side in store.sides() {
        if let Some(left) = store.beside(side, false) {
            all.push(splitter(store.app, store.shares, length, left, side).into_element());
        }
        all.push(one(side).into_element());
    }
    all
}

/// 两栏之间的分隔条，拖动改变这两栏占的比例。`length` 是各栏一共多长，零就不能拖。
pub fn splitter(app: App, shares: Signal<[f32; 3]>, length: impl Fn() -> f32 + 'static, left: Side, right: Side) -> impl IntoElement {
    let view_options = app.shared.view;
    let start = stored((0.0_f32, [0.0_f32; 3]));
    let along = move |e: &ResponderEvent| if view_options.with_untracked(|v| v.stacked) { e.page.y.0 } else { e.page.x.0 };
    view()
        .min_w(px(4.0))
        .min_h(px(4.0))
        .bg(theme::CHROME)
        .cursor(move || view_options.with(|v| match (v.lock_panes, v.stacked) {
            (true, _) => Cursor::Default,
            (_, true) => Cursor::RowResize,
            _ => Cursor::ColResize,
        }))
        .claim_touches(TouchClaim::on_start())
        .on_responder_grant(move |e: &ResponderEvent| {
            start.replace((along(e), shares.get_untracked()));
        })
        .on_responder_move(move |e: &ResponderEvent| {
            let length = length();
            if length > 0.0 && !view_options.with_untracked(|v| v.lock_panes) {
                let (x, mut now) = start.get();
                let (l, r) = (left.index(), right.index());
                let both = now[l] + now[r];
                now[l] = (now[l] + (along(e) - x) / length).clamp(0.1, both - 0.1);
                now[r] = both - now[l];
                shares.set(now);
            }
        })
}

pub fn pane(store: Store, side: Side) -> impl IntoElement {
    let pane = store.pane(side);
    store.keep_folded(side, &pane.editor);
    // 换行符只标在看得见的地方附近，否则几十万行的文件会卡住。标记变一次仍然不便宜，
    // 所以等滚动停下来再标。
    let nearby = signal(0..0);
    effect(move || {
        const MARGIN: f32 = 100.0;
        if !store.view.with(|v| v.eol_marks) && !store.is_table() {
            return;
        }
        let (top, bottom) = store.visible_rows();
        let around = move |margin: f32| {
            let line = |row: f32| store.compared.with(|c| c.comparison.line_at(side, row.max(0.0) as u32));
            line(top - margin)..line(bottom + margin) + 1
        };
        let (seen, wanted) = (around(0.0), around(MARGIN));
        let had: Range<u32> = nearby.get_untracked();
        if had.start <= seen.start && seen.end <= had.end {
            return;
        }
        // 再滚动时这个 effect 重来，没到时间的就取消了。
        set_timeout(Duration::from_millis(80), move || nearby.set(wanted));
    });
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .on_file_drop(move |e: &FileDropEvent| {
            store.dropped(side, e.uris.iter().filter_map(|u| file_url_path(u)).collect());
        })
        .child(header(store, side))
        .child(when(move || store.is_table(), move || table::header(store, side)))
        .child(when(move || store.view.with(|v| v.ruler) && !store.is_table(), move || ruler(store, side)))
        .child(
            editing(store, side, nearby)
                .component_ref(&pane.editor)
                .accessibility_label(move || Some(SharedString::from(side_name(side))))
                .on_change(move |text: &SharedString| store.edited(side, text.clone()))
                .on_focus(move || {
                    if let Some(session) = store.session_now() {
                        session.focused.set(false);
                    }
                    pane.below.set(false);
                    store.active.set(side);
                })
                .on_selection_change(move |all: &Vec<EditorSelection>| {
                    if let Some(s) = all.last().filter(|_| !pane.below.get_untracked()) {
                        pane.caret.set((s.head.line, s.head.column));
                        pane.selection.set(*s);
                    }
                })
                .on_search_change(move |r: &EditorSearchResult| {
                    if store.active.get_untracked() == side {
                        store.find.result.set(r.clone());
                    }
                })
                // 只有活动窗格需要查找，匹配数也以它为准。
                .search(move || if store.active.get() == side { store.find.search() } else { None })
                .on_scroll(move |e: &EditorEvent| {
                    if let EditorEvent::Scroll(offset, _, size) = e {
                        store.scrolled(side, *offset, size.height);
                    }
                }),
        )
}

/// 上下两排共用的编辑器：内容、外观和差异的标记。`nearby` 是要标换行符的行。
pub fn editing(store: Store, side: Side, nearby: Signal<Range<u32>>) -> EditorElement {
    let pane = store.pane(side);
    // 标记随文本走，与差异无关，单独算。
    let markers = store.app.shared.markers;
    let marked = computed(move || {
        let text = pane.text.get();
        markers.with(|m| if m.enabled { m.list.iter().flat_map(|m| marks(m, &text)).collect() } else { Vec::new() })
    });
    editor()
        .value(move || Some(pane.text.get()))
        .on_context_menu(move |_: &EditorContextMenuEvent| {
            store.active.set(side);
            let _ = popup_menu(menu::context(store, side));
        })
        .language(move || pane.language.get().map(SharedString::from).or_else(|| pane.document.with(|d| {
            d.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned().into())
        })))
        .highlighting(move || store.view.with(|v| v.highlight))
        // 表格里的制表符是分隔符，只占一个字。
        .tab_size(move || Some(if store.is_table() { 1 } else { store.view.with(|v| v.tab_size) }))
        .hard_tabs(move || Some(!store.view.with(|v| v.tab_spaces)))
        .gutter_decorations_width(move || {
            // 有书签时即使没开边距也要看得见。
            let shown = store.view.with(|v| v.margins) || pane.bookmarks.with(|b| !b.is_empty()) || store.sync.with(|s| !s.is_empty());
            px(if shown { 14.0 } else { 0.0 })
        })
        .read_only(move || pane.read_only.get())
        .line_numbers(move || store.view.with(|v| v.line_numbers))
        .show_whitespaces(move || store.view.with(|v| v.whitespace))
        .font_family(move || store.font.get())
        .font_size(move || px(store.view.with(|v| v.font_size())))
        .line_height(move || px(store.view.with(|v| v.line_height())))
        // 与 WinMerge 一致：只管文本，不自动补括号。折叠只用来藏起差异之外的行，
        // 用户自己不能折叠。
        .folding(move || store.view.with(|v| v.context.is_some() || v.invert) || store.filter.with(|f| !f.is_empty()))
        .fold_ranges(Some(Vec::new()))
        .on_fold_change(move |folds: &Vec<EditorFoldRange>| store.folds_changed(side, folds))
        .soft_wrap(move || store.view.with(|v| v.wrap) && !store.is_table())
        .auto_close(false)
        .indent_guides(false)
        .active_line(false)
        .scroll_beyond_last_line(false)
        .cursor_surrounding_lines(0)
        .decorations(move || {
            let look = Look { current: store.current.get(), hide_ignored: store.view.with(|v| v.hide_ignored), palette: store.palette.get() };
            let eols = store.view.with(|v| v.eol_marks).then(|| {
                store.compared.with(|c| store.skips.with(|s| eol_marks(c, side, nearby.get(), s)))
            });
            let mut fixed = eols.unwrap_or_default();
            fixed.extend(table::padding(store, side, nearby.get()));
            let mut all = store.compared.with(|c| decorations(&c.comparison, side, &look, fixed));
            all.extend(marked.get());
            all.extend(pane.bookmarks.with(|b| b.iter().map(|line| bookmark(*line)).collect::<Vec<_>>()));
            all.extend(store.sync.with(|s| s.iter().map(|p| sync_point(p[side.index()])).collect::<Vec<_>>()));
            // 差异行的底色盖住了编辑器自己的匹配高亮，正在看的匹配要另外标出来。
            if store.active.get() == side && store.find.result.with(|r| r.current.is_some()) {
                let s = pane.selection.get();
                let (from, to) = ((s.anchor.line, s.anchor.column), (s.head.line, s.head.column));
                let mut d = EditorDecoration::default();
                d.range = range(from.min(to), from.max(to));
                d.style = Some(background(theme::MATCH));
                all.push(d);
            }
            all
        })
        .blocks(move || {
            let height = store.view.with(|v| v.line_height());
            store.compared.with(|c| store.skips.with(|s| blocks(&c.comparison, side, height, s)))
        })
        .render_block(move |block: &EditorBlock| ghost(store, side, block))
        .styles(move || styles(store.view.with(|v| v.wrap)))
        .flex_1()
        .bg(theme::EDITOR)
}

fn styles(wrap: bool) -> EditorStyles {
    let style = |f: fn(StyleRefinement) -> StyleRefinement| Some(Style::from(f(StyleRefinement::default())).into());
    let mut styles = EditorStyles::default();
    styles.gutter = style(|s| s.bg(theme::MARGIN));
    // 自动换行时，行末的空格会让一行比算好的宽度略宽，界面库就把最后一个词裁掉了；
    // 给每行右边多留一点放空格的地方。
    if wrap {
        styles.line = style(|s| s.right(px(-24.0)));
    }
    styles.line_number = style(|s| s.text_color(theme::LINE_NUMBER));
    styles.active_line_number = style(|s| s.text_color(theme::LINE_NUMBER));
    styles
}

/// 路径栏：当前窗格用标题栏的蓝色，改过的文件名前有星号。
fn header(store: Store, side: Side) -> impl IntoElement {
    let pane = store.pane(side);
    path_bar(
        side,
        move || pane.title(),
        move || pane.modified.get(),
        move || store.active.get() == side,
        move || store.open(Some(side)),
        move || path_menu(store.app, side, |doc| matches!(doc, Doc::Text(s) if s.active == store.active)),
    )
}

pub fn path_bar(
    side: Side,
    title: impl Fn() -> String + Copy + 'static,
    modified: impl Fn() -> bool + 'static,
    active: impl Fn() -> bool + 'static,
    on_press: impl Fn() + 'static,
    on_menu: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .accessibility_label(move || Some(SharedString::from(fill!("{0}文件：{1}", [side_name(side), title()]))))
        .on_press(on_press)
        .on_context_menu(move |_: &ContextMenuEvent| on_menu())
        .h(px(20.0))
        .px_1()
        .justify_center()
        .bg(move || if active() { theme::ACTIVE_HEADER } else { theme::INACTIVE_HEADER })
        .child(
            text(move || format!("{}{}", if modified() { "* " } else { "" }, title()))
                .text_size(theme::UI_TEXT)
                .number_of_lines(1)
                .text_color(theme::TEXT),
        )
}

fn range(start: (u32, u32), end: (u32, u32)) -> EditorRange {
    EditorRange::new(EditorPosition::new(start.0, start.1), EditorPosition::new(end.0, end.1))
}

pub fn background(color: impl Into<AdaptiveColor>) -> Style {
    StyleRefinement::default().bg(color.into()).into()
}

/// 透明的行底色，见 [`decorations`]。
pub fn blank() -> EditorDecoration {
    let mut d = EditorDecoration::default();
    d.line_style = Some(StyleRefinement::default().bg(rgba(0)).into());
    d
}

/// 画差异要知道的状态。
pub struct Look {
    pub current: Option<usize>,
    pub hide_ignored: bool,
    pub palette: Palette,
}

/// 差异行的底色，每处差异一个装饰；行内不同的字再各加一个。`eols` 是行尾的换行符标记。
///
/// NSH 0.11.0 的编辑器有两处要绕开：
/// - 一行只在它的装饰“序号”变化时重画，同一个装饰换颜色不会重画。所以当前差异和
///   被忽略的差异不改原来的装饰，而是在末尾再叠一个；改了配色就换掉最前面垫的
///   个数，让全部序号都变。
/// - 一行建立时如果还没有任何带 `line_style` 的装饰，以后也不会有底色。所以第一个
///   装饰总是一个透明的。
pub fn decorations(comparison: &Comparison, side: Side, look: &Look, eols: Vec<EditorDecoration>) -> Vec<EditorDecoration> {
    let lines = |r: Range<u32>| range((r.start, 0), if r.len() == 1 { (r.start, 0) } else { (r.end - 1, 1) });
    let line = |r: Range<u32>, swatch: Swatch| {
        let mut d = EditorDecoration::default();
        if let Some(color) = swatch.text {
            // 文字颜色要盖到最后一行的末尾。
            d.range = range((r.start, 0), (r.end - 1, u32::MAX));
            d.style = Some(StyleRefinement::default().text_color(rgb(color)).into());
        } else {
            d.range = lines(r);
        }
        d.line_style = Some(background(rgb(swatch.back)));
        d
    };
    let word = |span: &InlineSpan, swatch: Swatch| {
        let mut d = EditorDecoration::default();
        d.range = range((span.line, span.columns.start), (span.line, span.columns.end));
        let style = StyleRefinement::default().bg(rgb(swatch.back));
        d.style = Some(match swatch.text {
            Some(color) => style.text_color(rgb(color)).into(),
            None => style.into(),
        });
        d
    };
    let (palette, current) = (&look.palette, look.current);
    let hunks = || comparison.hunks.iter().enumerate().filter(|(_, h)| !h.range(side).is_empty() && !(h.ignored && look.hide_ignored));
    let words = comparison.inline(side);
    // 移动的块盖在差异的底色上。
    let moved = |shade: Shade, chosen: &dyn Fn(&Range<u32>) -> bool| -> Vec<EditorDecoration> {
        comparison.moves.iter().map(|m| m.range(side)).filter(|r| !r.is_empty() && chosen(r)).map(|r| line(r, palette[shade])).collect()
    };
    let chosen = current.and_then(|i| comparison.hunks.get(i)).filter(|h| !h.ignored);
    let selected = chosen.map(|h| h.range(side));
    let in_selected = |r: &Range<u32>| selected.as_ref().is_some_and(|s| s.start < r.end && r.start < s.end);

    let mut all = vec![blank(); 1 + (palette.version % 4) as usize];
    all.extend(eols);
    all.extend(hunks().map(|(_, h)| line(h.range(side), if h.ignored { palette[Shade::Difference] } else { palette.line(h, side, false) })));
    all.extend(moved(Shade::Moved, &|_| true));
    all.extend(words.iter().map(|s| word(s, palette[Shade::Word])));
    all.extend(hunks().filter(|(_, h)| h.ignored).map(|(_, h)| line(h.range(side), palette[Shade::Ignored])));
    all.extend(chosen.filter(|h| !h.range(side).is_empty()).map(|h| line(h.range(side), palette.line(h, side, true))));
    all.extend(moved(Shade::SelectedMoved, &in_selected));
    all.extend(words.iter().filter(|s| current == Some(s.hunk)).map(|s| word(s, palette[Shade::SelectedWord])));
    all
}

fn bookmark(line: u32) -> EditorDecoration {
    let mut mark = EditorGutterMark::default();
    mark.style = Some(StyleRefinement::default().bg(theme::BOOKMARK).w(px(8.0)).h(px(8.0)).rounded(px(2.0)).into());
    let mut d = EditorDecoration::default();
    d.range = range((line, 0), (line, 0));
    d.gutter = Some(mark);
    d
}

/// 同步点：这一行左边一道竖条。
fn sync_point(line: u32) -> EditorDecoration {
    let mut mark = EditorGutterMark::default();
    mark.style = Some(StyleRefinement::default().bg(theme::SYNC).w(px(5.0)).into());
    let mut d = EditorDecoration::default();
    d.range = range((line, 0), (line, 0));
    d.gutter = Some(mark);
    d
}

/// 一种标记最多标这么多处。
const MARKS: usize = 10_000;

fn marks(marker: &Marker, text: &str) -> Vec<EditorDecoration> {
    let mark = |(line, columns): (u32, Range<u32>)| {
        let mut d = EditorDecoration::default();
        d.range = range((line, columns.start), (line, columns.end));
        // 标记的底色是浅的，深色外观下文字也要用黑色。
        d.style = Some(StyleRefinement::default().bg(rgb(marker.color)).text_color(rgb(0)).into());
        d
    };
    marker.find(text, MARKS).into_iter().map(mark).collect()
}

/// 同时最多标这么多行的换行符。
const EOL_MARKS: usize = 512;

/// `lines` 里的每行末尾标出是哪种换行符。最后一行没有换行，不标；藏起来的行也不标。
///
/// 标记变一个，编辑器就要把所有行挪一遍，换了序号也算变。所以总是返回同样多个，
/// 一行的标记总在固定的序号上，滚动时只有新露出来的行才变。
fn eol_marks(compared: &Compared, side: Side, lines: Range<u32>, skips: &[Skip]) -> Vec<EditorDecoration> {
    let text = &compared.source.texts[side.index()];
    let eols: Eols = compared.source.eols()[side.index()].clone();
    let style = || StyleRefinement::default().text_size(px(9.0)).text_color(theme::EOL_MARK);
    let mark = |i: u32, line: &str| {
        let mut d = EditorDecoration::default();
        let end = line.encode_utf16().count() as u32;
        d.range = range((i, end), (i, end));
        d.label = Some(SharedString::from(match eols.of_line(i as usize) {
            Eol::CrLf => "CR LF",
            Eol::Lf => "LF",
            Eol::Cr => "CR",
        }));
        d.label_style = Some(style().into());
        d
    };
    let mut all = vec![EditorDecoration::default(); EOL_MARKS];
    for (slot, i, line) in shown_lines(text, side, lines, skips, EOL_MARKS) {
        if let Some(line) = line.strip_suffix('\n') {
            all[slot] = mark(i, line);
        }
    }
    all
}

/// `lines` 里没有藏起来的行，最多 `most` 行：序号（同一行总是同一个，不超过 `most`）、
/// 行号、连着换行的文字。
pub fn shown_lines<'a>(
    text: &'a str,
    side: Side,
    lines: Range<u32>,
    skips: &[Skip],
    most: usize,
) -> impl Iterator<Item = (usize, u32, &'a str)> {
    let mut skips = skips.iter().map(move |s| s.range(side)).peekable();
    let mut hidden = 0;
    let all = (0..lines.end).zip(text.split_inclusive('\n'));
    let seen = all.filter_map(move |(i, line)| {
        while skips.next_if(|s| s.end <= i).is_some() {}
        if skips.peek().is_some_and(|s| s.contains(&i)) {
            hidden += 1;
            return None;
        }
        (i >= lines.start).then_some((((i - hidden) as usize) % most, i, line))
    });
    seen.take(most)
}

/// 为对齐而补的空行，藏起来的不补。
fn blocks(comparison: &Comparison, side: Side, line_height: f32, skips: &[Skip]) -> Vec<EditorBlock> {
    let count = comparison.line_counts[side.index()];
    let ghosts = comparison.ghosts(side).into_iter().filter_map(|g| {
        // 空行在这处差异的末尾。
        let end = comparison.hunks[g.hunk].row + comparison.hunks[g.hunk].rows();
        let first = skips.partition_point(|s| s.rows.end <= end - g.rows);
        let covering = || skips[first..].iter().take_while(|s| s.rows.start < end);
        let hidden: u32 = covering().map(|s| s.rows.end.min(end) - s.rows.start.max(end - g.rows)).sum();
        let (id, height) = (g.hunk.to_string(), px((g.rows - hidden) as f32 * line_height));
        // 挨着的那一行也藏起来了，就挂到后面第一个露出来的行上。
        let before = skips[first..].iter().map(|s| s.range(side)).fold(g.before_line, |line, s| if s.contains(&line) { s.end } else { line });
        (g.rows > hidden).then(|| if before < count {
            EditorBlock::above(id, before, height)
        } else {
            let last = skips.iter().rev().map(|s| s.range(side)).fold(count, |end, s| if s.end == end && !s.is_empty() { s.start } else { end });
            EditorBlock::below(id, last.saturating_sub(1), height)
        })
    });
    ghosts.collect()
}

fn ghost(store: Store, side: Side, block: &EditorBlock) -> impl IntoElement + use<> {
    let hunk: Option<usize> = block.id.parse().ok();
    let height = block.height.0;
    let width = signal(0.0);
    let back = move || {
        store.compared.with(|c| {
            let h = hunk.and_then(|i| c.comparison.hunks.get(i))?;
            let hidden = h.ignored && store.view.with(|v| v.hide_ignored);
            (!hidden).then(|| store.palette.get().line(h, side, store.current.get() == hunk).ghost)
        })
    };
    view()
        .flex_1()
        .overflow_hidden()
        .on_layout(move |b: &Bounds<Points>| width.set(b.size.width.0))
        .bg(move || back().map_or(theme::EDITOR, |c| rgb(c).into()))
        .child(when(
            move || store.palette.with(|p| p.hatch) && back().is_some(),
            move || canvas(move || hatch(width.get(), height)).flex_1(),
        ))
}

/// 从左下到右上的斜线。
fn hatch(width: f32, height: f32) -> Painter {
    const GAP: f32 = 8.0;
    let mut p = Painter::new().stroke_color(rgba(0x8080_8080)).line_width(1.0);
    for i in 1..=((width + height) / GAP) as u32 {
        let x = i as f32 * GAP;
        p = p.begin_path().move_to(x - height, height).line_to(x, 0.0).stroke();
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_lines_take_no_slots() {
        let skip = |r: Range<u32>| Skip { left: r.clone(), right: r.clone(), middle: 0..0, rows: r };
        let skips = [skip(1..3), skip(5..6)];
        let shown = |lines| shown_lines("a\nb\nc\nd\ne\nf\ng", Side::Left, lines, &skips, 3).collect::<Vec<_>>();
        assert_eq!(shown(0..7), [(0, 0, "a\n"), (1, 3, "d\n"), (2, 4, "e\n")]);
        assert_eq!(shown(4..7), [(2, 4, "e\n"), (0, 6, "g")]);
    }
}
