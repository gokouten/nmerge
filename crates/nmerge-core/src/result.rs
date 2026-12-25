//! 合并结果：不改动对比的几份原文，另外拼出一份。每处差异可以选取一侧或几侧，没选的留一行占位。

use crate::{
    compare::{Comparison, Odd, Side},
    merge::Edit,
};

/// 一行是哪里来的。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// 某一侧的第几行。
    From(Side, u32),
    /// 占位：这处差异还没选。
    Unresolved,
    /// 占位：选的那一侧在这里没有行。
    Nothing,
    /// 用户自己写的。
    Edited,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    pub origin: Origin,
    /// 属于哪一处差异；各侧相同的行不属于任何一处。
    pub hunk: Option<usize>,
}

/// 占位行显示的文字。
#[derive(Clone, Copy, Debug)]
pub struct Labels {
    pub conflict: &'static str,
    pub unresolved: &'static str,
    pub nothing: &'static str,
}

/// 用户改到了占位行，不能照办。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Protected;

/// 存盘用的内容。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    pub text: String,
    /// 每一行取自哪一侧的第几行，换行符跟着它走；自己写的和冲突标记没有。
    pub lines: Vec<Option<(Side, u32)>>,
}

/// 合并到一半的结果。文字由编辑器保管，这里只记每一行的来历。
#[derive(Clone, Debug)]
pub struct MergeResult {
    lines: Vec<Line>,
    /// 每处差异选了哪几侧，按选的先后。
    chosen: Vec<Vec<Side>>,
    labels: Labels,
    /// 相同的行取自这一侧。
    base: Side,
}

/// 各栏的文本行，按 [`Side::index`] 排。
type Texts<'a> = [&'a [&'a str]];

fn width(line: &str) -> u32 {
    line.encode_utf16().count() as u32
}

impl MergeResult {
    /// 从头开始，全部差异都还没选。被忽略的差异不用选，直接取自 `base`。
    pub fn new(comparison: &Comparison, base: Side, labels: Labels) -> MergeResult {
        let mut result = MergeResult { lines: Vec::new(), chosen: vec![Vec::new(); comparison.hunks.len()], labels, base };
        let mut at = 0;
        let common = |lines: std::ops::Range<u32>| lines.map(move |l| Line { origin: Origin::From(base, l), hunk: None });
        for (i, hunk) in comparison.hunks.iter().enumerate().filter(|(_, h)| !h.ignored) {
            let own = hunk.range(base);
            result.lines.extend(common(at..own.start));
            result.lines.push(Line { origin: Origin::Unresolved, hunk: Some(i) });
            at = own.end;
        }
        result.lines.extend(common(at..comparison.line_counts[base.index()]));
        result
    }

    pub fn lines(&self) -> &[Line] {
        &self.lines
    }

    pub fn chosen(&self, hunk: usize) -> &[Side] {
        self.chosen.get(hunk).map_or(&[], |c| c)
    }

    /// 全部行的文字。自己写的行在这里查不到，所以只在刚建立时用。
    pub fn text(&self, comparison: &Comparison, texts: &Texts) -> String {
        let all: Vec<&str> = self.lines.iter().map(|l| self.show(l, comparison, texts)).collect();
        all.join("\n")
    }

    fn show<'a>(&self, line: &Line, comparison: &Comparison, texts: &'a Texts) -> &'a str {
        match line.origin {
            Origin::From(side, l) => texts[side.index()][l as usize],
            Origin::Nothing => self.labels.nothing,
            Origin::Unresolved if line.hunk.is_some_and(|h| comparison.hunks[h].odd == Odd::All) => self.labels.conflict,
            Origin::Unresolved => self.labels.unresolved,
            Origin::Edited => "",
        }
    }

    pub fn is_resolved(&self, hunk: usize) -> bool {
        !self.lines.iter().any(|l| l.hunk == Some(hunk) && l.origin == Origin::Unresolved)
    }

    /// 还没选的各处差异，从上到下。
    pub fn unresolved(&self) -> Vec<usize> {
        self.lines.iter().filter(|l| l.origin == Origin::Unresolved).filter_map(|l| l.hunk).collect()
    }

    /// 选上或取消一侧。选了几侧时按选的先后排；一侧都不选就又变回没解决。
    pub fn toggle(&mut self, hunk: usize, side: Side, comparison: &Comparison, texts: &Texts, now: &str) -> Vec<Edit> {
        let mut sides = self.chosen(hunk).to_vec();
        match sides.iter().position(|s| *s == side) {
            Some(at) => drop(sides.remove(at)),
            None => sides.push(side),
        }
        self.choose(vec![(hunk, sides)], comparison, texts, now)
    }

    /// 还没解决的冲突全部取一侧。
    pub fn choose_all(&mut self, side: Side, comparison: &Comparison, texts: &Texts, now: &str) -> Vec<Edit> {
        let conflicts = self.unresolved().into_iter().filter(|&h| comparison.hunks[h].odd == Odd::All);
        let changes = conflicts.map(|h| (h, vec![side])).collect();
        self.choose(changes, comparison, texts, now)
    }

    /// 还没解决而又不冲突的，取改过的那一侧。返回处理了几处和对结果的编辑。
    pub fn resolve(&mut self, comparison: &Comparison, texts: &Texts, now: &str) -> (usize, Vec<Edit>) {
        let changes: Vec<_> =
            self.unresolved().into_iter().filter_map(|h| Some((h, vec![changed(comparison.hunks[h].odd)?]))).collect();
        (changes.len(), self.choose(changes, comparison, texts, now))
    }

    /// 换掉几处差异的内容。`changes` 从上到下，`now` 是结果现在的文字。
    fn choose(&mut self, changes: Vec<(usize, Vec<Side>)>, comparison: &Comparison, texts: &Texts, now: &str) -> Vec<Edit> {
        let old: Vec<&str> = now.split('\n').collect();
        let mut out = Vec::with_capacity(self.lines.len());
        let mut edits = Vec::new();
        let mut at = 0;
        for (hunk, sides) in changes {
            let place = self.lines[at..].iter().position(|l| l.hunk == Some(hunk));
            let start = at + place.unwrap_or_else(|| self.gap(at, hunk, comparison));
            let end = start + self.lines[start..].iter().take_while(|l| l.hunk == Some(hunk)).count();
            out.extend_from_slice(&self.lines[at..start]);
            let mut fresh: Vec<Line> = sides
                .iter()
                .flat_map(|&side| comparison.hunks[hunk].range(side).map(move |l| Origin::From(side, l)))
                .map(|origin| Line { origin, hunk: Some(hunk) })
                .collect();
            if fresh.is_empty() {
                let origin = if sides.is_empty() { Origin::Unresolved } else { Origin::Nothing };
                fresh.push(Line { origin, hunk: Some(hunk) });
            }
            let words: Vec<&str> = fresh.iter().map(|l| self.show(l, comparison, texts)).collect();
            let words = words.join("\n");
            edits.push(if end > start {
                let last = end as u32 - 1;
                Edit { start: (start as u32, 0), end: (last, width(old[last as usize])), text: words }
            } else if start < old.len() {
                // 这处的行被用户删光了，插回原来的位置。
                Edit { start: (start as u32, 0), end: (start as u32, 0), text: words + "\n" }
            } else {
                let last = (old.len() as u32 - 1, width(old[old.len() - 1]));
                Edit { start: last, end: last, text: format!("\n{words}") }
            });
            out.append(&mut fresh);
            self.chosen[hunk] = sides;
            at = end;
        }
        out.extend_from_slice(&self.lines[at..]);
        self.lines = out;
        edits
    }

    /// 被删光的一处差异本来在 `at` 之后第几行。
    fn gap(&self, at: usize, hunk: usize, comparison: &Comparison) -> usize {
        let after = comparison.hunks[hunk].range(self.base).end;
        let beyond = |l: &Line| match (l.hunk, l.origin) {
            (Some(h), _) => h > hunk,
            (None, Origin::From(_, line)) => line >= after,
            _ => false,
        };
        self.lines[at..].iter().position(beyond).unwrap_or(self.lines.len() - at)
    }

    /// 用户把结果从 `old` 改成了 `new`。改到占位行时不接受，自己不变。
    pub fn typed(&mut self, old: &str, new: &str) -> Result<(), Protected> {
        let (before, after): (Vec<&str>, Vec<&str>) = (old.split('\n').collect(), new.split('\n').collect());
        let head = before.iter().zip(&after).take_while(|(a, b)| a == b).count();
        let rest = before.len().min(after.len()) - head;
        let tail = before.iter().rev().zip(after.iter().rev()).take(rest).take_while(|(a, b)| a == b).count();
        let gone = head..before.len() - tail;
        if self.lines[gone.clone()].iter().any(|l| matches!(l.origin, Origin::Unresolved | Origin::Nothing)) {
            return Err(Protected);
        }
        // 改的是哪一处差异里的，新写的行就算哪一处的。
        let hunk = self.lines[gone.clone()].iter().find_map(|l| l.hunk);
        let count = after.len() - tail - head;
        self.lines.splice(gone, std::iter::repeat_n(Line { origin: Origin::Edited, hunk }, count));
        Ok(())
    }

    /// 存盘的内容。没解决的冲突写成冲突标记，没选而又不冲突的按自动合并处理。
    /// `now` 是结果现在的文字，`names` 是各侧写在标记后面的名字。
    pub fn output(&self, comparison: &Comparison, texts: &Texts, now: &str, names: &[String]) -> Output {
        let mut out: Vec<(&str, Option<(Side, u32)>)> = Vec::new();
        let marks = [Side::Right, Side::Middle, Side::Left].map(|s| {
            let mark = match s {
                Side::Right => "<<<<<<<",
                Side::Middle => "|||||||",
                Side::Left => ">>>>>>>",
            };
            format!("{mark} {}", names.get(s.index()).map_or("", String::as_str)).trim_end().to_owned()
        });
        let three = comparison.line_counts[Side::Middle.index()] > 0;
        for (line, text) in self.lines.iter().zip(now.split('\n')) {
            let hunk = line.hunk.map(|h| &comparison.hunks[h]);
            let from = |side: Side| {
                let range = hunk.map_or(0..0, |h| h.range(side));
                range.map(move |l| (texts[side.index()][l as usize], Some((side, l))))
            };
            match (line.origin, hunk) {
                (Origin::Nothing, _) => {}
                (Origin::Unresolved, Some(hunk)) => match changed(hunk.odd) {
                    Some(side) => out.extend(from(side)),
                    None => {
                        out.push((&marks[0], None));
                        out.extend(from(Side::Right));
                        if three {
                            out.push((&marks[1], None));
                            out.extend(from(Side::Middle));
                        }
                        out.push(("=======", None));
                        out.extend(from(Side::Left));
                        out.push((&marks[2], None));
                    }
                },
                (Origin::From(side, l), _) => out.push((text, Some((side, l)))),
                _ => out.push((text, None)),
            }
        }
        // 冲突在文末时，标记后面也要换行。
        if out.last().is_some_and(|(text, _)| *text == marks[2]) {
            out.push(("", None));
        }
        let (texts, lines): (Vec<&str>, Vec<_>) = out.into_iter().unzip();
        Output { text: texts.join("\n"), lines }
    }
}

/// 不冲突的差异该取哪一侧：只有一侧改过就取它，两侧改得一样取左侧。
pub fn changed(odd: Odd) -> Option<Side> {
    match odd {
        Odd::One(Side::Right) => Some(Side::Right),
        Odd::One(_) => Some(Side::Left),
        Odd::All => None,
    }
}
