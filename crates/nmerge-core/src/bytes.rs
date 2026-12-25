//! 二进制比较：两边同一个位置的字节对着比，连着不同的算一处。

use std::{fs, io, ops::Range, path::Path, sync::Arc};

use crate::{compare::{Odd, Side}, file::Stamp};

/// 每块多大。改动只重写碰到的块，所以撤销时留着好几份旧内容也不费内存。
const CHUNK: usize = 1 << 16;

/// 文件的全部字节，除最后一块外每块都是 `CHUNK` 大。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bytes {
    chunks: Vec<Arc<Vec<u8>>>,
}

impl From<&[u8]> for Bytes {
    fn from(all: &[u8]) -> Bytes {
        Bytes { chunks: all.chunks(CHUNK).map(|c| Arc::new(c.to_vec())).collect() }
    }
}

impl Bytes {
    pub fn load(path: &Path) -> io::Result<(Bytes, Stamp)> {
        let stamp = Stamp::of(path)?;
        Ok((Bytes::from(&fs::read(path)?[..]), stamp))
    }

    pub fn save(&self, path: &Path) -> io::Result<Stamp> {
        fs::write(path, self.slice(0..self.len()))?;
        Stamp::of(path)
    }

    pub fn len(&self) -> usize {
        self.chunks.last().map_or(0, |last| (self.chunks.len() - 1) * CHUNK + last.len())
    }

    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }

    pub fn get(&self, at: usize) -> Option<u8> {
        self.chunks.get(at / CHUNK)?.get(at % CHUNK).copied()
    }

    /// 取一段；超出末尾的部分没有。
    pub fn slice(&self, range: Range<usize>) -> Vec<u8> {
        let end = range.end.min(self.len());
        let mut out = Vec::with_capacity(end.saturating_sub(range.start));
        let mut at = range.start;
        while at < end {
            let chunk = &self.chunks[at / CHUNK];
            let stop = (at % CHUNK + end - at).min(chunk.len());
            out.extend_from_slice(&chunk[at % CHUNK..stop]);
            at += stop - at % CHUNK;
        }
        out
    }

    /// 从 `at` 起盖上 `new`，超出末尾就接长。`at` 不超过长度。
    pub fn write(&mut self, mut at: usize, mut new: &[u8]) {
        while !new.is_empty() {
            if at / CHUNK == self.chunks.len() {
                self.chunks.push(Arc::default());
            }
            let chunk = Arc::make_mut(&mut self.chunks[at / CHUNK]);
            let from = at % CHUNK;
            let n = new.len().min(CHUNK - from);
            chunk.truncate(chunk.len().max(from));
            if chunk.len() < from + n {
                chunk.resize(from + n, 0);
            }
            chunk[from..from + n].copy_from_slice(&new[..n]);
            (at, new) = (at + n, &new[n..]);
        }
    }

    pub fn truncate(&mut self, len: usize) {
        self.chunks.truncate(len.div_ceil(CHUNK));
        if let Some(last) = self.chunks.last_mut()
            && !len.is_multiple_of(CHUNK)
        {
            Arc::make_mut(last).truncate(len % CHUNK);
        }
    }

    /// 把一段换成 `new`，长度可以不同，后面的跟着移动。
    pub fn splice(&mut self, range: Range<usize>, new: &[u8]) {
        if range.len() == new.len() {
            return self.write(range.start, new);
        }
        let rest = self.slice(range.end..self.len());
        self.truncate(range.start);
        self.write(range.start, new);
        self.write(range.start + new.len(), &rest);
    }

    /// 从 `from` 起（往前找时是在它之前开始的）第一段 `what`。
    pub fn find(&self, what: &[u8], from: usize, forward: bool) -> Option<usize> {
        let last = self.len().checked_sub(what.len()).filter(|_| !what.is_empty())?;
        let hit = |at: &usize| (0..what.len()).all(|i| self.get(at + i) == Some(what[i]));
        if forward { (from..=last).find(hit) } else { (0..from.min(last + 1)).rev().find(hit) }
    }
}

/// 一次二进制比较的结果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ByteComparison {
    /// 各处差异的范围，在各栏里位置相同；短的一栏可能够不着。
    pub ranges: Vec<Range<usize>>,
    /// 每处差异里谁和另外两栏不同；两路时总是 [`Odd::All`]。
    pub odds: Vec<Odd>,
}

impl ByteComparison {
    /// 比较两份或三份。`all` 按左、右、中排。
    pub fn new(all: &[&Bytes]) -> ByteComparison {
        let mut result = ByteComparison::default();
        let longest = all.iter().map(|b| b.len()).max().unwrap_or(0);
        for (n, start) in (0..longest).step_by(CHUNK).enumerate() {
            let chunks: Vec<&[u8]> = all.iter().map(|b| b.chunks.get(n).map_or(&[][..], |c| c)).collect();
            if chunks.windows(2).all(|c| c[0] == c[1]) {
                continue;
            }
            let stop = chunks.iter().map(|c| c.len()).max().unwrap_or(0);
            for i in 0..stop {
                let at = |side: Side| chunks.get(side.index()).and_then(|c| c.get(i));
                let odd = if chunks.len() < 3 {
                    if at(Side::Left) == at(Side::Right) { continue } else { Odd::All }
                } else {
                    match (at(Side::Left), at(Side::Middle), at(Side::Right)) {
                        (l, m, r) if l == m && m == r => continue,
                        (l, m, _) if l == m => Odd::One(Side::Right),
                        (l, _, r) if l == r => Odd::One(Side::Middle),
                        (_, m, r) if m == r => Odd::One(Side::Left),
                        _ => Odd::All,
                    }
                };
                let at = start + i;
                match (result.ranges.last_mut(), result.odds.last_mut()) {
                    (Some(range), Some(before)) if range.end == at => {
                        range.end += 1;
                        if *before != odd {
                            *before = Odd::All;
                        }
                    }
                    _ => {
                        result.ranges.push(at..at + 1);
                        result.odds.push(odd);
                    }
                }
            }
        }
        result
    }

    /// 与 `range` 有重叠的各处差异。
    pub fn within(&self, range: Range<usize>) -> Range<usize> {
        let first = self.ranges.partition_point(|r| r.end <= range.start);
        first..self.ranges.partition_point(|r| r.start < range.end).max(first)
    }

    /// 把几处差异从 `from` 复制到 `to`。`from` 在那里已经结束时，`to` 也截到一样长。
    pub fn copy(&self, chosen: &[usize], from: &Bytes, to: &Bytes) -> Bytes {
        let mut out = to.clone();
        for &i in chosen {
            let range = self.ranges[i].clone();
            out.write(range.start.min(out.len()), &from.slice(range.clone()));
            if range.end > from.len() {
                out.truncate(from.len().max(range.start).min(out.len()));
            }
        }
        out
    }
}
