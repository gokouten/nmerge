//! 行内差异：先按单词比较，中日韩文字逐字比较；要细到字符时，再把不同的单词逐字符比一遍。

use std::ops::Range;

use imara_diff::{Algorithm, Diff, InternedInput};

use crate::compare::{Options, Whitespace, normalize};

/// 行内差异标到多细。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InlineLevel {
    Character,
    /// 空白隔开的算一个单词。
    Word,
    /// 空白和这些标点隔开的算一个单词。
    WordAndMarks(Marks),
}

/// 隔开单词的标点。只管 ASCII 里的，其他文字的标点总是隔开。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Marks(u128);

impl Marks {
    pub fn new(marks: &str) -> Marks {
        Marks(marks.chars().filter(|c| c.is_ascii_punctuation()).fold(0, |all, c| all | 1 << c as u32))
    }

    fn has(self, c: char) -> bool {
        c.is_ascii() && self.0 >> c as u32 & 1 == 1
    }
}

impl Default for Marks {
    /// 除下划线外的标点。
    fn default() -> Marks {
        Marks::new(".,:;?[](){}<=>`'!\"#$%&^~\\|@+-*/")
    }
}

impl std::fmt::Display for Marks {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        ('!'..='~').filter(|c| self.has(*c)).try_for_each(|c| write!(f, "{c}"))
    }
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Class {
    Word,
    Space,
    Single,
}

fn class(c: char, level: InlineLevel) -> Class {
    // 中日韩文字、假名、谚文没有空格分词，逐字成词。
    let cjk = matches!(c as u32,
        0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0x20000..=0x3FFFF);
    let mark = |marks: Marks| if c.is_ascii() { marks.has(c) } else { !c.is_alphanumeric() };
    if c.is_whitespace() {
        Class::Space
    } else if cjk {
        Class::Single
    } else {
        match level {
            InlineLevel::Character => Class::Single,
            InlineLevel::WordAndMarks(marks) if mark(marks) => Class::Single,
            _ => Class::Word,
        }
    }
}

struct Token<'a> {
    text: &'a str,
    columns: Range<u32>,
}

fn tokens<'a>(line: &'a str, options: &Options, level: InlineLevel) -> Vec<Token<'a>> {
    let mut out: Vec<(Class, Range<usize>, Range<u32>)> = Vec::new();
    let mut column = 0;
    for (at, c) in line.char_indices() {
        let kind = class(c, level);
        let end = at + c.len_utf8();
        let end_column = column + c.len_utf16() as u32;
        match out.last_mut() {
            Some((k, bytes, columns)) if *k == kind && kind != Class::Single => {
                bytes.end = end;
                columns.end = end_column;
            }
            _ => out.push((kind, at..end, column..end_column)),
        }
        column = end_column;
    }
    out.into_iter()
        .filter(|(k, ..)| *k != Class::Space || options.whitespace != Whitespace::IgnoreAll)
        .map(|(kind, bytes, columns)| {
            let same_space = kind == Class::Space && options.whitespace == Whitespace::IgnoreChanges;
            Token { text: if same_space { " " } else { &line[bytes] }, columns }
        })
        .collect()
}

/// 两行各自不同的片段（UTF-16 列）。
pub fn inline_diff(left: &str, right: &str, options: &Options) -> (Vec<Range<u32>>, Vec<Range<u32>>) {
    let (mut l, mut r): (Vec<_>, Vec<_>) = inline_pairs(left, right, options).into_iter().unzip();
    l.retain(|c| !c.is_empty());
    r.retain(|c| !c.is_empty());
    (l, r)
}

/// 两行里对应的不同片段；只有一侧多出来时，另一侧是空的，停在对应的位置上。
pub(crate) fn inline_pairs(left: &str, right: &str, options: &Options) -> Vec<(Range<u32>, Range<u32>)> {
    let level = options.inline_level;
    if level != InlineLevel::Character {
        return differ(&tokens(left, options, level), &tokens(right, options, level), options);
    }
    // 直接逐字符比，会在毫不相干的单词里凑出零碎的相同字母，所以先按单词分开。
    let words = InlineLevel::WordAndMarks(Marks::default());
    let found = differ(&tokens(left, options, words), &tokens(right, options, words), options);
    let (a, b) = (tokens(left, options, level), tokens(right, options, level));
    found.into_iter().flat_map(|(l, r)| refine(within(&a, &l), within(&b, &r), (l, r), options)).collect()
}

/// `tokens` 里落在 `columns` 内的。
fn within<'t, 'a>(tokens: &'t [Token<'a>], columns: &Range<u32>) -> &'t [Token<'a>] {
    let from = tokens.partition_point(|t| t.columns.start < columns.start);
    let to = tokens.partition_point(|t| t.columns.end <= columns.end);
    &tokens[from..to.max(from)]
}

/// 把一处不同再逐字符分开。
fn refine(a: &[Token], b: &[Token], whole: (Range<u32>, Range<u32>), options: &Options) -> Vec<(Range<u32>, Range<u32>)> {
    if a.is_empty() || b.is_empty() {
        return vec![whole];
    }
    let found = differ(a, b, options);
    let changed: u32 = found.iter().map(|(l, r)| (l.len() + r.len()) as u32).sum();
    let total = (whole.0.len() + whole.1.len()) as u32;
    // 改动的地方比相同的还多，就不算同一个单词改了几个字，只去掉两头相同的。
    if found.len() > 1 && changed * 2 > total {
        let (first, last) = (&found[0], &found[found.len() - 1]);
        return vec![(first.0.start..last.0.end, first.1.start..last.1.end)];
    }
    found
}

fn differ(a: &[Token], b: &[Token], options: &Options) -> Vec<(Range<u32>, Range<u32>)> {
    // 空白已由分词处理，这里只统一大小写。
    let case = Options { whitespace: Whitespace::Compare, ..*options };
    let keys = |tokens: &[Token]| -> Vec<String> {
        tokens.iter().map(|t| normalize(t.text, &case).into_owned()).collect()
    };
    let (a_keys, b_keys) = (keys(a), keys(b));
    let mut input = InternedInput::<&str>::default();
    input.update_before(a_keys.iter().map(String::as_str));
    input.update_after(b_keys.iter().map(String::as_str));
    // 一行的词不多，用最短编辑结果。
    let diff = Diff::compute(Algorithm::MyersMinimal, &input);
    diff.hunks().map(|h| (columns(a, h.before), columns(b, h.after))).collect()
}

fn columns(tokens: &[Token], range: Range<u32>) -> Range<u32> {
    let (from, to) = (range.start as usize, range.end as usize);
    match tokens[from..to] {
        [] => {
            let at = match from {
                0 => tokens.first().map_or(0, |t| t.columns.start),
                n => tokens[n - 1].columns.end,
            };
            at..at
        }
        ref some => some[0].columns.start..some[some.len() - 1].columns.end,
    }
}
