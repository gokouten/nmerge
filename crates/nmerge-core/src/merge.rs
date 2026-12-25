//! 把差异从一侧复制到另一侧，表示成对目标文本的编辑，由编辑器执行（可撤销）。

use std::ops::Range;

use crate::compare::{Comparison, Side};

/// 用 `text` 替换目标中 `start..end` 的内容。位置是（行，UTF-16 列）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub start: (u32, u32),
    pub end: (u32, u32),
    pub text: String,
}

fn width(line: &str) -> u32 {
    line.encode_utf16().count() as u32
}

/// 把 `target` 的若干整行换成 `lines`。
fn replace_lines(target: &[&str], range: Range<u32>, lines: &[&str]) -> Edit {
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

/// 把第 `hunk` 处差异从 `from` 复制到另一侧。`texts` 是对比时的左右文本行。
pub fn copy_hunk(comparison: &Comparison, texts: [&[&str]; 2], hunk: usize, from: Side) -> Option<Edit> {
    let h = comparison.hunks.get(hunk)?;
    let source = h.range(from);
    Some(replace_lines(
        texts[from.other().index()],
        h.range(from.other()),
        &texts[from.index()][source.start as usize..source.end as usize],
    ))
}

/// 复制若干处差异，作为一组编辑（位置都以复制前的目标文本计）。
pub fn copy_hunks(
    comparison: &Comparison,
    texts: [&[&str]; 2],
    hunks: impl IntoIterator<Item = usize>,
    from: Side,
) -> Vec<Edit> {
    hunks.into_iter().filter_map(|i| copy_hunk(comparison, texts, i, from)).collect()
}

/// 复制全部计数的差异。
pub fn copy_all(comparison: &Comparison, texts: [&[&str]; 2], from: Side) -> Vec<Edit> {
    let all = (0..comparison.hunks.len()).filter(|&i| !comparison.hunks[i].ignored);
    copy_hunks(comparison, texts, all, from)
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
