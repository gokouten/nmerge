//! 图像比较的设置，会保存。

use nmerge_core::{Detection, Filter, ImageOptions};

/// 两张图怎么叠着看。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Overlay {
    None,
    Xor,
    Blend,
    /// 透明度来回变。
    Fade,
}

/// 按住拖动时做什么。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Drag {
    None,
    Scroll,
    /// 挪动这张图，和别的图错开。
    Offset,
    /// 从按住的地方往下，换成另一张图。
    WipeDown,
    WipeAcross,
    Select,
}

/// 认出来的文字怎么写。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OcrResult {
    Text,
    /// 每行一项，带上位置。
    Lines,
    Words,
}

pub type Names<T> = &'static [(T, &'static str, &'static str)];

pub const OVERLAYS: Names<Overlay> = &[
    (Overlay::None, "none", "不叠加"),
    (Overlay::Xor, "xor", "异或"),
    (Overlay::Blend, "blend", "半透明"),
    (Overlay::Fade, "fade", "渐隐渐现"),
];

pub const DETECTIONS: Names<Detection> = &[
    (Detection::None, "none", "不检测"),
    (Detection::Vertical, "vertical", "按行检测"),
    (Detection::Horizontal, "horizontal", "按列检测"),
];

pub const DRAGS: Names<Drag> = &[
    (Drag::None, "none", "什么也不做"),
    (Drag::Scroll, "scroll", "滚动画面"),
    (Drag::Offset, "offset", "挪动这张图"),
    (Drag::WipeDown, "wipe_down", "上下擦除对比"),
    (Drag::WipeAcross, "wipe_across", "左右擦除对比"),
    (Drag::Select, "select", "框选"),
];

pub const OCR_RESULTS: Names<OcrResult> = &[
    (OcrResult::Text, "text", "只要文字"),
    (OcrResult::Lines, "lines", "每行一项，带位置（YAML）"),
    (OcrResult::Words, "words", "每个词一项，带位置（YAML）"),
];

/// 缩放的百分比，滑块和放大缩小都走这几档。
pub const ZOOMS: [u32; 12] = [10, 25, 50, 75, 100, 150, 200, 300, 400, 500, 600, 800];

pub fn named<T: Copy + PartialEq>(names: Names<T>, value: T) -> &'static str {
    names.iter().find(|n| n.0 == value).map_or("", |n| n.1)
}

pub fn chosen<T: Copy + PartialEq>(names: Names<T>, name: &str, now: T) -> T {
    names.iter().find(|n| n.1 == name).map_or(now, |n| n.0)
}

#[derive(Clone, PartialEq, Debug)]
pub struct ImageSettings {
    /// 哪些文件按图像比较。
    pub patterns: String,
    /// 文件夹比较里也按像素比。
    pub in_folders: bool,
    pub highlight: bool,
    pub blink: bool,
    pub block: u32,
    /// 差异底色的不透明度，百分比。
    pub alpha: u32,
    pub threshold: u32,
    pub detection: Detection,
    pub overlay: Overlay,
    pub overlay_alpha: u32,
    pub drag: Drag,
    pub zoom: u32,
    /// 矢量图画成原来大小的百分之几。
    pub vector: u32,
    pub ocr: OcrResult,
    /// 透明的地方垫这个颜色；不垫时显示灰色。
    pub back: bool,
    pub back_color: u32,
    /// 闪一次、变一回各多少毫秒。
    pub blink_every: u32,
    pub fade_every: u32,
}

impl Default for ImageSettings {
    fn default() -> ImageSettings {
        ImageSettings {
            patterns: "*.png;*.jpg;*.jpeg;*.jpe;*.jfif;*.gif;*.bmp;*.dib;*.ico;*.tif;*.tiff;*.webp;*.tga;*.pbm;*.pgm;*.ppm;*.pam;*.qoi;*.hdr;*.dds".to_owned(),
            in_folders: false,
            highlight: true,
            blink: false,
            block: 8,
            alpha: 70,
            threshold: 0,
            detection: Detection::None,
            overlay: Overlay::None,
            overlay_alpha: 30,
            drag: Drag::Scroll,
            zoom: 100,
            vector: 100,
            ocr: OcrResult::Text,
            back: true,
            back_color: 0xff_ffff,
            blink_every: 800,
            fade_every: 1000,
        }
    }
}

impl ImageSettings {
    pub fn takes(&self, name: &str) -> bool {
        !self.patterns.trim().is_empty() && Filter::new(&self.patterns).takes_file(name)
    }

    pub fn compare(&self) -> ImageOptions {
        ImageOptions { block: self.block, threshold: self.threshold as f32, detection: self.detection }
    }

    pub fn describe(&self) -> Vec<(&'static str, String)> {
        vec![
            ("image_patterns", self.patterns.clone()),
            ("image_in_folders", self.in_folders.to_string()),
            ("image_highlight", self.highlight.to_string()),
            ("image_blink", self.blink.to_string()),
            ("image_block", self.block.to_string()),
            ("image_alpha", self.alpha.to_string()),
            ("image_threshold", self.threshold.to_string()),
            ("image_detection", named(DETECTIONS, self.detection).to_owned()),
            ("image_overlay", named(OVERLAYS, self.overlay).to_owned()),
            ("image_overlay_alpha", self.overlay_alpha.to_string()),
            ("image_drag", named(DRAGS, self.drag).to_owned()),
            ("image_zoom", self.zoom.to_string()),
            ("image_vector", self.vector.to_string()),
            ("image_ocr", named(OCR_RESULTS, self.ocr).to_owned()),
            ("image_back", self.back.to_string()),
            ("image_back_color", self.back_color.to_string()),
            ("image_blink_every", self.blink_every.to_string()),
            ("image_fade_every", self.fade_every.to_string()),
        ]
    }

    /// 认不出的值跳过，保留现在的。
    pub fn restore(&mut self, name: &str, value: &str) {
        let on = value == "true";
        let number = |now: u32, least: u32, most: u32| value.parse().map_or(now, |n: u32| n.clamp(least, most));
        match name {
            "image_patterns" => self.patterns = value.to_owned(),
            "image_in_folders" => self.in_folders = on,
            "image_highlight" => self.highlight = on,
            "image_blink" => self.blink = on,
            "image_block" => self.block = number(self.block, 1, 64),
            "image_alpha" => self.alpha = number(self.alpha, 0, 100),
            "image_threshold" => self.threshold = number(self.threshold, 0, 442),
            "image_detection" => self.detection = chosen(DETECTIONS, value, self.detection),
            "image_overlay" => self.overlay = chosen(OVERLAYS, value, self.overlay),
            "image_overlay_alpha" => self.overlay_alpha = number(self.overlay_alpha, 0, 100),
            "image_drag" => self.drag = chosen(DRAGS, value, self.drag),
            "image_zoom" => self.zoom = number(self.zoom, ZOOMS[0], 800),
            "image_vector" => self.vector = number(self.vector, 1, 800),
            "image_ocr" => self.ocr = chosen(OCR_RESULTS, value, self.ocr),
            "image_back" => self.back = on,
            "image_back_color" => self.back_color = number(self.back_color, 0, 0xff_ffff),
            "image_blink_every" => self.blink_every = number(self.blink_every, 200, 8000),
            "image_fade_every" => self.fade_every = number(self.fade_every, 200, 8000),
            _ => {}
        }
    }
}
