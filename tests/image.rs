//! 图像比较：认出来、复制、撤销、保存。

mod common;

use std::{fs, io::Cursor, time::Duration};

use common::{Case, start};
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};

const WHITE: Rgba<u8> = Rgba([255; 4]);
const RED: Rgba<u8> = Rgba([255, 0, 0, 255]);

fn png(marks: &[(u32, u32)]) -> Vec<u8> {
    let mut picture = RgbaImage::from_pixel(64, 48, WHITE);
    for &(x, y) in marks {
        picture.put_pixel(x, y, RED);
    }
    let mut out = Cursor::new(Vec::new());
    DynamicImage::from(picture).write_to(&mut out, ImageFormat::Png).unwrap();
    out.into_inner()
}

fn open(name: &str) -> Case {
    let mut t = start(name, &[("left.png", png(&[])), ("right.png", png(&[(3, 3), (50, 40)]))]);
    t.see("有 2 处差异");
    t
}

#[test]
fn regions_are_copied_undone_and_saved() {
    let mut t = open("regions");
    t.saying("64×48 像素");
    t.keys(&["alt+down", "alt+right"]);
    t.saying("1 处");
    t.keys(&["mod+z"]);
    t.saying("2 处");
    t.keys(&["mod+y", "mod+s"]);
    let right = t.left.with_file_name("right.png");
    let done = move |_: &_| {
        let Ok(picture) = image::open(&right) else { return false };
        let picture = picture.to_rgba8();
        *picture.get_pixel(3, 3) == WHITE && *picture.get_pixel(50, 40) == RED
    };
    t.app.wait_until("已保存", Duration::from_secs(5), done).unwrap();
}

#[test]
fn an_image_can_be_compared_as_bytes_and_back() {
    let mut t = open("bytes");
    let size = fs::metadata(t.left.with_file_name("left.png")).unwrap().len();
    t.choose(&["文件(F)", "重新比较为(M)", "二进制(B)"]);
    t.saying(&format!("共 {size} 字节"));
    t.choose(&["文件(F)", "重新比较为(M)", "图像(I)"]);
    t.see("有 2 处差异");
}

#[test]
fn the_report_holds_both_images() {
    let mut t = open("report");
    let report = common::report(&mut t);
    assert!(report.contains("有 2 处差异"));
    assert_eq!(report.matches("data:image/png;base64,").count(), 2);
}
