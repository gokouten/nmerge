//! 行过滤器和置换过滤器：只在这些地方不同的差异不算差异。

use std::borrow::Cow;

use regex::{NoExpand, Regex};

use crate::mark::Marker;

/// 一种可以不管的改动：`find` 换成 `with`。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Replacement {
    pub find: String,
    pub with: String,
    pub regex: bool,
    pub match_case: bool,
    pub whole_word: bool,
    pub enabled: bool,
}

impl Replacement {
    /// 正则表达式写错时是 `None`。
    pub fn pattern(&self) -> Option<Regex> {
        let marker = Marker { text: self.find.clone(), whole_word: self.whole_word, match_case: self.match_case, regex: self.regex, ..Marker::default() };
        marker.pattern()
    }
}

/// 比较时用的全部规则。
#[derive(Debug, Clone, Default)]
pub struct Rules {
    lines: Vec<Regex>,
    replacements: Vec<(Regex, Replacement)>,
}

impl PartialEq for Rules {
    fn eq(&self, other: &Rules) -> bool {
        self.lines.iter().map(Regex::as_str).eq(other.lines.iter().map(Regex::as_str))
            && self.replacements.iter().map(|r| &r.1).eq(other.replacements.iter().map(|r| &r.1))
    }
}

impl Rules {
    /// `lines` 是正则表达式，符合的行不管。写错的、空的和没启用的跳过。
    pub fn new<'a>(lines: impl IntoIterator<Item = &'a str>, replacements: &[Replacement]) -> Rules {
        let usable = replacements.iter().filter(|r| r.enabled && !r.find.is_empty());
        Rules {
            lines: lines.into_iter().filter(|l| !l.is_empty()).filter_map(|l| Regex::new(l).ok()).collect(),
            replacements: usable.filter_map(|r| Some((r.pattern()?, r.clone()))).collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.replacements.is_empty()
    }

    /// 这一行用来比较的样子；不管的行是 `None`。
    pub(crate) fn apply<'a>(&self, line: &'a str) -> Option<Cow<'a, str>> {
        if self.lines.iter().any(|r| r.is_match(line)) {
            return None;
        }
        let mut line = Cow::Borrowed(line);
        for (pattern, r) in &self.replacements {
            let replaced = match r.regex {
                true => pattern.replace_all(&line, r.with.as_str()),
                false => pattern.replace_all(&line, NoExpand(&r.with)),
            };
            if let Cow::Owned(new) = replaced {
                line = Cow::Owned(new);
            }
        }
        Some(line)
    }
}
