//! 过滤器对话框里的两页：行过滤器和置换过滤器。

use nmerge_core::Replacement;
use nsh_base::{Input, button, checkbox, input};
use nsh_core::prelude::*;

use crate::{
    rules::RuleSettings,
    ui::{
        form::{X, Y, check, label, push, words},
        theme,
    },
};
use nmerge_core::lang::tr;

/// 一条行过滤器。
#[derive(Clone, Copy, PartialEq)]
struct Line {
    on: Signal<bool>,
    text: Signal<String>,
}

/// 一条置换过滤器。
#[derive(Clone, Copy, PartialEq)]
struct Pair {
    on: Signal<bool>,
    find: Signal<String>,
    with: Signal<String>,
    regex: Signal<bool>,
    match_case: Signal<bool>,
    whole_word: Signal<bool>,
}

impl Pair {
    fn new(r: Replacement) -> Pair {
        Pair {
            on: signal(r.enabled),
            find: signal(r.find),
            with: signal(r.with),
            regex: signal(r.regex),
            match_case: signal(r.match_case),
            whole_word: signal(r.whole_word),
        }
    }

    fn get(&self) -> Replacement {
        Replacement {
            enabled: self.on.get(),
            find: self.find.get(),
            with: self.with.get(),
            regex: self.regex.get(),
            match_case: self.match_case.get(),
            whole_word: self.whole_word.get(),
        }
    }
}

/// 正在改的内容，按“确定”才生效。
#[derive(Clone, Copy)]
pub struct Draft {
    lines_on: Signal<bool>,
    lines: Signal<Vec<(usize, Line)>>,
    pairs_on: Signal<bool>,
    pairs: Signal<Vec<(usize, Pair)>>,
    /// 正在哪一条上，和下一条的编号。
    line: Signal<usize>,
    pair: Signal<usize>,
    next: Signal<usize>,
    /// 对话框。新条目的信号归它管，换一页也还在。
    owner: Owner,
}

impl Draft {
    pub fn new(now: RuleSettings) -> Draft {
        let next = now.lines.len() + now.pairs.len();
        let lines = now.lines.into_iter().map(|(on, text)| Line { on: signal(on), text: signal(text) });
        let pairs = now.pairs.into_iter().map(Pair::new);
        Draft {
            lines_on: signal(now.lines_on),
            lines: signal(lines.enumerate().collect()),
            pairs_on: signal(now.pairs_on),
            pairs: signal(pairs.enumerate().collect()),
            line: signal(usize::MAX),
            pair: signal(usize::MAX),
            next: signal(next),
            owner: Owner::current(),
        }
    }

    /// 有写错的正则表达式时返回它。
    pub fn finish(&self) -> Result<RuleSettings, String> {
        untracked(|| {
            let mut new = RuleSettings::default();
            (new.lines_on, new.pairs_on) = (self.lines_on.get(), self.pairs_on.get());
            new.lines = self.lines.with(|l| l.iter().map(|(_, l)| (l.on.get(), l.text.get())).filter(|l| !l.1.is_empty()).collect());
            new.pairs = self.pairs.with(|p| p.iter().map(|(_, p)| p.get()).filter(|p| !p.find.is_empty()).collect());
            let line = |text: &str| Replacement { find: text.to_owned(), regex: true, ..Replacement::default() };
            let mut all = new.lines.iter().map(|l| line(&l.1)).chain(new.pairs.iter().cloned());
            if let Some(wrong) = all.find(|r| r.pattern().is_none()) {
                return Err(wrong.find);
            }
            new.compile();
            Ok(new)
        })
    }

    fn id(&self) -> usize {
        let id = self.next.get_untracked();
        self.next.set(id + 1);
        id
    }

    fn add_line(&self) {
        let id = self.id();
        self.line.set(id);
        let new = self.owner.run(|| Line { on: signal(true), text: signal(String::new()) });
        self.lines.update(|l| l.push((id, new)));
        self.lines_on.set(true);
    }

    fn add_pair(&self) {
        let id = self.id();
        self.pair.set(id);
        let new = self.owner.run(|| Pair::new(Replacement { enabled: true, ..Replacement::default() }));
        self.pairs.update(|p| p.push((id, new)));
        self.pairs_on.set(true);
    }

    pub fn lines_page(self) -> impl IntoElement {
        let row = move |id: usize, line: Line| {
            row(move || self.line.get() == id)
                .child(tick(tr("启用"), line.on))
                .child(cell(tr("正则表达式"), line.text, untracked(|| self.line.get() == id), move || self.line.set(id)).flex_1())
        };
        view()
            .flex_1()
            .child(check((7.0, 7.0, 351.0, 15.0), "启用行过滤器", move || self.lines_on.get(), move |on| self.lines_on.set(on)))
            .child(label((7.0, 24.0, 500.0, 10.0), tr("符合的行有没有、是什么都不算差异。每行一个正则表达式：")))
            .child(rows((6.0, 39.0, 516.0, 111.0), move || self.lines.get(), row))
            .child(push((6.0, 156.0, 50.0, 14.0), "新建", false, move || self.add_line()))
            .child(push((61.0, 156.0, 50.0, 14.0), "删除", false, move || drop_one(self.lines, self.line)))
    }

    pub fn pairs_page(self) -> impl IntoElement {
        let row = move |id: usize, pair: Pair| {
            let here = move || self.pair.set(id);
            row(move || self.pair.get() == id)
                .child(tick(tr("启用"), pair.on))
                .child(cell(tr("查找"), pair.find, untracked(|| self.pair.get() == id), here).flex_1())
                .child(cell(tr("替换成"), pair.with, false, here).flex_1())
                .child(tick(tr("正则"), pair.regex))
                .child(tick(tr("大小写"), pair.match_case))
                .child(tick(tr("全字"), pair.whole_word))
        };
        view()
            .flex_1()
            .child(label((8.0, 6.0, 516.0, 10.0), tr("只有下面这些改动的差异不算差异，左边是改之前，右边是改之后。补丁里照样写出来。")))
            .child(check((8.0, 24.0, 351.0, 10.0), "启用置换过滤器", move || self.pairs_on.get(), move |on| self.pairs_on.set(on)))
            .child(rows((6.0, 40.0, 516.0, 111.0), move || self.pairs.get(), row))
            .child(push((7.0, 156.0, 50.0, 14.0), "添加", false, move || self.add_pair()))
            .child(push((63.0, 156.0, 50.0, 14.0), "删除", false, move || drop_one(self.pairs, self.pair)))
            .child(push((474.0, 156.0, 50.0, 14.0), "清空", false, move || self.pairs.set(Vec::new())))
    }
}

/// 去掉正在的那一条，没有就去掉最后一条。
fn drop_one<T: Clone + 'static>(all: Signal<Vec<(usize, T)>>, chosen: Signal<usize>) {
    let id = chosen.get_untracked();
    all.update(|all| {
        let at = all.iter().position(|(i, _)| *i == id).or(all.len().checked_sub(1));
        if let Some(at) = at {
            all.remove(at);
        }
    });
}

fn rows<T: Clone + PartialEq + 'static, E: IntoElement + 'static>(
    (x, y, w, h): (f32, f32, f32, f32),
    all: impl Fn() -> Vec<(usize, T)> + 'static,
    row: impl Fn(usize, T) -> E + 'static,
) -> impl IntoElement {
    view()
        .absolute()
        .left(px(x * X))
        .top(px(y * Y))
        .w(px(w * X))
        .h(px(h * Y))
        .bg(theme::EDITOR)
        .border_1()
        .border_color(theme::BOX)
        .child(scroll().flex_1().child(each(computed(all), |one| one.0, move |one, _| {
            let (id, one) = one.get_untracked();
            row(id, one)
        })))
}

fn row(chosen: impl Fn() -> bool + 'static) -> View {
    view()
        .flex_row()
        .items_center()
        .h(px(24.0))
        .px(px(4.0))
        .gap(px(5.0))
        .bg(move || if chosen() { theme::CHROME_PRESSED } else { theme::EDITOR })
}

fn cell(name: &'static str, value: Signal<String>, focus: bool, on_focus: impl Fn() + 'static) -> Input {
    input()
        .label(name)
        .value(move || value.get())
        .on_change(move |v: &str| value.set(v.to_owned()))
        .auto_focus(focus)
        .on_focus(on_focus)
        .h(px(20.0))
        .px(px(3.0))
        .bg(theme::EDITOR)
        .border_1()
        .border_color(theme::BOX)
        .text_size(theme::UI_TEXT)
        .text_color(theme::TEXT)
}

fn tick(title: &'static str, on: Signal<bool>) -> impl IntoElement {
    checkbox()
        .accessibility_label(title)
        .checked(move || on.get())
        .on_change(move |v: &bool| on.set(*v))
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .indicator_style(|s| s.size(px(13.0)).items_center().justify_center().bg(theme::EDITOR).border_1().border_color(theme::BOX))
        .indicator(when(move || on.get(), || words("✓").text_size(px(10.0))))
        .child(words(title))
}

/// 上面的几个标签页。
pub fn tabs(page: Signal<usize>, titles: &'static [&'static str]) -> impl IntoElement {
    let one = |(i, title): (usize, &&'static str)| {
        button()
            .h(px(22.0))
            .px(px(12.0))
            .items_center()
            .justify_center()
            .border_1()
            .border_color(theme::LINE)
            .bg(move || if page.get() == i { theme::EDITOR } else { theme::CHROME })
            .on_press(move || page.set(i))
            .child(words(tr(title)))
    };
    view().flex_row().gap(px(2.0)).px(px(9.0)).pt(px(6.0)).children(titles.iter().enumerate().map(one).collect::<Vec<_>>())
}
