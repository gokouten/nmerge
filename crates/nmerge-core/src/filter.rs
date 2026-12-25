//! 文件过滤器：`*.c;*.h;!*.obj;!.git\` 这样的掩码。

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

/// 哪些文件和文件夹参加对比。末尾带 `\` 或 `/` 的掩码只管文件夹。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    files: Vec<Mask>,
    folders: Vec<Mask>,
}

impl Filter {
    pub fn new(text: &str) -> Filter {
        let mut filter = Filter::default();
        for word in text.split([';', ',', '|', ' ']).filter(|w| !w.is_empty()) {
            let (word, exclude) = word.strip_prefix('!').map_or((word, false), |w| (w, true));
            let (name, folder) = word.strip_suffix(['\\', '/']).map_or((word, false), |w| (w, true));
            // 与 WinMerge 相同，`*.*` 也包括没有扩展名的文件。
            let name = if name == "*.*" { "*" } else { name };
            let mask = Mask { pattern: lower(name), exclude };
            if folder { filter.folders.push(mask) } else { filter.files.push(mask) }
        }
        filter
    }

    pub fn takes_file(&self, name: &str) -> bool {
        takes(&self.files, name)
    }

    pub fn takes_folder(&self, name: &str) -> bool {
        takes(&self.folders, name)
    }
}

/// 有“包含”掩码时至少要中一条，并且不能中任何“排除”掩码。
fn takes(masks: &[Mask], name: &str) -> bool {
    let name = lower(name);
    let hit = |exclude| masks.iter().any(|m| m.exclude == exclude && m.matches(&name));
    let any = masks.iter().any(|m| !m.exclude);
    (!any || hit(false)) && !hit(true)
}

fn lower(text: &str) -> Vec<char> {
    text.chars().flat_map(char::to_lowercase).collect()
}
