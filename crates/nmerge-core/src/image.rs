//! 图像比较：按小块找出不同的区域，插入或删掉的行列可以对齐，还能把一处差异复制过去。

use std::{
    fs, io,
    ops::Range,
    path::Path,
    sync::Arc,
};

use image::{AnimationDecoder, DynamicImage, ImageFormat, ImageReader, RgbaImage};
use imara_diff::{Algorithm, Diff, InternedInput};

use crate::{compare::{Odd, Side}, drawing::{Drawing, is_svg}, file::Stamp};
use crate::lang::{fill, tr};

/// 一页图像，每个像素依次是红、绿、蓝、不透明度。
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Picture({}x{})", self.width, self.height)
    }
}

/// 图像怎么转。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Right,
    Left,
    Vertically,
    Horizontally,
}

impl Picture {
    fn new(image: RgbaImage) -> Picture {
        Picture { width: image.width(), height: image.height(), pixels: image.into_raw() }
    }

    fn blank(width: u32, height: u32) -> Picture {
        Picture { width, height, pixels: vec![0; width as usize * height as usize * 4] }
    }

    fn at(&self, x: u32, y: u32) -> usize {
        (y as usize * self.width as usize + x as usize) * 4
    }

    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let at = self.at(x, y);
        [self.pixels[at], self.pixels[at + 1], self.pixels[at + 2], self.pixels[at + 3]]
    }

    fn set(&mut self, x: u32, y: u32, pixel: [u8; 4]) {
        let at = self.at(x, y);
        self.pixels[at..at + 4].copy_from_slice(&pixel);
    }

    pub fn is_empty(&self) -> bool {
        self.pixels.is_empty()
    }

    /// 截出一块，超出边界的部分不要。
    pub fn cut(&self, left: u32, top: u32, right: u32, bottom: u32) -> Picture {
        let (right, bottom) = (right.min(self.width), bottom.min(self.height));
        let (left, top) = (left.min(right), top.min(bottom));
        let rows = (top..bottom).flat_map(|y| &self.pixels[self.at(left, y)..self.at(left, y) + (right - left) as usize * 4]);
        Picture { width: right - left, height: bottom - top, pixels: rows.copied().collect() }
    }

    /// 剪贴板等给的一张图。
    pub fn decode(bytes: &[u8]) -> Result<Picture, ImageError> {
        Ok(Picture::new(image::load_from_memory(bytes)?.into_rgba8()))
    }

    /// 把 `top` 从左上角 `(x, y)` 起贴上来，原来的像素换掉。放不下就加大，空出来的地方透明。
    pub fn pasted(&self, top: &Picture, x: u32, y: u32) -> Picture {
        let mut out = Picture::blank(self.width.max(x + top.width), self.height.max(y + top.height));
        for (from, left, down) in [(self, 0, 0), (top, x, y)] {
            let row = from.width as usize * 4;
            for line in 0..from.height {
                let (source, target) = (line as usize * row, out.at(left, down + line));
                out.pixels[target..target + row].copy_from_slice(&from.pixels[source..source + row]);
            }
        }
        out
    }

    /// 盖上同样大小、半透明的一层；自己是不透明的。
    pub fn covered(&self, layer: &Picture) -> Picture {
        let mix = |(under, top): (&[u8], &[u8])| {
            let c = over([top[0], top[1], top[2], top[3]], [under[0], under[1], under[2]]);
            [c[0], c[1], c[2], 255]
        };
        let pixels = self.pixels.chunks_exact(4).zip(layer.pixels.chunks_exact(4)).flat_map(mix).collect();
        Picture { width: self.width, height: self.height, pixels }
    }

    /// 垫上不透明的底色。
    pub fn covering(&self, back: [u8; 3]) -> Picture {
        let mix = |p: &[u8]| {
            let c = over([p[0], p[1], p[2], p[3]], back);
            [c[0], c[1], c[2], 255]
        };
        Picture { width: self.width, height: self.height, pixels: self.pixels.chunks_exact(4).flat_map(mix).collect() }
    }

    /// 缩小到 `times` 分之一，每块取平均。
    pub fn reduced(&self, times: u32) -> Picture {
        if times <= 1 {
            return self.clone();
        }
        let (width, height) = (self.width.div_ceil(times), self.height.div_ceil(times));
        let mut out = Picture::blank(width, height);
        for y in 0..height {
            for x in 0..width {
                let block = self.cut(x * times, y * times, (x + 1) * times, (y + 1) * times);
                let count = (block.pixels.len() / 4).max(1) as u32;
                let sum = |i: usize| block.pixels[i..].iter().step_by(4).map(|v| u32::from(*v)).sum::<u32>();
                out.set(x, y, [0, 1, 2, 3].map(|i| (sum(i) / count) as u8));
            }
        }
        out
    }

    /// 编码成 PNG。
    pub fn png(&self) -> Option<Vec<u8>> {
        let mut out = io::Cursor::new(Vec::new());
        RgbaImage::from_raw(self.width, self.height, self.pixels.clone())?.write_to(&mut out, ImageFormat::Png).ok()?;
        Some(out.into_inner())
    }

    /// 每个像素放大成 `times` 见方，不模糊。
    pub fn enlarged(&self, times: u32) -> Picture {
        let times = times.max(1) as usize;
        let mut pixels = Vec::with_capacity(self.pixels.len() * times * times);
        for row in self.pixels.chunks_exact((self.width as usize * 4).max(1)) {
            let wide: Vec<u8> = row.chunks_exact(4).flat_map(|p| std::iter::repeat_n(p, times).flatten().copied()).collect();
            for _ in 0..times {
                pixels.extend_from_slice(&wide);
            }
        }
        Picture { width: self.width * times as u32, height: self.height * times as u32, pixels }
    }

    pub fn turned(&self, turn: Turn) -> Picture {
        let (w, h) = (self.width, self.height);
        let mut out = if matches!(turn, Turn::Right | Turn::Left) { Picture::blank(h, w) } else { Picture::blank(w, h) };
        for y in 0..h {
            for x in 0..w {
                let (tx, ty) = match turn {
                    Turn::Right => (h - 1 - y, x),
                    Turn::Left => (y, w - 1 - x),
                    Turn::Vertically => (x, h - 1 - y),
                    Turn::Horizontally => (w - 1 - x, y),
                };
                out.set(tx, ty, self.pixel(x, y));
            }
        }
        out
    }
}

/// 一个图像文件。
#[derive(Clone, Debug)]
pub struct ImageFile {
    /// 动图的每一帧算一页；普通图像只有一页。
    pub pages: Vec<Arc<Picture>>,
    format: ImageFormat,
    /// 原图每个像素多少位。
    pub depth: u16,
    /// 矢量图要按比例重画；改过以后就只是像素了。
    drawing: Option<Arc<Drawing>>,
}

#[derive(Debug)]
pub enum ImageError {
    Io(io::Error),
    /// 认不出，或文件坏了。
    Decode(String),
    /// 这种格式只能看，不能写。
    ReadOnly,
    /// 有好几页，写回去会丢掉别的页。
    Pages,
}

impl std::fmt::Display for ImageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ImageError::Io(e) => e.fmt(f),
            ImageError::Decode(e) => f.write_str(&fill!("这不是能识别的图像：{e}", e)),
            ImageError::ReadOnly => f.write_str(tr("这种图像格式只能查看，不能保存。请另存为 PNG、BMP 等格式。")),
            ImageError::Pages => f.write_str(tr("这个图像有好几页，保存会丢掉其他页。请另存为 PNG、BMP 等格式，只存这一页。")),
        }
    }
}

impl std::error::Error for ImageError {}

impl From<io::Error> for ImageError {
    fn from(e: io::Error) -> ImageError {
        ImageError::Io(e)
    }
}

impl From<image::ImageError> for ImageError {
    fn from(e: image::ImageError) -> ImageError {
        match e {
            image::ImageError::IoError(e) => ImageError::Io(e),
            e => ImageError::Decode(e.to_string()),
        }
    }
}

impl Default for ImageFile {
    /// 空的一页，存成 PNG。
    fn default() -> ImageFile {
        ImageFile { pages: vec![Arc::default()], format: ImageFormat::Png, depth: 32, drawing: None }
    }
}

/// 动图最多读这么多帧。
const MOST_PAGES: usize = 500;

impl ImageFile {
    pub fn load(path: &Path) -> Result<(ImageFile, Stamp), ImageError> {
        let stamp = Stamp::of(path)?;
        let bytes = fs::read(path)?;
        Ok((ImageFile::decode(&bytes, path)?, stamp))
    }

    /// 格式先看内容，看不出来再看扩展名。
    pub fn decode(bytes: &[u8], path: &Path) -> Result<ImageFile, ImageError> {
        if is_svg(path) {
            let drawing = Drawing::parse(bytes, path)?;
            let pages = vec![drawing.draw(100)];
            return Ok(ImageFile { pages, format: ImageFormat::Png, depth: 32, drawing: Some(Arc::new(drawing)) });
        }
        let named = ImageFormat::from_path(path).ok();
        let mut reader = ImageReader::new(io::Cursor::new(bytes)).with_guessed_format()?;
        if reader.format().is_none()
            && let Some(format) = named
        {
            reader.set_format(format);
        }
        let format = reader.format().ok_or_else(|| ImageError::Decode(tr("未知的格式").to_owned()))?;
        let frames = match format {
            ImageFormat::Gif => Some(image::codecs::gif::GifDecoder::new(io::Cursor::new(bytes))?.into_frames()),
            ImageFormat::WebP => {
                let decoder = image::codecs::webp::WebPDecoder::new(io::Cursor::new(bytes))?;
                decoder.has_animation().then(|| decoder.into_frames())
            }
            _ => None,
        };
        if let Some(frames) = frames {
            let pages = frames.take(MOST_PAGES).map(|f| Ok(Arc::new(Picture::new(f?.into_buffer()))));
            let pages = pages.collect::<Result<Vec<_>, image::ImageError>>()?;
            if !pages.is_empty() {
                return Ok(ImageFile { pages, format, depth: if format == ImageFormat::Gif { 8 } else { 32 }, drawing: None });
            }
        }
        let image = reader.decode()?;
        let depth = image.color().bits_per_pixel();
        Ok(ImageFile { pages: vec![Arc::new(Picture::new(image.into_rgba8()))], format, depth, drawing: None })
    }

    /// 换掉一页。
    pub fn with_page(&self, page: usize, picture: Picture) -> ImageFile {
        let mut file = self.clone();
        file.pages[page] = Arc::new(picture);
        file.drawing = None;
        file
    }

    pub fn is_vector(&self) -> bool {
        self.drawing.is_some()
    }

    /// 第 `page` 页的像素；矢量图按原来大小的 `percent`% 画。
    pub fn page(&self, page: usize, percent: u32) -> Arc<Picture> {
        self.drawing.as_ref().map_or_else(|| self.pages[page].clone(), |d| d.draw(percent))
    }

    /// 两个文件的每一页是不是都一样；颜色相差不超过 `threshold` 也算一样。
    pub fn looks_like(&self, other: &ImageFile, threshold: f32) -> bool {
        let same = |(a, b): (&Arc<Picture>, &Arc<Picture>)| {
            let close = |a: &[u8], b: &[u8]| distance([a[0], a[1], a[2], a[3]], [b[0], b[1], b[2], b[3]]) <= threshold;
            (a.width, a.height) == (b.width, b.height)
                && (a == b || a.pixels.chunks_exact(4).zip(b.pixels.chunks_exact(4)).all(|(a, b)| close(a, b)))
        };
        self.pages.len() == other.pages.len() && self.pages.iter().zip(&other.pages).all(same)
    }

    /// 把第 `page` 页写进 `path`，格式看扩展名，矢量图按 `percent`% 画。`path` 就是原来的文件时，几页的图像不写。
    pub fn save(&self, path: &Path, same_file: bool, page: usize, percent: u32) -> Result<Stamp, ImageError> {
        if same_file && self.pages.len() > 1 {
            return Err(ImageError::Pages);
        }
        let picture = self.page(page.min(self.pages.len() - 1), percent);
        if is_svg(path) {
            return Err(ImageError::ReadOnly);
        }
        let format = ImageFormat::from_path(path).unwrap_or(self.format);
        if !format.writing_enabled() {
            return Err(ImageError::ReadOnly);
        }
        let pixels = RgbaImage::from_raw(picture.width, picture.height, picture.pixels.clone());
        let image = DynamicImage::ImageRgba8(pixels.ok_or(ImageError::ReadOnly)?);
        // JPEG 等没有透明；PNG、BMP 原来没有透明时也不多存一份。
        let opaque = picture.pixels.iter().skip(3).step_by(4).all(|a| *a == 255);
        let plain = matches!(format, ImageFormat::Jpeg | ImageFormat::Pnm | ImageFormat::Hdr | ImageFormat::Farbfeld);
        let image = if plain || opaque { DynamicImage::ImageRgb8(image.into_rgb8()) } else { image };
        let mut bytes = io::Cursor::new(Vec::new());
        if format == ImageFormat::Jpeg {
            let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 95);
            image.write_with_encoder(encoder)?;
        } else {
            image.write_to(&mut bytes, format).map_err(|_| ImageError::ReadOnly)?;
        }
        // 先编码好再写，编码失败时原文件不受影响。
        fs::write(path, bytes.into_inner())?;
        Ok(Stamp::of(path)?)
    }
}

/// 找插入或删掉的行、列。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Detection {
    #[default]
    None,
    /// 上下方向：找多出来的行。
    Vertical,
    /// 左右方向：找多出来的列。
    Horizontal,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageOptions {
    /// 差异按边长这么多像素的方块算。
    pub block: u32,
    /// 两个颜色相差不超过这么多不算不同。
    pub threshold: f32,
    pub detection: Detection,
}

impl Default for ImageOptions {
    fn default() -> ImageOptions {
        ImageOptions { block: 8, threshold: 0.0, detection: Detection::None }
    }
}

/// 一栏的图像放在共同的画布上：画布的每行、每列对着图像的哪一行、哪一列。
#[derive(Clone, Debug, PartialEq, Eq, Default)]
struct Placed {
    rows: Vec<Option<u32>>,
    columns: Vec<Option<u32>>,
}

/// 一处差异：连在一起的不同的方块。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    /// 画布上的范围，右、下不含。
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
    /// 三张图里哪一张与另外两张不同；两张时总是 [`Odd::All`]。
    pub odd: Odd,
}

/// 一次图像比较的结果。
#[derive(Clone, Debug, Default)]
pub struct ImageComparison {
    pub width: u32,
    pub height: u32,
    pub block: u32,
    /// 按 [`Side::index`] 排。
    placed: [Placed; 3],
    pub regions: Vec<Region>,
    /// 每个方块属于哪一处差异，从 1 数起；0 是相同。
    blocks: Vec<u32>,
    across: u32,
    three: bool,
}

/// 两个颜色的距离。全透明的都算一样。
pub fn distance(a: [u8; 4], b: [u8; 4]) -> f32 {
    if a == b || a[3] == 0 && b[3] == 0 {
        return 0.0;
    }
    let square = |i: usize| (f32::from(a[i]) - f32::from(b[i])).powi(2);
    (square(0) + square(1) + square(2) + square(3)).sqrt()
}

/// 各条（行或列）对齐：以第一张为准，返回画布上每条对着各张图的哪一条。
fn align(strips: &[Vec<u64>]) -> Vec<Vec<Option<u32>>> {
    let base = strips[0].len();
    // 每张图里，基准的每一条对着谁，以及插在它前面的有哪些。
    let others: Vec<(Vec<Option<u32>>, Vec<Range<u32>>)> = strips[1..]
        .iter()
        .map(|other| {
            let mut input = InternedInput::<u64>::default();
            input.update_before(strips[0].iter().copied());
            input.update_after(other.iter().copied());
            let diff = Diff::compute(Algorithm::Histogram, &input);
            let mut partner = vec![None; base];
            let mut inserted = vec![0..0; base + 1];
            let (mut a, mut b) = (0_u32, 0_u32);
            for h in diff.hunks() {
                while a < h.before.start {
                    partner[a as usize] = Some(b);
                    (a, b) = (a + 1, b + 1);
                }
                // 改过的先一对一，多出来的才算插入或删掉。
                let paired = h.before.len().min(h.after.len()) as u32;
                for i in 0..paired {
                    partner[(h.before.start + i) as usize] = Some(h.after.start + i);
                }
                inserted[(h.before.start + paired) as usize] = h.after.start + paired..h.after.end;
                (a, b) = (h.before.end, h.after.end);
            }
            while (a as usize) < base {
                partner[a as usize] = Some(b).filter(|b| (*b as usize) < other.len());
                (a, b) = (a + 1, b + 1);
            }
            (partner, inserted)
        })
        .collect();
    let mut out = vec![Vec::new(); strips.len()];
    for i in 0..=base {
        let most = others.iter().map(|o| o.1[i].len()).max().unwrap_or(0);
        for n in 0..most {
            out[0].push(None);
            for (o, other) in others.iter().enumerate() {
                out[o + 1].push(other.1[i].clone().nth(n));
            }
        }
        if i < base {
            out[0].push(Some(i as u32));
            for (o, other) in others.iter().enumerate() {
                out[o + 1].push(other.0[i]);
            }
        }
    }
    out
}

fn hash(bytes: impl Iterator<Item = u8>) -> u64 {
    bytes.fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

fn row_strips(p: &Picture) -> Vec<u64> {
    p.pixels.chunks_exact((p.width as usize * 4).max(1)).map(|row| hash(row.iter().copied())).collect()
}

fn column_strips(p: &Picture) -> Vec<u64> {
    let mut all = vec![0xcbf2_9ce4_8422_2325_u64; p.width as usize];
    for row in p.pixels.chunks_exact((p.width as usize * 4).max(1)) {
        for (h, pixel) in all.iter_mut().zip(row.chunks_exact(4)) {
            for b in pixel {
                *h = (*h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
            }
        }
    }
    all
}

/// 按原位置放，前面空出 `offset`，后面空到 `size`。
fn plain(offset: u32, length: u32, size: u32) -> Vec<Option<u32>> {
    (0..size).map(|i| i.checked_sub(offset).filter(|i| *i < length)).collect()
}

impl ImageComparison {
    /// 比较两张或三张图。`pictures` 按左、右、中排；`offsets` 是各张图挪开的距离。
    pub fn new(pictures: &[&Picture], offsets: &[(u32, u32)], options: &ImageOptions) -> ImageComparison {
        let count = pictures.len();
        let offset = |i: usize| offsets.get(i).copied().unwrap_or((0, 0));
        let widest = (0..count).map(|i| pictures[i].width + offset(i).0).max().unwrap_or(0);
        let tallest = (0..count).map(|i| pictures[i].height + offset(i).1).max().unwrap_or(0);
        let mut placed: [Placed; 3] = Default::default();
        for i in 0..count {
            placed[i] = Placed {
                rows: plain(offset(i).1, pictures[i].height, tallest),
                columns: plain(offset(i).0, pictures[i].width, widest),
            };
        }
        // 三张图以中间的为准，两张时以左边的为准。
        let order: Vec<usize> = if count > 2 { vec![2, 0, 1] } else { (0..count).collect() };
        if options.detection != Detection::None && count > 1 {
            let vertical = options.detection == Detection::Vertical;
            let strips = if vertical { row_strips } else { column_strips };
            let strips: Vec<Vec<u64>> = order.iter().map(|&i| strips(pictures[i])).collect();
            for (map, &i) in align(&strips).into_iter().zip(&order) {
                *(if vertical { &mut placed[i].rows } else { &mut placed[i].columns }) = map;
            }
        }
        let mut result = ImageComparison {
            width: placed[0].columns.len() as u32,
            height: placed[0].rows.len() as u32,
            block: options.block.max(1),
            placed,
            three: count > 2,
            ..ImageComparison::default()
        };
        result.find_regions(pictures, options.threshold);
        result
    }

    pub fn sides(&self) -> &'static [Side] {
        Side::all(self.three)
    }

    /// 画布上这一点在 `side` 的图里是哪个像素；那里没有图时是 `None`。
    pub fn source(&self, side: Side, x: u32, y: u32) -> Option<(u32, u32)> {
        let p = &self.placed[side.index()];
        Some((*p.columns.get(x as usize)?.as_ref()?, *p.rows.get(y as usize)?.as_ref()?))
    }

    fn pixel(&self, side: Side, picture: &Picture, x: u32, y: u32) -> Option<[u8; 4]> {
        self.source(side, x, y).map(|(x, y)| picture.pixel(x, y))
    }

    fn find_regions(&mut self, pictures: &[&Picture], threshold: f32) {
        self.across = self.width.div_ceil(self.block);
        let down = self.height.div_ceil(self.block);
        // 每个方块里，哪几对图不同：左中（两张时是左右）、中右、左右。
        let mut changed = vec![[false; 3]; (self.across * down) as usize];
        let pairs: &[(Side, Side)] = if self.three {
            &[(Side::Left, Side::Middle), (Side::Middle, Side::Right), (Side::Left, Side::Right)]
        } else {
            &[(Side::Left, Side::Right)]
        };
        for y in 0..self.height {
            for x in 0..self.width {
                let block = &mut changed[(y / self.block * self.across + x / self.block) as usize];
                for (n, &(a, b)) in pairs.iter().enumerate() {
                    if block[n] {
                        continue;
                    }
                    let of = |s: Side| self.pixel(s, pictures[s.index()], x, y);
                    block[n] = match (of(a), of(b)) {
                        (Some(a), Some(b)) => distance(a, b) > threshold,
                        (None, None) => false,
                        _ => true,
                    };
                }
            }
        }
        self.blocks = vec![0; changed.len()];
        for start in 0..changed.len() {
            if self.blocks[start] != 0 || changed[start] == [false; 3] {
                continue;
            }
            let id = self.regions.len() as u32 + 1;
            let mut all = [false; 3];
            let (mut left, mut top, mut right, mut bottom) = (u32::MAX, u32::MAX, 0, 0);
            self.blocks[start] = id;
            let mut queue = vec![start as u32];
            while let Some(at) = queue.pop() {
                let (x, y) = (at % self.across, at / self.across);
                (left, top) = (left.min(x), top.min(y));
                (right, bottom) = (right.max(x + 1), bottom.max(y + 1));
                for (a, c) in all.iter_mut().zip(changed[at as usize]) {
                    *a |= c;
                }
                for ny in y.saturating_sub(1)..(y + 2).min(down) {
                    for nx in x.saturating_sub(1)..(x + 2).min(self.across) {
                        let next = (ny * self.across + nx) as usize;
                        if self.blocks[next] == 0 && changed[next] != [false; 3] {
                            self.blocks[next] = id;
                            queue.push(next as u32);
                        }
                    }
                }
            }
            let odd = match all {
                _ if !self.three => Odd::All,
                [true, false, true] => Odd::One(Side::Left),
                [false, true, true] => Odd::One(Side::Right),
                [true, true, false] => Odd::One(Side::Middle),
                _ => Odd::All,
            };
            let block = self.block;
            self.regions.push(Region {
                left: left * block,
                top: top * block,
                right: (right * block).min(self.width),
                bottom: (bottom * block).min(self.height),
                odd,
            });
        }
    }

    /// 画布上这一点属于哪一处差异。
    pub fn region_at(&self, x: u32, y: u32) -> Option<usize> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let id = self.blocks[(y / self.block * self.across + x / self.block) as usize];
        id.checked_sub(1).map(|i| i as usize)
    }

    /// 把 `chosen` 几处差异从 `from` 复制到 `to`，返回新的图。多出来的行列一起带过去，
    /// `from` 没有的整行整列去掉。
    pub fn copy(&self, chosen: &[usize], (from, source): (Side, &Picture), (to, target): (Side, &Picture)) -> Picture {
        let taken = |x: u32, y: u32| self.region_at(x, y).is_some_and(|r| chosen.contains(&r));
        // 画布上每个像素在新图里是什么。
        let mut canvas: Vec<Option<[u8; 4]>> = Vec::with_capacity(self.width as usize * self.height as usize);
        for y in 0..self.height {
            for x in 0..self.width {
                let side = if taken(x, y) { (from, source) } else { (to, target) };
                canvas.push(self.pixel(side.0, side.1, x, y));
            }
        }
        // 有像素的行和列留下。
        let (mut rows, mut columns) = (vec![false; self.height as usize], vec![false; self.width as usize]);
        for (i, _) in canvas.iter().enumerate().filter(|(_, p)| p.is_some()) {
            rows[i / self.width as usize] = true;
            columns[i % self.width as usize] = true;
        }
        let kept = |all: Vec<bool>| (0..all.len()).filter(|i| all[*i]).collect::<Vec<_>>();
        let (rows, columns) = (kept(rows), kept(columns));
        let mut out = Vec::with_capacity(rows.len() * columns.len() * 4);
        for y in &rows {
            for x in &columns {
                out.extend(canvas[y * self.width as usize + x].unwrap_or([0; 4]));
            }
        }
        Picture { width: columns.len() as u32, height: rows.len() as u32, pixels: out }
    }

    /// 把 `side` 的图铺到画布上：透明的地方垫 `background`，没有图的地方填 `empty`。
    pub fn flat(&self, side: Side, picture: &Picture, background: Color, empty: Color) -> Picture {
        self.paint(|x, y| {
            let color = self.pixel(side, picture, x, y).map_or(empty, |p| over(p, background));
            [color[0], color[1], color[2], 255]
        })
    }

    /// 与 `other` 逐位异或，相同的地方是黑的。两张图都是 [`Self::flat`] 铺好的。
    pub fn xor(&self, flat: &Picture, other: &Picture) -> Picture {
        self.paint(|x, y| {
            let (a, b) = (flat.pixel(x, y), other.pixel(x, y));
            [a[0] ^ b[0], a[1] ^ b[1], a[2] ^ b[2], 255]
        })
    }

    /// 每个方块缩成一个像素的小图，用来做缩略。
    pub fn map(&self, current: Option<usize>, difference: Color, selected: Color, same: Color) -> Picture {
        let color = |id: &u32| match id.checked_sub(1) {
            None => same,
            Some(region) if current == Some(region as usize) => selected,
            Some(_) => difference,
        };
        let pixels = self.blocks.iter().flat_map(|id| {
            let c = color(id);
            [c[0], c[1], c[2], 255]
        });
        let height = self.blocks.len() as u32 / self.across.max(1);
        Picture { width: self.across, height, pixels: pixels.collect() }
    }

    /// 盖在图上的差异底色，别处透明。`current` 那处用 `selected`。
    pub fn highlight(&self, current: Option<usize>, difference: Color, selected: Color, alpha: f32) -> Picture {
        let alpha = (alpha * 255.0).round() as u8;
        self.paint(|x, y| match self.region_at(x, y) {
            None => [0; 4],
            Some(region) => {
                let c = if current == Some(region) { selected } else { difference };
                [c[0], c[1], c[2], alpha]
            }
        })
    }

    fn paint(&self, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Picture {
        let mut pixels = Vec::with_capacity(self.width as usize * self.height as usize * 4);
        for y in 0..self.height {
            for x in 0..self.width {
                pixels.extend(pixel(x, y));
            }
        }
        Picture { width: self.width, height: self.height, pixels }
    }

    /// 与谁叠在一起看：两张时是另一张，三张时左右都对着中间，中间对着右边。
    pub fn neighbour(&self, side: Side) -> Side {
        match side {
            Side::Left | Side::Right if self.three => Side::Middle,
            Side::Right => Side::Left,
            Side::Left | Side::Middle => Side::Right,
        }
    }
}

pub type Color = [u8; 3];

fn over(p: [u8; 4], background: Color) -> Color {
    let part = |i: usize| {
        let alpha = u32::from(p[3]);
        ((u32::from(p[i]) * alpha + u32::from(background[i]) * (255 - alpha) + 127) / 255) as u8
    };
    [part(0), part(1), part(2)]
}
