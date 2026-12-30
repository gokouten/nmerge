//! 网页比较：几个网页并排，标出文字的差异，滚动、点击、输入一起做。
//!
//! 网页由系统自带的浏览器组件显示。`page.js` 放进每个网页，交出文字、画差异、报告用户的动作。

mod capture;
mod command;
mod serve;
mod settings;
mod view;

use std::{path::{Path, PathBuf}, time::Duration};

use nmerge_core::{Comparison, Context, Hunk, Options, Side};
use nsh_core::{JsonValue, access::file_url_path, element::EvaluateOptions, prelude::*};

pub use command::WebCommand;
pub use settings::{Together, WebSettings};
pub use view::web_view;

use crate::{app::{App, Shot}, ui::theme::Shade};
use nmerge_core::lang::tr;

const PAGE: &str = include_str!("page.js");
/// 什么也没有的网页。
const BLANK: &str = "about:blank";

/// 一栏里的网页。
#[derive(Clone, Copy)]
pub struct Slot {
    /// 要它打开的地址。
    source: Signal<String>,
    /// 现在在哪个地址，可能是点链接过去的。本机的文件写成路径。
    pub url: Signal<String>,
    /// 地址栏里正在写的。
    typed: Signal<String>,
    title: Signal<String>,
    pub caption: Signal<Option<SharedString>>,
    loading: Signal<bool>,
    can_back: Signal<bool>,
    can_forward: Signal<bool>,
    /// 网页上看得见的文字，一段一个。
    texts: Signal<Shot<Vec<String>>>,
    /// 打开以后读到过上面的文字。
    read: Signal<bool>,
    page: ElementRef,
}

impl Slot {
    fn new() -> Slot {
        let blank = || signal(BLANK.to_owned());
        Slot {
            source: blank(),
            url: blank(),
            typed: signal(String::new()),
            title: signal(String::new()),
            caption: signal(None),
            loading: signal(false),
            can_back: signal(false),
            can_forward: signal(false),
            texts: signal(Shot(Default::default())),
            read: signal(true),
            page: element_ref(),
        }
    }

    /// 标签上的名字：网页的标题，没有就用地址。
    pub fn name(&self) -> String {
        let title = self.title.get();
        if title.trim().is_empty() { self.shown_title() } else { title }
    }

    /// 路径栏上的：说明，或者地址。
    pub fn shown_title(&self) -> String {
        match (self.caption.get(), self.url.get()) {
            (Some(caption), _) => caption.to_string(),
            (_, url) if url == BLANK => tr("未命名").to_owned(),
            (_, url) => url,
        }
    }
}

/// 一个网页比较。
#[derive(Clone, Copy)]
pub struct Pages {
    pub app: App,
    pub three: bool,
    pub active: Signal<Side>,
    slots: [Slot; 3],
    shares: Signal<[f32; 3]>,
    length: Signal<f32>,
    compared: Signal<Shot<Comparison>>,
    current: Signal<Option<usize>>,
    message: Signal<SharedString>,
    /// 网页比窗格大时，横着、竖着挪开了多少。几栏一起挪。
    shift: (Signal<f32>, Signal<f32>),
    /// 变了就把网页重做一遍，清掉“各用各的”数据时用。
    round: Signal<u32>,
}

impl Pages {
    pub fn new(app: App, three: bool) -> Pages {
        let pages = Pages {
            app,
            three,
            active: signal(Side::Left),
            slots: std::array::from_fn(|_| Slot::new()),
            shares: signal(if three { [1.0 / 3.0; 3] } else { [0.5, 0.5, 0.0] }),
            length: signal(0.0),
            compared: signal(Shot(Default::default())),
            current: signal(None),
            message: signal(SharedString::default()),
            shift: (signal(0.0), signal(0.0)),
            round: signal(0),
        };
        pages.follow();
        pages
    }

    /// 文字变了就重新比较，结果、颜色变了就重画。
    fn follow(&self) {
        let pages = *self;
        let turn = stored(0_u32);
        effect(move || {
            let texts: Vec<Vec<String>> = pages.sides().iter().map(|s| pages.slot(*s).texts.get().0.to_vec()).collect();
            let options = pages.app.shared.options.get();
            let mine = turn.get() + 1;
            turn.replace(mine);
            spawn(async move {
                let Ok(comparison) = blocking(move || compare(&texts, &options)).await else { return };
                if turn.get() == mine {
                    batch(|| {
                        pages.current.update(|c| *c = c.filter(|i| *i < comparison.hunks.len()));
                        pages.compared.set(Shot(comparison.into()));
                    });
                }
            });
        });
        effect(move || pages.sides().iter().for_each(|s| pages.mark(*s)));
        let zoom = computed(move || pages.app.shared.web.with(|w| w.zoom));
        effect(move || {
            let zoom = zoom.get();
            pages.sides().iter().for_each(|s| pages.tell(*s, format!("zoom({zoom})")));
        });
    }

    pub fn sides(&self) -> &'static [Side] {
        Side::all(self.three)
    }

    pub fn slot(&self, side: Side) -> Slot {
        self.slots[side.index()]
    }

    /// 从左到右每一栏的地址；存在的文件写成路径，空白的没有。
    pub fn files(&self) -> Vec<(Option<PathBuf>, bool)> {
        let one = |s: &Side| {
            let url = self.slot(*s).url.get();
            ((url != BLANK).then(|| url.into()), false)
        };
        self.sides().iter().map(one).collect()
    }

    /// 各栏的文字都读到了，比较的结果才算数。
    fn all_read(&self) -> bool {
        self.sides().iter().all(|s| self.slot(*s).read.get())
    }

    fn differences(&self) -> usize {
        self.compared.with(|c| c.0.hunks.iter().filter(|h| !h.ignored).count())
    }

    fn say(&self, message: impl Into<SharedString>) {
        self.message.set(message.into());
    }

    // 打开

    /// 打开几个地址或网页文件，记到最近比较过的里。
    pub fn load_all(&self, given: Vec<(Option<PathBuf>, bool)>) {
        let paths: Vec<String> = given.iter().filter_map(|(p, _)| Some(p.as_ref()?.display().to_string())).collect();
        for (side, (path, _)) in self.sides().iter().zip(&given) {
            if let Some(path) = path {
                self.load(*side, &path.display().to_string());
            }
        }
        if paths.len() == given.len() {
            self.app.remember(paths);
        }
    }

    pub fn load(&self, side: Side, typed: &str) {
        let slot = self.slot(side);
        let url = address(typed);
        let shown = shown(&url);
        if slot.source.get_untracked() == url {
            // 地址没变，网页不会自己重新打开。
            if slot.url.get_untracked() == shown {
                return slot.page.reload();
            }
            return slot.page.inject_java_script(format!("location.href = {}", JsonValue::from(url)));
        }
        batch(|| {
            slot.typed.set(if url == BLANK { String::new() } else { shown.clone() });
            slot.url.set(shown);
            slot.read.set(url == BLANK);
            slot.source.set(url);
        });
    }

    /// 网页走到了别处，或者标题变了。
    fn moved(&self, side: Side, now: &WebNavigation) {
        let slot = self.slot(side);
        batch(|| {
            let url = shown(&now.url);
            if !url.is_empty() && slot.url.get_untracked() != url {
                slot.typed.set(if url == BLANK { String::new() } else { url.clone() });
                slot.url.set(url);
            }
            slot.title.set(now.title.clone());
            slot.loading.set(now.loading);
            slot.can_back.set(now.can_go_back);
            slot.can_forward.set(now.can_go_forward);
        });
    }

    // 和网页里的脚本说话

    /// 让 `side` 的网页做一件事，不等结果。
    fn tell(&self, side: Side, what: String) {
        self.slot(side).page.inject_java_script(format!("window.__nmerge?.{what}"));
    }

    async fn ask(&self, side: Side, script: &str) -> Result<JsonValue, String> {
        let answer = self.slot(side).page.evaluate(script, EvaluateOptions::default()).await;
        answer.map(|a| a.value).map_err(|e| format!("{e:?}"))
    }

    /// 网页里的脚本来了消息。内容出自网页，不能全信，只挑认得的往外传。
    fn heard(&self, side: Side, message: &str) {
        let Some(message) = message.parse::<JsonValue>().ok() else { return };
        let does = |what: Together| self.app.shared.web.with_untracked(|w| w.does(what));
        let together = match message["kind"].as_str() {
            Some("ready") => {
                let zoom = self.app.shared.web.with_untracked(|w| w.zoom);
                if zoom != 100 {
                    self.tell(side, format!("zoom({zoom})"));
                }
                return self.collect(side);
            }
            Some("changed") => return self.collect(side),
            Some("scroll") => does(Together::Scroll),
            Some("click") => does(Together::Click),
            Some("input") => does(Together::Input),
            _ => false,
        };
        if together {
            self.sides().iter().filter(|s| **s != side).for_each(|s| self.tell(*s, format!("apply({message})")));
        }
    }

    /// 重新读一遍网页上的文字。
    fn collect(&self, side: Side) {
        let pages = *self;
        self.app.start(async move {
            let script = "window.__nmerge ? { title: document.title, texts: __nmerge.texts() } : null";
            let Ok(JsonValue::Object(found)) = pages.ask(side, script).await else { return };
            // 打开时报来的标题有时是空的。
            let title = found["title"].as_str().unwrap_or_default();
            if !title.is_empty() {
                pages.slot(side).title.set(title.to_owned());
            }
            let all: Vec<String> = found["texts"].as_array().into_iter().flatten().filter_map(|t| t.as_str()).map(|t| t.replace('\n', " ")).collect();
            pages.slot(side).read.set(true);
            let texts = pages.slot(side).texts;
            if texts.with_untracked(|t| *t.0 != all) {
                texts.set(Shot(all.into()));
            } else {
                // 文字没变，但网页可能重新打开过，颜色没了。
                untracked(|| pages.mark(side));
            }
        });
    }

    /// 把差异标在网页上：整段的底色，和里面不同的字。
    fn mark(&self, side: Side) {
        let palette = self.app.shared.palette.get();
        let compared = self.compared.get().0;
        let current = self.current.get();
        let shown = self.app.shared.web.with(|w| w.highlight);
        let looks = [
            ("nmerge-difference", Shade::Difference, false),
            ("nmerge-current", Shade::Selected, true),
            ("nmerge-word", Shade::Word, false),
            ("nmerge-current-word", Shade::SelectedWord, true),
        ];
        let kept = |i: usize, selected: bool| shown && (current == Some(i)) == selected && !compared.hunks[i].ignored;
        let marks = looks.iter().enumerate().map(|(n, &(name, shade, selected))| {
            let places: Vec<JsonValue> = if n < 2 {
                let hunks = compared.hunks.iter().enumerate().filter(|(i, _)| kept(*i, selected));
                hunks.flat_map(|(_, h)| h.range(side)).map(|line| vec![line].into()).collect()
            } else {
                let spans = compared.inline(side).iter().filter(|s| kept(s.hunk, selected));
                spans.map(|s| vec![s.line, s.columns.start, s.columns.end].into()).collect()
            };
            let swatch = palette[shade];
            let color = |c: u32| format!("#{c:06x}");
            // 底色是浅的，深色网页上的浅字会看不清，所以字也定下颜色。
            let look = [("name", name.into()), ("back", color(swatch.back).into()), ("text", color(swatch.text.unwrap_or(0)).into()), ("places", places.into())];
            JsonValue::Object(look.into_iter().map(|(k, v): (&str, JsonValue)| (k.to_owned(), v)).collect())
        });
        let marks = JsonValue::Array(marks.collect());
        self.tell(side, format!("mark({marks})"));
    }

    // 在差异之间跳转

    fn go_to(&self, hunk: Option<usize>) {
        let Some(i) = hunk else { return self.say(tr("没有别的差异了")) };
        self.current.set(Some(i));
        let compared = self.compared.get_untracked().0;
        for side in self.sides() {
            // 这一栏没有对应的文字时，停在它前面那一段。
            let range = compared.hunks[i].range(*side);
            let line = if range.is_empty() { range.start.saturating_sub(1) } else { range.start };
            self.tell(*side, format!("show({line})"));
        }
        self.say("");
    }

    fn step(&self, forward: bool, keep: impl Fn(&Hunk) -> bool) {
        let from = self.current.get_untracked();
        let c = self.compared.get_untracked().0;
        self.go_to(if forward { c.next(from, keep) } else { c.previous(from, keep) });
    }
}

/// 每段文字当成一行来比较。
fn compare(texts: &[Vec<String>], options: &Options) -> Comparison {
    let all: Vec<String> = texts.iter().map(|t| t.join("\n")).collect();
    let options = Options { inline: true, ..*options };
    match &all[..] {
        [left, middle, right] => Comparison::three_way([left, middle, right], &options, None, &[], &Context::default()),
        [left, right] => Comparison::with_context(left, right, &options, &Context::default()),
        _ => Comparison::default(),
    }
}

/// 是不是网址。
pub fn is_url(text: &str) -> bool {
    let start = text.trim_start().get(..8).unwrap_or(text).to_ascii_lowercase();
    start.starts_with("http://") || start.starts_with("https://")
}

/// 地址栏里写的变成能打开的地址：网址、文件路径，或者没写 `https://` 的网址。
fn address(typed: &str) -> String {
    let typed = typed.trim();
    if typed.is_empty() {
        BLANK.to_owned()
    } else if let Some(path) = file_url_path(typed).or_else(|| Path::new(typed).exists().then(|| typed.into())) {
        serve::url_of(&path).unwrap_or_else(|| typed.to_owned())
    } else if is_url(typed) || ["about:", "file:"].iter().any(|s| typed.starts_with(s)) {
        typed.to_owned()
    } else {
        format!("https://{typed}")
    }
}

/// 给人看的地址：程序自己交出去的本机文件写成路径。
fn shown(url: &str) -> String {
    serve::path_of(url).map_or_else(|| url.to_owned(), |p| p.display().to_string())
}

/// 网页重新打开以后，过这么久再读一遍文字：有些网页的内容是后来才填进去的。
const SETTLE: Duration = Duration::from_millis(800);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_completed() {
        assert_eq!(address(" example.com/a "), "https://example.com/a");
        assert_eq!(address("HTTP://a.b"), "HTTP://a.b");
        assert_eq!(address(""), BLANK);
        assert_eq!(address("about:blank"), BLANK);
        let page = std::env::temp_dir().join(format!("nmerge-address-{}.html", std::process::id()));
        std::fs::write(&page, "").unwrap();
        let url = address(&page.display().to_string());
        assert!(url.starts_with("http://127.0.0.1:"));
        assert!(shown(&url).ends_with(".html") && !shown(&url).contains("127.0.0.1"));
        std::fs::remove_file(page).unwrap();
        assert!(is_url("https://a") && !is_url("httpd") && !is_url("汉字汉字"));
    }

    #[test]
    fn text_pieces_are_compared_as_lines() {
        let page = |all: &[&str]| all.iter().map(|t| (*t).to_owned()).collect::<Vec<_>>();
        let c = compare(&[page(&["标题", "价格 10", "尾"]), page(&["标题", "价格 12", "尾", "新的"])], &Options::default());
        assert_eq!(c.hunks.len(), 2);
        assert_eq!((c.hunks[0].range(Side::Left), c.hunks[1].range(Side::Right)), (1..2, 3..4));
        assert_eq!(c.inline(Side::Right)[0].line, 1);
        assert_eq!(compare(&[page(&[]), page(&[])], &Options::default()).hunks.len(), 0);
    }
}
