//! 文件过滤器：`*.c;*.h;!*.obj;!.git\` 这样的掩码，加上条件。

use regex::{Regex, RegexBuilder};

use crate::condition::{Condition, Facts, OF_ITEMS};
use crate::lang::fill;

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
/// `[F:名字]` 用一份过滤器文件，见 [`FilterFile`]。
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
    /// 用到的过滤器文件，和是不是排除。
    files: Vec<(FileRules, bool)>,
}

/// 一份过滤器文件：名字，和文件里的内容。
///
/// 写法照 WinMerge 的 `.flt`：每行 `名字: 值`，`##` 后面是注释。`def: include` 是除了列出的
/// 都要，`def: exclude` 是只要列出的；`f:`、`d:` 是文件名、文件夹名的正则，`f!:`、`d!:` 是例外，
/// `fe:`、`de:` 是条件。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FilterFile {
    pub name: String,
    pub text: String,
}

impl FilterFile {
    /// `title` 是文件里没写名字时用的。
    pub fn new(title: &str, text: String) -> FilterFile {
        let name = lines(&text).find(|(key, _)| key == "name").map_or(title, |(_, value)| value).to_owned();
        FilterFile { name, text }
    }

    pub fn about(&self) -> &str {
        lines(&self.text).find(|(key, _)| key == "desc").map_or("", |(_, value)| value)
    }

    /// 文件的规则和文件夹的规则。写错的行跳过，交给 `wrong`。
    fn rules(&self, wrong: &mut dyn FnMut(String)) -> [FileRules; 2] {
        let mut both = [FileRules::default(), FileRules::default()];
        for (key, value) in lines(&self.text) {
            let folder = usize::from(key.starts_with('d'));
            let error = match key.as_str() {
                "def" => {
                    both.iter_mut().for_each(|r| r.only = value.eq_ignore_ascii_case("exclude"));
                    continue;
                }
                "f" | "d" | "f!" | "d!" => match RegexBuilder::new(value).case_insensitive(true).build() {
                    Ok(regex) => {
                        both[folder].patterns.push((Pattern(regex), key.ends_with('!')));
                        continue;
                    }
                    Err(_) => fill!("正则表达式不对：{value}", value),
                },
                "fe" | "de" => match Condition::parse(value, OF_ITEMS) {
                    Ok(condition) => {
                        both[folder].conditions.push(condition);
                        continue;
                    }
                    Err(e) => e,
                },
                _ => continue,
            };
            wrong(fill!("过滤器“{0}”里{error}", error, [self.name]));
        }
        both
    }
}

/// 过滤器文件的每一行：小写的名字和值。
fn lines(text: &str) -> impl Iterator<Item = (String, &str)> {
    text.trim_start_matches('\u{feff}').lines().filter_map(|line| {
        // 正则里的 `#` 前面没有空白，注释的有。
        let line = if line.trim_start().starts_with("##") { "" } else { line.split_once(" ##").map_or(line, |(l, _)| l) };
        let (key, value) = line.split_once(':')?;
        Some((key.trim().to_lowercase(), value.trim()))
    })
}

#[derive(Clone, Debug)]
struct Pattern(Regex);

impl PartialEq for Pattern {
    fn eq(&self, other: &Pattern) -> bool {
        self.0.as_str() == other.0.as_str()
    }
}

impl Eq for Pattern {}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct FileRules {
    /// 只要列出的；否则是不要列出的。
    only: bool,
    /// 正则，和是不是例外。
    patterns: Vec<(Pattern, bool)>,
    conditions: Vec<Condition>,
}

impl FileRules {
    fn take(&self, name: &str, folder: bool, facts: Option<&Facts>) -> bool {
        // 文件夹的写法常以 `\\` 开头，前面有没有它都试一次。
        let hit = |p: &Pattern| p.0.is_match(name) || folder && p.0.is_match(&format!("\\{name}"));
        let any = |except| self.patterns.iter().any(|p| p.1 == except && hit(&p.0));
        // 只看名字时，条件说不准，先留着。
        let holds = || match facts {
            Some(facts) => self.conditions.iter().any(|c| c.holds(facts)),
            None => self.only && !self.conditions.is_empty(),
        };
        // “只要列出的”没有写文件夹时，文件夹都要进去看。
        if self.only && folder && self.patterns.is_empty() && self.conditions.is_empty() {
            return true;
        }
        ((any(false) || holds()) && !any(true)) == self.only
    }
}

impl Filter {
    /// 写错的条件忽略掉。
    pub fn new(text: &str) -> Filter {
        Filter::with(text, &[])
    }

    /// 可以用 `files` 里的过滤器文件。
    pub fn with(text: &str, files: &[FilterFile]) -> Filter {
        Filter::read(text, files, &mut |_| {})
    }

    /// 有写错的条件时说明错在哪里。
    pub fn parse(text: &str, files: &[FilterFile]) -> Result<Filter, String> {
        let mut wrong = None;
        let filter = Filter::read(text, files, &mut |e| wrong = wrong.take().or(Some(e)));
        wrong.map_or(Ok(filter), Err)
    }

    fn read(text: &str, files: &[FilterFile], wrong: &mut dyn FnMut(String)) -> Filter {
        let mut filter = Filter::default();
        for group in split(text, '|') {
            let mut rules = Group::default();
            for part in split(group, ';') {
                let (bare, exclude) = part.trim().strip_prefix('!').map_or((part.trim(), false), |p| (p, true));
                let condition = [("fe:", false), ("de:", true)].iter().find_map(|(prefix, folder)| {
                    bare.get(..prefix.len()).filter(|p| p.eq_ignore_ascii_case(prefix)).map(|_| (&bare[prefix.len()..], *folder))
                });
                if let Some(name) = bare.strip_prefix("[F:").and_then(|n| n.strip_suffix(']')) {
                    match files.iter().find(|f| f.name.eq_ignore_ascii_case(name.trim())) {
                        Some(file) => {
                            let [of_files, of_folders] = file.rules(wrong);
                            rules.files.files.push((of_files, exclude));
                            rules.folders.files.push((of_folders, exclude));
                        }
                        None => wrong(fill!("没有叫“{name}”的过滤器", name)),
                    }
                    continue;
                }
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
        self.groups.iter().all(|g| g.files.take(name, false, None))
    }

    pub fn takes_folder(&self, name: &str) -> bool {
        self.groups.iter().all(|g| g.folders.take(name, true, None))
    }

    /// 名字和条件都看。
    pub fn takes(&self, name: &str, is_folder: bool, facts: &Facts) -> bool {
        self.groups.iter().all(|g| if is_folder { &g.folders } else { &g.files }.take(name, is_folder, Some(facts)))
    }
}

impl Filter {
    /// 是不是写明了不要它。文件夹这样被排除时，里面的也不要。
    pub fn excludes(&self, name: &str, is_folder: bool, facts: &Facts) -> bool {
        self.groups.iter().any(|g| if is_folder { &g.folders } else { &g.files }.excludes(name, is_folder, facts))
    }
}

impl Group {
    fn of(&mut self, folder: bool) -> &mut Rules {
        if folder { &mut self.folders } else { &mut self.files }
    }
}

impl Rules {
    fn excludes(&self, name: &str, folder: bool, facts: &Facts) -> bool {
        let file = |(rules, exclude): &(FileRules, bool)| rules.take(name, folder, Some(facts)) == *exclude;
        if self.files.iter().any(|f| (f.1 || !f.0.only) && file(f)) {
            return true;
        }
        let name = lower(name);
        self.masks.iter().any(|m| m.exclude && m.matches(&name)) || self.conditions.iter().any(|c| c.1 && c.0.holds(facts))
    }

    /// 有“包含”的项时至少要中一条，并且不能中任何“排除”的项。先看名字，免得白读文件。
    fn take(&self, name: &str, folder: bool, facts: Option<&Facts>) -> bool {
        let file = |exclude| self.files.iter().any(|f| f.1 == exclude && f.0.take(name, folder, facts));
        let (in_file, out_file) = (file(false), file(true));
        let name = lower(name);
        let conditions = |exclude| self.conditions.iter().filter(move |c| c.1 == exclude);
        let named = |exclude| self.masks.iter().any(|m| m.exclude == exclude && m.matches(&name));
        let holds = |exclude| facts.is_some_and(|f| conditions(exclude).any(|c| c.0.holds(f)));
        let any = self.files.iter().any(|f| !f.1) || self.masks.iter().any(|m| !m.exclude) || facts.is_some() && conditions(false).next().is_some();
        !named(true) && !out_file && (!any || in_file || named(false) || holds(false)) && !holds(true)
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
