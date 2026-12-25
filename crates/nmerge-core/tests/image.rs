//! 图像比较：差异区域、对齐多出来的行列、复制、读写。

use nmerge_core::{Detection, ImageComparison, ImageFile, ImageOptions, Odd, Picture, Side, Turn};
use proptest::prelude::*;

const BASE: [u8; 4] = [10, 20, 30, 255];
const RED: [u8; 4] = [255, 0, 0, 255];

/// 每行内容都不同的图，这样对齐才有意义。
fn picture(width: u32, height: u32, seed: u8) -> Picture {
    let pixel = |i: u32| [(i / width) as u8, (i % width) as u8, seed, 255];
    Picture { width, height, pixels: (0..width * height).flat_map(pixel).collect() }
}

fn plain(width: u32, height: u32) -> Picture {
    Picture { width, height, pixels: BASE.repeat((width * height) as usize) }
}

fn paint(p: &mut Picture, x: u32, y: u32, color: [u8; 4]) {
    let at = ((y * p.width + x) * 4) as usize;
    p.pixels[at..at + 4].copy_from_slice(&color);
}

fn compare(l: &Picture, r: &Picture, options: ImageOptions) -> ImageComparison {
    ImageComparison::new(&[l, r], &[], &options)
}

#[test]
fn touching_blocks_make_one_region() {
    let left = plain(64, 64);
    let mut right = left.clone();
    for (x, y) in [(1, 1), (9, 9), (40, 1)] {
        paint(&mut right, x, y, RED);
    }
    let c = compare(&left, &right, ImageOptions::default());
    let found: Vec<_> = c.regions.iter().map(|r| (r.left, r.top, r.right, r.bottom)).collect();
    assert_eq!(found, [(0, 0, 16, 16), (40, 0, 48, 8)]);
    assert_eq!((c.region_at(9, 9), c.region_at(9, 1), c.region_at(41, 3)), (Some(0), None, Some(1)));
    // 只复制第二处。
    let copied = c.copy(&[1], (Side::Right, &right), (Side::Left, &left));
    assert_eq!((copied.pixel(40, 1), copied.pixel(1, 1)), (RED, BASE));
}

#[test]
fn small_colour_differences_can_be_ignored() {
    let left = plain(8, 8);
    let mut right = left.clone();
    paint(&mut right, 3, 3, [13, 24, 30, 255]);
    let count = |threshold| compare(&left, &right, ImageOptions { threshold, ..ImageOptions::default() }).regions.len();
    assert_eq!((count(0.0), count(4.9), count(5.0)), (1, 1, 0));
}

#[test]
fn an_inserted_row_does_not_shift_the_rest() {
    let left = picture(8, 32, 0);
    let mut right = left.clone();
    right.height += 4;
    right.pixels.splice(10 * 32..10 * 32, RED.repeat(8 * 4));
    let options = ImageOptions { block: 1, ..ImageOptions::default() };
    assert!(compare(&left, &right, options).regions[0].bottom > 30);
    let c = compare(&left, &right, ImageOptions { detection: Detection::Vertical, ..options });
    assert_eq!((c.height, c.regions.len(), c.regions[0].top, c.regions[0].bottom), (36, 1, 10, 14));
    // 两个方向复制过去都与对方完全一样：多出来的行带过去，或者去掉。
    assert_eq!(c.copy(&[0], (Side::Right, &right), (Side::Left, &left)), right);
    assert_eq!(c.copy(&[0], (Side::Left, &left), (Side::Right, &right)), left);
}

#[test]
fn an_inserted_column_is_found_too() {
    let left = picture(20, 4, 0);
    let right = {
        // 先转过去插行，再转回来，就是插列。
        let mut p = left.turned(Turn::Right);
        p.height += 2;
        let row = p.width as usize * 4;
        p.pixels.splice(5 * row..5 * row, RED.repeat(p.width as usize * 2));
        p.turned(Turn::Left)
    };
    let c = compare(&left, &right, ImageOptions { block: 1, detection: Detection::Horizontal, ..ImageOptions::default() });
    assert_eq!((c.width, c.regions.len(), c.regions[0].left, c.regions[0].right), (22, 1, 5, 7));
}

#[test]
fn says_which_of_three_is_different() {
    let middle = plain(40, 8);
    let (mut left, mut right) = (middle.clone(), middle.clone());
    paint(&mut left, 0, 0, RED);
    paint(&mut right, 17, 0, RED);
    paint(&mut left, 33, 0, RED);
    paint(&mut right, 33, 0, RED);
    let c = ImageComparison::new(&[&left, &right, &middle], &[], &ImageOptions::default());
    let odd: Vec<_> = c.regions.iter().map(|r| r.odd).collect();
    assert_eq!(odd, [Odd::One(Side::Left), Odd::One(Side::Right), Odd::One(Side::Middle)]);
}

#[test]
fn offsets_move_a_picture_over() {
    let left = picture(16, 16, 1);
    let mut right = Picture { width: 18, height: 16, pixels: Vec::new() };
    for row in left.pixels.chunks(64) {
        right.pixels.extend(BASE.repeat(2));
        right.pixels.extend(row);
    }
    let c = ImageComparison::new(&[&left, &right], &[(2, 0)], &ImageOptions { block: 1, ..ImageOptions::default() });
    assert_eq!(c.regions.iter().map(|r| (r.left, r.right)).collect::<Vec<_>>(), [(0, 2)]);
}

#[test]
fn files_come_back_the_same() {
    let dir = std::env::temp_dir().join(format!("nmerge-image-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut p = picture(13, 7, 200);
    paint(&mut p, 2, 2, [1, 2, 3, 100]);
    let path = dir.join("a.png");
    let blank = ImageFile::decode(b"P3 1 1 255 0 0 0", &path).unwrap();
    blank.with_page(0, p.clone()).save(&path, false, 0, 100).unwrap();
    let (file, _) = ImageFile::load(&path).unwrap();
    assert_eq!((*file.pages[0]).clone(), p);
    assert_eq!(file.depth, 32);
    assert!(ImageFile::decode(b"not an image", &dir.join("a.txt")).is_err());
}

#[test]
fn layers_are_painted_on_the_same_canvas() {
    let left = plain(8, 8);
    let mut right = plain(8, 10);
    paint(&mut right, 1, 1, [255, 255, 255, 0]);
    let c = compare(&left, &right, ImageOptions { block: 1, ..ImageOptions::default() });
    let (white, grey) = ([255; 3], [9; 3]);
    let (l, r) = (c.flat(Side::Left, &left, white, grey), c.flat(Side::Right, &right, white, grey));
    // 左图没有的两行填灰，透明的地方垫白。
    assert_eq!((l.pixel(0, 9), r.pixel(1, 1), r.pixel(0, 9)), ([9, 9, 9, 255], [255; 4], BASE));
    assert_eq!(c.xor(&l, &r).pixel(0, 0), [0, 0, 0, 255]);
    let marks = c.highlight(c.region_at(1, 1), white, grey, 0.5);
    assert_eq!((marks.pixel(0, 0), marks.pixel(1, 1), marks.pixel(0, 9)), ([0; 4], [9, 9, 9, 128], [255, 255, 255, 128]));
    let big = l.enlarged(3);
    assert_eq!((big.width, big.height, big.pixel(2, 29)), (24, 30, [9, 9, 9, 255]));
}

proptest! {
    #[test]
    fn copying_everything_makes_them_equal(
        rows in prop::collection::vec(0..4_u8, 1..12),
        others in prop::collection::vec(0..4_u8, 1..12),
        detect in any::<bool>(),
        block in 1..5_u32,
    ) {
        // 每行一种颜色，所以行可以插入、删掉和改动。
        let of = |rows: &[u8]| Picture {
            width: 5,
            height: rows.len() as u32,
            pixels: rows.iter().flat_map(|r| [*r * 50, 0, 0, 255].repeat(5)).collect(),
        };
        let (l, r) = (of(&rows), of(&others));
        let detection = if detect { Detection::Vertical } else { Detection::None };
        let c = compare(&l, &r, ImageOptions { block, detection, threshold: 0.0 });
        let all: Vec<usize> = (0..c.regions.len()).collect();
        prop_assert_eq!(c.copy(&all, (Side::Left, &l), (Side::Right, &r)), l.clone());
        prop_assert_eq!(c.copy(&all, (Side::Right, &r), (Side::Left, &l)), r);
    }
}

#[test]
fn a_pasted_picture_replaces_pixels_and_grows_the_page() {
    let page = Picture { width: 2, height: 1, pixels: vec![1, 1, 1, 255, 2, 2, 2, 255] };
    let top = Picture { width: 2, height: 1, pixels: vec![3, 3, 3, 255, 4, 4, 4, 255] };
    let out = page.pasted(&top, 1, 0);
    assert_eq!((out.width, out.height), (3, 1));
    assert_eq!([0, 1, 2].map(|x| out.pixel(x, 0)[0]), [1, 3, 4]);
}

/// 矢量图按要的大小重画，不是把小图放大。
#[test]
fn a_drawing_is_redrawn_at_the_wanted_size() {
    let svg = |x: u32| format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect x="{x}" y="2" width="4.5" height="5" fill="#f00"/></svg>"##);
    let path = std::path::Path::new("a.svg");
    let file = ImageFile::decode(svg(3).as_bytes(), path).unwrap();
    assert!(file.is_vector());
    let (small, large) = (file.page(0, 100), file.page(0, 400));
    assert_eq!((small.width, small.height, large.width, large.height), (20, 10, 80, 40));
    // 右边落在半个像素上：原大是半透明的，放大后是实的。
    assert!((100..155).contains(&small.pixel(7, 4)[3]));
    assert_eq!((large.pixel(29, 16), large.pixel(30, 16)), ([255, 0, 0, 255], [0; 4]));

    assert!(file.looks_like(&ImageFile::decode(svg(3).as_bytes(), path).unwrap(), 0.0));
    assert!(!file.looks_like(&ImageFile::decode(svg(4).as_bytes(), path).unwrap(), 0.0));
    assert!(ImageFile::decode(b"<svg", path).is_err());

    // 改过以后只剩像素，不能写回 SVG。
    let turned = file.with_page(0, large.turned(Turn::Right));
    assert_eq!((turned.is_vector(), turned.page(0, 100).width), (false, 40));
    assert!(turned.save(path, false, 0, 100).is_err());
}
