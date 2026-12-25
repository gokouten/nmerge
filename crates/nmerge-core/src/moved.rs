//! 找出换了位置的行：在左侧某处删掉、又在右侧别处出现的同样内容。

use std::{collections::HashMap, ops::Range};

use crate::compare::{Hunk, Side};

/// 换了位置的一段，两栏里行数相同。三路时说的是相邻的两栏，另外一栏是空的。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Move {
    pub left: Range<u32>,
    pub right: Range<u32>,
    pub middle: Range<u32>,
}

impl Move {
    pub fn range(&self, side: Side) -> Range<u32> {
        match side {
            Side::Left => self.left.clone(),
            Side::Right => self.right.clone(),
            Side::Middle => self.middle.clone(),
        }
    }

    /// 是哪两栏之间的，按画面从左到右。
    pub fn sides(&self) -> [Side; 2] {
        match (self.left.is_empty(), self.right.is_empty()) {
            (true, _) => [Side::Middle, Side::Right],
            (_, true) => [Side::Left, Side::Middle],
            _ => [Side::Left, Side::Right],
        }
    }
}

/// 从两侧各只出现一次的行出发，往上下扩成最长的一段。
pub fn find_moves(hunks: &[Hunk], left: &[String], right: &[String]) -> Vec<Move> {
    // 差异里每种内容在一侧出现在哪一行；出现多次的不能当起点，不知道对应哪个。
    let index = |lines: &[String], side: Side| -> HashMap<String, Option<u32>> {
        let mut seen: HashMap<String, Option<u32>> = HashMap::new();
        for line in hunks.iter().filter(|h| !h.ignored).flat_map(|h| h.range(side)) {
            let text = &lines[line as usize];
            if !text.trim().is_empty() {
                seen.entry(text.clone()).and_modify(|l| *l = None).or_insert(Some(line));
            }
        }
        seen
    };
    let (in_left, in_right) = (index(left, Side::Left), index(right, Side::Right));
    let inside = |side: Side, line: u32| {
        let after = hunks.partition_point(|h| h.range(side).start <= line);
        hunks[..after].iter().rev().take(2).any(|h| h.range(side).contains(&line) && !h.ignored)
    };
    let mut starts: Vec<(u32, u32)> = in_left
        .iter()
        .filter_map(|(text, l)| Some(((*l)?, (*in_right.get(text)?)?)))
        .collect();
    starts.sort_unstable();
    let mut moves: Vec<Move> = Vec::new();
    for (l, r) in starts {
        if moves.last().is_some_and(|m| m.left.contains(&l)) {
            continue;
        }
        let same = |l: u32, r: u32| left[l as usize] == right[r as usize] && inside(Side::Left, l) && inside(Side::Right, r);
        let (mut up, mut down) = (0, 1);
        // 不越过上一段的末尾。
        let floor = moves.last().map_or(0, |m| m.left.end);
        while l - up > floor && r > up && same(l - up - 1, r - up - 1) {
            up += 1;
        }
        while ((l + down) as usize) < left.len() && ((r + down) as usize) < right.len() && same(l + down, r + down) {
            down += 1;
        }
        moves.push(Move { left: l - up..l + down, right: r - up..r + down, middle: 0..0 });
    }
    moves
}
