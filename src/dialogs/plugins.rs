//! 选插件、写流水线；全部插件的设置；添加和编辑插件。

use std::sync::Arc;

use nmerge_core::{Plugin, PluginKind, Plugins, Work};
use nsh_base::{button, checkbox};
use nsh_core::{
    element::desktop::{MenuItem, current_window, popup_menu},
    prelude::*,
};

use crate::{
    app::App,
    plugins::kind_name,
    ui::{
        form::{X, Y, check, choice, close, drop_button, field, label, list, open_dialog, push, typed_field, words},
        theme,
    },
};
use nmerge_core::lang::{fill, tr};

/// 说明文字，可以有几行。
fn about(place: (f32, f32, f32, f32), text: impl Fn() -> String + 'static) -> impl IntoElement {
    let (x, y, w, h) = place;
    scroll()
        .absolute()
        .left(px(x * X))
        .top(px(y * Y))
        .w(px(w * X))
        .h(px(h * Y))
        .px(px(3.0))
        .border_1()
        .border_color(theme::LINE)
        .child(words(move || SharedString::from(text())))
}

/// 选一个插件，或把几个串起来。`names` 是正在比较的文件名；`on_ok` 得到流水线，空的是不用。
pub fn choose_plugin(app: App, kind: PluginKind, now: String, names: Vec<String>, on_ok: impl Fn(String) + Clone + 'static) {
    let title = match kind {
        PluginKind::Unpack => tr("选择解包插件"),
        PluginKind::Prediff => tr("选择预比较插件"),
        PluginKind::Align => tr("选择对齐插件"),
        PluginKind::Edit => tr("选择脚本"),
    };
    let settings = app.shared.plugins;
    open_dialog("choose-plugin", title, (321.0, 174.0), move || {
        let pipeline = signal(now.clone());
        let name = signal(String::new());
        let arguments = signal(String::new());
        let wrong = signal(SharedString::default());
        // 正在选的这一个前面，已经串好的部分。
        let before = signal(String::new());
        let plugin = move || settings.with(|s| name.with(|n| s.plugins.find(n).cloned()));
        let rebuild = move || {
            let (name, arguments) = (name.get_untracked(), arguments.get_untracked());
            pipeline.set(format!("{}{name} {arguments}", before.get_untracked()).trim_end().to_owned());
            wrong.set(SharedString::default());
        };
        let pick = move |new: &str| {
            name.set(new.to_owned());
            arguments.set(untracked(plugin).map_or(String::new(), |p| p.arguments));
            rebuild();
        };
        if now.split_whitespace().count() == 1 {
            // 从菜单里挑好了一个，只等着写参数。
            pick(&now);
        } else if now.is_empty() {
            // 有专门给这种文件用的，先替用户挑上。
            let shown: Vec<&str> = names.iter().map(String::as_str).collect();
            let fit = settings.with_untracked(|s| s.plugins.of(kind).find(|p| Plugins::fits(p, &shown)).map(|p| p.name.clone()));
            fit.iter().for_each(|name| pick(name));
        }
        let shown = names.clone();
        let combo = move || {
            let any = settings.with(|s| s.any_file);
            let shown: Vec<&str> = shown.iter().map(String::as_str).collect();
            let all = settings.with(|s| {
                let fits = |p: &&Plugin| any || p.files.trim().is_empty() || Plugins::fits(p, &shown);
                s.plugins.of(kind).filter(fits).map(|p| (p.name.clone(), p.title().to_owned())).collect::<Vec<_>>()
            });
            list((92.0, 7.0, 220.0, 13.0), "插件名称", all, move || name.get(), move |v| pick(v))
        };
        let on_ok = on_ok.clone();
        let apply = move || {
            let text = pipeline.get_untracked().trim().to_owned();
            if !text.is_empty()
                && let Err(e) = settings.with_untracked(|s| s.plugins.check(kind, &text))
            {
                return wrong.set(e.into());
            }
            // 接下来可能还要开别的对话框，先关掉自己。
            close();
            on_ok(text);
        };
        let recent = move || {
            let all = settings.with_untracked(|s| s.recent.clone());
            let item = |one: String| MenuItem::new(one.clone()).on_select(move || pipeline.set(one.clone()));
            let none = vec![MenuItem::new(tr("（还没有用过的）")).disabled(true)];
            let _ = popup_menu(if all.is_empty() { none } else { all.into_iter().map(item).collect() });
        };
        let alias = move || {
            let new = Plugin {
                name: String::new(),
                title: String::new(),
                about: String::new(),
                kinds: vec![kind],
                files: String::new(),
                arguments: String::new(),
                needs_arguments: false,
                automatic: false,
                work: Work::Pipeline(pipeline.get_untracked()),
            };
            edit_plugin(new, settings.with_untracked(|s| s.plugins.clone()), None, move |new| {
                settings.update(|s| Arc::make_mut(&mut s.plugins).all.push(new));
            });
        };
        view()
            .flex_1()
            .child(label((7.0, 8.0, 83.0, 10.0), tr("插件名称：")))
            .child(dynamic(combo))
            .child(label((7.0, 26.0, 83.0, 10.0), tr("适用的文件：")))
            .child(label((92.0, 26.0, 220.0, 10.0), move || {
                SharedString::from(plugin().map_or(String::new(), |p| if p.files.is_empty() { tr("不限").to_owned() } else { p.files }))
            }))
            .child(label((7.0, 43.0, 83.0, 10.0), tr("说明：")))
            .child(about((92.0, 41.0, 220.0, 46.0), move || plugin().map_or(String::new(), |p| p.about().to_owned())))
            .child(label((7.0, 95.0, 83.0, 10.0), tr("参数：")))
            .child(typed_field((92.0, 93.0, 220.0, 12.0), "参数", arguments, false, move |_| rebuild(), apply.clone()))
            .child(check((7.0, 108.0, 300.0, 11.0), "列出全部插件，不管适不适合这种文件", move || settings.with(|s| s.any_file), move |on| settings.update(|s| s.any_file = on)))
            .children((kind == PluginKind::Unpack).then(|| {
                check((7.0, 120.0, 300.0, 11.0), "解包后仍按文本显示（否则 Excel 文件按表格显示）", move || settings.with(|s| s.same_window), move |on| settings.update(|s| s.same_window = on))
            }))
            .child(label((7.0, 135.0, 83.0, 10.0), tr("流水线：")))
            .child(field((92.0, 134.0, 207.0, 13.0), "流水线", pipeline, true, apply.clone()))
            .child(drop_button((299.0, 134.0, 13.0, 13.0), "用过的流水线", recent))
            .child(label((7.0, 146.0, 305.0, 8.0), move || wrong.get()))
            .child(push((7.0, 155.0, 80.0, 14.0), "插件设置...", false, move || plugins(app)))
            .child(push((91.0, 155.0, 58.0, 14.0), "存成插件...", false, alias))
            .child(push((153.0, 155.0, 20.0, 14.0), "|", false, move || {
                let now = pipeline.get_untracked();
                if !now.trim().is_empty() && !now.trim_end().ends_with('|') {
                    pipeline.set(format!("{} | ", now.trim_end()));
                    before.set(pipeline.get_untracked());
                    name.set(String::new());
                    arguments.set(String::new());
                }
            }))
            .child(push((210.0, 155.0, 50.0, 14.0), "确定", true, apply))
            .child(push((264.0, 155.0, 50.0, 14.0), "取消", false, close))
    });
}

/// 全部插件：哪些自动用，适合哪些文件，默认的参数；添加自己的。
pub fn plugins(app: App) {
    let settings = app.shared.plugins;
    open_dialog("plugins", "插件", (469.0, 256.0), move || {
        let draft = signal(settings.with_untracked(|s| Plugins::clone(&s.plugins)));
        let kind = signal(PluginKind::Unpack);
        let chosen = signal(None::<String>);
        let files = signal(String::new());
        let arguments = signal(String::new());
        let note = signal(SharedString::default());
        let choose = move |name: Option<String>| {
            let found = draft.with_untracked(|d| name.as_ref().and_then(|n| d.find(n)).map(|p| (p.files.clone(), p.arguments.clone())));
            let (f, a) = found.unwrap_or_default();
            batch(|| {
                files.set(f);
                arguments.set(a);
                chosen.set(name);
                note.set(SharedString::default());
            });
        };
        let change = move |f: &dyn Fn(&mut Plugin)| {
            let Some(name) = chosen.get_untracked() else { return };
            draft.update(|d| d.all.iter_mut().filter(|p| p.name == name).for_each(f));
        };
        // 只按名字生成行，勾选和改字时不重画。
        let shown = computed(move || draft.with(|d| d.of(kind.get()).map(|p| p.name.clone()).collect::<Vec<_>>()));
        let row = move |name: String| {
            let plugin = draft.with_untracked(|d| d.find(&name).cloned()).expect("行表里的插件都在");
            let (one, two, three) = (name.clone(), name.clone(), name.clone());
            let on = move || draft.with(|d| d.find(&one).is_some_and(|p| p.automatic));
            let seen = on.clone();
            let (title, about) = (plugin.title().to_owned(), plugin.about().to_owned());
            let what = match plugin.work {
                Work::Own => tr("自带").to_owned(),
                Work::Program(line) | Work::Pipeline(line) => line,
            };
            view()
                .flex_row()
                .items_center()
                .h(px(20.0))
                .px(px(4.0))
                .bg(move || if chosen.with(|c| c.as_ref() == Some(&two)) { theme::CHROME_PRESSED } else { theme::EDITOR })
                .child(
                    checkbox()
                        .accessibility_label(fill!("自动用 {0}", [title]))
                        .checked(on)
                        .on_change(move |v: &bool| {
                            let v = *v;
                            choose(Some(three.clone()));
                            change(&move |p| p.automatic = v);
                        })
                        .indicator_style(|s| s.size(px(13.0)).items_center().justify_center().bg(theme::EDITOR).border_1().border_color(theme::BOX))
                        .indicator(when(seen, || words("✓").text_size(px(10.0)))),
                )
                .child(
                    button()
                        .accessibility_label(title.clone())
                        .flex_1()
                        .flex_row()
                        .items_center()
                        .h(px(20.0))
                        .pl(px(6.0))
                        .on_press(move || choose(Some(name.clone())))
                        .child(words(title).number_of_lines(1).w(px(170.0)))
                        .child(words(plugin.name).number_of_lines(1).w(px(130.0)))
                        .child(words(what).number_of_lines(1).w(px(110.0)))
                        .child(words(about).number_of_lines(1).flex_1()),
                )
        };
        let put = move |new: Plugin, old: Option<String>| {
            let name = new.name.clone();
            draft.update(|d| match d.all.iter_mut().find(|p| Some(&p.name) == old.as_ref()) {
                Some(place) => *place = new,
                None => d.all.push(new),
            });
            choose(Some(name));
        };
        let create = move |from: Plugin| {
            edit_plugin(from, Arc::new(draft.get_untracked()), None, move |new| put(new, None));
        };
        let add = move || {
            let blank = |kind| Plugin {
                name: String::new(),
                title: String::new(),
                about: String::new(),
                kinds: vec![kind],
                files: String::new(),
                arguments: String::new(),
                needs_arguments: false,
                automatic: false,
                work: Work::Program(String::new()),
            };
            let mut menu: Vec<MenuItem> = PluginKind::ALL
                .map(|k| MenuItem::new(fill!("添加{0}插件...", [kind_name(k)])).on_select(move || create(blank(k))))
                .into();
            menu.push(MenuItem::separator());
            let now = chosen.get_untracked().and_then(|n| draft.with_untracked(|d| d.find(&n).cloned()));
            let copy = MenuItem::new(tr("照选中的再做一个...")).disabled(now.is_none());
            menu.push(copy.on_select(move || {
                if let Some(mut p) = now.clone() {
                    // 自带的做成只有一步的流水线，参数可以另写。
                    if p.work == Work::Own {
                        p.work = Work::Pipeline(format!("{} ${{*}}", p.name));
                    }
                    p.name += "2";
                    create(p);
                }
            }));
            let _ = popup_menu(menu);
        };
        // 自带的不能改做法，也不能删。
        let added = move || {
            let name = chosen.get_untracked()?;
            let found = draft.with_untracked(|d| d.find(&name).cloned()).filter(|p| p.work != Work::Own);
            if found.is_none() {
                note.set(tr("这是自带的插件，只能改适用的文件和参数；要改做法，用“添加”里的“照选中的再做一个”。").into());
            }
            found
        };
        let edit = move || {
            if let Some(p) = added() {
                let old = Some(p.name.clone());
                edit_plugin(p, Arc::new(draft.get_untracked()), old.clone(), move |new| put(new, old.clone()));
            }
        };
        let remove = move || {
            if let Some(p) = added() {
                draft.update(|d| d.all.retain(|o| o.name != p.name));
                choose(None);
            }
        };
        let any = move || PluginKind::ALL[..3].iter().any(|k| draft.with(|d| d.automatic.get(k) == Some(&true)));
        let apply = move || {
            settings.update(|s| s.plugins = Arc::new(draft.get_untracked()));
            close();
        };
        let kinds = PluginKind::ALL.iter().enumerate().map(|(i, k)| (i.to_string(), kind_name(*k).to_owned())).collect();
        view()
            .flex_1()
            .child(check((7.0, 6.0, 455.0, 11.0), "启用插件", move || draft.with(|d| d.enabled), move |on| draft.update(|d| d.enabled = on)))
            .child(label((7.0, 21.0, 70.0, 10.0), tr("插件类型：")))
            .child(list(
                (80.0, 20.0, 306.0, 14.0),
                "插件类型",
                kinds,
                move || PluginKind::ALL.iter().position(|k| *k == kind.get()).unwrap_or(0).to_string(),
                move |v| {
                    kind.set(PluginKind::ALL[v.parse::<usize>().unwrap_or(0)]);
                    choose(None);
                },
            ))
            .child(
                scroll()
                    .absolute()
                    .left(px(7.0 * X))
                    .top(px(38.0 * Y))
                    .w(px(456.0 * X))
                    .h(px(139.0 * Y))
                    .bg(theme::EDITOR)
                    .border_1()
                    .border_color(theme::BOX)
                    .child(dynamic(move || view().children(shown.get().into_iter().map(row).collect::<Vec<_>>()))),
            )
            .child(label((7.0, 184.0, 92.0, 10.0), tr("适用的文件：")))
            .child(typed_field((104.0, 183.0, 281.0, 13.0), "适用的文件", files, false, move |v| change(&|p| p.files = v.to_owned()), apply))
            .child(label((7.0, 200.0, 92.0, 10.0), tr("默认的参数：")))
            .child(typed_field((104.0, 200.0, 281.0, 13.0), "默认的参数", arguments, false, move |v| change(&|p| p.arguments = v.to_owned()), apply))
            .child(check((7.0, 218.0, 220.0, 10.0), "打勾的插件按文件名自动用上", any, move |on| {
                draft.update(|d| d.automatic = PluginKind::ALL.map(|k| (k, on && k != PluginKind::Edit)).into());
            }))
            .child(label((230.0, 218.0, 235.0, 10.0), move || note.get()))
            .child(push((390.0, 182.0, 74.0, 14.0), "默认", false, move || {
                // 自己加的留着，自带的都还原。
                let own = Plugins::default();
                draft.update(|d| {
                    for p in &mut d.all {
                        if let Some(old) = own.find(&p.name) {
                            *p = old.clone();
                        }
                    }
                });
                choose(chosen.get_untracked());
            }))
            .child(push((6.0, 236.0, 60.0, 14.0), "添加 ▾", false, add))
            .child(push((70.0, 236.0, 50.0, 14.0), "编辑...", false, edit))
            .child(push((126.0, 236.0, 50.0, 14.0), "删除", false, remove))
            .child(push((300.0, 236.0, 50.0, 14.0), "确定", true, apply))
            .child(push((356.0, 236.0, 50.0, 14.0), "取消", false, close))
            .child(push((412.0, 236.0, 50.0, 14.0), "帮助", false, move || app.visit("/blob/main/docs/details.zh-CN.md#插件")))
    });
}

/// 添加或编辑一个插件。`old` 是原来的名字。
fn edit_plugin(from: Plugin, all: Arc<Plugins>, old: Option<String>, on_ok: impl Fn(Plugin) + Clone + 'static) {
    open_dialog("edit-plugin", "编辑插件", (336.0, 262.0), move || {
        let kind = signal(from.kinds.first().copied().unwrap_or(PluginKind::Edit));
        let name = signal(from.name.clone());
        let title = signal(from.title().to_owned());
        let files = signal(from.files.clone());
        let detail = signal(from.about().to_owned());
        let arguments = signal(from.arguments.clone());
        let automatic = signal(from.automatic);
        let needs = signal(from.needs_arguments);
        let script = signal(from.kinds[1..].contains(&PluginKind::Edit));
        let aligner = signal(from.kinds[1..].contains(&PluginKind::Align));
        let (program, line) = match &from.work {
            Work::Program(line) => (true, line.clone()),
            Work::Pipeline(line) => (false, line.clone()),
            Work::Own => (false, String::new()),
        };
        let program = signal(program);
        let line = signal(line);
        let wrong = signal(SharedString::default());
        let (all, old, on_ok) = (all.clone(), old.clone(), on_ok.clone());
        let window = current_window();
        let apply = move || {
            let new = name.get_untracked().trim().to_owned();
            if new.is_empty() || new.contains(|c: char| c.is_whitespace() || c == '|' || c == '"') {
                return wrong.set(tr("名称不能空着，也不能有空格、竖线和双引号。").into());
            }
            if all.find(&new).is_some_and(|p| Some(&p.name) != old.as_ref()) {
                return wrong.set(tr("已经有叫这个名字的插件。").into());
            }
            let work = line.get_untracked().trim().to_owned();
            if work.is_empty() {
                return wrong.set(tr("还没有写命令行或流水线。").into());
            }
            let kind = kind.get_untracked();
            let mut kinds = vec![kind];
            if script.get_untracked() && kind != PluginKind::Edit {
                kinds.push(PluginKind::Edit);
            }
            if aligner.get_untracked() && kind == PluginKind::Prediff {
                kinds.push(PluginKind::Align);
            }
            on_ok(Plugin {
                title: Some(title.get_untracked().trim().to_owned()).filter(|t| !t.is_empty()).unwrap_or_else(|| new.clone()),
                name: new,
                about: detail.get_untracked(),
                kinds,
                files: files.get_untracked().trim().to_owned(),
                arguments: arguments.get_untracked().trim().to_owned(),
                needs_arguments: needs.get_untracked(),
                automatic: automatic.get_untracked(),
                work: if program.get_untracked() { Work::Program(work) } else { Work::Pipeline(work) },
            });
            window.close();
        };
        let kinds = PluginKind::ALL.iter().enumerate().map(|(i, k)| (i.to_string(), kind_name(*k).to_owned())).collect();
        let fields = [(tr("插件名称"), name), (tr("菜单里的名字"), title), (tr("适用的文件"), files), (tr("说明"), detail), (tr("默认的参数"), arguments)];
        let apply = std::rc::Rc::new(apply);
        let submit = |apply: &std::rc::Rc<dyn Fn()>| {
            let apply = apply.clone();
            move || apply()
        };
        let apply: std::rc::Rc<dyn Fn()> = apply;
        let rows = fields.into_iter().enumerate().flat_map(|(i, (name, value))| {
            let y = 22.0 + 17.0 * i as f32;
            [
                label((8.0, y, 98.0, 12.0), fill!("{name}：", name)).into_element(),
                field((108.0, y, 220.0, 13.0), name, value, i == 0, submit(&apply)).into_element(),
            ]
        });
        let rows: Vec<AnyElement> = rows.collect();
        view()
            .flex_1()
            .child(label((8.0, 4.0, 98.0, 12.0), tr("插件类型：")))
            .child(list(
                (108.0, 4.0, 220.0, 14.0),
                "插件类型",
                kinds,
                move || PluginKind::ALL.iter().position(|k| *k == kind.get()).unwrap_or(0).to_string(),
                move |v| kind.set(PluginKind::ALL[v.parse::<usize>().unwrap_or(0)]),
            ))
            .children(rows)
            .child(check((8.0, 110.0, 304.0, 11.0), "按文件名自动用上", move || automatic.get(), move |v| automatic.set(v)))
            .child(check((8.0, 122.0, 304.0, 11.0), "一定要写参数", move || needs.get(), move |v| needs.set(v)))
            .child(when(move || kind.get() != PluginKind::Edit, move || {
                check((8.0, 134.0, 304.0, 11.0), "也能当编辑脚本用", move || script.get(), move |v| script.set(v))
            }))
            .child(when(move || kind.get() == PluginKind::Prediff, move || {
                check((8.0, 146.0, 304.0, 11.0), "也能当对齐插件用", move || aligner.get(), move |v| aligner.set(v))
            }))
            .child(choice((8.0, 162.0, 120.0, 11.0), "命令行", move || program.get(), move || program.set(true)))
            .child(choice((130.0, 162.0, 120.0, 11.0), "插件流水线", move || !program.get(), move || program.set(false)))
            .child(field((8.0, 176.0, 320.0, 13.0), "做法", line, false, submit(&apply)))
            .child(about((8.0, 192.0, 320.0, 34.0), move || {
                if program.get() {
                    tr("${SRC_FILE} 是来源文件，${DST_FILE} 是结果写到哪里，不写就取程序打印的内容；${*} 是参数。\n例如：sort -o ${DST_FILE} ${SRC_FILE}").to_owned()
                } else {
                    tr("几个插件用 | 串起来，${*} 是参数。\n例如：Keep ${*} | SortUp | Unique").to_owned()
                }
            }))
            .child(label((8.0, 230.0, 320.0, 10.0), move || wrong.get()))
            .child(push((224.0, 243.0, 50.0, 14.0), "确定", true, submit(&apply)))
            .child(push((278.0, 243.0, 50.0, 14.0), "取消", false, close))
    });
}
