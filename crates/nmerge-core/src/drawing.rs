//! 矢量图：按要的大小画成像素再比较。

use std::{path::Path, sync::{Arc, LazyLock, Mutex}};

use resvg::{tiny_skia::{Pixmap, Transform}, usvg::{self, Tree}};

use crate::image::{ImageError, Picture};

/// 一张 SVG。
pub struct Drawing {
    tree: Tree,
    /// 上次按百分之几画的。改别的选项时不用重画。
    drawn: Mutex<Option<(u32, Arc<Picture>)>>,
}

impl std::fmt::Debug for Drawing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Drawing({:?})", self.tree.size())
    }
}

/// 画出来最多这么多像素，免得放大以后占满内存。
const MOST_PIXELS: f32 = 64_000_000.0;

pub fn is_svg(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg") || e.eq_ignore_ascii_case("svgz"))
}

impl Drawing {
    /// `path` 用来找图里引用的别的图。
    pub fn parse(bytes: &[u8], path: &Path) -> Result<Drawing, ImageError> {
        // 找一遍系统字体要花些时间，只找一次。
        static FONTS: LazyLock<usvg::FontdbResolver> = LazyLock::new(usvg::FontdbResolver::system);
        let options = usvg::Options { resources_dir: path.parent().map(Path::to_owned), ..usvg::Options::default() };
        let resolvers = usvg::Resolvers { font: &*FONTS, ..usvg::Resolvers::default() };
        let tree = Tree::from_data(bytes, &options, &resolvers).map_err(|e| ImageError::Decode(e.to_string()))?;
        Ok(Drawing { tree, drawn: Mutex::default() })
    }

    /// 按原来大小的 `percent`% 画出来。
    pub fn draw(&self, percent: u32) -> Arc<Picture> {
        let mut drawn = self.drawn.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, picture)) = drawn.as_ref().filter(|d| d.0 == percent) {
            return picture.clone();
        }
        let size = self.tree.size();
        let wanted = percent.max(1) as f32 / 100.0;
        let scale = wanted.min((MOST_PIXELS / (size.width() * size.height())).sqrt());
        let (width, height) = ((size.width() * scale).ceil() as u32, (size.height() * scale).ceil() as u32);
        let picture = Pixmap::new(width.max(1), height.max(1)).map_or_else(Picture::default, |mut pixmap| {
            resvg::render(&self.tree, Transform::from_scale(scale, scale), &mut pixmap.as_mut());
            Picture { width: pixmap.width(), height: pixmap.height(), pixels: pixmap.take_demultiplied() }
        });
        let picture = Arc::new(picture);
        *drawn = Some((percent, picture.clone()));
        picture
    }
}
