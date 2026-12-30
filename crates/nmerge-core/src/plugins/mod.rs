//! 插件：比较以前把文件解成文字、把不想看的部分抹掉，或者改写选中的文字。
//!
//! 自带的写在 [`text`] 和 [`unpack`] 里；用户可以另加，用命令行调别的程序，或把几个插件串起来。

mod text;
mod unpack;

use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering::Relaxed},
};

use crate::{Filter, Side, TextFile};
use crate::lang::{fill, tr, tr_or};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PluginKind {
    /// 打开文件时先把它变成文字。
    Unpack,
    /// 比较时用变过的文字，画面上仍是原文。
    Prediff,
    /// 只在找哪一行对着哪一行时用变过的文字。
    Align,
    /// 改写正在编辑的文字。
    Edit,
}

impl PluginKind {
    pub const ALL: [PluginKind; 4] = [PluginKind::Unpack, PluginKind::Prediff, PluginKind::Align, PluginKind::Edit];

    /// 结果的行数必须和原文一样，否则对不上画面里的行。
    fn keeps_lines(self) -> bool {
        matches!(self, PluginKind::Prediff | PluginKind::Align)
    }
}

/// 插件怎样工作。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Work {
    /// 自带的，按名字找。
    Own,
    /// 调别的程序。`${SRC_FILE}` 是来源，`${DST_FILE}` 是结果写到哪里（不写就取它打印的），`${*}` 是参数。
    Program(String),
    /// 几个插件串起来，`${*}` 是参数。
    Pipeline(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plugin {
    /// 流水线里用的名字，不含空格。
    pub name: String,
    pub title: String,
    pub about: String,
    pub kinds: Vec<PluginKind>,
    /// 自动使用时，适合哪些文件。
    pub files: String,
    /// 默认的参数。
    pub arguments: String,
    pub needs_arguments: bool,
    /// 打开自动时，遇到适合的文件就用。
    pub automatic: bool,
    pub work: Work,
}

/// 一个文件该用哪个插件。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Choice {
    /// 看设置：打开了自动，就按文件名找。
    #[default]
    Automatic,
    Nothing,
    /// 指定的流水线。
    Use(String),
}

/// 一组文件各种插件的选择。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choices {
    pub unpack: Choice,
    pub prediff: Choice,
    pub align: Choice,
}

impl Choices {
    pub fn of(&self, kind: PluginKind) -> &Choice {
        match kind {
            PluginKind::Unpack => &self.unpack,
            PluginKind::Prediff => &self.prediff,
            _ => &self.align,
        }
    }

    pub fn set(&mut self, kind: PluginKind, choice: Choice) {
        match kind {
            PluginKind::Unpack => self.unpack = choice,
            PluginKind::Prediff => self.prediff = choice,
            _ => self.align = choice,
        }
    }
}

/// 现在能用的全部插件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plugins {
    pub all: Vec<Plugin>,
    pub enabled: bool,
    /// 解包、预比较、对齐各自要不要自动找。
    pub automatic: BTreeMap<PluginKind, bool>,
}

impl Default for Plugins {
    fn default() -> Plugins {
        let all = unpack::PLUGINS.iter().chain(text::PLUGINS).map(|own| Plugin {
            name: own.name.to_owned(),
            title: own.title.to_owned(),
            about: own.about.to_owned(),
            kinds: own.kinds.to_vec(),
            files: own.files.to_owned(),
            arguments: own.arguments.to_owned(),
            needs_arguments: own.needs_arguments,
            automatic: own.automatic,
            work: Work::Own,
        });
        Plugins { all: all.collect(), enabled: true, automatic: BTreeMap::new() }
    }
}

impl Plugin {
    /// 显示用的名字。自带的跟着界面语言。
    pub fn title(&self) -> &str {
        tr_or(&self.title)
    }

    pub fn about(&self) -> &str {
        tr_or(&self.about)
    }
}

/// 自带插件的说明和做法。
struct Own {
    name: &'static str,
    title: &'static str,
    about: &'static str,
    kinds: &'static [PluginKind],
    files: &'static str,
    arguments: &'static str,
    needs_arguments: bool,
    automatic: bool,
    run: Run,
}

enum Run {
    Text(fn(&str, &[String]) -> Result<String, String>),
    /// 从文件的字节里取文字。
    Bytes(fn(&[u8]) -> Result<String, String>),
}

/// 在插件之间传的东西。
enum Data {
    Text(String),
    Bytes(Vec<u8>),
}

impl Data {
    fn into_text(self) -> Result<String, String> {
        match self {
            Data::Text(text) => Ok(text),
            Data::Bytes(bytes) => Ok(TextFile::decode(&bytes).map_err(|e| e.to_string())?.text),
        }
    }
}

impl Plugins {
    pub fn find(&self, name: &str) -> Option<&Plugin> {
        self.all.iter().find(|p| p.name.eq_ignore_ascii_case(name))
    }

    pub fn of(&self, kind: PluginKind) -> impl Iterator<Item = &Plugin> {
        self.all.iter().filter(move |p| p.kinds.contains(&kind))
    }

    /// 这一组文件实际用的流水线。`names` 是各侧的文件名，有一个适合就算。
    pub fn chosen(&self, kind: PluginKind, choice: &Choice, names: &[&str]) -> Option<String> {
        match choice {
            _ if !self.enabled => None,
            Choice::Nothing => None,
            Choice::Use(pipeline) => Some(pipeline.clone()).filter(|p| !p.trim().is_empty()),
            Choice::Automatic if self.automatic.get(&kind).copied().unwrap_or(false) => {
                let fits = |p: &&Plugin| p.automatic && Plugins::fits(p, names);
                self.of(kind).find(fits).map(|p| p.name.clone())
            }
            Choice::Automatic => None,
        }
    }

    pub fn fits(plugin: &Plugin, names: &[&str]) -> bool {
        let filter = Filter::new(&plugin.files);
        !plugin.files.trim().is_empty() && names.iter().any(|n| filter.takes_file(n))
    }

    /// 打开文件，交给流水线，得到文字。
    pub fn unpack(&self, pipeline: &str, path: &Path) -> Result<String, String> {
        let bytes = fs::read(path).map_err(|e| e.to_string())?;
        self.run(PluginKind::Unpack, pipeline, Data::Bytes(bytes), 0)?.into_text()
    }

    /// 把一段文字交给流水线。预比较和对齐用的插件不能改变行数。
    pub fn apply(&self, kind: PluginKind, pipeline: &str, text: &str) -> Result<String, String> {
        let out = self.run(kind, pipeline, Data::Text(text.to_owned()), 0)?.into_text()?;
        let lines = |t: &str| t.matches('\n').count();
        // 别的程序常在末尾多写或少写一个换行。
        let out = match (text.ends_with('\n'), out.strip_suffix('\n')) {
            _ if !kind.keeps_lines() => out,
            (true, None) => out + "\n",
            (false, Some(rest)) => rest.to_owned(),
            _ => out,
        };
        if kind.keeps_lines() && lines(&out) != lines(text) {
            return Err(fill!("“{pipeline}”改变了行数，不能用在这里。", pipeline));
        }
        Ok(out)
    }

    /// 各侧的文字都变一遍，按 [`Side::index`] 排。
    pub fn apply_all(&self, kind: PluginKind, pipeline: &str, texts: [&str; 3], sides: &[Side]) -> Result<[String; 3], String> {
        let mut out = [const { String::new() }; 3];
        for side in sides {
            out[side.index()] = self.apply(kind, pipeline, texts[side.index()])?;
        }
        Ok(out)
    }

    /// 流水线写得对不对：写法、名字、该写的参数。
    pub fn check(&self, kind: PluginKind, pipeline: &str) -> Result<(), String> {
        for (name, arguments) in parse(pipeline)? {
            let plugin = self.find(&name).ok_or_else(|| fill!("没有叫“{name}”的插件。", name))?;
            if !plugin.kinds.contains(&kind) {
                return Err(fill!("“{0}”不能用在这里。", [plugin.title()]));
            }
            if plugin.needs_arguments && arguments.is_empty() && plugin.arguments.trim().is_empty() {
                return Err(fill!("“{0}”要写参数。{1}", [plugin.title(), plugin.about()]));
            }
        }
        Ok(())
    }

    fn run(&self, kind: PluginKind, pipeline: &str, mut data: Data, depth: usize) -> Result<Data, String> {
        if depth > 8 {
            return Err(tr("插件互相调用，没有尽头。").to_owned());
        }
        for (name, arguments) in parse(pipeline)? {
            let plugin = self.find(&name).ok_or_else(|| fill!("没有叫“{name}”的插件。", name))?;
            let arguments = if arguments.is_empty() { split(&plugin.arguments)? } else { arguments };
            data = match &plugin.work {
                Work::Own => {
                    let own = unpack::PLUGINS.iter().chain(text::PLUGINS).find(|o| o.name == plugin.name).expect("自带的都在表里");
                    let out = match (&own.run, data) {
                        (Run::Text(run), data) => run(&data.into_text()?, &arguments),
                        (Run::Bytes(run), Data::Bytes(bytes)) => run(&bytes),
                        (Run::Bytes(run), Data::Text(text)) => run(text.as_bytes()),
                    };
                    Data::Text(out.map_err(|e| fill!("{0}：{e}", e, [plugin.title()]))?)
                }
                Work::Program(line) => program(line, &arguments, data).map_err(|e| fill!("{0}：{e}", e, [plugin.title()]))?,
                Work::Pipeline(inner) => self.run(kind, &inner.replace("${*}", &join(&arguments)), data, depth + 1)?,
            };
        }
        Ok(data)
    }
}

/// 临时文件，用完就删。
struct Temporary(PathBuf);

impl Temporary {
    fn new() -> Temporary {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let name = format!("nmerge-plugin-{}-{}", std::process::id(), NEXT.fetch_add(1, Relaxed));
        Temporary(std::env::temp_dir().join(name))
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// 调别的程序，不经过命令行外壳。
fn program(line: &str, arguments: &[String], data: Data) -> Result<Data, String> {
    let (from, to) = (Temporary::new(), Temporary::new());
    let bytes = match data {
        Data::Text(text) => text.into_bytes(),
        Data::Bytes(bytes) => bytes,
    };
    fs::write(&from.0, bytes).map_err(|e| e.to_string())?;
    let mut words: Vec<OsString> = Vec::new();
    for word in split(line)? {
        if word == "${*}" {
            words.extend(arguments.iter().map(OsString::from));
            continue;
        }
        let word = word.replace("${SRC_FILE}", &from.0.to_string_lossy()).replace("${DST_FILE}", &to.0.to_string_lossy());
        words.push(word.replace("${*}", &arguments.join(" ")).into());
    }
    let (first, rest) = words.split_first().ok_or(tr("没有写命令行。"))?;
    let mut command = Command::new(first);
    command.args(rest).stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // 不要闪出一个黑窗口。
        command.creation_flags(0x0800_0000);
    }
    let output = command.output().map_err(|e| fill!("无法运行 {0}：{e}", e, [first.to_string_lossy()]))?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        return Err(fill!("程序出错了（{0}）\n{1}", [output.status, said.trim()]));
    }
    if line.contains("${DST_FILE}") {
        return fs::read(&to.0).map(Data::Bytes).map_err(|e| fill!("程序没有写出结果：{e}", e));
    }
    Ok(Data::Bytes(output.stdout))
}

/// 一串词拆开，双引号里的算一个，连写两个双引号是引号本身。
fn split(line: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quoted = false;
    let mut all = line.chars().peekable();
    while let Some(c) = all.next() {
        match c {
            '"' if quoted && all.peek() == Some(&'"') => {
                all.next();
                word.get_or_insert_default().push('"');
            }
            '"' => {
                quoted = !quoted;
                word.get_or_insert_default();
            }
            c if c.is_whitespace() && !quoted => words.extend(word.take()),
            c => word.get_or_insert_default().push(c),
        }
    }
    if quoted {
        return Err(tr("双引号没有成对。").to_owned());
    }
    words.extend(word);
    Ok(words)
}

/// [`split`] 反过来。
fn join(words: &[String]) -> String {
    let one = |w: &String| {
        if w.is_empty() || w.contains(|c: char| c.is_whitespace() || c == '"' || c == '|') {
            format!("\"{}\"", w.replace('"', "\"\""))
        } else {
            w.clone()
        }
    };
    words.iter().map(one).collect::<Vec<_>>().join(" ")
}

/// 流水线拆成一个个插件的名字和参数。`|` 隔开，双引号里的不算。
fn parse(pipeline: &str) -> Result<Vec<(String, Vec<String>)>, String> {
    let mut quoted = false;
    let stages = pipeline.split(|c| {
        quoted ^= c == '"';
        c == '|' && !quoted
    });
    stages
        .map(|stage| {
            let mut words = split(stage)?.into_iter();
            let name = words.next().ok_or(tr("流水线里有一段是空的。"))?;
            Ok((name, words.collect()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pipeline_is_a_chain_of_names_and_arguments() {
        let words = |all: &[&str]| all.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
        let parsed = parse(r#"Replace "a | b" "say ""hi""" | Upper"#).unwrap();
        assert_eq!(parsed, [("Replace".to_owned(), words(&["a | b", "say \"hi\""])), ("Upper".to_owned(), vec![])]);
        assert_eq!(split(&join(&words(&["a b", "", "x|y", "z"]))).unwrap(), words(&["a b", "", "x|y", "z"]));
        assert!(parse("Upper | ").is_err() && parse("Upper \"a").is_err());
        let plugins = Plugins::default();
        assert_eq!(plugins.apply(PluginKind::Edit, r"Replace b x | upper", "abc").unwrap(), "AXC");
        assert!(plugins.apply(PluginKind::Edit, "Nothing", "abc").is_err());
    }

    #[test]
    fn comparing_needs_the_same_number_of_lines() {
        let plugins = Plugins::default();
        assert!(plugins.apply(PluginKind::Prediff, "Unique", "a\na\n").is_err());
        assert_eq!(plugins.apply(PluginKind::Edit, "Unique", "a\na\n").unwrap(), "a\n");
    }

    #[test]
    fn plugins_are_found_by_file_name() {
        let mut plugins = Plugins::default();
        let chosen = |p: &Plugins, choice: Choice| p.chosen(PluginKind::Unpack, &choice, &["a.JSON", "b.txt"]);
        assert_eq!(chosen(&plugins, Choice::Automatic), None);
        plugins.automatic.insert(PluginKind::Unpack, true);
        assert_eq!(chosen(&plugins, Choice::Automatic).as_deref(), Some("FormatJson"));
        assert_eq!(chosen(&plugins, Choice::Nothing), None);
        assert_eq!(chosen(&plugins, Choice::Use("Upper".into())).as_deref(), Some("Upper"));
        plugins.enabled = false;
        assert_eq!(chosen(&plugins, Choice::Use("Upper".into())), None);
    }

    #[test]
    #[cfg(unix)]
    fn another_program_can_do_the_work() {
        let mut plugins = Plugins::default();
        let own = plugins.all[0].clone();
        let add = |name: &str, work| Plugin { name: name.into(), work, arguments: String::new(), ..own.clone() };
        plugins.all.push(add("Tr", Work::Program("tr ${*}".into())));
        plugins.all.push(add("Sort", Work::Program("sort -o ${DST_FILE} ${*} ${SRC_FILE}".into())));
        plugins.all.push(add("Both", Work::Pipeline("Sort ${*} | Upper".into())));
        plugins.all.push(add("Loop", Work::Pipeline("Loop".into())));
        assert_eq!(plugins.apply(PluginKind::Edit, "Both -r", "a\nb\n").unwrap(), "B\nA\n");
        assert!(plugins.apply(PluginKind::Edit, "Loop", "").is_err());
        assert!(plugins.apply(PluginKind::Edit, "Tr", "a").unwrap_err().contains("出错"));
    }
}
