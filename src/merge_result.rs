//! 合并结果窗格：几份原文只看不改，每处差异选取哪一侧，另外拼出一份结果来保存。

use std::{path::PathBuf, rc::Rc};

use nmerge_core::{Edit, Eol, Labels, MergeResult, Origin, Side, TextFile, apply_edits, lines_of};
use nsh_base::{
    Editor, alert_dialog, editor,
    editor::{EditorApi, EditorCommand, EditorDecoration, EditorEdit, EditorGutterMark, EditorPosition, EditorRange, EditorSelection},
};
use nsh_core::{element::{StyleRefinement, desktop::popup_menu}, prelude::*};

use crate::{
    app::Shot,
    menu,
    pane::{background, blank},
    status::{cell, divider, eol_name, press, row},
    store::{Compared, Store, conflict},
    ui::theme::{self, Shade},
};
use nmerge_core::lang::{fill, tr};

fn labels() -> Labels {
    Labels { conflict: tr("〈这里有冲突，还没选〉"), unresolved: tr("〈这里不同，还没选〉"), nothing: tr("〈所选的一侧这里没有行〉") }
}

/// 撤销用的记录合计最多记这么多行，再多就从最早的丢起。
const REMEMBERED: usize = 10_000_000;

type Model = Shot<MergeResult>;

/// 一次合并。原文和对比结果从开始那一刻起就固定了。
#[derive(Clone, Copy)]
pub struct Session {
    compared: Stored<Compared>,
    pub model: Signal<Model>,
    pub text: Signal<SharedString>,
    /// 上次存盘（或刚开始）时的文字。
    saved: Signal<SharedString>,
    pub path: Signal<Option<PathBuf>>,
    /// 全部换成这种换行符；`None` 是每行保持原样。
    pub eol: Signal<Option<Eol>>,
    editor: ComponentRef<Editor>,
    caret: Signal<(u32, u32)>,
    /// 键盘在结果里，而不在上面的某一栏。
    pub focused: Signal<bool>,
    /// 文字和当时每一行的来历。撤销时编辑器只还原文字，来历靠它找回。
    steps: Stored<Vec<(SharedString, Model)>>,
    /// 开始之前各栏是不是只读。
    locks: [bool; 3],
}

impl PartialEq for Session {
    fn eq(&self, other: &Session) -> bool {
        self.text == other.text
    }
}

impl Session {
    fn api(&self) -> Option<Rc<EditorApi>> {
        self.editor.api::<EditorApi>()
    }

    pub fn compared(&self) -> Compared {
        self.compared.get()
    }

    pub fn is_modified(&self) -> bool {
        self.text.with(|t| self.saved.with(|s| t != s))
    }

    /// 还没解决的冲突数，和还没选的总数。
    pub fn left(&self) -> (usize, usize) {
        let open = self.model.with(|m| m.unresolved());
        let conflicts = self.compared.with(|c| open.iter().filter(|&&i| conflict(&c.comparison.hunks[i])).count());
        (conflicts, open.len())
    }

    /// 结果存到的文件名，定了才有。
    pub fn file_name(&self) -> Option<String> {
        self.path.with(|p| Some(p.as_ref()?.file_name()?.to_string_lossy().into_owned()))
    }

    fn remember(&self, text: SharedString, model: Model) {
        self.steps.with(|steps| {
            steps.retain(|s| s.0 != text);
            steps.push((text, model));
            let mut total: usize = steps.iter().map(|s| s.1.lines().len()).sum();
            while total > REMEMBERED && steps.len() > 2 {
                total -= steps.remove(0).1.lines().len();
            }
        });
    }

    /// 选取或取消以后，把编辑交给编辑器，一步撤销。
    fn apply(&self, model: MergeResult, edits: Vec<Edit>) {
        if edits.is_empty() {
            return;
        }
        let (old, model) = (self.text.get_untracked(), Shot(Rc::new(model)));
        let new = SharedString::from(apply_edits(&old, &edits));
        self.remember(old, self.model.get_untracked());
        self.remember(new.clone(), model.clone());
        // 窗格刚打开、编辑器还没有时，只换文字就够了。
        if let Some(api) = self.api() {
            let at = |(line, column)| EditorPosition::new(line, column);
            let edits = edits.into_iter().map(|e| EditorEdit::new(EditorRange::new(at(e.start), at(e.end)), e.text));
            api.edit(edits.collect());
        }
        batch(|| {
            self.model.set(model);
            self.text.set(new);
        });
    }

    /// 编辑器里的文字变了。返回能不能接受：改到占位行的不行。
    fn accept(&self, text: SharedString) -> bool {
        let old = self.text.get_untracked();
        if old == text {
            return true;
        }
        let known = self.steps.with(|s| s.iter().find(|s| s.0 == text).map(|s| s.1.clone()));
        let model = known.or_else(|| {
            let mut model = MergeResult::clone(&self.model.get_untracked().0);
            model.typed(&old, &text).ok()?;
            Some(Shot(Rc::new(model)))
        });
        let Some(model) = model else { return false };
        batch(|| {
            self.model.set(model);
            self.text.set(text);
        });
        true
    }

    /// 光标所在的那处差异。
    fn hunk_at(&self, line: u32) -> Option<usize> {
        self.model.with_untracked(|m| m.lines().get(line as usize).and_then(|l| l.hunk))
    }

    /// 让第 `hunk` 处差异露出来，光标已经在里面就不动。
    fn reveal(&self, hunk: usize) {
        if self.hunk_at(self.caret.get_untracked().0) == Some(hunk) {
            return;
        }
        let line = self.model.with_untracked(|m| m.lines().iter().position(|l| l.hunk == Some(hunk)));
        if let (Some(line), Some(api)) = (line, self.api()) {
            let at = EditorPosition::new(line as u32, 0);
            self.caret.set((at.line, 0));
            api.set_selections(vec![EditorSelection::caret(at)]);
            api.reveal_position(at, true);
        }
    }
}

impl Store {
    /// 正在进行的合并。
    pub fn session_now(&self) -> Option<Session> {
        self.session.get_untracked()
    }

    /// 开始合并：各栏变成只读，全部差异都还没选。`path` 是结果存到哪里，没定时以后再问。
    pub fn begin_merge(&self, path: Option<PathBuf>) -> Option<Session> {
        if let Some(session) = self.session_now() {
            return Some(session);
        }
        let compared = self.fresh();
        if compared.comparison.significant() == 0 {
            self.say(tr("没有差异，不用合并"));
            return None;
        }
        let base = if self.three { Side::Middle } else { Side::Right };
        let model = MergeResult::new(&compared.comparison, base, labels());
        let lines = compared.source.texts.each_ref().map(|t| lines_of(t));
        let text = SharedString::from(model.text(&compared.comparison, &lines.each_ref().map(|t| &t[..])));
        let every = [Side::Left, Side::Right, Side::Middle];
        // 信号归标签，合并结束后窗格拆掉的过程中还会用到。
        let session = self.owner.run(|| Session {
            compared: stored(compared.clone()),
            model: signal(Shot(Rc::new(model))),
            saved: signal(text.clone()),
            text: signal(text),
            path: signal(path),
            eol: signal(None),
            editor: component_ref::<Editor>(),
            caret: signal((0, 0)),
            focused: signal(false),
            steps: stored(Vec::new()),
            locks: every.map(|s| self.pane(s).read_only.get_untracked()),
        });
        batch(|| {
            for side in every {
                self.pane(side).read_only.set(true);
            }
            self.session.set(Some(session));
            self.view.update(|v| v.result_pane = true);
        });
        self.say(tr("开始合并：给每处差异选取一侧"));
        Some(session)
    }

    /// 结束合并，各栏恢复原样。有没存的先问；用户取消时返回 `false`。
    pub async fn end_merge(&self) -> bool {
        let Some(session) = self.session_now() else { return true };
        if untracked(|| session.is_modified()) {
            let (_, open) = untracked(|| session.left());
            let body = if open > 0 {
                fill!("合并还没做完，有 {open} 处没有选。\n不保存的话，合并结果会丢掉。", open)
            } else {
                tr("合并结果还没有保存。").to_owned()
            };
            let dialog = alert_dialog()
                .title(tr("保存合并结果？"))
                .description(body)
                .action("save", tr("保存"))
                .destructive("discard", tr("不保存"))
                .cancel("cancel", tr("取消"));
            match self.app.answer(dialog).await.as_deref() {
                Some("save") if self.write_result(false).await => {}
                Some("discard") => {}
                _ => return false,
            }
        }
        batch(|| {
            self.session.set(None);
            for (side, lock) in [Side::Left, Side::Right, Side::Middle].into_iter().zip(session.locks) {
                self.pane(side).read_only.set(lock);
            }
        });
        self.refresh();
        self.focus();
        self.say(tr("合并已结束"));
        true
    }

    /// 选取或取消一侧，对选中的差异。
    pub fn choose(&self, side: Side) {
        let Some(session) = self.session_now() else { return };
        let compared = session.compared();
        // 键盘在结果里时，以那里的光标为准。
        let here = Some(session.caret.get_untracked().0).filter(|_| session.focused.get_untracked()).and_then(|l| session.hunk_at(l));
        let chosen = here.map_or_else(|| self.chosen(&compared), |h| vec![h]);
        let chosen: Vec<usize> = chosen.into_iter().filter(|&i| !compared.comparison.hunks[i].ignored).collect();
        if chosen.is_empty() {
            return self.say(tr("先选中一处差异"));
        }
        for &hunk in &chosen {
            self.change_result(session, |m, texts, now| m.toggle(hunk, side, &compared.comparison, texts, now));
        }
        if let [one] = chosen[..] {
            self.current.set(Some(one));
        }
    }

    /// 没解决的冲突全部取一侧。
    pub fn choose_all(&self, side: Side) {
        let Some(session) = self.session_now() else { return };
        let compared = session.compared();
        self.change_result(session, |m, texts, now| m.choose_all(side, &compared.comparison, texts, now));
    }

    fn change_result(&self, session: Session, change: impl FnOnce(&mut MergeResult, &[&[&str]], &str) -> Vec<Edit>) {
        let compared = session.compared();
        let lines = compared.source.texts.each_ref().map(|t| lines_of(t));
        let mut model = MergeResult::clone(&session.model.get_untracked().0);
        let edits = change(&mut model, &lines.each_ref().map(|t| &t[..]), &session.text.get_untracked());
        session.apply(model, edits);
    }

    /// 在合并结果里自动处理不冲突的差异，然后停在第一处冲突上。
    pub fn merge_into_result(&self) {
        let Some(session) = self.begin_merge(None) else { return };
        let compared = session.compared();
        let mut count = 0;
        self.change_result(session, |m, texts, now| {
            let (n, edits) = m.resolve(&compared.comparison, texts, now);
            count = n;
            edits
        });
        let (conflicts, _) = untracked(|| session.left());
        self.say(fill!("自动合并了 {count} 处，还有 {conflicts} 处冲突", count, conflicts));
        self.current.set(None);
        self.next_conflict(true);
    }

    /// 下一处（或上一处）冲突；正在合并时跳过已经解决的。
    pub fn next_conflict(&self, forward: bool) {
        let open = self.session_now().map(|s| s.model.with_untracked(|m| m.unresolved()));
        let compared = self.fresh();
        let hunks = &compared.comparison.hunks;
        let stops = |h: &nmerge_core::Hunk| {
            conflict(h) && open.as_ref().is_none_or(|o| hunks.iter().position(|x| x == h).is_some_and(|i| o.contains(&i)))
        };
        if forward { self.next(stops) } else { self.previous(stops) }
    }

    pub fn save_result(&self, elsewhere: bool) {
        let this = *self;
        self.start(async move {
            this.write_result(elsewhere).await;
        });
    }

    /// 保存合并结果。没定位置或 `elsewhere` 时先选。返回是否已保存。
    async fn write_result(&self, elsewhere: bool) -> bool {
        let Some(session) = self.session_now() else { return true };
        let (_, open) = untracked(|| session.left());
        if open > 0 {
            let body = fill!("还有 {open} 处没有选。\n其中的冲突会写成冲突标记（<<<<<<<），以后可以重新打开接着合并；不冲突的取改过的那一侧。", open);
            if !self.app.ask(tr("还没合并完，现在就保存？"), body, tr("保存")).await {
                return false;
            }
        }
        let path = match session.path.get_untracked().filter(|_| !elsewhere) {
            Some(path) => path,
            None => match file_dialog().title(tr("合并结果另存为")).file_name(untracked(|| session.file_name()).unwrap_or_else(|| tr("合并结果").to_owned())).save_file().await {
                Ok(Some(path)) => path,
                Ok(None) => return false,
                Err(e) => {
                    self.fail(tr("无法打开对话框"), e).await;
                    return false;
                }
            },
        };
        let text = session.text.get_untracked();
        let (file, body) = self.result_file(session);
        if self.write_file(path.clone(), file, body.into()).await.is_none() {
            return false;
        }
        session.path.set(Some(path));
        session.saved.set(text);
        true
    }

    /// 结果要存的内容。编码跟改过的那一侧，每行的换行符跟它的来处。
    fn result_file(&self, session: Session) -> (TextFile, String) {
        let compared = session.compared();
        let lines = compared.source.texts.each_ref().map(|t| lines_of(t));
        let names = [Side::Left, Side::Right, Side::Middle].map(|s| untracked(|| self.pane(s).name()));
        let output = session.model.with_untracked(|m| {
            m.output(&compared.comparison, &lines.each_ref().map(|t| &t[..]), &session.text.get_untracked(), &names)
        });
        let file = |side: Side| compared.source.file(side);
        let moved = |side: Side| file(side).encoding_name() != file(Side::Middle).encoding_name();
        let base = if self.three && moved(Side::Left) && !moved(Side::Right) { Side::Left } else { Side::Right };
        let mut out = TextFile::clone(file(base));
        match session.eol.get_untracked() {
            Some(eol) => out.set_eol(eol),
            None => {
                let eols = compared.source.eols();
                let own = |line: &Option<(Side, u32)>| line.map_or(out.eol(), |(side, l)| eols[side.index()].of_line(l as usize));
                let all: Vec<Eol> = output.lines.iter().map(own).collect();
                out.adopt_eols(&output.text, &[(0, all)]);
            }
        }
        (out, output.text)
    }

    /// 合并时，撤销、剪贴板这些命令由结果的编辑器执行。返回是不是做了。
    pub fn result_command(&self, command: EditorCommand) -> bool {
        let Some(session) = self.session_now() else { return false };
        let travel = matches!(command, EditorCommand::Undo | EditorCommand::Redo);
        let Some(api) = session.api().filter(|_| travel || session.focused.get_untracked()) else { return false };
        let back = if matches!(command, EditorCommand::Undo) { EditorCommand::Redo } else { EditorCommand::Undo };
        api.run(command);
        if travel && !session.accept(api.value().into()) {
            // 太早的步骤已经丢掉，不知道那时每行的来历。
            api.run(back);
            self.say(tr("不能再往回撤销了"));
        }
        true
    }

    fn typed_in_result(&self, session: Session, text: SharedString) {
        if !session.accept(text) {
            if let Some(api) = session.api() {
                api.run(EditorCommand::Undo);
            }
            self.say(tr("先给这处差异选取一侧，再修改"));
        }
    }
}

/// 记号的文字和颜色：取自哪一侧、自己写的，还是没选。
fn mark(origin: Origin) -> (&'static str, u32) {
    match origin {
        Origin::From(Side::Left, _) => (tr("左"), 0x1f6fc4),
        Origin::From(Side::Middle, _) => (tr("中"), 0x1e8f8a),
        Origin::From(Side::Right, _) => (tr("右"), 0x8a3fc0),
        Origin::Edited => (tr("改"), 0x2c8a3a),
        Origin::Unresolved => (tr("？"), 0xcc2b1d),
        Origin::Nothing => ("", 0x808080),
    }
}

/// 来源记号和底色。相邻的、来历相同的行合成一个。
fn marks(store: Store, session: Session) -> Vec<EditorDecoration> {
    let palette = store.palette.get();
    let current = store.current.get();
    let at = |line: usize, column: u32| EditorPosition::new(line as u32, column);
    let mut all = vec![blank(); 1 + (palette.version % 4) as usize];
    let mut selected = Vec::new();
    let widths: Vec<u32> = session.text.with(|t| t.split('\n').map(|l| l.encode_utf16().count() as u32).collect());
    session.model.with(|model| {
        let kind = |i: usize| {
            let line = model.lines()[i];
            (line.hunk, mark(line.origin))
        };
        let count = model.lines().len().min(widths.len());
        let mut start = 0;
        while start < count {
            let (hunk, (name, color)) = kind(start);
            let end = (start + 1..count).find(|&i| kind(i) != kind(start)).unwrap_or(count);
            if hunk.is_some() || name == tr("改") {
                let mut line = EditorDecoration::default();
                line.range = EditorRange::new(at(start, 0), at(end - 1, u32::from(end - start > 1)));
                let shade = if name == tr("？") { Shade::Difference } else { Shade::Ignored };
                line.line_style = Some(background(rgb(palette[shade].back)));
                let mut strip = EditorGutterMark::default();
                strip.style = Some(StyleRefinement::default().bg(rgb(color)).w(px(5.0)).into());
                line.gutter = Some(strip);
                if current.is_some() && hunk == current {
                    let mut chosen = line.clone();
                    chosen.gutter = None;
                    chosen.line_style = Some(background(rgb(palette[Shade::Selected].back)));
                    selected.push(chosen);
                }
                all.push(line);
                // 每一段的第一行末尾写上来处。
                let mut word = EditorDecoration::default();
                word.range = EditorRange::new(at(start, widths[start]), at(start, widths[start]));
                word.label = Some(name.into());
                word.label_style = Some(StyleRefinement::default().ml(px(8.0)).text_size(px(10.0)).text_color(rgb(color)).into());
                all.push(word);
            }
            start = end;
        }
    });
    all.extend(selected);
    all
}

pub fn result_pane(store: Store, session: Session) -> impl IntoElement {
    // 上面选中哪处，结果就跟到哪处。
    effect(move || {
        if let Some(hunk) = store.current.get() {
            untracked(|| session.reveal(hunk));
        }
    });
    let start = stored((0.0_f32, 0.0_f32));
    view()
        .h(move || px(store.result_height.get()))
        .child(
            view()
                .h(px(4.0))
                .bg(theme::CHROME)
                .cursor(Cursor::RowResize)
                .claim_touches(TouchClaim::on_start())
                .on_responder_grant(move |e: &ResponderEvent| {
                    start.replace((e.page.y.0, store.result_height.get_untracked()));
                })
                .on_responder_move(move |e: &ResponderEvent| {
                    let (y, height) = start.get();
                    store.result_height.set((height + y - e.page.y.0).clamp(80.0, 600.0));
                }),
        )
        .child(
            view()
                .h(px(20.0))
                .px_1()
                .justify_center()
                .bg(move || if session.focused.get() { theme::ACTIVE_HEADER } else { theme::INACTIVE_HEADER })
                .child(cell(move || SharedString::from(fill!("{0}合并结果", [if session.is_modified() { "* " } else { "" }])))),
        )
        .child(
            editor()
                .component_ref(&session.editor)
                .accessibility_label(crate::lang::spoken("合并结果"))
                .value(move || Some(session.text.get()))
                .on_change(move |text: &SharedString| store.typed_in_result(session, text.clone()))
                .on_focus(move || session.focused.set(true))
                .on_selection_change(move |all: &Vec<EditorSelection>| {
                    let Some(s) = all.last() else { return };
                    session.caret.set((s.head.line, s.head.column));
                    // 在结果里点到哪处差异，上面也跟过去。
                    if session.focused.get_untracked()
                        && let Some(hunk) = session.hunk_at(s.head.line).filter(|h| store.current.get_untracked() != Some(*h))
                    {
                        store.go_to(hunk);
                    }
                })
                .on_context_menu(move |_: &editor::EditorContextMenuEvent| {
                    session.focused.set(true);
                    let _ = popup_menu(menu::result_context(store));
                })
                .language(move || {
                    session.file_name().or_else(|| Some(store.pane(Side::Right).name())).map(SharedString::from)
                })
                .highlighting(move || store.view.with(|v| v.highlight))
                .tab_size(move || Some(store.view.with(|v| v.tab_size)))
                .hard_tabs(move || Some(!store.view.with(|v| v.tab_spaces)))
                .gutter_decorations_width(px(8.0))
                .line_numbers(move || store.view.with(|v| v.line_numbers))
                .show_whitespaces(move || store.view.with(|v| v.whitespace))
                .font_family(move || store.font.get())
                .font_size(move || px(store.view.with(|v| v.font_size())))
                .line_height(move || px(store.view.with(|v| v.line_height())))
                .folding(false)
                .auto_close(false)
                .indent_guides(false)
                .active_line(false)
                .scroll_beyond_last_line(false)
                .decorations(move || marks(store, session))
                .flex_1()
                .bg(theme::EDITOR),
        )
        .child(status(store, session))
}

/// 结果的状态栏：没解决的有几处、存到哪里、光标、编码和换行符。
fn status(store: Store, session: Session) -> impl IntoElement {
    let left = computed(move || session.left());
    let count = move || SharedString::from(fill!("冲突：{0}，没选的：{1}", [left.get().0, left.get().1]));
    let path = move || SharedString::from(session.path.with(|p| p.as_ref().map_or(tr("还没定保存位置").to_owned(), |p| p.display().to_string())));
    let caret = move || {
        let (line, column) = session.caret.get();
        SharedString::from(fill!("行：{0}  列：{1}", [line + 1, column + 1]))
    };
    let eol = move || SharedString::from(session.eol.get().map_or(tr("各行原来的换行符"), eol_name));
    let encoding = store.owner.run(|| computed(move || {
        session.model.with(|_| ());
        SharedString::from(untracked(|| store.result_file(session).0.encoding_name()))
    }));
    row()
        .child(cell(count))
        .child(divider())
        .child(cell(path).flex_1())
        .child(divider())
        .child(cell(caret))
        .child(divider())
        .child(cell(encoding))
        .child(divider())
        .child(press("结果的换行符", cell(eol), move || {
            let _ = popup_menu(menu::result_eols(store));
        }))
}

/// 选取某一侧的菜单文字。
pub fn choose_label(side: Side, all: bool) -> &'static str {
    match (side, all) {
        (Side::Left, false) => tr("选取左侧"),
        (Side::Middle, false) => tr("选取中间"),
        (Side::Right, false) => tr("选取右侧"),
        (Side::Left, true) => tr("没解决的冲突都取左侧"),
        (Side::Middle, true) => tr("没解决的冲突都取中间"),
        (Side::Right, true) => tr("没解决的冲突都取右侧"),
    }
}
