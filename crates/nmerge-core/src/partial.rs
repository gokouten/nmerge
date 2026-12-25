//! 只复制一处差异里选中的那部分：选中的行、选中的行内差异，或正好选中的字。

use std::ops::Range;

use crate::{
    compare::{Comparison, Options, Side},
    inline::inline_pairs,
    merge::{Edit, replace_lines, width},
};

/// 选区，`start` 不晚于 `end`。位置是（行，UTF-16 列）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selected {
    pub side: Side,
    pub start: (u32, u32),
    pub end: (u32, u32),
}

/// 复制时以什么为单位。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    /// 选区碰到的整行。
    Line,
    /// 选区碰到的行内差异。
    Inline,
    /// 正好选中的字。
    Character,
}

/// 复制的办法。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Part {
    pub edits: Vec<Edit>,
    /// 整行复制的地方：来源的行、目标里换掉的行。换行符要跟着这些行走。
    pub lines: Vec<(Range<u32>, Range<u32>)>,
}

/// 把选区涉及的差异里选中的部分从 `from` 复制到 `to`。`texts` 是对比时各栏的文本行。
/// 选区没有碰到差异时返回 `None`。
pub fn copy_part(comparison: &Comparison, texts: &[&[&str]], options: &Options, selected: Selected, unit: Unit, from: Side, to: Side) -> Option<Part> {
    let ((first, _), (mut last, column)) = (selected.start, selected.end);
    // 停在一行开头的选区没有选中那一行。
    if column == 0 && last > first {
        last -= 1;
    }
    let (source, target) = (texts[from.index()], texts[to.index()]);
    let mut part = None::<Part>;
    // 挨着的几处并成一个编辑，见 `merge::edits`。
    let mut pieces: Vec<(Range<u32>, Vec<String>)> = Vec::new();
    for h in comparison.hunks.iter().filter(|h| !h.ignored) {
        let own = h.range(selected.side);
        // 选区在这处差异里的几行，从差异的开头数。
        let begin = first.saturating_sub(own.start);
        let end = if last >= own.end { h.rows() } else { (last + 1).saturating_sub(own.start) };
        let empty = own.is_empty() && !(first < own.start && last >= own.start);
        if first >= own.end && !own.is_empty() || begin >= end || empty {
            continue;
        }
        let part = part.get_or_insert_default();
        let line = |side: Side, row: u32| Some(h.range(side).start + row).filter(|l| *l < h.range(side).end);
        let mut whole = true;
        let mut lines = Vec::new();
        for row in begin..end {
            // 这一行选中了哪几列；没有这一行就算整行。
            let chosen = line(selected.side, row).map(|l| {
                let all = width(texts[selected.side.index()][l as usize]);
                let a = if l == selected.start.0 { selected.start.1 } else { 0 };
                let b = if l == selected.end.0 { selected.end.1 } else { all };
                (a.min(all), b.min(all), all)
            });
            let chosen = chosen.filter(|&(a, b, all)| unit != Unit::Line && (a, b) != (0, all)).map(|(a, b, _)| a..b);
            whole &= chosen.is_none();
            let old = line(to, row).map(|l| target[l as usize]);
            let new = line(from, row).map(|l| source[l as usize]);
            lines.extend(match chosen {
                None => new.map(str::to_owned),
                Some(chosen) => mix(new, old, &chosen, unit, options, (selected.side == from, selected.side == to)),
            });
        }
        let within = |side: Side| {
            let r = h.range(side);
            (r.start + begin).min(r.end)..(r.start + end).min(r.end)
        };
        if whole {
            part.lines.push((within(from), within(to)));
        }
        let replaced = within(to);
        match pieces.last_mut().filter(|(range, _)| range.end == replaced.start) {
            Some((range, all)) => {
                range.end = replaced.end;
                all.extend(lines);
            }
            None => pieces.push((replaced, lines)),
        }
    }
    let mut part = part?;
    part.edits = pieces
        .iter()
        .map(|(range, lines)| replace_lines(target, range.clone(), &lines.iter().map(String::as_str).collect::<Vec<_>>()))
        .collect();
    Some(part)
}

/// 目标的一行 `old` 换成什么：把来源 `new` 里选中的部分拿过来。`None` 是没有这一行。
/// `(ours, theirs)` 说明选中的列是来源的还是目标的。
fn mix(new: Option<&str>, old: Option<&str>, chosen: &Range<u32>, unit: Unit, options: &Options, (ours, theirs): (bool, bool)) -> Option<String> {
    let (Some(new), Some(old)) = (new, old) else {
        return match (new, old) {
            (Some(new), _) if unit == Unit::Character && ours => {
                Some(cut(new, chosen).to_owned()).filter(|t| !t.is_empty())
            }
            (_, Some(old)) if unit == Unit::Character && theirs => {
                Some(format!("{}{}", cut(old, &(0..chosen.start)), cut(old, &(chosen.end..u32::MAX))))
            }
            _ => new.map(str::to_owned),
        };
    };
    let pairs = inline_pairs(new, old, options);
    // 选中的列在另一栏里，说不清是哪几个字，就整行都要。
    if !ours && !theirs {
        return Some(new.to_owned());
    }
    // 目标里换掉的列，和换上来源的哪几列。
    let swaps: Vec<(Range<u32>, Range<u32>)> = if unit == Unit::Character {
        let at = |column, end| map(&pairs, column, ours, end);
        let other = at(chosen.start, false)..at(chosen.end, true);
        vec![if ours { (other, chosen.clone()) } else { (chosen.clone(), other) }]
    } else {
        let touched = |r: &Range<u32>| match r.is_empty() || chosen.is_empty() {
            true => r.start <= chosen.end && chosen.start <= r.end,
            false => r.start < chosen.end && chosen.start < r.end,
        };
        pairs.into_iter().filter(|(n, o)| touched(if ours { n } else { o })).map(|(n, o)| (o, n)).collect()
    };
    let (mut out, mut done) = (String::new(), 0);
    for (replaced, by) in swaps {
        out.push_str(cut(old, &(done..replaced.start)));
        out.push_str(cut(new, &by));
        done = replaced.end;
    }
    out.push_str(cut(old, &(done..u32::MAX)));
    Some(out)
}

/// 一行里的一列对应到另一行的哪一列。`forward` 时从来源对应到目标。
fn map(pairs: &[(Range<u32>, Range<u32>)], column: u32, forward: bool, end: bool) -> u32 {
    let mut shift = 0;
    for (new, old) in pairs {
        let (own, other) = if forward { (new, old) } else { (old, new) };
        // 正好在选区边上、另一行多出来的字不要。
        if column < own.start || column == own.start && (end || !own.is_empty()) {
            break;
        }
        if column < own.end {
            return if end { other.end } else { other.start };
        }
        shift = i64::from(other.end) - i64::from(own.end);
    }
    (i64::from(column) + shift) as u32
}

/// 按 UTF-16 列截取。
fn cut<'a>(line: &'a str, columns: &Range<u32>) -> &'a str {
    let at = |column: u32| {
        let mut seen = 0;
        line.char_indices().find(|(_, c)| {
            let here = seen >= column;
            seen += c.len_utf16() as u32;
            here
        }).map_or(line.len(), |(i, _)| i)
    };
    let from = at(columns.start);
    &line[from..at(columns.end).max(from)]
}
