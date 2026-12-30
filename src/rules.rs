//! 行过滤器和置换过滤器的设置：哪些行、哪些改动不用管。

use std::sync::Arc;

use nmerge_core::{Replacement, Rules, Side, inline_pairs, lines_of};

use crate::store::Store;
use nmerge_core::lang::{fill, tr};

#[derive(Clone, PartialEq, Default)]
pub struct RuleSettings {
    pub lines_on: bool,
    /// 正则表达式和它启用没有。
    pub lines: Vec<(bool, String)>,
    pub pairs_on: bool,
    pub pairs: Vec<Replacement>,
    ready: Arc<Rules>,
}

impl RuleSettings {
    /// 改过以后调用，之后的比较才用上。
    pub fn compile(&mut self) {
        let lines = self.lines.iter().filter(|l| self.lines_on && l.0).map(|l| l.1.as_str());
        self.ready = Arc::new(Rules::new(lines, if self.pairs_on { &self.pairs } else { &[] }));
    }

    pub fn ready(&self) -> Arc<Rules> {
        self.ready.clone()
    }

    pub fn describe(&self) -> Vec<(&'static str, String)> {
        let mut all = vec![("line_filters", self.lines_on.to_string()), ("replacements", self.pairs_on.to_string())];
        all.extend(self.lines.iter().map(|(on, text)| ("line_filter", format!("{},{text}", u8::from(*on)))));
        all.extend(self.pairs.iter().map(|r| {
            let flags = [r.enabled, r.regex, r.match_case, r.whole_word].map(|on| if on { '1' } else { '0' });
            // 两段文字里什么都可能有，所以先写明第一段多长。
            ("replacement", format!("{},{},{}{}", flags.iter().collect::<String>(), r.find.len(), r.find, r.with))
        }));
        all
    }

    pub fn restore(&mut self, name: &str, value: &str) {
        match name {
            "line_filters" => self.lines_on = value == "true",
            "replacements" => self.pairs_on = value == "true",
            "line_filter" => self.lines.extend(value.split_once(',').map(|(on, text)| (on == "1", text.to_owned()))),
            "replacement" => self.pairs.extend(parse(value)),
            _ => {}
        }
    }
}

fn parse(value: &str) -> Option<Replacement> {
    let mut parts = value.splitn(3, ',');
    let flags: Vec<bool> = parts.next()?.chars().map(|c| c == '1').collect();
    let [enabled, regex, match_case, whole_word] = flags[..] else { return None };
    let length = parts.next()?.parse().ok()?;
    let (find, with) = parts.next()?.split_at_checked(length)?;
    Some(Replacement { find: find.to_owned(), with: with.to_owned(), enabled, regex, match_case, whole_word })
}

impl Store {
    /// 选中的文字加到过滤器栏里，只看有它的行。
    pub fn add_to_display_filter(&self) {
        let Some(text) = self.chosen_text() else { return };
        let old = self.filter.get_untracked();
        let part = format!("le:contains(Line, \"{}\")", text.replace('\\', "\\\\").replace('"', "\\\""));
        self.view.update(|v| v.filter_bar = true);
        let _ = self.narrow(if old.is_empty() { part } else { format!("{old} | {part}") });
    }

    /// 以后不管有选中文字的行。
    pub fn add_to_line_filters(&self) {
        let Some(text) = self.chosen_text() else { return };
        self.app.shared.rules.update(|r| {
            r.lines_on = true;
            r.lines.push((true, nmerge_core::escape(&text)));
            r.compile();
        });
        self.say(fill!("有“{text}”的行不再算差异", text));
    }

    /// 以后不管光标所在的这种改动。
    pub fn add_to_replacements(&self) {
        let compared = self.fresh();
        let side = self.active.get_untracked();
        let (line, column) = self.pane(side).caret.get_untracked();
        let found = compared.comparison.hunk_at(side, line).and_then(|i| {
            let h = &compared.comparison.hunks[i];
            // 三栏时和旁边那一栏比。
            let other = self.beside(side, true).or_else(|| self.beside(side, false))?;
            let row = line.checked_sub(h.range(side).start)?;
            let there = Some(h.range(other).start + row).filter(|l| *l < h.range(other).end)?;
            let text = |s: Side, line: u32| lines_of(&compared.source.texts[s.index()])[line as usize].to_owned();
            let (own, theirs) = (text(side, line), text(other, there));
            let options = &compared.source.options;
            let pairs = inline_pairs(&own, &theirs, options);
            let near = pairs.iter().find(|(own, _)| own.start <= column && column <= own.end).or(pairs.first())?;
            let (own, theirs) = (cut(&own, &near.0), cut(&theirs, &near.1));
            // 只有一边多出来的字，写成“换成空的”。
            Some(if own.is_empty() || side == Side::Right && !theirs.is_empty() { (theirs, own) } else { (own, theirs) })
        });
        let Some((find, with)) = found else { return self.say(tr("光标不在行内差异上")) };
        self.say(fill!("“{find}”改成“{with}”不再算差异", find, with));
        self.app.shared.rules.update(|r| {
            r.pairs_on = true;
            r.pairs.push(Replacement { find, with, match_case: true, enabled: true, ..Replacement::default() });
            r.compile();
        });
    }

    /// 活动窗格选中的文字，跨行时只要第一行；没有选中就说一声。
    fn chosen_text(&self) -> Option<String> {
        let text = self.pane(self.active.get_untracked()).focused().map(|a| a.selected_text()).unwrap_or_default();
        let line = text.lines().find(|l| !l.trim().is_empty()).map(str::to_owned);
        if line.is_none() {
            self.say(tr("先选中一段文字"));
        }
        line
    }
}

/// 按 UTF-16 列截取。
fn cut(line: &str, columns: &std::ops::Range<u32>) -> String {
    let units: Vec<u16> = line.encode_utf16().skip(columns.start as usize).take(columns.len()).collect();
    String::from_utf16_lossy(&units)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_survive_saving() {
        let pair = Replacement { find: "a,1=é".into(), with: ",b".into(), regex: true, enabled: true, ..Replacement::default() };
        let old = RuleSettings { lines_on: true, lines: vec![(true, "^a,b".into()), (false, String::new())], pairs: vec![pair], ..RuleSettings::default() };
        let mut new = RuleSettings::default();
        for (name, value) in old.describe() {
            new.restore(name, &value);
        }
        assert_eq!((new.lines_on, new.pairs_on), (true, false));
        assert_eq!((&new.lines, &new.pairs), (&old.lines, &old.pairs));
        assert!(parse("1111,99,ab").is_none());
    }
}
