//! 二进制比较的成段修改：填充、按位、反转、移动、替换，和导出成文字。

use std::ops::Range;

use nmerge_core::html_escape;
use nmerge_core::lang::{fill, tr};

/// 填充时新旧字节怎么合。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mix {
    Set,
    Or,
    And,
    Xor,
}

/// `pattern` 反复用，填满 `old`。
pub fn filled(old: &[u8], pattern: &[u8], mix: Mix) -> Vec<u8> {
    let mixed = |(old, new): (&u8, &u8)| match mix {
        Mix::Set => *new,
        Mix::Or => old | new,
        Mix::And => old & new,
        Mix::Xor => old ^ new,
    };
    old.iter().zip(pattern.iter().cycle()).map(mixed).collect()
}

/// `count` 份 `data`；每两份之间隔 `skip` 个字节，盖写时那里留着原来的。
/// 返回（从 `at` 起换掉几个字节，换成什么）。
pub fn repeated(old: &[u8], at: usize, data: &[u8], count: usize, skip: usize, insert: bool) -> (usize, Vec<u8>) {
    let after = old.get(at..).unwrap_or_default();
    let mut out = Vec::new();
    let mut read = 0;
    for i in 0..count {
        out.extend_from_slice(data);
        read += if insert { 0 } else { data.len() };
        if i + 1 < count {
            let end = (read + skip).min(after.len());
            out.extend_from_slice(after.get(read..end).unwrap_or_default());
            read += skip;
        }
    }
    (read.min(after.len()), out)
}

/// 把 `range` 挪到从 `to` 开始的地方，中间的让出位置。放不下时为空。
pub fn shifted(old: &[u8], range: Range<usize>, to: usize) -> Option<Vec<u8>> {
    if range.is_empty() || range.end > old.len() || to + range.len() > old.len() {
        return None;
    }
    let mut out = old.to_vec();
    if to < range.start {
        out[to..range.end].rotate_right(range.len());
    } else {
        out[range.start..to + range.len()].rotate_left(range.len());
    }
    Some(out)
}

/// 每一处 `what` 换成 `new`，返回换了几处。
pub fn replaced(old: &[u8], what: &[u8], new: &[u8]) -> (usize, Vec<u8>) {
    let (mut out, mut at, mut count) = (Vec::with_capacity(old.len()), 0, 0);
    while at < old.len() {
        if !what.is_empty() && old[at..].starts_with(what) {
            out.extend_from_slice(new);
            (at, count) = (at + what.len(), count + 1);
        } else {
            out.push(old[at]);
            at += 1;
        }
    }
    (count, out)
}

/// 和画面上一样的文字：位置、十六进制、字符。
pub fn dump(bytes: &[u8], start: usize, row: usize) -> String {
    let line = |(i, part): (usize, &[u8])| {
        let hex = part.iter().map(|b| format!("{b:02X} ")).collect::<String>();
        let text = part.iter().map(|b| if (0x20..0x7F).contains(b) { char::from(*b) } else { '.' }).collect::<String>();
        format!("{:08X}  {hex:<width$} {text}\n", start + i * row, width = row * 3)
    };
    bytes.chunks(row).enumerate().map(line).collect()
}

/// 报告里的一格：从 `start` 起的一行，落在 `marked` 里的字节标出来。
pub fn row_html(start: usize, bytes: &[u8], row: usize, marked: &[Range<usize>]) -> String {
    let first = marked.partition_point(|r| r.end <= start);
    let near = &marked[first..];
    let is_marked = |i: usize| near.iter().take_while(|r| r.start <= start + i).any(|r| r.contains(&(start + i)));
    let one = |i: usize, text: &str| if is_marked(i) { format!("<span class=\"w\">{text}</span>") } else { text.to_owned() };
    let mut out = format!("<td>{start:08X}  ");
    for i in 0..row {
        out.push_str(&bytes.get(i).map_or("   ".to_owned(), |b| one(i, &format!("{b:02X}")) + " "));
    }
    out.push(' ');
    for (i, b) in bytes.iter().enumerate() {
        let text = if (0x20..0x7F).contains(b) { char::from(*b) } else { '.' };
        out.push_str(&one(i, &html_escape(text.encode_utf8(&mut [0; 4]))));
    }
    out + "</td>"
}

/// 很大和很小的数用科学记数法，免得一长串零。
fn written(value: impl Into<f64> + std::fmt::Display + std::fmt::LowerExp + Copy) -> String {
    let size = value.into().abs();
    if size == 0.0 || (1e-4..1e15).contains(&size) || !size.is_finite() { value.to_string() } else { format!("{value:e}") }
}

/// `bytes` 开头当成各种数是多少，一行一种。
pub fn values(bytes: &[u8], big: bool) -> Vec<(&'static str, String)> {
    let first = |n: usize| -> Option<[u8; 8]> {
        let mut own = bytes.get(..n)?.to_vec();
        // 都换成低位在前。
        if big {
            own.reverse();
        }
        own.resize(8, 0);
        own.try_into().ok()
    };
    let whole = |n: usize| {
        first(n).map(|b| {
            let value = u64::from_le_bytes(b);
            let empty = 64 - n as u32 * 8;
            fill!("{value}，带符号 {0}", value, [(value << empty) as i64 >> empty])
        })
    };
    let all = [
        (tr("8 位整数"), whole(1)),
        (tr("16 位整数"), whole(2)),
        (tr("32 位整数"), whole(4)),
        (tr("64 位整数"), whole(8)),
        (tr("32 位小数"), first(4).map(|b| written(f32::from_bits(u64::from_le_bytes(b) as u32)))),
        (tr("64 位小数"), first(8).map(|b| written(f64::from_le_bytes(b)))),
    ];
    all.into_iter().map(|(name, value)| (name, value.unwrap_or_else(|| tr("字节不够").to_owned()))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_are_filled_and_repeated() {
        assert_eq!(filled(&[1, 2, 3], &[0xF0, 0x0F], Mix::Set), [0xF0, 0x0F, 0xF0]);
        assert_eq!(filled(&[1, 2, 3], &[1], Mix::Xor), [0, 3, 2]);
        assert_eq!(repeated(&[0, 1, 2, 3, 4], 1, &[9], 2, 1, false), (3, vec![9, 2, 9]));
        assert_eq!(repeated(&[0, 1, 2, 3, 4], 1, &[9], 2, 1, true), (1, vec![9, 1, 9]));
        assert_eq!(repeated(&[0], 1, &[9], 2, 0, false), (0, vec![9, 9]));
    }

    #[test]
    fn blocks_move_and_make_room() {
        assert_eq!(shifted(&[0, 1, 2, 3, 4], 1..3, 0), Some(vec![1, 2, 0, 3, 4]));
        assert_eq!(shifted(&[0, 1, 2, 3, 4], 1..3, 3), Some(vec![0, 3, 4, 1, 2]));
        assert_eq!(shifted(&[0, 1, 2, 3, 4], 1..3, 4), None);
    }

    #[test]
    fn bytes_are_replaced_and_shown() {
        assert_eq!(replaced(&[1, 1, 1, 2], &[1, 1], &[7]), (1, vec![7, 1, 2]));
        assert_eq!(dump(b"AB\0", 16, 2), "00000010  41 42  AB\n00000012  00     .\n");
        let all = values(&[0xFF, 0xFE], false);
        assert_eq!((all[0].1.as_str(), all[1].1.as_str(), all[2].1.as_str()), ("255，带符号 -1", "65279，带符号 -257", "字节不够"));
        assert_eq!(values(&1.5_f32.to_be_bytes(), true)[4].1, "1.5");
    }
}
