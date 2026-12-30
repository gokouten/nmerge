//! 插件：设置，菜单，用在文本对比和文件夹对比里。插件本身在引擎里。

use std::{path::Path, rc::Rc, sync::Arc};

use nmerge_core::{Choice, Choices, Edit, Plugin, PluginKind, Plugins, Side, Work};
use nsh_base::editor::EditorSelection;
use nsh_core::prelude::*;

use crate::{
    app::{App, Doc},
    command::Command,
    dialogs,
    folder::Folder,
    menu::Entry,
    settings,
    store::Store,
};

#[derive(Clone, PartialEq, Debug, Default)]
pub struct PluginSettings {
    pub plugins: Arc<Plugins>,
    /// 解包以后仍按原来的窗口显示。关着时，Excel 文件解出来按表格显示。
    pub same_window: bool,
    /// 选插件时不管适不适合这种文件，全都列出来。
    pub any_file: bool,
    /// 复制差异时顺便改写，空的不改。
    pub copying: String,
    /// 用过的流水线，新的在前。
    pub recent: Vec<String>,
}

/// 记这么多条用过的流水线。
const RECENT: usize = 10;

const KINDS: [(PluginKind, char); 4] =
    [(PluginKind::Unpack, 'u'), (PluginKind::Prediff, 'p'), (PluginKind::Align, 'a'), (PluginKind::Edit, 'e')];

pub fn kind_name(kind: PluginKind) -> &'static str {
    match kind {
        PluginKind::Unpack => tr("解包"),
        PluginKind::Prediff => tr("预比较"),
        PluginKind::Align => tr("对齐"),
        PluginKind::Edit => tr("编辑脚本"),
    }
}

impl PluginSettings {
    pub fn remember(&mut self, pipeline: &str) {
        self.recent.retain(|p| p != pipeline);
        self.recent.insert(0, pipeline.to_owned());
        self.recent.truncate(RECENT);
    }

    pub fn describe(&self) -> Vec<(&'static str, String)> {
        let p = &self.plugins;
        let automatic = KINDS.iter().filter(|(k, _)| p.automatic.get(k) == Some(&true)).map(|k| k.1).collect();
        let mut all = vec![
            ("plugins", p.enabled.to_string()),
            ("plugins_automatic", automatic),
            ("plugins_same_window", self.same_window.to_string()),
            ("plugins_any_file", self.any_file.to_string()),
            ("plugins_copying", self.copying.clone()),
        ];
        all.extend(self.recent.iter().map(|r| ("plugins_recent", r.clone())));
        // 自带的只存改过的。
        let own = Plugins::default();
        all.extend(p.all.iter().filter(|p| !own.all.contains(p)).map(|p| ("plugin", write(p))));
        all
    }

    /// 从头读一遍以前，先忘掉改过的。
    pub fn restore(&mut self, name: &str, value: &str) {
        let plugins = Arc::make_mut(&mut self.plugins);
        match name {
            "plugins" => plugins.enabled = value == "true",
            "plugins_automatic" => plugins.automatic = KINDS.iter().map(|(k, c)| (*k, value.contains(*c))).collect(),
            "plugins_same_window" => self.same_window = value == "true",
            "plugins_any_file" => self.any_file = value == "true",
            "plugins_copying" => self.copying = value.to_owned(),
            "plugins_recent" => self.recent.push(value.to_owned()),
            "plugin" => {
                let Some(plugin) = read(value) else { return };
                match plugins.all.iter_mut().find(|p| p.name == plugin.name) {
                    // 自带的只有这几样能改。
                    Some(old) if old.work == Work::Own => {
                        (old.files, old.arguments, old.automatic) = (plugin.files, plugin.arguments, plugin.automatic);
                    }
                    Some(old) => *old = plugin,
                    None if plugin.work != Work::Own => plugins.all.push(plugin),
                    None => {}
                }
            }
            _ => {}
        }
    }
}

/// 各项用制表符隔开。
fn write(p: &Plugin) -> String {
    let safe = |t: &str| t.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n");
    let kinds: String = KINDS.iter().filter(|k| p.kinds.contains(&k.0)).map(|k| k.1).collect();
    let (how, line) = match &p.work {
        Work::Own => ("own", ""),
        Work::Program(line) => ("program", line.as_str()),
        Work::Pipeline(line) => ("pipeline", line.as_str()),
    };
    let flag = |on| if on { "1" } else { "0" };
    let parts = [&p.name, &p.title, &p.about, &kinds, &p.files, &p.arguments, flag(p.needs_arguments), flag(p.automatic), how, line];
    parts.map(safe).join("\t")
}

fn read(line: &str) -> Option<Plugin> {
    let plain = |t: &str| {
        let mut out = String::new();
        let mut all = t.chars();
        while let Some(c) = all.next() {
            out.push(match c {
                '\\' => match all.next() {
                    Some('t') => '\t',
                    Some('n') => '\n',
                    Some(c) => c,
                    None => break,
                },
                c => c,
            });
        }
        out
    };
    let parts: Vec<String> = line.split('\t').map(plain).collect();
    let [name, title, about, kinds, files, arguments, needs, automatic, how, work] = <[String; 10]>::try_from(parts).ok()?;
    Some(Plugin {
        name,
        title,
        about,
        kinds: KINDS.iter().filter(|k| kinds.contains(k.1)).map(|k| k.0).collect(),
        files,
        arguments,
        needs_arguments: needs == "1",
        automatic: automatic == "1",
        work: match how.as_str() {
            "program" => Work::Program(work),
            "pipeline" => Work::Pipeline(work),
            _ => Work::Own,
        },
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PluginCommand {
    Settings,
    Reload,
    /// 这种插件要不要按文件名自动用。
    Automatic(PluginKind, bool),
    /// 正在比较的（或选中的）文件用哪个。
    Choose(PluginKind, Pick),
    /// 从对话框里选，可以写参数和流水线。
    Ask(PluginKind),
    /// 选一个解包插件来重新打开。
    OpenUnpacked,
    /// 改写选中的文字，没有选中时是整个文件。
    Script(u16),
    AskScript,
    /// 复制差异时用哪个脚本改写。
    CopyScript(Pick),
    AskCopyScript,
}

/// 菜单里选的是哪个插件。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pick {
    Automatic,
    Nothing,
    /// 全部插件里的第几个。
    One(u16),
}

use PluginCommand as P;
use nmerge_core::lang::{fill, tr};

/// 菜单里由现有的插件生成的一段。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Listed {
    Choose(PluginKind),
    Scripts,
    CopyScripts,
}

/// 展开 [`Listed`]。
pub fn entries(listed: Listed, app: App) -> Vec<Entry> {
    let run = |label: &str, command| Entry::Item(label.to_owned(), Some(Command::Plugin(command)));
    let kind = match listed {
        Listed::Choose(kind) => kind,
        _ => PluginKind::Edit,
    };
    let names = app.doc().map(|d| names(&d)).unwrap_or_default();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    app.shared.plugins.with(|s| {
        let one = |(i, p): (usize, &Plugin)| {
            let command = match listed {
                Listed::Choose(kind) => P::Choose(kind, Pick::One(i as u16)),
                Listed::Scripts => P::Script(i as u16),
                Listed::CopyScripts => P::CopyScript(Pick::One(i as u16)),
            };
            // 要写参数的，先问。
            run(&if p.needs_arguments { format!("{}...", p.title()) } else { p.title().to_owned() }, command)
        };
        let all = s.plugins.all.iter().enumerate().filter(|(_, p)| p.kinds.contains(&kind));
        // 适合这种文件的排在前面。
        let (fit, rest): (Vec<_>, Vec<_>) = all.partition(|(_, p)| Plugins::fits(p, &names));
        let mut out = match listed {
            Listed::Choose(kind) => vec![run(tr("不用"), P::Choose(kind, Pick::Nothing)), run(tr("看设置自动选"), P::Choose(kind, Pick::Automatic)), Entry::Line],
            Listed::CopyScripts => vec![run(tr("不用"), P::CopyScript(Pick::Nothing)), Entry::Line],
            Listed::Scripts => Vec::new(),
        };
        if !fit.is_empty() && listed != Listed::Scripts {
            out.extend(fit.into_iter().map(one));
            out.push(Entry::Line);
            out.extend(rest.into_iter().map(one));
        } else {
            out.extend(fit.into_iter().chain(rest).map(one));
        }
        out
    })
}

/// 正在比较的几个文件叫什么。
fn names(doc: &Doc) -> Vec<String> {
    match doc {
        Doc::Folder(folder) => untracked(|| folder.selected_texts()).iter().flatten().filter_map(|p| name_of(p)).collect(),
        _ => doc.files().iter().filter_map(|(p, _)| name_of(p.as_ref()?)).collect(),
    }
}

fn name_of(path: &Path) -> Option<String> {
    Some(path.file_name()?.to_string_lossy().into_owned())
}

impl PluginCommand {
    pub fn enabled(self, app: App) -> bool {
        let on = app.shared.plugins.with(|s| s.plugins.enabled);
        match self {
            P::Settings | P::Reload => true,
            P::Automatic(..) => on,
            P::Choose(..) | P::Ask(_) | P::OpenUnpacked => {
                on && match app.doc() {
                    Some(Doc::Text(_)) => true,
                    Some(Doc::Folder(folder)) => folder.selected.with(|s| !s.is_empty()),
                    // 看成图像或二进制的文件，也可以解成文字来看。
                    Some(doc) => matches!(self, P::OpenUnpacked) && doc.files().iter().any(|f| f.0.is_some()),
                    None => false,
                }
            }
            P::Script(_) | P::AskScript => {
                on && matches!(app.doc(), Some(Doc::Text(store)) if !store.pane(store.active.get()).read_only.get())
            }
            P::CopyScript(_) | P::AskCopyScript => on && matches!(app.doc(), Some(Doc::Text(_))),
        }
    }

    pub fn checked(self, app: App) -> Option<bool> {
        let picked = |choice: &Choice, pick: Pick| match (choice, pick) {
            (Choice::Automatic, Pick::Automatic) | (Choice::Nothing, Pick::Nothing) => true,
            (Choice::Use(pipeline), Pick::One(i)) => {
                app.shared.plugins.with(|s| s.plugins.all.get(usize::from(i)).is_some_and(|p| pipeline.split_whitespace().next() == Some(&p.name)))
            }
            _ => false,
        };
        match self {
            P::Automatic(kind, on) => Some(app.shared.plugins.with(|s| s.plugins.automatic.get(&kind).copied().unwrap_or(false)) == on),
            P::Choose(kind, pick) => match app.doc()? {
                Doc::Text(store) => Some(store.choices.with(|c| picked(c.of(kind), pick))),
                Doc::Folder(folder) => Some(picked(folder.choices().of(kind), pick)),
                _ => None,
            },
            P::CopyScript(pick) => {
                let copying = app.shared.plugins.with(|s| s.copying.clone());
                Some(picked(&if copying.is_empty() { Choice::Nothing } else { Choice::Use(copying) }, pick))
            }
            _ => None,
        }
    }

    pub fn run(self, app: App) {
        let doc = untracked(|| app.doc());
        // 不要参数的直接用，要的先打开对话框。
        let named = |i: u16| app.shared.plugins.with_untracked(|s| s.plugins.all.get(usize::from(i)).map(|p| (p.name.clone(), p.needs_arguments)));
        let choose = move |kind, choice: Choice| match untracked(|| app.doc()) {
            Some(Doc::Text(store)) => store.choose_plugin(kind, choice),
            Some(Doc::Folder(folder)) => folder.choose_plugin(kind, choice),
            Some(doc) => app.open_unpacked(&doc, choice),
            None => {}
        };
        let script = move |pipeline: String| {
            if let Some(Doc::Text(store)) = untracked(|| app.doc()) {
                store.run_script(pipeline);
            }
        };
        let copying = move |pipeline: String| app.shared.plugins.update(|s| s.copying = pipeline);
        let ask = move |kind, now: String, done: Rc<dyn Fn(String)>| {
            let names = untracked(|| app.doc().map(|d| names(&d))).unwrap_or_default();
            dialogs::choose_plugin(app, kind, now, names, move |pipeline| {
                if !pipeline.is_empty() {
                    app.shared.plugins.update(|s| s.remember(&pipeline));
                }
                done(pipeline);
            });
        };
        let to_choice = |pipeline: String| if pipeline.is_empty() { Choice::Nothing } else { Choice::Use(pipeline) };
        match self {
            P::Settings => dialogs::plugins(app),
            P::Reload => {
                settings::reload_plugins(app.shared);
                app.log(tr("插件重新读过了").to_owned());
            }
            P::Automatic(kind, on) => {
                app.shared.plugins.update(|s| {
                    Arc::make_mut(&mut s.plugins).automatic.insert(kind, on);
                });
                // 开着的文件也跟着换，有没保存的修改时会先问。
                if let Some(Doc::Text(store)) = doc
                    && kind == PluginKind::Unpack
                    && store.choices.with_untracked(|c| c.unpack == Choice::Automatic)
                {
                    store.reload();
                }
            }
            P::Choose(kind, Pick::Automatic) => choose(kind, Choice::Automatic),
            P::Choose(kind, Pick::Nothing) => choose(kind, Choice::Nothing),
            P::Choose(kind, Pick::One(i)) => match named(i) {
                Some((name, false)) => choose(kind, Choice::Use(name)),
                Some((name, true)) => ask(kind, name, Rc::new(move |p| choose(kind, to_choice(p)))),
                None => {}
            },
            P::Ask(kind) => {
                let now = match &doc {
                    Some(Doc::Text(store)) => store.choices.with_untracked(|c| c.of(kind).clone()),
                    Some(Doc::Folder(folder)) => folder.choices().of(kind).clone(),
                    _ => Choice::Nothing,
                };
                let now = if let Choice::Use(pipeline) = now { pipeline } else { String::new() };
                ask(kind, now, Rc::new(move |p| choose(kind, to_choice(p))));
            }
            P::OpenUnpacked => {
                let kind = PluginKind::Unpack;
                ask(kind, String::new(), Rc::new(move |p| {
                    if p.is_empty() {
                        return;
                    }
                    choose(kind, Choice::Use(p));
                    if let Some(Doc::Folder(folder)) = untracked(|| app.doc()) {
                        folder.open_as(crate::app::Kind::Text);
                    }
                }));
            }
            P::Script(i) => match named(i) {
                Some((name, false)) => script(name),
                Some((name, true)) => ask(PluginKind::Edit, name, Rc::new(script)),
                None => {}
            },
            P::AskScript => ask(PluginKind::Edit, String::new(), Rc::new(script)),
            P::CopyScript(Pick::One(i)) => match named(i) {
                Some((name, false)) => copying(name),
                Some((name, true)) => ask(PluginKind::Edit, name, Rc::new(copying)),
                None => {}
            },
            P::CopyScript(_) => copying(String::new()),
            P::AskCopyScript => ask(PluginKind::Edit, app.shared.plugins.with_untracked(|s| s.copying.clone()), Rc::new(copying)),
        }
    }
}

/// 一次对比用的插件。
#[derive(Clone, PartialEq)]
pub struct InUse {
    plugins: Arc<Plugins>,
    prediff: Option<String>,
    align: Option<String>,
}

impl InUse {
    /// 预比较和对齐以后的文字；有插件出错时另外说明，那个插件就不算。
    pub fn apply(&self, texts: &[SharedString; 3], sides: &[Side]) -> ([Option<Arc<[String; 3]>>; 2], Option<String>) {
        let mut trouble = None;
        let mut run = |kind, pipeline: &Option<String>| {
            let done = self.plugins.apply_all(kind, pipeline.as_ref()?, texts.each_ref().map(|t| t.as_ref()), sides);
            done.map(Arc::new).map_err(|e| trouble = Some(fill!("{0}插件没有用上：{e}", e, [kind_name(kind)]))).ok()
        };
        let done = [run(PluginKind::Prediff, &self.prediff), run(PluginKind::Align, &self.align)];
        (done, trouble)
    }
}

impl Store {
    /// 现在比较要用的插件，没有时是 `None`。
    pub(crate) fn plugins_in_use(&self) -> Option<InUse> {
        let names: Vec<String> = self.sides().iter().map(|s| self.pane(*s).name()).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let plugins = self.app.shared.plugins.with(|s| s.plugins.clone());
        self.choices.with(|c| {
            let chosen = |kind| plugins.chosen(kind, c.of(kind), &names);
            let (prediff, align) = (chosen(PluginKind::Prediff), chosen(PluginKind::Align));
            (prediff.is_some() || align.is_some()).then(|| InUse { plugins: plugins.clone(), prediff, align })
        })
    }

    fn choose_plugin(&self, kind: PluginKind, choice: Choice) {
        if self.choices.with_untracked(|c| *c.of(kind) == choice) {
            return;
        }
        let this = *self;
        if kind != PluginKind::Unpack {
            return this.choices.update(|c| c.set(kind, choice));
        }
        self.start(async move {
            if !this.may_discard(this.sides()).await {
                return;
            }
            this.choices.update(|c| c.set(kind, choice));
            let paths = this.sides().iter().filter_map(|&s| Some((s, this.pane(s).document.with_untracked(|d| d.path.clone())?)));
            this.load(paths.collect());
        });
    }

    /// 改写活动窗格里选中的文字，没有选中时是全部。
    fn run_script(&self, pipeline: String) {
        let side = self.active.get_untracked();
        let pane = self.pane(side);
        let Some(api) = pane.focused() else { return };
        let mut chosen: Vec<EditorSelection> = api.selections().into_iter().filter(|s| s.anchor != s.head).collect();
        chosen.sort_by_key(|s| (s.anchor.line, s.anchor.column).min((s.head.line, s.head.column)));
        let text = pane.text.get_untracked();
        let ranges: Vec<((u32, u32), (u32, u32))> = if chosen.is_empty() {
            let last = text.rsplit('\n').next().unwrap_or("");
            vec![((0, 0), (text.matches('\n').count() as u32, last.encode_utf16().count() as u32))]
        } else {
            chosen.iter().map(|s| ((s.anchor.line, s.anchor.column), (s.head.line, s.head.column))).map(|(a, b)| (a.min(b), a.max(b))).collect()
        };
        let plugins = self.app.shared.plugins.with_untracked(|s| s.plugins.clone());
        let this = *self;
        self.start(async move {
            let before = text.clone();
            let work = blocking(move || {
                let one = |(start, end): ((u32, u32), (u32, u32))| {
                    let old = between(&text, start, end);
                    Ok(Edit { start, end, text: plugins.apply(PluginKind::Edit, &pipeline, &old)? })
                };
                ranges.into_iter().map(one).collect::<Result<Vec<_>, String>>()
            });
            match work.await {
                // 等的时候又改过字，位置就不对了。
                Ok(Ok(_)) if pane.text.get_untracked() != before => this.say(tr("文字刚才又改过，脚本没有用上")),
                Ok(Ok(edits)) => drop(this.apply(side, edits)),
                Ok(Err(e)) => this.fail(tr("脚本没有完成"), e).await,
                Err(e) => this.fail(tr("脚本没有完成"), e.to_string()).await,
            }
        });
    }

    /// 复制过去的文字按“用于复制的脚本”改写。出错时说一声，返回 `None`。
    pub(crate) fn rewrite_copied(&self, mut edits: Vec<Edit>) -> Option<Vec<Edit>> {
        let (plugins, pipeline) = self.app.shared.plugins.with_untracked(|s| (s.plugins.clone(), s.copying.clone()));
        if pipeline.is_empty() || !plugins.enabled {
            return Some(edits);
        }
        for edit in edits.iter_mut().filter(|e| !e.text.is_empty()) {
            match plugins.apply(PluginKind::Edit, &pipeline, &edit.text) {
                Ok(text) => edit.text = text,
                Err(e) => {
                    self.say(fill!("用于复制的脚本出错了：{e}", e));
                    return None;
                }
            }
        }
        Some(edits)
    }
}

/// 两个位置之间的文字，列按 UTF-16 数。
fn between(text: &str, start: (u32, u32), end: (u32, u32)) -> String {
    let at = |(line, column): (u32, u32)| {
        let from = if line == 0 { 0 } else { text.match_indices('\n').nth(line as usize - 1).map_or(text.len(), |m| m.0 + 1) };
        let mut units = 0;
        let rest = text[from..].char_indices().find(|(_, c)| {
            let here = units >= column || *c == '\n';
            units += c.len_utf16() as u32;
            here
        });
        rest.map_or(text.len(), |(i, _)| from + i)
    };
    text[at(start)..at(end)].to_owned()
}

impl Folder {
    /// 选中的第一个文件用的插件。
    pub fn choices(&self) -> Choices {
        let paths = untracked(|| self.selected_texts());
        self.app.choices.with(|all| paths.iter().flatten().find_map(|p| all.get(p).cloned())).unwrap_or_default()
    }

    /// 选中的文件都用它，再比较一遍；之后打开也用。
    fn choose_plugin(&self, kind: PluginKind, choice: Choice) {
        self.app.choices.with(|all| {
            for path in self.selected_texts().into_iter().flatten() {
                all.entry(path).or_default().set(kind, choice.clone());
            }
        });
        self.update_selected();
    }
}

impl App {
    /// 当成图像或二进制打开的文件，解成文字重新打开。
    fn open_unpacked(&self, doc: &Doc, choice: Choice) {
        let paths = untracked(|| doc.files()).into_iter().filter_map(|f| f.0);
        self.choices.with(|all| {
            for path in paths {
                all.entry(path).or_default().unpack = choice.clone();
            }
        });
        self.show_as(crate::app::Kind::Text);
    }

    /// 打开这几个文件时用的解包流水线；第二个值是不是用户指定的。
    pub fn unpacker(&self, choices: &Choices, paths: &[&Path]) -> Option<(String, bool)> {
        let names: Vec<String> = paths.iter().filter_map(|p| name_of(p)).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let found = self.shared.plugins.with_untracked(|s| s.plugins.chosen(PluginKind::Unpack, &choices.unpack, &names))?;
        Some((found, choices.unpack != Choice::Automatic))
    }

    /// 这几个文件以后都用这些插件。文件夹不算。
    pub fn choose_for<'a>(&self, paths: impl Iterator<Item = &'a Path>, choices: &Choices) {
        self.choices.with(|all| {
            for path in paths.filter(|p| p.is_file()) {
                all.insert(path.to_owned(), choices.clone());
            }
        });
    }

    /// 文件夹对比或命令行给这几个文件指定过的插件。
    pub fn known_choices(&self, paths: &[&Path]) -> Option<Choices> {
        self.choices.with(|all| paths.iter().find_map(|p| all.get(*p).cloned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugins_survive_saving() {
        let mut old = PluginSettings { copying: "Upper".into(), any_file: true, ..PluginSettings::default() };
        old.remember("Replace a b | Lower");
        let plugins = Arc::make_mut(&mut old.plugins);
        plugins.automatic = PluginKind::ALL.map(|k| (k, k == PluginKind::Prediff)).into();
        plugins.all[0].files = "*.log".into();
        let own = plugins.all[0].clone();
        plugins.all.push(Plugin { name: "Mine".into(), about: "一\t二\\n\n三".into(), work: Work::Program("tr \"a b\"".into()), needs_arguments: true, ..own });
        let mut new = PluginSettings::default();
        for (name, value) in old.describe() {
            assert!(!value.contains('\n'));
            new.restore(name, &value);
        }
        assert_eq!(new, old);
        assert!(read("a\tb").is_none());
    }

    #[test]
    fn positions_are_counted_in_utf16() {
        assert_eq!(between("甲😀乙\nab", (0, 1), (1, 1)), "😀乙\na");
        assert_eq!(between("ab", (0, 0), (0, 2)), "ab");
    }
}
