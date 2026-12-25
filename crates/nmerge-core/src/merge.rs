//! 把差异从一侧复制到另一侧，表示成对目标文本的编辑，由编辑器执行（可撤销）。

use std::ops::Range;

use crate::{
    compare::{Comparison, Odd, Side},
    result::changed,
};

/// 用 `text` 替换目标中 `start..end` 的内容。位置是（行，UTF-16 列）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub start: (u32, u32),
    pub end: (u32, u32),
    pub text: String,
}

pub(crate) fn width(line: &str) -> u32 {
    line.encode_utf16().count() as u32
}

/// 把 `target` 的若干整行换成 `lines`。
pub(crate) fn replace_lines(target: &[&str], range: Range<u32>, lines: &[&str]) -> Edit {
    let count = target.len() as u32;
    let end_of_text = (count - 1, width(target[count as usize - 1]));
    if range.end < count {
        let text = lines.iter().flat_map(|l| [*l, "\n"]).collect();
        Edit { start: (range.start, 0), end: (range.end, 0), text }
    } else if range.start > 0 {
        // 到了文末：换行要加在每行前面，删除时连同上一行的换行一起删。
        let before = range.start - 1;
        let text = lines.iter().flat_map(|l| ["\n", *l]).collect();
        Edit { start: (before, width(target[before as usize])), end: end_of_text, text }
    } else {
        Edit { start: (0, 0), end: end_of_text, text: lines.join("\n") }
    }
}

/// 对 `to` 的编辑，每处差异各取自哪一栏由 `taken` 说明（按先后）。`texts` 是对比时各栏的
/// 文本行，按 [`Side::index`] 排；位置都以复制前的文本计。
///
/// 挨在一起的几处并成一个编辑：到了文末要连带改上一行的换行，分开就会互相重叠。
fn edits(comparison: &Comparison, texts: &[&[&str]], taken: &[(usize, Side)], to: Side) -> Vec<Edit> {
    let mut pieces: Vec<(Range<u32>, Vec<&str>)> = Vec::new();
    for &(hunk, from) in taken {
        let Some(h) = comparison.hunks.get(hunk) else { continue };
        let (source, target) = (h.range(from), h.range(to));
        let lines = &texts[from.index()][source.start as usize..source.end as usize];
        match pieces.last_mut().filter(|(range, _)| range.end == target.start) {
            Some((range, all)) => {
                range.end = target.end;
                all.extend(lines);
            }
            None => pieces.push((target, lines.to_vec())),
        }
    }
    pieces.into_iter().map(|(range, lines)| replace_lines(texts[to.index()], range, &lines)).collect()
}

/// 把若干处差异从 `from` 复制到 `to`。
pub fn copy_hunks(
    comparison: &Comparison,
    texts: &[&[&str]],
    hunks: impl IntoIterator<Item = usize>,
    from: Side,
    to: Side,
) -> Vec<Edit> {
    let taken: Vec<_> = hunks.into_iter().map(|i| (i, from)).collect();
    edits(comparison, texts, &taken, to)
}

/// 复制全部计数的差异。
pub fn copy_all(comparison: &Comparison, texts: &[&[&str]], from: Side, to: Side) -> Vec<Edit> {
    let all = (0..comparison.hunks.len()).filter(|&i| !comparison.hunks[i].ignored);
    copy_hunks(comparison, texts, all, from, to)
}

/// 自动合并到 `to`，冲突留着不动。返回哪几处取自哪一侧，和对 `to` 的编辑。
///
/// 合并到中间时，中间是共同祖先：只有一侧改过的取那一侧，两侧改得一样的取左侧。
/// 合并到旁边时，`to` 是自己改的，中间是别人改的，另一边是共同祖先：只有别人改过的取过来。
pub fn auto_merge(comparison: &Comparison, texts: &[&[&str]], to: Side) -> (Vec<(usize, Side)>, Vec<Edit>) {
    let hunks = comparison.hunks.iter().enumerate().filter(|(_, h)| !h.ignored);
    let taken: Vec<_> = hunks.filter_map(|(i, h)| Some((i, source(h.odd, to)?))).collect();
    let edits = edits(comparison, texts, &taken, to);
    (taken, edits)
}

fn source(odd: Odd, to: Side) -> Option<Side> {
    if to == Side::Middle { changed(odd) } else { (odd == Odd::One(Side::Middle)).then_some(Side::Middle) }
}

/// 在纯文本上执行编辑，供测试和没有编辑器的平台使用。编辑须按位置排序、互不重叠。
pub fn apply_edits(text: &str, edits: &[Edit]) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut starts = Vec::with_capacity(lines.len());
    let mut at = 0;
    for line in &lines {
        starts.push(at);
        at += line.len() + 1;
    }
    let offset = |(line, column): (u32, u32)| {
        let text = lines[line as usize];
        let mut left = column;
        let mut bytes = 0;
        for c in text.chars() {
            if left == 0 {
                break;
            }
            left -= c.len_utf16() as u32;
            bytes += c.len_utf8();
        }
        starts[line as usize] + bytes
    };
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    for e in edits {
        out.push_str(&text[done..offset(e.start)]);
        out.push_str(&e.text);
        done = offset(e.end);
    }
    out.push_str(&text[done..]);
    out
}
