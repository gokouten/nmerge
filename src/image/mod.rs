//! 图像比较：几张图对着看，标出不同的方块，叠着看或擦除对比，还能复制差异。

mod command;
mod ocr;
mod settings;
mod tools;
mod view;

use std::{path::Path, sync::Arc};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use nmerge_core::{ImageComparison, ImageFile, ImageOptions, Odd, Picture, Side, Stamp, Turn, html_escape};
use nsh_core::prelude::*;

pub use command::ImageCommand;
pub use settings::{Drag, ImageSettings, OCR_RESULTS, OcrResult, Overlay, chosen, named};
pub use view::image_view;

use crate::{app::App, files::{Content, Files}, ui::theme::{self, Shade}};
use settings::ZOOMS;
use nmerge_core::lang::{fill, tr};

/// 比较哪几页，怎样错开。
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Shown {
    pub options: ImageOptions,
    /// 按 [`Side::index`] 排。
    pub pages: [usize; 3],
    pub offsets: [(u32, u32); 3],
    /// 矢量图画成原来大小的百分之几。
    pub vector: u32,
}

/// 比较的结果，带上比较的那几张图：换过文件以后，旧结果配的仍是旧图。
#[derive(Default)]
pub struct Matched {
    pub comparison: ImageComparison,
    pub pictures: Vec<Arc<Picture>>,
    pages: [usize; 3],
}

impl Content for ImageFile {
    type Options = Shown;
    type Comparison = Matched;

    fn load(path: &Path) -> Result<(ImageFile, Stamp), String> {
        ImageFile::load(path).map_err(|e| e.to_string())
    }

    fn save(&self, path: &Path, same_file: bool, side: Side, shown: &Shown) -> Result<Stamp, String> {
        let page = shown.pages[side.index()].min(self.pages.len() - 1);
        self.save(path, same_file, page, shown.vector).map_err(|e| e.to_string())
    }

    fn compare(contents: &[Arc<ImageFile>], shown: &Shown) -> Matched {
        // 页数少的停在最后一页。
        let pages: [usize; 3] =
            std::array::from_fn(|i| shown.pages[i].min(contents.get(i).map_or(0, |c| c.pages.len() - 1)));
        let pictures: Vec<Arc<Picture>> = contents.iter().zip(pages).map(|(c, page)| c.page(page, shown.vector)).collect();
        let all: Vec<&Picture> = pictures.iter().map(|p| &**p).collect();
        Matched { comparison: ImageComparison::new(&all, &shown.offsets, &shown.options), pictures, pages }
    }

    fn differences(matched: &Matched) -> Vec<Odd> {
        matched.comparison.regions.iter().map(|r| r.odd).collect()
    }

    fn copy(matched: &Matched, chosen: &[usize], from: Side, (to, target): (Side, &ImageFile)) -> ImageFile {
        let picture = |s: Side| (s, &*matched.pictures[s.index()]);
        target.with_page(matched.pages[to.index()], matched.comparison.copy(chosen, picture(from), picture(to)))
    }
}

/// 画布上的一个框：左、上、右、下。
pub type Frame = (u32, u32, u32, u32);

/// 一个图像比较。
#[derive(Clone, Copy)]
pub struct Images {
    pub app: App,
    pub files: Files<ImageFile>,
    pages: Signal<[usize; 3]>,
    offsets: Signal<[(u32, u32); 3]>,
    /// 滚到哪里，单位是点；几栏共用。
    left: Signal<f32>,
    top: Signal<f32>,
    /// 一栏看得见多大。
    viewport: Signal<(f32, f32)>,
    /// 每个图像像素占多少点。
    scale: Memo<f32>,
    /// 画布多大，单位是像素。
    canvas: Memo<(u32, u32)>,
    /// 从哪里开始换成另一张：`true` 是上下分。
    wipe: Signal<Option<(bool, u32)>>,
    selection: Signal<Option<(Side, Frame)>>,
    /// 鼠标指着画布上哪里。
    pointed: Signal<Option<(u32, u32)>>,
    /// 闪动时差异底色现在亮不亮，和另一张图现在的不透明度。
    lit: Signal<bool>,
    fade: Signal<f32>,
}

impl Images {
    pub fn new(app: App, three: bool) -> Images {
        let settings = app.shared.image;
        let shown = move |s: &ImageSettings| Shown { options: s.compare(), vector: s.vector, ..Shown::default() };
        let files = Files::new(app, three, settings.with_untracked(shown));
        let (pages, offsets) = (signal([0; 3]), signal([(0, 0); 3]));
        effect(move || {
            let (options, vector) = settings.with(|s| (s.compare(), s.vector));
            let shown = Shown { options, vector, pages: pages.get(), offsets: offsets.get() };
            files.options.set(shown);
        });
        let images = Images {
            app,
            files,
            pages,
            offsets,
            left: signal(0.0),
            top: signal(0.0),
            viewport: signal((0.0, 0.0)),
            // 100% 时一个像素正好是屏幕上的一个像素。
            scale: computed(move || settings.with(|s| s.zoom) as f32 / 100.0 / pixel_ratio()),
            canvas: computed(move || files.compared.with(|c| (c.comparison.width, c.comparison.height))),
            wipe: signal(None),
            selection: signal(None),
            pointed: signal(None),
            lit: signal(true),
            fade: signal(0.0),
        };
        images.animate();
        effect(move || {
            if files.reveal.get() > 0 {
                untracked(|| images.show_current());
            }
        });
        images
    }

    fn settings<T>(&self, read: impl FnOnce(&ImageSettings) -> T) -> T {
        self.app.shared.image.with(read)
    }

    fn set(&self, change: impl FnOnce(&mut ImageSettings)) {
        self.app.shared.image.update(change);
    }

    /// 这个标签正在看，而且开着闪动或渐变时，隔一会儿变一下。
    fn animate(&self) {
        let this = *self;
        let settings = self.app.shared.image;
        let showing = computed(move || matches!(this.app.doc(), Some(crate::app::Doc::Image(i)) if i.files == this.files));
        let blink = computed(move || settings.with(|s| (s.blink && s.highlight && showing.get()).then_some(s.blink_every)));
        effect(move || {
            this.lit.set(true);
            if let Some(every) = blink.get() {
                set_interval(std::time::Duration::from_millis(every.into()), move || this.lit.update(|l| *l = !*l));
            }
        });
        let fade = computed(move || settings.with(|s| (s.overlay == Overlay::Fade && showing.get()).then_some(s.fade_every)));
        effect(move || {
            const STEP: u32 = 50;
            let Some(every) = fade.get() else { return };
            let passed = stored(0_u32);
            set_interval(std::time::Duration::from_millis(STEP.into()), move || {
                let now = passed.get() + STEP;
                passed.replace(now);
                // 先变到另一张，再变回来。
                let part = (now % (2 * every)) as f32 / every as f32;
                this.fade.set(if part > 1.0 { 2.0 - part } else { part });
            });
        });
    }

    // 滚动和缩放

    /// 内容的大小，单位是点。
    fn content(&self) -> (f32, f32) {
        let ((w, h), scale) = (self.canvas.get(), self.scale.get());
        (w as f32 * scale, h as f32 * scale)
    }

    fn scroll_to(&self, x: f32, y: f32) {
        let ((w, h), (vw, vh)) = untracked(|| (self.content(), self.viewport.get()));
        batch(|| {
            self.left.set(x.min(w - vw).max(0.0));
            self.top.set(y.min(h - vh).max(0.0));
        });
    }

    fn scroll_by(&self, (x, y): (f32, f32)) {
        self.scroll_to(self.left.get_untracked() + x, self.top.get_untracked() + y);
    }

    /// 让画布上这一点到正中。
    fn center(&self, x: f32, y: f32) {
        let (scale, (w, h)) = untracked(|| (self.scale.get(), self.viewport.get()));
        self.scroll_to(x * scale - w / 2.0, y * scale - h / 2.0);
    }

    fn show_current(&self) {
        let Some(current) = self.files.current.get_untracked() else { return };
        let Some(r) = self.files.compared.with_untracked(|c| c.comparison.regions.get(current).copied()) else { return };
        let (scale, (w, h)) = untracked(|| (self.scale.get(), self.viewport.get()));
        let (left, top) = (self.left.get_untracked(), self.top.get_untracked());
        let inside = |from: u32, to: u32, at: f32, size: f32| from as f32 * scale >= at && to as f32 * scale <= at + size;
        if !inside(r.left, r.right, left, w) || !inside(r.top, r.bottom, top, h) {
            self.center((r.left + r.right) as f32 / 2.0, (r.top + r.bottom) as f32 / 2.0);
        }
    }

    /// 缩放到 `zoom`，`at` 是栏里保持不动的那一点。
    fn zoom_to(&self, zoom: u32, at: Option<(f32, f32)>) {
        let (w, h) = self.viewport.get_untracked();
        let (x, y) = at.unwrap_or((w / 2.0, h / 2.0));
        let old = self.scale.get_untracked();
        let (cx, cy) = ((self.left.get_untracked() + x) / old, (self.top.get_untracked() + y) / old);
        self.set(|s| s.zoom = zoom);
        let new = self.scale.get_untracked();
        self.scroll_to(cx * new - x, cy * new - y);
    }

    /// 放大或缩小一档。
    fn zoom_step(&self, closer: bool, at: Option<(f32, f32)>) {
        let now = untracked(|| self.settings(|s| s.zoom));
        let next = if closer { ZOOMS.iter().find(|z| **z > now) } else { ZOOMS.iter().rev().find(|z| **z < now) };
        if let Some(next) = next {
            self.zoom_to(*next, at);
        }
    }

    // 页

    fn page_count(&self, side: Side) -> usize {
        self.files.slot(side).content.with(|c| c.pages.len())
    }

    fn most_pages(&self) -> usize {
        self.files.sides().iter().map(|s| self.page_count(*s)).max().unwrap_or(1)
    }

    /// 各栏一起翻到第几页；页数不够的停在自己的最后一页。
    fn page_to(&self, page: usize) {
        self.pages.set([page.min(untracked(|| self.most_pages()) - 1); 3]);
        self.selection.set(None);
    }

    fn page_of(&self, side: Side) -> usize {
        self.pages.with(|p| p[side.index()]).min(self.page_count(side) - 1)
    }

    /// 看见的那一页的像素。
    fn picture(&self, file: &ImageFile, page: usize) -> Arc<Picture> {
        file.page(page, untracked(|| self.settings(|s| s.vector)))
    }

    /// 开着的有没有矢量图。
    fn has_vector(&self) -> bool {
        self.files.sides().iter().any(|s| self.files.slot(*s).content.with(|c| c.is_vector()))
    }

    fn turn(&self, turn: Turn) {
        let side = self.files.active.get_untracked();
        let page = untracked(|| self.page_of(side));
        let file = self.files.slot(side).content.get_untracked();
        self.selection.set(None);
        self.files.change(side, file.with_page(page, self.picture(&file, page).turned(turn)));
    }

    // 画面

    /// 差异底色：平常的和选中的。
    fn colors(&self) -> [[u8; 3]; 2] {
        self.app.shared.palette.with(|p| [Shade::Difference, Shade::Selected].map(|s| channels(p[s].back)))
    }

    /// 缩略图里没有差异的地方。
    fn behind(&self) -> [u8; 3] {
        let c = color(theme::EDITOR).to_rgb();
        [c.r, c.g, c.b].map(|v| (v * 255.0).round() as u8)
    }

    /// 框选的那一块。
    fn cut(&self) -> Option<Picture> {
        let (side, (left, top, right, bottom)) = self.selection.get_untracked()?;
        self.files.compared.with_untracked(|c| {
            let corner = |x: u32, y: u32| c.comparison.source(side, x, y);
            let (l, t) = corner(left, top)?;
            let (r, b) = corner(right.checked_sub(1)?, bottom.checked_sub(1)?)?;
            Some(c.pictures.get(side.index())?.cut(l, t, r + 1, b + 1))
        })
    }

    fn copy_selection(&self) {
        if let Some(png) = self.cut().and_then(|p| p.png()) {
            set_clipboard_image(png_uri(&png));
            self.files.say(tr("已复制框选的图像"));
        }
    }

    /// 剪贴板里的图贴到活动窗格：框选过就从框的左上角开始，否则从图的左上角。
    fn paste(&self) {
        let this = *self;
        self.app.start(async move {
            let Some(copied) = clipboard_picture().await else { return this.files.say(tr("剪贴板里没有图像")) };
            let side = this.files.active.get_untracked();
            let page = untracked(|| this.page_of(side));
            let file = this.files.slot(side).content.get_untracked();
            let corner = this.selection.get_untracked().filter(|s| s.0 == side).and_then(|(_, (left, top, ..))| {
                this.files.compared.with_untracked(|c| c.comparison.source(side, left, top))
            });
            let (x, y) = corner.unwrap_or_default();
            this.selection.set(None);
            this.files.change(side, file.with_page(page, this.picture(&file, page).pasted(&copied, x, y)));
        });
    }

    /// 新开的比较里直接放一张图。
    pub fn fill(&self, side: Side, picture: Picture) {
        let file = self.files.slot(side).content.get_untracked();
        self.files.change(side, file.with_page(0, picture));
    }

    /// 网页报告：几张图并排，标着差异。图就写在网页里。
    pub async fn report(self) -> String {
        let (c, pictures) = self.files.compared.with_untracked(|c| (c.comparison.clone(), c.pictures.clone()));
        let count = c.regions.len();
        let names: Vec<String> = untracked(|| self.files.sides().iter().map(|s| self.files.slot(*s).title()).collect());
        let sides = self.files.sides();
        let colors = untracked(|| self.colors());
        let (back, alpha) = untracked(|| self.settings(|s| (if s.back { s.back_color } else { 0xff_ffff }, s.alpha)));
        let made = blocking(move || {
            let marks = c.highlight(None, colors[0], colors[1], alpha as f32 / 100.0);
            let picture = |s: &Side| {
                let picture = pictures.get(s.index())?;
                let shown = c.flat(*s, picture, channels(back), [0xc0; 3]).covered(&marks);
                Some((shown.png()?, picture.width, picture.height))
            };
            sides.iter().map(picture).collect::<Vec<_>>()
        });
        let pictures = made.await.unwrap_or_default();
        let cells = pictures.iter().map(|p| match p {
            Some((png, w, h)) => format!("<td><img src=\"{}\" alt=\"\"><br>{}</td>", png_uri(png), fill!("{w}×{h} 像素", w, h)),
            None => "<td></td>".to_owned(),
        });
        let heads = names.iter().map(|n| format!("<th>{}</th>", html_escape(n)));
        format!(
            "<!DOCTYPE html>\n<html lang=\"{}\"><head><meta charset=\"utf-8\"><title>{}</title>\n<style>\n\
             body{{font:13px sans-serif;margin:12px}}table{{border-collapse:collapse;width:100%;table-layout:fixed}}\n\
             th{{background:#99b4d1;text-align:left;padding:3px 6px;font-weight:normal;word-break:break-all}}\n\
             td{{vertical-align:top;padding:4px}}img{{max-width:100%;border:1px solid #808080}}\n\
             *{{print-color-adjust:exact;-webkit-print-color-adjust:exact}}\n</style></head><body>\n\
             <p>{}</p>\n<table>\n<tr>{}</tr>\n<tr>{}</tr>\n</table>\n</body></html>\n",
            nmerge_core::lang::current().code(),
            tr("nmerge 图像比较报告"),
            if count == 0 { tr("完全相同").to_owned() } else { fill!("有 {count} 处差异", count) },
            heads.collect::<String>(),
            cells.collect::<String>(),
        )
    }

    /// 认出现在看的这几页里的字，另开一个文本比较。
    async fn compare_texts(self) {
        self.files.say(tr("正在认图里的字……"));
        let sides = self.files.sides();
        let result = untracked(|| self.settings(|s| s.ocr));
        let titles: Vec<SharedString> = sides.iter().map(|s| untracked(|| self.files.slot(*s).title()).into()).collect();
        let folder = crate::app::scratch();
        let extension = if result == OcrResult::Text { "txt" } else { "yaml" };
        let mut given = Vec::new();
        for side in sides {
            let picture = untracked(|| self.picture(&self.files.slot(*side).content.get(), self.page_of(*side)));
            let path = folder.join(side.index().to_string()).join(format!("text.{extension}"));
            let made = blocking(move || {
                let text = ocr::describe(&ocr::read(&picture)?, result);
                let folder = path.parent().expect("上面拼过文件夹");
                std::fs::create_dir_all(folder).and_then(|()| std::fs::write(&path, text)).map_err(|e| e.to_string())?;
                Ok::<_, String>(path)
            });
            match made.await.map_err(|e| e.to_string()).and_then(|m| m) {
                Ok(path) => given.push((Some(path), true)),
                Err(e) => {
                    self.files.say(tr("没有认成"));
                    return self.app.tell(tr("没有认出图里的字"), e).await;
                }
            }
        }
        self.files.say("");
        self.app.show_files(crate::app::Kind::Text, given, None, None);
        if let Some(doc) = untracked(|| self.app.doc()) {
            doc.sides().iter().zip(titles).for_each(|(s, title)| doc.set_caption(*s, Some(title)));
        }
    }

    fn select_all(&self) {
        let (w, h) = self.canvas.get_untracked();
        self.selection.set((w > 0 && h > 0).then_some((self.files.active.get_untracked(), (0, 0, w, h))));
    }
}

fn png_uri(png: &[u8]) -> String {
    format!("data:image/png;base64,{}", STANDARD.encode(png))
}

/// 剪贴板里的图。NSH 给的总是一个 `data:` 地址。
pub async fn clipboard_picture() -> Option<Picture> {
    let url = clipboard_image().await?.url;
    let bytes = STANDARD.decode(url.split_once(";base64,")?.1).ok()?;
    blocking(move || Picture::decode(&bytes).ok()).await.ok()?
}

fn channels(color: u32) -> [u8; 3] {
    [(color >> 16) as u8, (color >> 8) as u8, color as u8]
}
