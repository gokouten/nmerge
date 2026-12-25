//! 在文本里找要标出的字，以及一个名字是在哪里定义的。

use std::ops::Range;

use regex::{Regex, RegexBuilder};

/// 一种标记：找到的字都用 `color` 作底色。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Marker {
    pub text: String,
    pub color: u32,
    pub whole_word: bool,
    pub match_case: bool,
    pub regex: bool,
    pub enabled: bool,
}

impl Marker {
    /// 正则表达式写错时是 `None`。
    pub fn pattern(&self) -> Option<Regex> {
        let text = if self.regex { self.text.clone() } else { regex::escape(&self.text) };
        let text = if self.whole_word { format!(r"\b(?:{text})\b") } else { text };
        RegexBuilder::new(&text).case_insensitive(!self.match_case).multi_line(true).build().ok()
    }

    /// 找到的位置：行号和 UTF-16 列。最多 `limit` 个，跨行的不算。
    pub fn find(&self, text: &str, limit: usize) -> Vec<(u32, Range<u32>)> {
        if !self.enabled || self.text.is_empty() {
            return Vec::new();
        }
        let Some(pattern) = self.pattern() else { return Vec::new() };
        let mut found = Vec::new();
        for (row, line) in text.split('\n').enumerate() {
            for hit in pattern.find_iter(line).filter(|h| !h.is_empty()) {
                if found.len() == limit {
                    return found;
                }
                let start = utf16(&line[..hit.start()]);
                found.push((row as u32, start..start + utf16(hit.as_str())));
            }
        }
        found
    }
}

fn utf16(text: &str) -> u32 {
    text.encode_utf16().count() as u32
}

/// 第 `line` 行第 `column` 列（UTF-16）处的名字；光标紧跟在名字后面也算。
pub fn word_at(text: &str, line: u32, column: u32) -> Option<&str> {
    let line = text.split('\n').nth(line as usize)?;
    let mut at = 0;
    let part = |c: char| c.is_alphanumeric() || c == '_';
    let mut start = None;
    for (byte, c) in line.char_indices().chain([(line.len(), ' ')]) {
        match (part(c), start) {
            (true, None) => start = Some((byte, at)),
            (false, Some((from, column_from))) => {
                if (column_from..=at).contains(&column) {
                    return Some(&line[from..byte]);
                }
                start = None;
            }
            _ => {}
        }
        at += c.len_utf16() as u32;
    }
    None
}

/// `name` 在 `text` 里定义在哪：行号和列。看的是常见语言的写法，不分析语法，所以可能认错。
/// 有几处时取 `after` 行之后的第一处，再没有就从头取。
pub fn definition(text: &str, name: &str, after: u32) -> Option<(u32, u32)> {
    let name = regex::escape(name);
    // 关键字加名字；C 一类语言的“类型 名字(…) {”；“名字 = function”或箭头函数。
    let keywords = "fn|func|fun|function|def|class|struct|enum|union|trait|interface|type|typedef|mod|module|namespace|\
                    protocol|extension|impl|macro_rules!|const|static|let|var|val|#\\s*define|sub|object|record";
    let pattern = format!(
        r"(?m)^[^\n/]*?\b?(?:{keywords})\s+(?:mut\s+|\([^)]*\)\s*)?(?P<a>{name})\b|^\s*(?:[\w:<>,&*\[\]~]+\s+)+[*&]*(?:\w+::)?(?P<b>{name})\s*\([^;]*$|^\s*(?:(?:async|static|public|private)\s+)*(?P<c>{name})\s*(?:\([^;=]*\)\s*\{{|[:=]\s*(?:async\s*)?(?:function|\([^)]*\)\s*=>))"
    );
    let pattern = Regex::new(&pattern).ok()?;
    let not_definition = Regex::new(r"^\s*(?:return|else|new|throw|case|await|delete|goto)\b").ok()?;
    let mut first = None;
    for (row, line) in text.split('\n').enumerate() {
        let Some(hit) = pattern.captures(line).filter(|_| !not_definition.is_match(line)) else { continue };
        let at = hit.name("a").or(hit.name("b")).or(hit.name("c"))?;
        let place = (row as u32, utf16(&line[..at.start()]));
        if place.0 > after {
            return Some(place);
        }
        first = first.or(Some(place));
    }
    first
}
