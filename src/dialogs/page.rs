//! 页面设置。布局照 Windows 的“页面设置”对话框：纸张、方向、页边距。

use nsh_core::prelude::*;

use crate::{
    app::Shared,
    output::{PAPERS, Paper},
    ui::form::{choice, close, field, group, label, list, open_dialog, push},
};
use nmerge_core::lang::tr;

pub fn page(shared: Shared) {
    open_dialog("page", "页面设置", (240.0, 146.0), move || {
        let now = shared.output.get_untracked();
        let paper = signal(now.paper.0.to_owned());
        let landscape = signal(now.landscape);
        let margins: [Signal<String>; 4] = std::array::from_fn(|i| signal(now.page_margins[i].to_string()));
        let apply = move || {
            shared.output.update(|o| {
                if let Some((name, _)) = PAPERS.iter().find(|p| paper.with_untracked(|v| v == p.0)) {
                    o.paper = Paper(name);
                }
                o.landscape = landscape.get_untracked();
                for (kept, typed) in o.page_margins.iter_mut().zip(margins) {
                    // 再宽就没有地方印字了。
                    *kept = typed.get_untracked().trim().parse().map_or(*kept, |m: u32| m.min(80));
                }
            });
            close();
        };
        let papers = PAPERS.iter().map(|(name, title)| ((*name).to_owned(), tr(title).to_owned())).collect();
        let mut all: Vec<AnyElement> = vec![
            group((7.0, 7.0, 226.0, 34.0), "纸张").into_element(),
            label((14.0, 22.0, 30.0, 10.0), tr("大小：")).into_element(),
            list((46.0, 20.0, 180.0, 14.0), "纸张大小", papers, move || paper.get(), move |v| paper.set(v.to_owned())).into_element(),
            group((7.0, 46.0, 64.0, 72.0), "方向").into_element(),
            choice((14.0, 64.0, 50.0, 10.0), "纵向", move || !landscape.get(), move || landscape.set(false)).into_element(),
            choice((14.0, 86.0, 50.0, 10.0), "横向", move || landscape.get(), move || landscape.set(true)).into_element(),
            group((78.0, 46.0, 155.0, 72.0), "页边距（毫米）").into_element(),
        ];
        // 上、右、下、左，照系统对话框排成左右一行、上下一行。
        for (i, name, x, y) in [(3, tr("左"), 86.0, 62.0), (1, tr("右"), 162.0, 62.0), (0, tr("上"), 86.0, 90.0), (2, tr("下"), 162.0, 90.0)] {
            all.push(label((x, y + 2.0, 16.0, 10.0), name).into_element());
            all.push(field((x + 18.0, y, 44.0, 14.0), name, margins[i], false, apply).into_element());
        }
        all.push(push((128.0, 125.0, 50.0, 14.0), "确定", true, apply).into_element());
        all.push(push((183.0, 125.0, 50.0, 14.0), "取消", false, close).into_element());
        view().flex_1().children(all)
    });
}
