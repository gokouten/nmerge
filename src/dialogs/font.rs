use nsh_core::prelude::*;

use crate::{
    app::Shared,
    ui::form::{close, field, label, open_dialog, push},
};
use nmerge_core::lang::tr;

/// 选择字体。NSH 没有系统字体对话框，先填字体名。
pub fn font(shared: Shared) {
    open_dialog("font", "选择字体", (200.0, 84.0), move || {
        let family = signal(shared.font.get_untracked().to_string());
        let points = signal(shared.view.with_untracked(|v| v.base_size).to_string());
        let apply = move || {
            let name = family.get_untracked().trim().to_owned();
            if !name.is_empty() {
                shared.font.set(name.into());
            }
            if let Ok(size) = points.get_untracked().trim().parse::<f32>() {
                shared.view.update(|v| v.base_size = size.clamp(6.0, 72.0));
            }
            close();
        };
        view().flex_1().children([
            label((7.0, 9.0, 40.0, 12.0), tr("字体：")).into_element(),
            field((50.0, 8.0, 142.0, 14.0), "字体", family, true, apply).into_element(),
            label((7.0, 31.0, 40.0, 12.0), tr("大小：")).into_element(),
            field((50.0, 30.0, 40.0, 14.0), "大小", points, false, apply).into_element(),
            push((88.0, 60.0, 50.0, 14.0), "确定", true, apply).into_element(),
            push((142.0, 60.0, 50.0, 14.0), "取消", false, close).into_element(),
        ])
    });
}
