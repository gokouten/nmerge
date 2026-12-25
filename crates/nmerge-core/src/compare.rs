//! 行级对比：差异块、两侧对齐的行号、行内差异。

use std::{borrow::Cow, ops::Range, sync::Arc};

use imara_diff::{Algorithm, Diff, InternedInput};

use crate::{align::align, comments::CommentStyle, file::Eols, inline::{InlineLevel, inline_diff}, moved::{Move, find_moves}, rules::Rules, table::{Columns, without}};

/// 一栏。`Middle` 只在三路对比里有，放在最后，所以两路的数据里左、右总是第 0、1 个。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    Right,
    Middle,
}

impl Side {
    /// 对面的一栏。三路时中间的对面算右边。
    pub fn other(self) -> Side {
        match self {
            Side::Left | Side::Middle => Side::Right,
            Side::Right => Side::Left,
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }

    /// 两栏或三栏，按画面从左到右。
    pub fn all(three: bool) -> &'static [Side] {
        if three { &[Side::Left, Side::Middle, Side::Right] } else { &[Side::Left, Side::Right] }
    }
}

/// 空白字符怎么参与比较。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Whitespace {
    /// 逐字比较。
    #[default]
    Compare,
    /// 空白数量不同视为相同，行尾空白忽略。
    IgnoreChanges,
    /// 完全忽略空白。
    IgnoreAll,
}

/// 行级对比的算法。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DiffAlgorithm {
    #[default]
    Myers,
    /// 结果最短，大改动时较慢。
    Minimal,
    Histogram,
}

/// 比较选项。默认值与 WinMerge 相同。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    pub whitespace: Whitespace,
    pub ignore_case: bool,
    /// 只含空行的差异不算差异（仍会标成“忽略的差异”）。
    pub ignore_blank_lines: bool,
    pub ignore_numbers: bool,
    /// 只差换行符（Windows/Unix/Mac）的行视为相同。
    pub ignore_eol: bool,
    /// 一个文件末尾有换行、另一个没有，不算差异。
    pub ignore_missing_trailing_eol: bool,
    /// 换行当成空格：只是断行位置不同的差异不算差异。
    pub ignore_line_breaks: bool,
    /// 只差在注释里的差异不算差异。
    pub ignore_comments: bool,
    /// 内容相同、编码不同时视为相同。不影响逐行比较。
    pub ignore_codepage: bool,
    pub algorithm: DiffAlgorithm,
    /// 差异的边界靠近缩进变化处，读起来更自然。
    pub indent_heuristic: bool,
    /// 计算行内差异。
    pub inline: bool,
    pub inline_level: InlineLevel,
    /// 把一处差异里相似的行对到一起，对不上的行单独成为一处差异。
    pub align_similar: bool,
    /// 找出换了位置的行。
    pub moved_blocks: bool,
}

/// 文本之外还要参与比较的信息。
#[derive(Debug, Clone, Default)]
pub struct Context {
    /// 两侧的换行符；`None` 时不比较。
    pub eols: Option<[Eols; 2]>,
    /// 注释写法；`None` 时 `ignore_comments` 不起作用。
    pub comments: Option<CommentStyle>,
    /// 同步点：每个是左右两侧切开的那一行，前后两段分开比较。两侧都要越来越大，不合的不算。
    pub sync: Vec<[u32; 2]>,
    /// 按表格比较，有的列不看。
    pub columns: Option<Columns>,
    /// 只在这些地方不同的差异不算差异。
    pub rules: Arc<Rules>,
    /// 比较时当作是这些文字，每侧的行数和原文相同，按 [`Side::index`] 排。
    pub read_as: Option<Arc<[String; 3]>>,
    /// 只在找对应的行时当作是这些文字。
    pub align_as: Option<Arc<[String; 3]>>,
}

/// 同步点里能用的：不在开头，不超出文末，每一栏都比前一个靠后。
pub fn usable_sync<const N: usize>(points: &[[u32; N]], counts: [usize; N]) -> Vec<[u32; N]> {
    let mut out: Vec<[u32; N]> = Vec::new();
    for &point in points {
        let before = out.last().copied().unwrap_or([0; N]);
        if (0..N).all(|i| point[i] > before[i] && (point[i] as usize) < counts[i]) {
            out.push(point);
        }
    }
    out
}

impl Default for Options {
    fn default() -> Self {
        Options {
            whitespace: Whitespace::Compare,
            ignore_case: false,
            ignore_blank_lines: false,
            ignore_numbers: false,
            ignore_eol: false,
            ignore_missing_trailing_eol: false,
            ignore_line_breaks: false,
            ignore_comments: false,
            ignore_codepage: false,
            algorithm: DiffAlgorithm::Myers,
            indent_heuristic: true,
            inline: true,
            inline_level: InlineLevel::Character,
            align_similar: false,
            moved_blocks: false,
        }
    }
}

/// 三路对比里，一处差异是哪一栏与另外两栏不同。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Odd {
    /// 三栏各不相同，也就是冲突。两路对比总是这个。
    #[default]
    All,
    One(Side),
}

/// 一处差异。各栏的行按顺序一一对齐，较短一侧在末尾补空行。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hunk {
    pub left: Range<u32>,
    pub right: Range<u32>,
    /// 两路对比时总是空的。
    pub middle: Range<u32>,
    pub odd: Odd,
    /// 在对齐后的画面里从第几行开始。
    pub row: u32,
    /// 被选项忽略的差异：显示，但不计数，也不参与跳转。
    pub ignored: bool,
}

impl Hunk {
    pub fn range(&self, side: Side) -> Range<u32> {
        match side {
            Side::Left => self.left.clone(),
            Side::Right => self.right.clone(),
            Side::Middle => self.middle.clone(),
        }
    }

    /// 对齐后占多少行。
    pub fn rows(&self) -> u32 {
        self.left.len().max(self.right.len()).max(self.middle.len()) as u32
    }
}

/// 一段藏起来的行。各栏的行数可以不同，少的那栏藏的是补的空行。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skip {
    pub left: Range<u32>,
    pub right: Range<u32>,
    /// 两路对比时总是空的。
    pub middle: Range<u32>,
    /// 对齐后的行号。
    pub rows: Range<u32>,
}

impl Skip {
    pub fn range(&self, side: Side) -> Range<u32> {
        match side {
            Side::Left => self.left.clone(),
            Side::Right => self.right.clone(),
            Side::Middle => self.middle.clone(),
        }
    }
}

/// 某一侧为了对齐而补的空行。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ghost {
    /// 空行位于这一行之前；等于总行数时位于全文末尾。
    pub before_line: u32,
    pub rows: u32,
    /// 属于哪个差异块。
    pub hunk: usize,
}

/// 一行之内不同的片段。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineSpan {
    pub line: u32,
    /// UTF-16 列。
    pub columns: Range<u32>,
    pub hunk: usize,
}

/// 一次对比的结果。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Comparison {
    pub hunks: Vec<Hunk>,
    /// 每栏各有多少行（末尾换行后的空行也算一行，与编辑器一致）。两路对比时中间是 0。
    pub line_counts: [u32; 3],
    /// 对齐后的总行数。
    pub rows: u32,
    pub(crate) inline: [Vec<InlineSpan>; 3],
    /// 换了位置的行块，按左侧先后；三路时先是左和中之间的，再是中和右之间的。
    pub moves: Vec<Move>,
}

/// 超过这个长度的行不做行内对比，整行标色。
const MAX_INLINE_LINE: usize = 4_000;

/// 按编辑器的规则分行：`"a\n"` 是两行，第二行为空。
pub fn lines_of(text: &str) -> Vec<&str> {
    text.split('\n').collect()
}

impl Comparison {
    /// 对比两段文本（换行须已统一为 `\n`）。
    pub fn new(left: &str, right: &str, options: &Options) -> Comparison {
        Comparison::with_context(left, right, options, &Context::default())
    }

    /// 对比两段文本，连同换行符和注释。
    pub fn with_context(left: &str, right: &str, options: &Options, context: &Context) -> Comparison {
        let left = lines_of(left);
        let right = lines_of(right);
        let mut result = Comparison {
            line_counts: [left.len() as u32, right.len() as u32, 0],
            ..Comparison::default()
        };

        let eols = context.eols.as_ref().filter(|[l, r]| !options.ignore_eol && l != r);
        // 预比较插件变过的文字；没有时就是原文。
        let changed = |texts: &Option<Arc<[String; 3]>>, side: Side| texts.as_ref().map(|t| t[side.index()].clone());
        let read = [changed(&context.read_as, Side::Left), changed(&context.read_as, Side::Right)];
        let seen_left = read[0].as_deref().map_or_else(|| left.clone(), lines_of);
        let seen_right = read[1].as_deref().map_or_else(|| right.clone(), lines_of);
        assert_eq!((seen_left.len(), seen_right.len()), (left.len(), right.len()), "插件不能改变行数");
        // 画面上的行里不看的部分，和变过的行里不看的部分。
        let hide = |lines: &[&str], side: Side| context.columns.as_ref().and_then(|c| c.hidden(side, lines));
        let hidden = [hide(&left, Side::Left), hide(&right, Side::Right)];
        let keys = |lines: &[&'_ str], side: Side, hidden: &Option<Vec<Vec<Range<u32>>>>| -> Vec<String> {
            let eols = eols.map(|e| &e[side.index()]);
            lines
                .iter()
                .enumerate()
                .map(|(i, line)| {
                    let mut key = match hidden {
                        Some(hidden) => normalize(&without(line, &hidden[i]), options).into_owned(),
                        None => normalize(line, options).into_owned(),
                    };
                    // 正文里没有换行，加在末尾不会与内容相混。
                    key.push_str(eols.map_or("", |e| e.of_line(i).as_str()));
                    key
                })
                .collect()
        };
        let seen_hidden = [hide(&seen_left, Side::Left), hide(&seen_right, Side::Right)];
        let (left_keys, right_keys) = (keys(&seen_left, Side::Left, &seen_hidden[0]), keys(&seen_right, Side::Right, &seen_hidden[1]));
        // 有的列只在找对应的行时不看，这时另用一份。
        let to_align = |lines: &[&str], side: Side| {
            let other = changed(&context.align_as, side);
            let lines = &other.as_deref().map_or_else(|| lines.to_vec(), lines_of)[..];
            let hidden = context.columns.as_ref().and_then(|c| c.hidden_to_align(side, lines));
            (hidden.is_some() || other.is_some()).then(|| keys(lines, side, &hidden))
        };
        let own = [to_align(&seen_left, Side::Left), to_align(&seen_right, Side::Right)];
        let apart = own.iter().any(Option::is_some);
        let [left_pairing, right_pairing] = [own[0].as_ref().unwrap_or(&left_keys), own[1].as_ref().unwrap_or(&right_keys)];
        let algorithm = match options.algorithm {
            DiffAlgorithm::Myers => Algorithm::Myers,
            DiffAlgorithm::Minimal => Algorithm::MyersMinimal,
            DiffAlgorithm::Histogram => Algorithm::Histogram,
        };
        // 两行之间 `l` 和 `r` 里的差异。
        let differences = |l: Range<u32>, r: Range<u32>| -> Vec<(Range<u32>, Range<u32>)> {
            let mut input = InternedInput::<&str>::default();
            input.update_before(left_pairing[range(&l)].iter().map(String::as_str));
            input.update_after(right_pairing[range(&r)].iter().map(String::as_str));
            let mut diff = Diff::compute(algorithm, &input);
            if options.indent_heuristic {
                diff.postprocess_lines(&input);
            } else {
                diff.postprocess_no_heuristic(&input);
            }
            let shift = |h: Range<u32>, by: u32| h.start + by..h.end + by;
            diff.hunks().map(|h| (shift(h.before, l.start), shift(h.after, r.start))).collect()
        };
        let code = context.comments.filter(|_| options.ignore_comments).map(|c| [c.strip(&seen_left), c.strip(&seen_right)]);
        let ignored = |l: &Range<u32>, r: &Range<u32>| {
            let blank = |lines: &[&str]| lines.iter().all(|l| l.trim().is_empty());
            let (a, b) = (&seen_left[range(l)], &seen_right[range(r)]);
            if options.ignore_blank_lines && blank(a) && blank(b) {
                return true;
            }
            // 文末多一个换行，表现为多一个空的最后一行。
            let last = |lines: &[&str], own: &Range<u32>, other: &Range<u32>| {
                other.is_empty() && own.len() == 1 && own.end as usize == lines.len() && lines[own.start as usize].is_empty()
            };
            if options.ignore_missing_trailing_eol && (last(&left, l, r) || last(&right, r, l)) {
                return true;
            }
            if options.ignore_line_breaks {
                let words = |lines: &[&str]| normalize(&lines.join(" "), options).split_whitespace().collect::<String>();
                let spaced = |lines: &[&str]| normalize(&lines.join(" "), options).split_whitespace().collect::<Vec<_>>().join(" ");
                let same = match options.whitespace {
                    Whitespace::IgnoreAll => words(a) == words(b),
                    _ => spaced(a) == spaced(b),
                };
                if same {
                    return true;
                }
            }
            if !context.rules.is_empty() {
                let rules = &context.rules;
                let kept = |lines: &[&str]| -> Vec<String> {
                    lines.iter().filter_map(|l| Some(normalize(&rules.apply(l)?, options).into_owned())).collect()
                };
                if kept(a) == kept(b) {
                    return true;
                }
            }
            code.as_ref().is_some_and(|[a, b]| {
                let kept = |lines: &[String]| -> Vec<String> {
                    let kept = lines.iter().map(|l| normalize(l.trim_end(), options).into_owned());
                    kept.filter(|l| !l.trim().is_empty()).collect()
                };
                kept(&a[range(l)]) == kept(&b[range(r)])
            })
        };

        // 差异块之前累计的行数。
        let mut row = 0;
        let mut left_end = 0;
        // 同步点把文件切成几段，各段自己比较。
        let mut from = [0, 0];
        let mut found = Vec::new();
        let counts = [left.len(), right.len()];
        for to in usable_sync(&context.sync, counts).into_iter().chain([counts.map(|n| n as u32)]) {
            found.extend(differences(from[0]..to[0], from[1]..to[1]));
            from = to;
        }
        if options.align_similar {
            found = found.into_iter().flat_map(|(l, r)| align(left_pairing, right_pairing, l, r)).collect();
        }
        if apart {
            // 对上了的行，连同刚才没看的列再比一次。
            let mut all: Vec<(Range<u32>, Range<u32>)> = Vec::new();
            let (mut l, mut r) = (0, 0);
            for (before, after) in found.into_iter().chain([(left.len() as u32..left.len() as u32, right.len() as u32..right.len() as u32)]) {
                let mut open = false;
                while l < before.start {
                    let differs = left_keys[l as usize] != right_keys[r as usize];
                    match all.last_mut() {
                        Some((a, b)) if differs && open => (a.end, b.end) = (l + 1, r + 1),
                        _ if differs => all.push((l..l + 1, r..r + 1)),
                        _ => {}
                    }
                    open = differs;
                    (l, r) = (l + 1, r + 1);
                }
                (l, r) = (before.end, after.end);
                if !before.is_empty() || !after.is_empty() {
                    all.push((before, after));
                }
            }
            found = all;
        }
        for (before, after) in found {
            row += before.start - left_end;
            let ignored = ignored(&before, &after);
            let hunk = Hunk { left: before.clone(), right: after.clone(), middle: 0..0, odd: Odd::All, row, ignored };
            row += hunk.rows();
            left_end = before.end;
            if options.inline && !ignored {
                let index = result.hunks.len();
                for (l, r) in before.clone().zip(after.clone()) {
                    let (a, b) = (left[l as usize], right[r as usize]);
                    if a.len() > MAX_INLINE_LINE || b.len() > MAX_INLINE_LINE {
                        continue;
                    }
                    let spans = inline_diff(a, b, options);
                    for (side, (line, spans)) in [(l, spans.0), (r, spans.1)].into_iter().enumerate() {
                        let hidden = hidden[side].as_ref().map_or(&[][..], |h| &h[line as usize]);
                        let seen = |s: &Range<u32>| !hidden.iter().any(|h| h.start < s.end && s.start < h.end);
                        result.inline[side].extend(
                            spans.into_iter().filter(seen).map(|columns| InlineSpan { line, columns, hunk: index }),
                        );
                    }
                }
            }
            result.hunks.push(hunk);
        }
        if options.moved_blocks {
            result.moves = find_moves(&result.hunks, &left_keys, &right_keys);
        }
        result.rows = row + (left.len() as u32 - left_end);
        result
    }

    /// 计入数量、参与跳转的差异数。
    pub fn significant(&self) -> usize {
        self.hunks.iter().filter(|h| !h.ignored).count()
    }

    /// 某一侧的行内差异，按位置排序。
    pub fn inline(&self, side: Side) -> &[InlineSpan] {
        &self.inline[side.index()]
    }

    /// 只看差异和前后 `context` 行时，要藏起来的行。
    ///
    /// 每一段相同的行至少留第一行：编辑器折叠时要有一行露在外面。
    pub fn skips(&self, context: u32) -> Vec<Skip> {
        let mut skips = Vec::new();
        let shown: Vec<&Hunk> = self.hunks.iter().filter(|h| !h.ignored).collect();
        // 没有差异时全部显示。
        if shown.is_empty() {
            return skips;
        }
        let [left, right, middle] = self.line_counts;
        let three = middle > 0;
        let end = Hunk { left: left..left, right: right..right, middle: middle..middle, odd: Odd::All, row: self.rows, ignored: false };
        let (mut l, mut r, mut m, mut row) = (0, 0, 0, 0);
        for (i, h) in shown.iter().copied().chain([&end]).enumerate() {
            let count = h.row - row;
            // 中间夹着被忽略的差异而且补了空行时，各栏行数对不上，这样的一段不藏。
            let same = h.left.start - l == count && h.right.start - r == count && (!three || h.middle.start - m == count);
            let head = if i == 0 { 1 } else { context.max(1) };
            let last = i == shown.len();
            // 文件末尾补的空行挂在最后一行下面，那一行不能藏。
            let hangs = !last && (h.left.start == left || h.right.start == right || three && h.middle.start == middle);
            let tail = if last { 0 } else { context.max(u32::from(hangs)) };
            if same && count > head + tail {
                let (from, to) = (head, count - tail);
                skips.push(Skip {
                    left: l + from..l + to,
                    right: r + from..r + to,
                    middle: if three { m + from..m + to } else { 0..0 },
                    rows: row + from..row + to,
                });
            }
            (l, r, m, row) = (h.left.end, h.right.end, h.middle.end, h.row + h.rows());
        }
        skips
    }

    /// 对齐后每一行上，各栏是第几行；补的空行是 `None`。按 [`Side::index`] 排。
    pub fn rows_of_lines(&self) -> Vec<[Option<u32>; 3]> {
        let mut rows = vec![[None; 3]; self.rows as usize];
        for side in [Side::Left, Side::Right, Side::Middle] {
            for line in 0..self.line_counts[side.index()] {
                if let Some(row) = rows.get_mut(self.row_of(side, line) as usize) {
                    row[side.index()] = Some(line);
                }
            }
        }
        rows
    }

    /// 藏起 `hidden` 里标出的各行。
    ///
    /// 每一栏的第一行总是留着：编辑器折叠时，藏起来的行上面要有一行露在外面。
    pub fn hide(&self, hidden: &[bool]) -> Vec<Skip> {
        let mut skips: Vec<Skip> = Vec::new();
        let mut next = [0; 3];
        for (row, lines) in self.rows_of_lines().into_iter().enumerate() {
            let from = next;
            for (next, line) in next.iter_mut().zip(lines) {
                *next = line.map_or(*next, |l| l + 1);
            }
            if !hidden[row] || lines.contains(&Some(0)) {
                continue;
            }
            let row = row as u32;
            match skips.last_mut().filter(|s| s.rows.end == row) {
                Some(skip) => (skip.left.end, skip.right.end, skip.middle.end, skip.rows.end) = (next[0], next[1], next[2], row + 1),
                None => skips.push(Skip { left: from[0]..next[0], right: from[1]..next[1], middle: from[2]..next[2], rows: row..row + 1 }),
            }
        }
        skips
    }

    /// `side` 第 `line` 行属于哪个移动的块。
    pub fn move_at(&self, side: Side, line: u32) -> Option<&Move> {
        self.moves.iter().find(|m| m.range(side).contains(&line))
    }

    /// `from` 的第 `line` 行在 `to` 里移到了哪一行。
    pub fn moved_line(&self, from: Side, line: u32, to: Side) -> Option<u32> {
        let same = |m: &&Move| m.range(from).contains(&line) && !m.range(to).is_empty();
        self.moves.iter().find(same).map(|m| m.range(to).start + line - m.range(from).start)
    }

    /// 某一侧要补的空行。
    pub fn ghosts(&self, side: Side) -> Vec<Ghost> {
        self.hunks
            .iter()
            .enumerate()
            .filter_map(|(hunk, h)| {
                let own = h.range(side);
                let rows = h.rows() - own.len() as u32;
                (rows > 0).then_some(Ghost { before_line: own.end, rows, hunk })
            })
            .collect()
    }

    /// `side` 第 `line` 行在对齐画面里的行号。
    pub fn row_of(&self, side: Side, line: u32) -> u32 {
        let after = self.hunks.partition_point(|h| h.range(side).start <= line);
        let Some(h) = after.checked_sub(1).map(|i| &self.hunks[i]) else {
            return line;
        };
        let own = h.range(side);
        if line < own.end {
            h.row + (line - own.start)
        } else {
            h.row + h.rows() + (line - own.end)
        }
    }

    /// 对齐后第 `row` 行上 `side` 的那一行；是补的空行时取它上面最近的一行。
    pub fn line_at(&self, side: Side, row: u32) -> u32 {
        let after = self.hunks.partition_point(|h| h.row <= row);
        let line = match after.checked_sub(1).map(|i| &self.hunks[i]) {
            None => row,
            Some(h) if row < h.row + h.rows() => {
                let own = h.range(side);
                (own.start + (row - h.row)).min(own.end.max(1) - 1).max(own.start.saturating_sub(1))
            }
            Some(h) => h.range(side).end + (row - h.row - h.rows()),
        };
        line.min(self.line_counts[side.index()].saturating_sub(1))
    }

    /// `side` 第 `line` 行所在的差异块。
    pub fn hunk_at(&self, side: Side, line: u32) -> Option<usize> {
        let after = self.hunks.partition_point(|h| h.range(side).start <= line);
        let i = after.checked_sub(1)?;
        self.hunks[i].range(side).contains(&line).then_some(i)
    }

    /// 从 `from`（不含）往后第一个满足 `keep` 的差异；`None` 表示从头开始。
    pub fn next(&self, from: Option<usize>, keep: impl Fn(&Hunk) -> bool) -> Option<usize> {
        let start = from.map_or(0, |i| i + 1);
        (start..self.hunks.len()).find(|&i| !self.hunks[i].ignored && keep(&self.hunks[i]))
    }

    /// 从 `from`（不含）往前第一个满足 `keep` 的差异；`None` 表示从末尾开始。
    pub fn previous(&self, from: Option<usize>, keep: impl Fn(&Hunk) -> bool) -> Option<usize> {
        let end = from.unwrap_or(self.hunks.len()).min(self.hunks.len());
        (0..end).rev().find(|&i| !self.hunks[i].ignored && keep(&self.hunks[i]))
    }

    /// 第 `hunk` 块在计数里排第几（从 1 开始）；被忽略的没有序号。
    pub fn ordinal(&self, hunk: usize) -> Option<usize> {
        let h = self.hunks.get(hunk)?;
        (!h.ignored).then(|| self.hunks[..=hunk].iter().filter(|h| !h.ignored).count())
    }
}

fn range(r: &Range<u32>) -> Range<usize> {
    r.start as usize..r.end as usize
}

/// 比较用的键：两行的键相同即视为相同。
pub(crate) fn normalize<'a>(line: &'a str, options: &Options) -> Cow<'a, str> {
    let spaced: Cow<'a, str> = match options.whitespace {
        Whitespace::Compare => Cow::Borrowed(line),
        Whitespace::IgnoreAll if !line.contains(char::is_whitespace) => Cow::Borrowed(line),
        Whitespace::IgnoreAll => line.chars().filter(|c| !c.is_whitespace()).collect(),
        Whitespace::IgnoreChanges => {
            let mut out = String::with_capacity(line.len());
            let mut space = false;
            for c in line.trim_end().chars() {
                if c.is_whitespace() {
                    space = true;
                    continue;
                }
                if std::mem::take(&mut space) {
                    out.push(' ');
                }
                out.push(c);
            }
            Cow::Owned(out)
        }
    };
    let counted: Cow<'a, str> = if options.ignore_numbers && spaced.contains(|c: char| c.is_ascii_digit()) {
        spaced.chars().filter(|c| !c.is_ascii_digit()).collect()
    } else {
        spaced
    };
    if options.ignore_case { Cow::Owned(counted.to_lowercase()) } else { counted }
}
