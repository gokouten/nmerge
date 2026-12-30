//! 行过滤器：只看符合条件的行。
//!
//! 几组用两边带空格的 `|` 隔开，都要符合；`!` 开头是不要。一组可以是普通文字、`/正则/`、
//! `le:` 开头的条件，或者对找到的行再加工的 `context:3`、`first:5`、`last:5`、`after:5`。

use regex::{Regex, RegexBuilder};

use crate::{
    Comparison, Eol, Eols, Side,
    condition::{Condition, Subject, Value},
};
use crate::lang::fill;

const OF_LINES: &[&str] = &[
    "Line", "Length", "WordCount", "LineNumber", "Different", "Identical", "Trivial", "Exists", "Missing", "Moved",
    "Bookmarked", "EOL", "Column1", "Column2", "Column3", "Column4", "Column5", "Column6", "Column7", "Column8",
    "Column9", "Column10",
];

#[derive(Clone, Debug)]
enum Rule {
    /// 小写的文字。
    Words(String),
    Regex(Regex),
    Condition(Condition),
}

/// 找到以后再加工。
#[derive(Clone, Copy, Debug)]
enum Refine {
    Context(usize),
    First(usize),
    Last(usize),
    After(usize),
}

#[derive(Clone, Debug, Default)]
pub struct LineFilter {
    /// 规则，和是不是不要。
    rules: Vec<(Rule, bool)>,
    refine: Vec<Refine>,
}

/// 过滤时要看的东西，各栏的按 [`Side::index`] 排。
pub struct Lines<'a> {
    pub comparison: &'a Comparison,
    pub texts: [&'a [&'a str]; 3],
    pub eols: &'a [Eols; 3],
    pub bookmarks: [Vec<u32>; 3],
    /// 表格里一格的文字：哪一栏、第几行、第几列（从 0 数）。
    pub cell: &'a dyn Fn(Side, u32, u32) -> Option<String>,
}

impl LineFilter {
    pub fn parse(text: &str) -> Result<LineFilter, String> {
        let mut filter = LineFilter::default();
        for part in groups(text) {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            if let Some(refine) = refine(part)? {
                filter.refine.push(refine);
                continue;
            }
            let (bare, exclude) = part.strip_prefix('!').filter(|p| !p.is_empty()).map_or((part, false), |p| (p, true));
            let rule = if let Some(condition) = bare.strip_prefix("le:") {
                Rule::Condition(Condition::parse(condition, OF_LINES)?)
            } else if let Some(pattern) = bare.strip_prefix('/').and_then(|p| p.strip_suffix('/')).filter(|p| !p.is_empty()) {
                let made = RegexBuilder::new(pattern).case_insensitive(true).build();
                Rule::Regex(made.map_err(|_| fill!("正则表达式不对：{pattern}", pattern))?)
            } else {
                Rule::Words(bare.to_lowercase())
            };
            filter.rules.push((rule, exclude));
        }
        Ok(filter)
    }

    pub fn is_empty(&self) -> bool {
        self.rules.is_empty() && self.refine.is_empty()
    }

    /// 对齐后的每一行要不要留下。
    pub fn keeps(&self, lines: &Lines) -> Vec<bool> {
        let comparison = lines.comparison;
        let mut hunks = comparison.hunks.iter().peekable();
        let rows = comparison.rows_of_lines().into_iter().enumerate();
        let mut kept: Vec<bool> = rows.map(|(row, places)| {
            while hunks.next_if(|h| h.row + h.rows() <= row as u32).is_some() {}
            let hunk = hunks.peek().filter(|h| h.row <= row as u32);
            let status = hunk.map(|h| h.ignored);
            let row = Row { lines, places, status };
            self.rules.iter().all(|(rule, exclude)| row.fits(rule) != *exclude)
        }).collect();
        for refine in &self.refine {
            refine.apply(&mut kept);
        }
        kept
    }
}

/// 按两边带空格的 `|` 分开；引号里的不算。
fn groups(text: &str) -> Vec<&str> {
    let mut quoted = false;
    let mut parts = Vec::new();
    let (bytes, mut from) = (text.as_bytes(), 0);
    for (i, b) in bytes.iter().enumerate() {
        // 普通文字里可以有落单的引号，只有条件里的才配对。
        quoted ^= *b == b'"' && text[from..].trim_start().trim_start_matches('!').starts_with("le:");
        if *b == b'|' && !quoted && i > 0 && bytes[i - 1] == b' ' && bytes.get(i + 1) == Some(&b' ') {
            parts.push(&text[from..i]);
            from = i + 1;
            quoted = false;
        }
    }
    parts.push(&text[from..]);
    parts
}

fn refine(part: &str) -> Result<Option<Refine>, String> {
    let kinds: [(&str, fn(usize) -> Refine); 4] =
        [("context:", Refine::Context), ("first:", Refine::First), ("last:", Refine::Last), ("after:", Refine::After)];
    let Some((count, make)) = kinds.iter().find_map(|(name, make)| Some((part.strip_prefix(name)?, make))) else { return Ok(None) };
    count.trim().parse().map(|n| Some(make(n))).map_err(|_| fill!("“{part}”后面要写数字", part))
}

impl Refine {
    fn apply(self, kept: &mut [bool]) {
        let found: Vec<usize> = (0..kept.len()).filter(|&i| kept[i]).collect();
        let from_end = |n: usize| found.len().saturating_sub(n);
        let stay = match self {
            Refine::First(n) => 0..n.min(found.len()),
            Refine::Last(n) => from_end(n)..found.len(),
            Refine::After(n) => n.min(found.len())..found.len(),
            Refine::Context(n) => {
                let mut filled = 0;
                for at in found {
                    let to = (at + n + 1).min(kept.len());
                    let from = at.saturating_sub(n).max(filled).min(to);
                    kept[from..to].fill(true);
                    filled = to;
                }
                return;
            }
        };
        for (nth, at) in found.into_iter().enumerate() {
            kept[at] = stay.contains(&nth);
        }
    }
}

/// 对齐后的一行。
struct Row<'a> {
    lines: &'a Lines<'a>,
    places: [Option<u32>; 3],
    /// 在一处差异里时，它是不是被忽略。
    status: Option<bool>,
}

impl Row<'_> {
    fn line(&self, side: Side) -> Option<&str> {
        self.lines.texts[side.index()].get(self.places[side.index()]? as usize).copied()
    }

    /// 没有写明哪一栏时，有一栏符合就算。
    fn fits(&self, rule: &Rule) -> bool {
        let any = |fits: &dyn Fn(&str) -> bool| self.sides().into_iter().filter_map(|s| self.line(s)).any(fits);
        match rule {
            Rule::Words(words) => any(&|l| l.to_lowercase().contains(words)),
            Rule::Regex(regex) => any(&|l| regex.is_match(l)),
            Rule::Condition(condition) => condition.holds(self),
        }
    }
}

impl Subject for Row<'_> {
    fn sides(&self) -> Vec<Side> {
        Side::all(self.lines.comparison.line_counts[Side::Middle.index()] > 0).to_vec()
    }

    fn property(&self, side: Side, name: &str) -> Value {
        // 整行的事，哪一栏都一样。
        match name {
            "Different" => return Value::Flag(self.status == Some(false)),
            "Trivial" => return Value::Flag(self.status == Some(true)),
            "Identical" => return Value::Flag(self.status.is_none()),
            _ => {}
        }
        let place = self.places[side.index()];
        match name {
            "Exists" => return Value::Flag(place.is_some()),
            "Missing" => return Value::Flag(place.is_none()),
            _ => {}
        }
        let (Some(line), Some(place)) = (self.line(side), place) else { return Value::Missing };
        match name {
            "Line" => Value::Text(line.to_owned()),
            "Length" => Value::Number(line.chars().count() as f64),
            "WordCount" => Value::Number(line.split_whitespace().count() as f64),
            "LineNumber" => Value::Number(f64::from(place + 1)),
            "Moved" => Value::Flag(self.lines.comparison.move_at(side, place).is_some()),
            "Bookmarked" => Value::Flag(self.lines.bookmarks[side.index()].contains(&place)),
            // 最后一行没有换行。
            "EOL" if place as usize + 1 == self.lines.texts[side.index()].len() => Value::Text(String::new()),
            "EOL" => Value::Text(match self.lines.eols[side.index()].of_line(place as usize) {
                Eol::CrLf => "CRLF",
                Eol::Lf => "LF",
                Eol::Cr => "CR",
            }.to_owned()),
            _ => {
                let column = name.strip_prefix("Column").and_then(|n| n.parse::<u32>().ok());
                column.and_then(|c| (self.lines.cell)(side, place, c - 1)).map_or(Value::Missing, Value::Text)
            }
        }
    }
}
