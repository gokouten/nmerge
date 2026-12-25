//! 把一处差异里相似的行对到一起。

use std::ops::Range;

/// 两侧行数相乘超过这个数就不对齐，免得大段改动时太慢。
const MAX_CELLS: usize = 40_000;
/// 相似到这个程度才算同一行改过的样子。
const SIMILAR: f32 = 0.5;

/// 把一处差异拆开：每一对相似的行一处，它们之间剩下的行另成一处。相邻的一对对连在一起。
pub fn align(left: &[String], right: &[String], l: Range<u32>, r: Range<u32>) -> Vec<(Range<u32>, Range<u32>)> {
    let (rows, columns) = (l.len(), r.len());
    if rows == 0 || columns == 0 || rows * columns > MAX_CELLS || rows == 1 && columns == 1 {
        return vec![(l, r)];
    }
    let grams = |lines: &[String], range: &Range<u32>| -> Vec<Vec<[char; 2]>> {
        lines[range.start as usize..range.end as usize].iter().map(|l| pairs(l)).collect()
    };
    let (a, b) = (grams(left, &l), grams(right, &r));
    // best[i][j]：左边从 i、右边从 j 起往后，相似程度之和最大是多少。
    let width = columns + 1;
    let mut best = vec![0.0_f32; (rows + 1) * width];
    let mut likeness = vec![0.0_f32; rows * columns];
    for i in (0..rows).rev() {
        for j in (0..columns).rev() {
            let like = similarity(&a[i], &b[j]);
            likeness[i * columns + j] = like;
            let skip = best[(i + 1) * width + j].max(best[i * width + j + 1]);
            let both = if like >= SIMILAR { like + best[(i + 1) * width + j + 1] } else { 0.0 };
            best[i * width + j] = skip.max(both);
        }
    }
    let mut out: Vec<(Range<u32>, Range<u32>)> = Vec::new();
    let (mut i, mut j) = (0, 0);
    // 还没有归到任何一处的行从哪里开始。
    let (mut from, mut paired) = ((0, 0), false);
    let mut close = |from: (usize, usize), to: (usize, usize)| {
        if from != to {
            out.push((l.start + from.0 as u32..l.start + to.0 as u32, r.start + from.1 as u32..r.start + to.1 as u32));
        }
    };
    while i < rows && j < columns {
        let like = likeness[i * columns + j];
        let here = best[i * width + j];
        if like >= SIMILAR && here == like + best[(i + 1) * width + j + 1] {
            if !paired {
                close(from, (i, j));
                (from, paired) = ((i, j), true);
            }
            (i, j) = (i + 1, j + 1);
            continue;
        }
        if paired {
            close(from, (i, j));
            (from, paired) = ((i, j), false);
        }
        if here == best[(i + 1) * width + j] { i += 1 } else { j += 1 }
    }
    if paired {
        close(from, (i, j));
        from = (i, j);
    }
    close(from, (rows, columns));
    out
}

/// 一行里相邻两个字的组合，排好序；空白不算。
fn pairs(line: &str) -> Vec<[char; 2]> {
    let chars: Vec<char> = line.chars().filter(|c| !c.is_whitespace()).take(1000).collect();
    let mut pairs: Vec<[char; 2]> = match chars[..] {
        [one] => vec![[one, '\0']],
        _ => chars.windows(2).map(|w| [w[0], w[1]]).collect(),
    };
    pairs.sort_unstable();
    pairs
}

/// 共有的组合占多大比例，0 到 1。
fn similarity(a: &[[char; 2]], b: &[[char; 2]]) -> f32 {
    if a.is_empty() || b.is_empty() {
        return if a.len() == b.len() { 1.0 } else { 0.0 };
    }
    let (mut i, mut j, mut shared) = (0, 0, 0);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => (i, j, shared) = (i + 1, j + 1, shared + 1),
        }
    }
    2.0 * shared as f32 / (a.len() + b.len()) as f32
}
