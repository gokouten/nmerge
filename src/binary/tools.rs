//! 书签、编码解码、模板、读回导出的文字：命令和它们的对话框。

use nsh_core::prelude::*;

use super::{
    Binaries,
    codec::{self, CODECS},
    command::{form, hex, number},
};
use crate::ui::form::{choice, close, field, label, listing, open_dialog, push};
use nmerge_core::lang::{fill, tr};

pub fn add_bookmark(b: Binaries) {
    form("hex-bookmark", tr("添加书签"), (157.0, 83.0), move || {
        let (at, name) = (signal(hex(b.caret.get_untracked())), signal(String::new()));
        let rows = vec![
            label((7.0, 7.0, 142.0, 9.0), tr("位置（十六进制写成 0x1F）：")).into_element(),
            field((7.0, 17.0, 143.0, 12.0), "位置", at, false, || {}).into_element(),
            label((7.0, 33.0, 100.0, 9.0), tr("名字：")).into_element(),
            field((7.0, 43.0, 143.0, 12.0), "名字", name, true, || {}).into_element(),
        ];
        let go = move || {
            let at = number(at).filter(|at| *at <= untracked(|| b.longest())).ok_or(tr("位置不对，或者超出了文件"))?;
            b.mark(at, name.get_untracked().trim().to_owned());
            Ok(())
        };
        (rows, Box::new(go))
    });
}

pub fn bookmarks(b: Binaries) {
    open_dialog("hex-bookmarks", "全部书签", (209.0, 167.0), move || {
        let chosen = signal(Some(0));
        let jump = move || {
            if let Some((at, _)) = chosen.get_untracked().and_then(|i| b.bookmarks.with_untracked(|b| b.get(i).cloned())) {
                b.move_to(at, false);
                close();
            }
        };
        let remove = move || {
            let Some(i) = chosen.get_untracked() else { return };
            b.bookmarks.update(|b| {
                if i < b.len() {
                    b.remove(i);
                }
            });
            let left = b.bookmarks.with_untracked(Vec::len);
            chosen.set(left.checked_sub(1).map(|last| i.min(last)));
        };
        view()
            .flex_1()
            .child(dynamic(move || {
                let lines = b.bookmarks.with(|b| b.iter().map(|(at, name)| format!("{}  {name}", hex(*at))).collect());
                listing((7.0, 7.0, 195.0, 133.0), lines, move || chosen.get(), move |i| chosen.set(Some(i))).into_element()
            }))
            .child(push((44.0, 146.0, 50.0, 14.0), "转到", true, jump))
            .child(push((98.0, 146.0, 50.0, 14.0), "删除", false, remove))
            .child(push((152.0, 146.0, 50.0, 14.0), "关闭", false, close))
    });
}

pub fn codec(b: Binaries) {
    // 没有选区时算整个文件。
    let range = if b.anchor.get_untracked().is_some() { b.taken().0 } else { 0..b.all().len() };
    open_dialog("hex-codec", "编码和解码", (234.0, 188.0), move || {
        let (chosen, argument, decode) = (signal(0), signal(String::new()), signal(false));
        let wrong = signal("");
        let range = range.clone();
        let size = range.len();
        let go = move || {
            let old = b.all()[range.clone()].to_vec();
            match CODECS[chosen.get_untracked()].run(&old, &argument.get_untracked(), decode.get_untracked()) {
                Ok(new) => {
                    b.replace(range.clone(), &new);
                    b.select(range.start..range.start + new.len());
                    close();
                }
                Err(reason) => wrong.set(reason),
            }
        };
        let titles = CODECS.iter().map(|c| c.title().to_owned()).collect();
        view().flex_1().children([
            label((4.0, 4.0, 172.0, 9.0), fill!("用哪一种（一共 {size} 个字节）：", size)).into_element(),
            listing((4.0, 16.0, 172.0, 108.0), titles, move || Some(chosen.get()), move |i| chosen.set(i)).into_element(),
            label((4.0, 128.0, 60.0, 9.0), tr("参数：")).into_element(),
            field((4.0, 140.0, 172.0, 13.0), "参数", argument, true, || {}).into_element(),
            choice((4.0, 157.0, 76.0, 10.0), "编码", move || !decode.get(), move || decode.set(false)).into_element(),
            choice((100.0, 157.0, 76.0, 10.0), "解码", move || decode.get(), move || decode.set(true)).into_element(),
            label((4.0, 172.0, 226.0, 10.0), move || SharedString::from(wrong.get())).into_element(),
            push((180.0, 4.0, 50.0, 14.0), "确定", true, go).into_element(),
            push((180.0, 21.0, 50.0, 14.0), "取消", false, close).into_element(),
        ])
    });
}

pub fn template(b: Binaries) {
    b.app.start(async move {
        let Ok(Some(path)) = file_dialog().title(tr("用哪个模板")).open_file().await else { return };
        let source = match std::fs::read_to_string(&path) {
            Ok(source) => source,
            Err(e) => return b.files.say(fill!("读不出 {0}：{e}", e, [path.display()])),
        };
        let start = b.taken().0.start;
        let lines = match codec::template(&source, &b.all()[start..], start, b.big_endian()) {
            Ok(lines) => lines,
            Err(reason) => return b.files.say(reason),
        };
        open_dialog("hex-template", "套用模板的结果", (304.0, 174.0), move || {
            let text = lines.join("\n");
            view().flex_1().children([
                label((7.0, 7.0, 290.0, 9.0), fill!("从位置 {0} 开始：", [hex(start)])).into_element(),
                listing((7.0, 17.0, 290.0, 132.0), lines.clone(), || None, |_| {}).into_element(),
                push((193.0, 154.0, 50.0, 14.0), "复制", false, move || drop(set_clipboard_text(text.clone()))).into_element(),
                push((247.0, 154.0, 50.0, 14.0), "确定", true, close).into_element(),
            ])
        });
    });
}

/// 用导出的文字换掉这一栏的全部内容，可以撤销。
pub fn read_dump(b: Binaries) {
    b.app.start(async move {
        let Ok(Some(path)) = file_dialog().title(tr("读哪个导出的文字")).open_file().await else { return };
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) => return b.files.say(fill!("读不出 {0}：{e}", e, [path.display()])),
        };
        match codec::undump(&text) {
            Some(new) => {
                b.replace(0..b.all().len(), &new);
                b.move_to(0, false);
            }
            None => b.files.say(tr("这个文件里不是导出的十六进制文字")),
        }
    });
}
