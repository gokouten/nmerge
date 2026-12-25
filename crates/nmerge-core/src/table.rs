//! CSV、TSV 这类表格：一行里各个单元格在哪里，以及比较时不看哪些列。

use std::ops::Range;

use crate::compare::Side;

/// 表格的写法。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Table {
    pub delimiter: char,
    /// 引号里的分隔符不算；`None` 时没有引号。
    pub quote: Option<char>,
    /// 引号里可以换行，这时一个单元格占几行。
    pub newlines: bool,
}

/// 单元格在一行里的部分。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cell {
    /// 第几列，从 0 开始。
    pub column: u32,
    /// UTF-16 列，不含后面的分隔符。
    pub range: Range<u32>,
}

impl Table {
    /// 每行有哪些单元格。上一行的引号没有结束时，这一行从同一列接着算。
    pub fn cells(&self, lines: &[&str]) -> Vec<Vec<Cell>> {
        let mut column = 0;
        let mut quoted = false;
        lines
            .iter()
            .map(|line| {
                if !(quoted && self.newlines) {
                    (column, quoted) = (0, false);
                }
                let mut cells = Vec::new();
                let (mut start, mut at) = (0, 0);
                for c in line.chars() {
                    let next = at + c.len_utf16() as u32;
                    if Some(c) == self.quote {
                        // 连写两个引号表示引号本身，正好进出各一次。
                        quoted = !quoted;
                    } else if c == self.delimiter && !quoted {
                        cells.push(Cell { column, range: start..at });
                        column += 1;
                        start = next;
                    }
                    at = next;
                }
                cells.push(Cell { column, range: start..at });
                cells
            })
            .collect()
    }
}

/// 按表格比较。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Columns {
    pub table: Table,
    /// 各栏不参加比较的列，按 [`Side::index`] 排。
    pub ignored: [Vec<u32>; 3],
    /// 只在找哪一行对着哪一行时不看的列；行对好以后，这些列不同仍算差异。
    pub unaligned: [Vec<u32>; 3],
}

impl Columns {
    /// `side` 各行里不看的部分；没有时是 `None`。
    pub(crate) fn hidden(&self, side: Side, lines: &[&str]) -> Option<Vec<Vec<Range<u32>>>> {
        self.leave_out(&self.ignored[side.index()], lines)
    }

    /// 找对应的行时各行里不看的部分。不比较的列也算；没有另外要去掉的列时是 `None`。
    pub(crate) fn hidden_to_align(&self, side: Side, lines: &[&str]) -> Option<Vec<Vec<Range<u32>>>> {
        let own = &self.unaligned[side.index()];
        if own.is_empty() {
            return None;
        }
        self.leave_out(&[&self.ignored[side.index()][..], own].concat(), lines)
    }

    fn leave_out(&self, ignored: &[u32], lines: &[&str]) -> Option<Vec<Vec<Range<u32>>>> {
        if ignored.is_empty() {
            return None;
        }
        let hidden = |cells: Vec<Cell>| {
            // 剩下的单元格之间仍然各有一个分隔符：前面有要看的列就去掉前面那个，没有就去掉后面那个。
            let mut seen = false;
            let mut out = Vec::new();
            for (i, c) in cells.iter().enumerate() {
                if !ignored.contains(&c.column) {
                    seen = true;
                } else if seen {
                    out.push(cells[i - 1].range.end..c.range.end);
                } else {
                    out.push(c.range.start..cells.get(i + 1).map_or(c.range.end, |n| n.range.start));
                }
            }
            out
        };
        Some(self.table.cells(lines).into_iter().map(hidden).collect())
    }

    /// 两次对比里第 `i` 次用的：左、中、右里相邻的两栏。
    pub(crate) fn pair(&self, i: usize) -> Columns {
        let [a, b] = if i == 0 { [Side::Left, Side::Middle] } else { [Side::Middle, Side::Right] };
        let two = |all: &[Vec<u32>; 3]| [all[a.index()].clone(), all[b.index()].clone(), Vec::new()];
        Columns { table: self.table, ignored: two(&self.ignored), unaligned: two(&self.unaligned) }
    }
}

/// 去掉 `hidden` 这几段以后的文字。
pub(crate) fn without(line: &str, hidden: &[Range<u32>]) -> String {
    let mut at = 0;
    line.chars()
        .filter(|c| {
            let own = at;
            at += c.len_utf16() as u32;
            !hidden.iter().any(|h| h.contains(&own))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Comparison, Context, Options};

    const CSV: Table = Table { delimiter: ',', quote: Some('"'), newlines: true };

    fn ranges(table: &Table, text: &str) -> Vec<Vec<(u32, u32, u32)>> {
        let lines = crate::lines_of(text);
        table.cells(&lines).into_iter().map(|l| l.into_iter().map(|c| (c.column, c.range.start, c.range.end)).collect()).collect()
    }

    #[test]
    fn quotes_hide_delimiters_and_line_breaks() {
        assert_eq!(ranges(&CSV, "a,\"b,\"\"c\",d"), [vec![(0, 0, 1), (1, 2, 9), (2, 10, 11)]]);
        assert_eq!(ranges(&CSV, "a,\"b\nc\",d\ne"), [vec![(0, 0, 1), (1, 2, 4)], vec![(1, 0, 2), (2, 3, 4)], vec![(0, 0, 1)]]);
        let flat = Table { newlines: false, ..CSV };
        assert_eq!(ranges(&flat, "\"b\nc,d"), [vec![(0, 0, 2)], vec![(0, 0, 1), (1, 2, 3)]]);
    }

    fn compare(l: &str, r: &str, left: &[u32], right: &[u32]) -> Comparison {
        let columns = Columns { table: CSV, ignored: [left.to_vec(), right.to_vec(), Vec::new()], unaligned: Default::default() };
        Comparison::with_context(l, r, &Options::default(), &Context { columns: Some(columns), ..Context::default() })
    }

    #[test]
    fn ignored_columns_do_not_count() {
        assert_eq!(compare("a,1,x\n", "a,2,x\n", &[1], &[1]).hunks.len(), 0);
        // 只有右侧有的列，在开头、中间和末尾都可以不看。
        assert_eq!(compare("a,b\n", "0,a,b\n", &[], &[0]).hunks.len(), 0);
        assert_eq!(compare("a,b\n", "a,0,b\n", &[], &[1]).hunks.len(), 0);
        assert_eq!(compare("a,b\n", "a,b,0,1\n", &[], &[2, 3]).hunks.len(), 0);
        // 别的列不同时，行内差异里也没有不看的列。
        let c = compare("a,1,x\n", "a,2,y\n", &[1], &[1]);
        assert_eq!(c.inline(Side::Left).iter().map(|s| s.columns.clone()).collect::<Vec<_>>(), [4..5]);
    }

    #[test]
    fn a_column_left_out_of_the_alignment_still_counts() {
        // 编号全都变了，按名字才对得上。
        let (l, r) = ("1,ann\n2,bob\n3,cat\n", "7,new\n8,ann\n2,bob\n9,cat\n");
        let columns = Columns { table: CSV, ignored: Default::default(), unaligned: [vec![0], vec![0], Vec::new()] };
        let c = Comparison::with_context(l, r, &Options::default(), &Context { columns: Some(columns), ..Context::default() });
        let ranges: Vec<_> = c.hunks.iter().map(|h| (h.left.clone(), h.right.clone())).collect();
        assert_eq!(ranges, [(0..0, 0..1), (0..1, 1..2), (2..3, 3..4)]);
        assert_eq!(c.rows, 5);
    }

    #[test]
    fn three_panes_ignore_columns_too() {
        let columns = Columns { table: CSV, ignored: [vec![1], vec![1], vec![1]], unaligned: Default::default() };
        let context = Context { columns: Some(columns), ..Context::default() };
        let c = Comparison::three_way(["a,1\nb\n", "a,2\nb\n", "a,3\nB\n"], &Options::default(), None, &[], &context);
        assert_eq!(c.hunks.len(), 1);
    }
}
