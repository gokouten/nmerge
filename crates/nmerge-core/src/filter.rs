//! 文件过滤器：`*.c;*.h;!*.obj;!.git\` 这样的掩码，加上条件。

use crate::condition::{Condition, Facts, OF_ITEMS};

/// 一条掩码：`*` 任意多个字符，`?` 一个字符，不分大小写。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Mask {
    pattern: Vec<char>,
    exclude: bool,
}

impl Mask {
    fn matches(&self, name: &[char]) -> bool {
        // 贪心匹配：遇到 `*` 记下位置，后面对不上就回来让它多吃一个字符。
        let (mut p, mut n, mut star) = (0, 0, None);
        while n < name.len() {
            match self.pattern.get(p) {
                Some('*') => {
                    star = Some((p, n));
                    p += 1;
                }
                Some(&c) if c == '?' || c == name[n] => {
                    p += 1;
                    n += 1;
                }
                _ => {
                    let Some((at, eaten)) = star else { return false };
                    star = Some((at, eaten + 1));
                    (p, n) = (at + 1, eaten + 1);
                }
            }
        }
        self.pattern[p..].iter().all(|c| *c == '*')
    }
}

/// 哪些文件和文件夹参加对比，写成 `*.c;*.h;!*.obj;!.git\|fe:Size < 1MB`。
///
/// `|` 隔开几组，每组都要通过；组里用 `;` 隔开几项，`!` 开头是排除，有一项包含的符合就行。
/// 末尾带 `\` 或 `/` 的掩码只管文件夹；`fe:` 后面是文件的条件，`de:` 后面是文件夹的。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    groups: Vec<Group>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Group {
    files: Rules,
    folders: Rules,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Rules {
    masks: Vec<Mask>,
    /// 条件，和是不是排除。
    conditions: Vec<(Condition, bool)>,
}

impl Filter {
    /// 写错的条件忽略掉。
    pub fn new(text: &str) -> Filter {
        Filter::read(text, &mut |_| {})
    }

    /// 有写错的条件时说明错在哪里。
    pub fn parse(text: &str) -> Result<Filter, String> {
        let mut wrong = None;
        let filter = Filter::read(text, &mut |e| wrong = wrong.take().or(Some(e)));
        wrong.map_or(Ok(filter), Err)
    }

    fn read(text: &str, wrong: &mut dyn FnMut(String)) -> Filter {
        let mut filter = Filter::default();
        for group in split(text, '|') {
            let mut rules = Group::default();
            for part in split(group, ';') {
                let (bare, exclude) = part.trim().strip_prefix('!').map_or((part.trim(), false), |p| (p, true));
                let condition = [("fe:", false), ("de:", true)].iter().find_map(|(prefix, folder)| {
                    bare.get(..prefix.len()).filter(|p| p.eq_ignore_ascii_case(prefix)).map(|_| (&bare[prefix.len()..], *folder))
                });
                if let Some((condition, folder)) = condition {
                    match Condition::parse(condition, OF_ITEMS) {
                        Ok(c) => rules.of(folder).conditions.push((c, exclude)),
                        Err(e) => wrong(e),
                    }
                    continue;
                }
                for word in part.split([',', ' ']).filter(|w| !w.is_empty()) {
                    let (word, exclude) = word.strip_prefix('!').map_or((word, false), |w| (w, true));
                    let (name, folder) = word.strip_suffix(['\\', '/']).map_or((word, false), |w| (w, true));
                    // 与 WinMerge 相同，`*.*` 也包括没有扩展名的文件。
                    let name = if name == "*.*" { "*" } else { name };
                    rules.of(folder).masks.push(Mask { pattern: lower(name), exclude });
                }
            }
            filter.groups.push(rules);
        }
        filter
    }

    /// 只看名字。
    pub fn takes_file(&self, name: &str) -> bool {
        self.groups.iter().all(|g| g.files.take(name, None))
    }

    pub fn takes_folder(&self, name: &str) -> bool {
        self.groups.iter().all(|g| g.folders.take(name, None))
    }

    /// 名字和条件都看。
    pub fn takes(&self, name: &str, is_folder: bool, facts: &Facts) -> bool {
        self.groups.iter().all(|g| if is_folder { &g.folders } else { &g.files }.take(name, Some(facts)))
    }
}

impl Filter {
    /// 是不是写明了不要它。文件夹这样被排除时，里面的也不要。
    pub fn excludes(&self, name: &str, is_folder: bool, facts: &Facts) -> bool {
        self.groups.iter().any(|g| if is_folder { &g.folders } else { &g.files }.excludes(name, facts))
    }
}

impl Group {
    fn of(&mut self, folder: bool) -> &mut Rules {
        if folder { &mut self.folders } else { &mut self.files }
    }
}

impl Rules {
    fn excludes(&self, name: &str, facts: &Facts) -> bool {
        let name = lower(name);
        self.masks.iter().any(|m| m.exclude && m.matches(&name)) || self.conditions.iter().any(|c| c.1 && c.0.holds(facts))
    }

    /// 有“包含”的项时至少要中一条，并且不能中任何“排除”的项。先看名字，免得白读文件。
    fn take(&self, name: &str, facts: Option<&Facts>) -> bool {
        let name = lower(name);
        let conditions = |exclude| self.conditions.iter().filter(move |c| c.1 == exclude);
        let named = |exclude| self.masks.iter().any(|m| m.exclude == exclude && m.matches(&name));
        let holds = |exclude| facts.is_some_and(|f| conditions(exclude).any(|c| c.0.holds(f)));
        let any = self.masks.iter().any(|m| !m.exclude) || facts.is_some() && conditions(false).next().is_some();
        !named(true) && (!any || named(false) || holds(false)) && !holds(true)
    }
}

/// 按 `at` 分开，引号里的不算；条件里的 `||` 也不算。
fn split(text: &str, at: char) -> Vec<&str> {
    let (mut parts, mut start, mut quoted, mut skip) = (Vec::new(), 0, false, false);
    for (i, c) in text.char_indices() {
        if skip {
            skip = false;
        } else if c == '"' {
            quoted = !quoted;
        } else if c == at && !quoted {
            if at == '|' && text[i + 1..].starts_with('|') {
                skip = true;
                continue;
            }
            parts.push(&text[start..i]);
            start = i + c.len_utf8();
        }
    }
    parts.push(&text[start..]);
    parts.retain(|p| !p.trim().is_empty());
    parts
}

fn lower(text: &str) -> Vec<char> {
    text.chars().flat_map(char::to_lowercase).collect()
}
