//! 图像比较才有的命令，和右键菜单。

use nmerge_core::{Detection, Side, Turn};
use nsh_core::{element::desktop::MenuItem, prelude::*};

use super::{Images, settings::{Drag, Overlay}};
use crate::{
    dialogs,
    command::Command::{self, *},
    menu::{Row::{self, Line, More, Run}, items},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ImageCommand {
    Highlight,
    Block(u32),
    Threshold(u32),
    Detect(Detection),
    /// 各栏一起翻页；`true` 是下一页。
    Page(bool),
    /// 只翻活动窗格。
    OwnPage(bool),
    Turn(Turn),
    Zoom(u32),
    /// 矢量图画多大再比。
    Vector(u32),
    Overlay(Overlay),
    Drag(Drag),
    Background,
    BlinkEvery(u32),
    FadeEvery(u32),
    /// 认出图里的字，拿去比较。
    Texts,
}

use ImageCommand as I;

impl Images {
    pub fn enabled(&self, command: Command) -> bool {
        let files = self.files;
        match command {
            Image(I::Page(forward)) => {
                let now = self.pages.with(|p| *p.iter().max().unwrap_or(&0));
                if forward { now + 1 < self.most_pages() } else { now > 0 }
            }
            Image(I::OwnPage(forward)) => {
                let side = files.active.get();
                if forward { self.page_of(side) + 1 < self.page_count(side) } else { self.page_of(side) > 0 }
            }
            Image(I::Turn(_)) => {
                let slot = files.slot(files.active.get());
                !slot.read_only.get() && slot.path.with(|p| p.is_some())
            }
            Image(I::Vector(_)) => self.has_vector(),
            Image(_) | ZoomIn | ZoomOut | ZoomNormal | LocationPane | SelectAll | LockPanes => true,
            Copy => self.selection.with(|s| s.is_some()),
            Paste => !files.slot(files.active.get()).read_only.get(),
            GenerateReport => true,
            _ => files.enabled(command),
        }
    }

    pub fn checked(&self, command: Command) -> Option<bool> {
        let is = |f: &dyn Fn(&super::ImageSettings) -> bool| Some(self.settings(f));
        match command {
            Image(I::Highlight) => is(&|s| s.highlight),
            Image(I::Block(n)) => is(&|s| s.block == n),
            Image(I::Threshold(n)) => is(&|s| s.threshold == n),
            Image(I::Detect(d)) => is(&|s| s.detection == d),
            Image(I::Zoom(z)) => is(&|s| s.zoom == z),
            Image(I::Vector(z)) => is(&|s| s.vector == z),
            Image(I::Overlay(o)) => is(&|s| s.overlay == o),
            Image(I::Drag(d)) => is(&|s| s.drag == d),
            Image(I::Background) => is(&|s| s.back),
            Image(I::BlinkEvery(n)) => is(&|s| s.blink_every == n),
            Image(I::FadeEvery(n)) => is(&|s| s.fade_every == n),
            LocationPane => Some(self.app.shared.view.with(|v| v.location_pane)),
            LockPanes => Some(self.app.shared.view.with(|v| v.lock_panes)),
            _ => self.files.checked(command),
        }
    }

    pub fn run(&self, command: Command) {
        let files = self.files;
        match command {
            Image(I::Highlight) => self.set(|s| s.highlight = !s.highlight),
            Image(I::Block(n)) => self.set(|s| s.block = n),
            Image(I::Threshold(n)) => self.set(|s| s.threshold = n),
            Image(I::Detect(d)) => self.set(|s| s.detection = d),
            Image(I::Page(forward)) => {
                let now = self.pages.with_untracked(|p| *p.iter().max().unwrap_or(&0));
                self.page_to(if forward { now + 1 } else { now.saturating_sub(1) });
            }
            Image(I::OwnPage(forward)) => {
                let side = files.active.get_untracked();
                let now = untracked(|| self.page_of(side));
                self.selection.set(None);
                self.pages.update(|p| p[side.index()] = if forward { now + 1 } else { now.saturating_sub(1) });
            }
            Image(I::Turn(turn)) => self.turn(turn),
            Image(I::Zoom(z)) => self.zoom_to(z, None),
            Image(I::Vector(z)) => {
                // 画布大小变了，框选的位置对不上。
                self.selection.set(None);
                self.set(|s| s.vector = z);
            }
            Image(I::Overlay(o)) => self.set(|s| s.overlay = o),
            Image(I::Drag(d)) => {
                self.set(|s| s.drag = d);
                self.selection.set(None);
            }
            Image(I::Background) => self.set(|s| s.back = !s.back),
            Image(I::BlinkEvery(n)) => self.set(|s| s.blink_every = n),
            Image(I::FadeEvery(n)) => self.set(|s| s.fade_every = n),
            Image(I::Texts) => self.app.start(self.compare_texts()),
            ZoomIn => self.zoom_step(true, None),
            ZoomOut => self.zoom_step(false, None),
            ZoomNormal => self.zoom_to(100, None),
            LocationPane => self.app.shared.view.update(|v| v.location_pane = !v.location_pane),
            LockPanes => self.app.shared.view.update(|v| v.lock_panes = !v.lock_panes),
            Copy => self.copy_selection(),
            Paste => self.paste(),
            GenerateReport => dialogs::report(self.app),
            SelectAll => self.select_all(),
            SwapPanes(a, b) => {
                self.pages.update(|p| p.swap(a.index(), b.index()));
                self.offsets.update(|o| o.swap(a.index(), b.index()));
                files.run(command);
            }
            _ => files.run(command),
        }
    }
}

fn each(values: &[u32], names: &[&'static str], command: fn(u32) -> ImageCommand) -> Vec<Row> {
    values.iter().zip(names).map(|(v, n)| Run(n, Image(command(*v)))).collect()
}

const MILLISECONDS: [u32; 10] = [200, 400, 600, 800, 1000, 1200, 1500, 2000, 3000, 4000];
const MILLISECOND_NAMES: [&str; 10] =
    ["200 毫秒", "400 毫秒", "600 毫秒", "800 毫秒", "1000 毫秒", "1200 毫秒", "1500 毫秒", "2000 毫秒", "3000 毫秒", "4000 毫秒"];
const PERCENTS: [&str; 6] = ["800%", "400%", "200%", "100%", "50%", "25%"];

/// 图像上的右键菜单。结构和顺序照 WinMerge。
pub fn context(images: Images) -> Vec<MenuItem> {
    let mut zoom = each(&[800, 400, 200, 100, 50, 25], &PERCENTS, I::Zoom);
    zoom.extend([Line, Run("放大一档", ZoomIn), Run("缩小一档", ZoomOut), Run("原始大小", ZoomNormal)]);
    let rows = vec![
        Run("标出差异", Image(I::Highlight)),
        More("差异方块的边长", each(&[1, 2, 4, 8, 16, 32], &["1", "2", "4", "8", "16", "32"], I::Block)),
        More("颜色相差多少以内不算", each(&[0, 2, 4, 8, 16, 32, 64], &["0", "2", "4", "8", "16", "32", "64"], I::Threshold)),
        More("检测插入和删掉的部分", super::settings::DETECTIONS.iter().map(|d| Run(d.2, Image(I::Detect(d.0)))).collect()),
        Line,
        Run("上一页", Image(I::Page(false))),
        Run("下一页", Image(I::Page(true))),
        More("只对活动窗格", vec![
            Run("向右转 90 度", Image(I::Turn(Turn::Right))),
            Run("向左转 90 度", Image(I::Turn(Turn::Left))),
            Run("上下颠倒", Image(I::Turn(Turn::Vertically))),
            Run("左右颠倒", Image(I::Turn(Turn::Horizontally))),
            Line,
            Run("上一页", Image(I::OwnPage(false))),
            Run("下一页", Image(I::OwnPage(true))),
        ]),
        Line,
        More("缩放", zoom),
        More("叠加另一张图", super::settings::OVERLAYS.iter().map(|o| Run(o.2, Image(I::Overlay(o.0)))).collect()),
        More("按住拖动时", super::settings::DRAGS.iter().map(|d| Run(d.2, Image(I::Drag(d.0)))).collect()),
        Run("透明处垫上底色", Image(I::Background)),
        More("矢量图的缩放", each(&[800, 400, 200, 100, 50, 25], &PERCENTS, I::Vector)),
        More("动画快慢", vec![
            More("多久闪一次", each(&MILLISECONDS, &MILLISECOND_NAMES, I::BlinkEvery)),
            More("多久变一回", each(&MILLISECONDS, &MILLISECOND_NAMES, I::FadeEvery)),
        ]),
        Line,
        Run("比较图里认出的文字", Image(I::Texts)),
    ];
    items(rows, images.app)
}

/// “页”菜单等用得到的活动窗格。
pub fn focus(images: Images, side: Side) {
    images.files.active.set(side);
}
