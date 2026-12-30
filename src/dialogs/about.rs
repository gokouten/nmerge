use nsh_core::prelude::*;

use crate::ui::form::{close, label, open_dialog, push};
use nmerge_core::lang::tr;

pub fn about() {
    open_dialog("about", "关于 nmerge", (220.0, 90.0), || {
        view().flex_1().children([
            label((10.0, 10.0, 200.0, 12.0), concat!("nmerge ", env!("CARGO_PKG_VERSION"))).into_element(),
            label((10.0, 26.0, 200.0, 12.0), tr("文件对比与合并工具，界面使用 NSH")).into_element(),
            label((10.0, 42.0, 200.0, 12.0), tr("功能对标 WinMerge，代码和图标为本项目自有")).into_element(),
            push((85.0, 66.0, 50.0, 14.0), "确定", true, close).into_element(),
        ])
    });
}
