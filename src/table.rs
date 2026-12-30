//! 表格比较：仍然是文本窗格，单元格之间垫上空白，让各列对齐；上方有列标题。

use std::{ops::Range, rc::Rc, time::Duration};

use nmerge_core::{Cell, Columns, Filter, Side, Table, lines_of};
use nsh_base::editor::{EditorDecoration, EditorPosition, EditorRange};
use nsh_core::{element::{StyleRefinement, desktop::popup_menu}, prelude::*};

use crate::{
    app::Shot,
    dialogs, menu,
    pane::shown_lines,
    store::Store,
    ui::{form::words, theme},
};
use nmerge_core::lang::tr;

/// 选项里“表格”一页的设置。
#[derive(Clone, PartialEq, Debug)]
pub struct TableSettings {
    pub csv: String,
    pub csv_delimiter: char,
    pub tsv: String,
    pub other: String,
    pub other_delimiter: char,
    pub quote: Option<char>,
    pub newlines: bool,
}

impl Default for TableSettings {
    fn default() -> TableSettings {
        TableSettings {
            csv: "*.csv".to_owned(),
            csv_delimiter: ',',
            tsv: "*.tsv".to_owned(),
            other: String::new(),
            other_delimiter: ';',
            quote: Some('"'),
            newlines: true,
        }
    }
}

impl TableSettings {
    pub fn with(&self, delimiter: char) -> Table {
        Table { delimiter, quote: self.quote, newlines: self.newlines }
    }

    /// 这个文件名该按哪种表格打开。
    pub fn of(&self, name: &str) -> Option<Table> {
        let kinds = [(&self.csv, self.csv_delimiter), (&self.tsv, '\t'), (&self.other, self.other_delimiter)];
        let hit = |masks: &str| !masks.trim().is_empty() && Filter::new(masks).takes_file(name);
        kinds.into_iter().find(|(masks, _)| hit(masks)).map(|(_, delimiter)| self.with(delimiter))
    }

    pub fn describe(&self) -> Vec<(&'static str, String)> {
        vec![
            ("table_csv", self.csv.clone()),
            ("table_csv_delimiter", code(Some(self.csv_delimiter))),
            ("table_tsv", self.tsv.clone()),
            ("table_other", self.other.clone()),
            ("table_other_delimiter", code(Some(self.other_delimiter))),
            ("table_quote", code(self.quote)),
            ("table_newlines", self.newlines.to_string()),
        ]
    }

    pub fn restore(&mut self, name: &str, value: &str) {
        let character = value.parse().ok().and_then(char::from_u32);
        match name {
            "table_csv" => self.csv = value.to_owned(),
            "table_csv_delimiter" => self.csv_delimiter = character.unwrap_or(','),
            "table_tsv" => self.tsv = value.to_owned(),
            "table_other" => self.other = value.to_owned(),
            "table_other_delimiter" => self.other_delimiter = character.unwrap_or(';'),
            "table_quote" => self.quote = character,
            "table_newlines" => self.newlines = value == "true",
            _ => {}
        }
    }
}

/// 字符存成编号，免得制表符和空格读回来时丢掉。
fn code(c: Option<char>) -> String {
    c.map_or(String::new(), |c| u32::from(c).to_string())
}

/// 一次表格比较的样子。
#[derive(Clone, PartialEq)]
pub struct Grid {
    pub columns: Columns,
    /// 第一行是标题，写在列标题里。
    pub headers: bool,
    /// 拖宽过的列：最少这么宽。
    pub wider: Vec<f32>,
}

impl Grid {
    pub fn new(table: Table) -> Grid {
        Grid { columns: Columns { table, ignored: Default::default(), unaligned: Default::default() }, headers: false, wider: Vec::new() }
    }
}

/// 一个字占多宽：半角是 `narrow`，中日韩文字和表情是 `wide`。
#[derive(Clone, Copy, PartialEq, Default)]
pub struct Advance {
    narrow: f32,
    wide: f32,
}

impl Advance {
    fn of(&self, text: &str) -> f32 {
        let wide = |c: char| matches!(c as u32, 0x1100..=0x115F | 0x2E80..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFE30..=0xFE6F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6 | 0x1F300..=0x1FAFF | 0x20000..=0x3FFFD);
        text.chars().map(|c| if wide(c) { self.wide } else { self.narrow }).sum()
    }
}

/// 单元格右边至少留这么宽，列标题最少这么多个字。
const GAP: f32 = 6.0;
const LEAST: f32 = 3.0;

/// 表格排好以后的数据，随文本变。
#[derive(Clone, Copy)]
pub struct Layout {
    /// 各栏每行的单元格，按 [`Side::index`] 排。
    cells: Memo<Shot<[Vec<Vec<Cell>>; 3]>>,
    /// 各列的宽度，几栏共用。
    widths: Memo<Shot<Vec<f32>>>,
    pub advance: Signal<Advance>,
}

impl Layout {
    pub fn new(grid: Signal<Option<Grid>>, texts: [Signal<SharedString>; 3]) -> Layout {
        let advance = signal(Advance::default());
        let cells = computed(move || {
            let grid = grid.get();
            Shot(Rc::new(texts.map(|text| match &grid {
                Some(g) => text.with(|t| g.columns.table.cells(&lines_of(t))),
                None => Vec::new(),
            })))
        });
        let widths = computed(move || {
            let (grid, advance, cells) = (grid.get(), advance.get(), cells.get());
            let wider = grid.map(|g| g.wider).unwrap_or_default();
            let mut widths: Vec<f32> = Vec::new();
            for (text, cells) in texts.iter().zip(cells.iter()) {
                text.with(|text| {
                    for (line, cells) in lines_of(text).into_iter().zip(cells) {
                        for cell in cells {
                            let at = cell.column as usize;
                            if widths.len() <= at {
                                widths.resize(at + 1, advance.narrow * LEAST);
                            }
                            widths[at] = widths[at].max(advance.of(part(line, &cell.range)));
                        }
                    }
                });
            }
            for (at, width) in widths.iter_mut().enumerate() {
                *width = (*width + GAP).ceil().max(wider.get(at).copied().unwrap_or(0.0));
            }
            Shot(Rc::new(widths))
        });
        Layout { cells, widths, advance }
    }
}

impl Store {
    /// 表格里一格的文字，不带引号；没有这一格时是 `None`。
    pub fn cell_text(&self, side: Side, text: &str, line: u32, column: u32) -> Option<String> {
        let quote = self.grid.with(|g| g.as_ref().map(|g| g.columns.table.quote))?;
        let cells = self.layout.cells.get();
        let cell = cells[side.index()].get(line as usize)?.iter().find(|c| c.column == column)?;
        let text = part(text, &cell.range).trim();
        Some(quote.map_or(text, |q| text.trim_matches(q)).to_owned())
    }
}

/// `line` 里这几个 UTF-16 列的文字。
fn part<'a>(line: &'a str, columns: &Range<u32>) -> &'a str {
    if line.is_ascii() {
        return &line[columns.start as usize..columns.end as usize];
    }
    let (mut at, mut from, mut to) = (0, line.len(), line.len());
    for (i, c) in line.char_indices() {
        if at == columns.start {
            from = from.min(i);
        }
        if at >= columns.end {
            to = i;
            break;
        }
        at += c.len_utf16() as u32;
    }
    &line[from.min(to)..to]
}

/// 同时最多给这么多行垫空白。
const ROWS: usize = 256;

/// `lines` 这些行里，每个单元格后面垫到列宽，分隔符藏起来。
///
/// 与换行符的标记一样，总是返回同样多个，一格总在固定的序号上，滚动时只动新露出来的行。
pub fn padding(store: Store, side: Side, lines: Range<u32>) -> Vec<EditorDecoration> {
    let Some(grid) = store.grid.get() else { return Vec::new() };
    let layout = store.layout;
    let (cells, widths, advance) = (layout.cells.get(), layout.widths.get(), layout.advance.get());
    if advance.narrow < 1.0 {
        return Vec::new();
    }
    let skips = store.skips.get();
    let ignored = &grid.columns.ignored[side.index()];
    // 每列两个（空白、分隔符），再加接着上一行的格子前面的空白。
    let slots = widths.len() * 3 + 1;
    let mut all = vec![EditorDecoration::default(); slots * ROWS];
    let blank = |line: u32, column: u32, width: f32, edge: bool| {
        let mut d = EditorDecoration::default();
        d.range = range(line, column, column);
        d.label = Some("".into());
        let style = StyleRefinement::default().w(px(width.max(0.0))).h(px(store.view.with(|v| v.line_height())));
        d.label_style = Some(if edge { style.border_r_1().border_color(theme::GRID) } else { style }.into());
        d
    };
    store.pane(side).text.with(|text| {
        for (slot, line_at, line) in shown_lines(text, side, lines, &skips, ROWS) {
            let Some(cells) = cells[side.index()].get(line_at as usize) else { break };
            let line = line.strip_suffix('\n').unwrap_or(line);
            let first = slot * slots;
            if let Some(cell) = cells.first().filter(|c| c.column > 0) {
                let before = widths[..cell.column as usize].iter().map(|w| w + advance.narrow).sum();
                all[first] = blank(line_at, 0, before, false);
            }
            for (n, cell) in cells.iter().enumerate() {
                let at = first + 1 + cell.column as usize * 3;
                if ignored.contains(&cell.column) && !cell.range.is_empty() {
                    let mut d = EditorDecoration::default();
                    d.range = range(line_at, cell.range.start, cell.range.end);
                    d.style = Some(StyleRefinement::default().text_color(theme::IGNORED_COLUMN).into());
                    all[at + 2] = d;
                }
                // 最后一格后面没有分隔符，不用垫。
                if n + 1 == cells.len() {
                    continue;
                }
                let end = cell.range.end;
                let width = widths[cell.column as usize] - advance.of(part(line, &cell.range));
                all[at] = blank(line_at, end, width, true);
                let mut d = EditorDecoration::default();
                d.range = range(line_at, end, end + grid.columns.table.delimiter.len_utf16() as u32);
                d.style = Some(StyleRefinement::default().text_color(rgba(0)).into());
                all[at + 1] = d;
            }
        }
    });
    all
}

fn range(line: u32, from: u32, to: u32) -> EditorRange {
    EditorRange::new(EditorPosition::new(line, from), EditorPosition::new(line, to))
}

/// 第几列的名字：A、B……Z、AA。
pub fn letters(mut column: u32) -> String {
    let mut out = String::new();
    loop {
        out.insert(0, char::from(b'A' + (column % 26) as u8));
        if column < 26 {
            return out;
        }
        column = column / 26 - 1;
    }
}

/// 量一个字的宽度用几个字；太多的话中文会折行，量不准。
const SAMPLE: usize = 16;

/// 一栏上方的列标题：右键是列的菜单，拖右边缘改宽度。
pub fn header(store: Store, side: Side) -> impl IntoElement {
    let layout = store.layout;
    let start = signal(0.0_f32);
    effect(move || {
        store.view.with(|_| {});
        layout.widths.with(|_| {});
        store.compared.with(|_| {});
        store.pane(side).scroll_x.get();
        // 等编辑器排好再量第 0 列在哪里。
        set_timeout(Duration::from_millis(16), move || {
            let Some(api) = store.pane(side).api() else { return };
            // 接着上一行的格子前面垫了空白，要找一行从第一列开始的。
            let visible = api.visible_range();
            let cells = layout.cells.get_untracked();
            let line = (visible.start.line..=visible.end.line)
                .find(|l| cells[side.index()].get(*l as usize).is_some_and(|c| c.first().is_some_and(|c| c.column == 0)));
            let Some(line) = line else { return };
            if let Some(place) = api.range_bounds(range(line, 0, 0)).first() {
                start.set(place.bounds.origin.x.0);
            }
        });
    });
    let sample = move |character: &'static str, set: fn(&mut Advance, f32)| {
        text(character.repeat(SAMPLE))
            .absolute()
            .opacity(0.0)
            .number_of_lines(1)
            .font_family(move || store.font.get())
            .text_size(move || px(store.view.with(|v| v.font_size())))
            .on_layout(move |b: &Bounds<Points>| {
                // 只在真的变了时才动，免得量一次排一次没完。
                let width = b.size.width.0 / SAMPLE as f32;
                let mut advance = layout.advance.get_untracked();
                set(&mut advance, width);
                if advance != layout.advance.get_untracked() {
                    layout.advance.set(advance);
                }
            })
    };
    let count = computed(move || layout.widths.with(|w| w.len()));
    view()
        .h(px(20.0))
        .overflow_hidden()
        .bg(theme::MARGIN)
        .label(move || tr("列标题"))
        .child(sample("0", |a, w| a.narrow = w))
        .child(sample("中", |a, w| a.wide = w))
        .child(
            view()
                .absolute()
                .top_0()
                .bottom_0()
                .left(move || px(start.get()))
                .flex_row()
                .child(each(move || (0..count.get()).collect::<Vec<_>>(), |i| *i, move |i, _| {
                    title(store, side, i.get_untracked())
                })),
        )
}

fn title(store: Store, side: Side, column: usize) -> impl IntoElement {
    let layout = store.layout;
    let width = move || layout.widths.with(|w| w.get(column).copied().unwrap_or(0.0));
    let ignored = move || {
        store.grid.with(|g| g.as_ref().is_some_and(|g| g.columns.ignored[side.index()].contains(&(column as u32))))
    };
    let name = move || {
        let first = || {
            let cells = layout.cells.get();
            let cell = cells[side.index()].first()?.iter().find(|c| c.column as usize == column)?.clone();
            let quote = store.grid.with(|g| g.as_ref().and_then(|g| g.columns.table.quote));
            store.pane(side).text.with(|t| {
                let text = part(t.split('\n').next()?, &cell.range).trim();
                Some(quote.map_or(text, |q| text.trim_matches(q)).to_owned())
            })
        };
        let headers = store.grid.with(|g| g.as_ref().is_some_and(|g| g.headers));
        SharedString::from(headers.then(first).flatten().unwrap_or_else(|| letters(column as u32)))
    };
    let from = stored((0.0_f32, 0.0_f32));
    view()
        // 分隔符藏起来了，仍占一个字的位置。
        .w(move || px(width() + layout.advance.get().narrow))
        .justify_center()
        .px(px(2.0))
        .border_r_1()
        .border_color(theme::GRID)
        .on_context_menu(move |_: &ContextMenuEvent| {
            store.active.set(side);
            let _ = popup_menu(menu::column_context(store, side, column as u32));
        })
        .child(words(name).number_of_lines(1).text_color(move || if ignored() { theme::IGNORED_COLUMN } else { theme::TEXT }))
        .child(
            view()
                .absolute()
                .right_0()
                .top_0()
                .bottom_0()
                .w(px(5.0))
                .cursor(Cursor::ColResize)
                .claim_touches(TouchClaim::on_start())
                .on_responder_grant(move |e: &ResponderEvent| {
                    from.replace((e.page.x.0, untracked(width)));
                })
                .on_responder_move(move |e: &ResponderEvent| {
                    let (x, old) = from.get();
                    let wide = (old + e.page.x.0 - x).max(0.0);
                    store.change_grid(|g| {
                        if g.wider.len() <= column {
                            g.wider.resize(column + 1, 0.0);
                        }
                        g.wider[column] = wide;
                    });
                }),
        )
}

impl Store {
    pub fn is_table(&self) -> bool {
        self.grid.with(|g| g.is_some())
    }

    fn change_grid(&self, change: impl FnOnce(&mut Grid)) {
        self.grid.update(|g| {
            if let Some(g) = g {
                change(g);
            }
        });
    }

    /// 刚打开的文件按名字决定是不是表格；用户自己选过就不再变。分隔符没变时，列的设置不动。
    pub(crate) fn guess_table(&self) {
        if self.kind_chosen.get() {
            return;
        }
        let settings = self.app.shared.table.get_untracked();
        // Excel 文件解出来，每行的单元格用制表符隔开。
        let sheet = |s: &Side| self.pane(*s).document.with_untracked(|d| {
            let extension = d.path.as_ref().and_then(|p| p.extension()).map(|e| e.to_string_lossy().to_lowercase());
            d.unpacked && extension.is_some_and(|e| matches!(e.as_str(), "xlsx" | "xlsm" | "xltx"))
        });
        if self.sides().iter().any(sheet) && !self.app.shared.plugins.with_untracked(|s| s.same_window) {
            return self.grid.set(Some(Grid::new(Table { delimiter: '\t', quote: None, newlines: false })));
        }
        let table = self.sides().iter().find_map(|s| settings.of(&untracked(|| self.pane(*s).name())));
        if self.grid.with_untracked(|g| g.as_ref().map(|g| g.columns.table)) != table {
            self.grid.set(table.map(Grid::new));
        }
    }

    /// 用户选了按表格（或按普通文本）比较。
    pub fn show_as(&self, table: Option<Table>) {
        self.kind_chosen.replace(true);
        self.grid.set(table.map(Grid::new));
    }

    /// 换成表格，不问；没有指定分隔符时按文件名，再不行就是逗号。
    pub fn show_as_delimited(&self, delimiter: Option<char>) {
        let table = self.app.shared.table.with_untracked(|t| {
            let known = self.sides().iter().find_map(|s| t.of(&untracked(|| self.pane(*s).name())));
            let mut table = known.unwrap_or(Table { delimiter: ',', quote: t.quote, newlines: t.newlines });
            table.delimiter = delimiter.unwrap_or(table.delimiter);
            table
        });
        self.show_as(Some(table));
    }

    /// 换成表格；文件名看不出分隔符时先问。
    pub fn show_as_table(&self) {
        let shared = self.app.shared;
        let known = self.sides().iter().find_map(|s| {
            let name = untracked(|| self.pane(*s).name());
            shared.table.with_untracked(|t| t.of(&name))
        });
        let this = *self;
        match known {
            Some(table) => self.show_as(Some(table)),
            None => dialogs::table(shared, move |table| this.show_as(Some(table))),
        }
    }

    pub fn toggle_headers(&self) {
        self.change_grid(|g| g.headers = !g.headers);
    }

    pub fn fit_columns(&self) {
        self.change_grid(|g| g.wider.clear());
    }

    /// 比较时不看这一列；`only` 时只在这一栏不看。再选一次恢复。
    pub fn ignore_column(&self, side: Side, column: u32, only: bool) {
        self.leave_out(side, column, only, |c| &mut c.ignored);
    }

    /// 找对应的行时不看这一列，用法同 [`Self::ignore_column`]。
    pub fn unalign_column(&self, side: Side, column: u32, only: bool) {
        self.leave_out(side, column, only, |c| &mut c.unaligned);
    }

    pub fn align_all_columns(&self) {
        self.change_grid(|g| g.columns.unaligned = Default::default());
    }

    fn leave_out(&self, side: Side, column: u32, only: bool, of: impl Fn(&mut Columns) -> &mut [Vec<u32>; 3]) {
        self.change_grid(|g| {
            let all = of(&mut g.columns);
            let on = !all[side.index()].contains(&column);
            for (i, list) in all.iter_mut().enumerate() {
                if only && i != side.index() {
                    continue;
                }
                list.retain(|c| *c != column);
                if on {
                    list.push(column);
                }
            }
        });
    }

    pub fn ignore_no_columns(&self) {
        self.change_grid(|g| g.columns.ignored = Default::default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_are_named_like_a_spreadsheet() {
        assert_eq!([0, 25, 26, 51, 52, 701, 702].map(letters), ["A", "Z", "AA", "AZ", "BA", "ZZ", "AAA"]);
    }

    #[test]
    fn parts_count_utf16() {
        assert_eq!(part("a😀b,中", &(1..4)), "😀b");
        assert_eq!(part("a😀b,中", &(5..6)), "中");
        assert_eq!(part("中,", &(2..2)), "");
    }

    #[test]
    fn settings_survive_saving() {
        let old = TableSettings { csv_delimiter: '\t', quote: None, other: "*.txt".to_owned(), ..TableSettings::default() };
        let mut new = TableSettings::default();
        for (name, value) in old.describe() {
            new.restore(name, &value);
        }
        assert_eq!(new, old);
        assert_eq!(old.of("a.TXT").map(|t| t.delimiter), Some(';'));
        assert_eq!(old.of("a.rs"), None);
    }
}
