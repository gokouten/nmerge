//! 窗口菜单里的平铺和层叠：每个对比有自己的边框，可以拖动、改大小；放大后回到只看一个标签。

use std::collections::BTreeMap;

use nsh_base::button;
use nsh_core::prelude::*;

use crate::{
    app::{App, Tab},
    ui::theme,
};
use nmerge_core::lang::tr;

const TITLE: f32 = 24.0;
/// 层叠时每个比前一个往右下挪多少，占标题栏高的倍数。
const STEP: f32 = 1.1;
/// 最小的宽和高，占整块地方的比例。
const LEAST: f32 = 0.12;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Arrange {
    /// 一个在另一个上面。
    Horizontal,
    /// 左右排开。
    Vertical,
    Cascade,
}

/// 左、上、宽、高，都是占整块地方的比例。
type Place = [f32; 4];

#[derive(Clone, PartialEq, Default)]
pub struct Frames {
    /// 平常放大着，只看得见一个标签。
    arranged: bool,
    places: BTreeMap<u32, Place>,
    /// 从下到上叠放的次序。
    order: Vec<u32>,
    area: (f32, f32),
}

impl Frames {
    fn arrange(&mut self, how: Arrange, tabs: &[u32]) {
        self.arranged = true;
        let places = match how {
            Arrange::Cascade => (0..tabs.len()).map(|i| self.cascaded(i)).collect(),
            Arrange::Horizontal => grid(tabs.len(), false),
            Arrange::Vertical => grid(tabs.len(), true),
        };
        self.places = tabs.iter().copied().zip(places).collect();
    }

    fn cascaded(&self, i: usize) -> Place {
        let (w, h) = (self.area.0.max(1.0), self.area.1.max(1.0));
        let at = (i % 8) as f32 * STEP * TITLE;
        [at / w, at / h, 0.72, 0.72]
    }

    fn place(&self, id: u32) -> Place {
        self.places.get(&id).copied().unwrap_or_else(|| self.cascaded(id as usize))
    }

    fn raise(&mut self, id: u32) {
        self.order.retain(|o| *o != id);
        self.order.push(id);
    }

    fn level(&self, id: u32) -> i32 {
        self.order.iter().position(|o| *o == id).map_or(0, |i| i as i32 + 1)
    }
}

/// `count` 个排成格子。`across` 时先往右排，两个就是左右并排；否则先往下排。
fn grid(count: usize, across: bool) -> Vec<Place> {
    let lines = count.isqrt().max(1);
    (0..lines)
        .flat_map(|line| {
            // 不能整除时，后面几行多排一个。
            let least = count / lines;
            let own = least + usize::from(line >= lines - count % lines);
            (0..own).map(move |i| {
                let (along, wide) = (i as f32 / own as f32, 1.0 / own as f32);
                let (beside, high) = (line as f32 / lines as f32, 1.0 / lines as f32);
                if across { [along, beside, wide, high] } else { [beside, along, high, wide] }
            })
        })
        .collect()
}

impl App {
    pub fn arrange(&self, how: Arrange) {
        let tabs: Vec<u32> = self.tabs.with_untracked(|t| t.iter().map(|t| t.id).collect());
        self.frames.update(|f| f.arrange(how, &tabs));
    }

    fn enlarge(&self, id: u32) {
        batch(|| {
            self.active.set(id);
            self.frames.update(|f| f.arranged = false);
        });
    }
}

/// 所有标签都留在界面上，这样切回来时滚动位置和撤销都还在。
pub fn frames(app: App, body: fn(Tab) -> AnyElement) -> impl IntoElement {
    let frames = app.frames;
    effect(move || {
        let id = app.active.get();
        frames.update(|f| f.raise(id));
    });
    view()
        .flex_1()
        .min_h(px(0.0))
        .style_when(move || app.tabs.with(Vec::is_empty), |s| s.hidden())
        .bg(theme::BEHIND)
        .overflow_hidden()
        .on_layout(move |b: &Bounds<Points>| {
            let area = (b.size.width.0, b.size.height.0);
            if frames.with_untracked(|f| f.area != area) {
                frames.update(|f| f.area = area);
            }
        })
        .child(each(app.tabs, |tab| tab.id, move |tab, _| frame(app, tab.get_untracked(), body)))
}

fn frame(app: App, tab: Tab, body: fn(Tab) -> AnyElement) -> impl IntoElement {
    let (frames, id) = (app.frames, tab.id);
    let arranged = move || frames.with(|f| f.arranged);
    let active = move || app.active.get() == id;
    let at = move |i: usize| {
        Length::from(px(frames.with(|f| {
            let (w, h) = f.area;
            let all = if i % 2 == 0 { w } else { h };
            match f.arranged {
                true => f.place(id)[i] * all,
                false if i < 2 => 0.0,
                false => all,
            }
        })))
    };
    view()
        .absolute()
        .left(move || at(0))
        .top(move || at(1))
        .w(move || at(2))
        .h(move || at(3))
        .z_index(move || frames.with(|f| f.level(id)))
        .bg(theme::CHROME)
        .style_when(move || !arranged() && !active(), |s| s.hidden())
        .style_when(arranged, |s| s.border_1().border_color(theme::BOX))
        // 点到里面任何地方都换成它；点击本身照旧交给里面。
        .claim_touches(TouchClaim::on_start().capture().block_native(false).ask(move |_: &ClaimRequest| {
            if app.active.get_untracked() != id {
                app.active.set(id);
            }
        }))
        .child(when(arranged, move || title(app, tab)))
        .child(body(tab))
        .child(when(arranged, move || {
            let drag = drag(app, id, |p, dx, dy| {
                p[2] = (p[2] + dx).max(LEAST);
                p[3] = (p[3] + dy).max(LEAST);
            });
            drag.absolute().right_0().bottom_0().size(px(12.0)).cursor(Cursor::NwseResize).label(tr("改变大小"))
        }))
}

/// 拖动时按移动了多少改位置。
fn drag(app: App, id: u32, change: fn(&mut Place, f32, f32)) -> View {
    let frames = app.frames;
    let start = stored(((0.0_f32, 0.0_f32), Place::default()));
    view()
        .claim_touches(TouchClaim::on_start())
        .on_responder_grant(move |e: &ResponderEvent| {
            start.replace(((e.page.x.0, e.page.y.0), frames.with_untracked(|f| f.place(id))));
        })
        .on_responder_move(move |e: &ResponderEvent| {
            let ((x, y), mut place) = start.get();
            frames.update(|f| {
                change(&mut place, (e.page.x.0 - x) / f.area.0.max(1.0), (e.page.y.0 - y) / f.area.1.max(1.0));
                f.places.insert(id, place);
            });
        })
}

fn title(app: App, tab: Tab) -> impl IntoElement {
    let id = tab.id;
    let small = |name: &'static str, sign: &'static str, run: fn(App, u32)| {
        button()
            .accessibility_label(name)
            .size(px(20.0))
            .items_center()
            .justify_center()
            .hover(|s| s.bg(theme::CHROME_PRESSED))
            .on_press(move || run(app, id))
            .child(text(sign).text_size(px(13.0)).text_color(theme::TEXT))
    };
    view()
        .flex_row()
        .items_center()
        .h(px(TITLE))
        .bg(move || if app.active.get() == id { theme::ACTIVE_HEADER } else { theme::INACTIVE_HEADER })
        .child(
            // 不能拖到找不回来的地方。
            drag(app, id, |p, dx, dy| {
                p[0] = (p[0] + dx).clamp(0.05 - p[2], 0.95);
                p[1] = (p[1] + dy).clamp(0.0, 0.95);
            })
            .flex_1()
            .h(px(TITLE))
            .justify_center()
            .px(px(8.0))
            .child(
                text(move || SharedString::from(tab.title())).text_size(theme::UI_TEXT).number_of_lines(1).text_color(theme::TEXT),
            ),
        )
        .child(small(tr("放大"), "□", |app, id| app.enlarge(id)))
        .child(small(tr("关闭窗口"), "×", |app, id| app.close(id)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_fill_the_area() {
        assert_eq!(grid(2, true), [[0.0, 0.0, 0.5, 1.0], [0.5, 0.0, 0.5, 1.0]]);
        assert_eq!(grid(2, false), [[0.0, 0.0, 1.0, 0.5], [0.0, 0.5, 1.0, 0.5]]);
        for count in 1..12 {
            let all = grid(count, true);
            assert_eq!(all.len(), count);
            assert!((all.iter().map(|p| p[2] * p[3]).sum::<f32>() - 1.0).abs() < 1e-4);
        }
    }
}
