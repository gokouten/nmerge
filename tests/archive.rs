//! 压缩包当文件夹比较。

mod common;

use std::fs;

use common::start;
use nmerge_core::pack;

#[test]
fn archives_are_compared_like_folders() {
    let dir = std::env::temp_dir().join(format!("nmerge-archive-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let make = |name: &str, text: &str| {
        fs::write(dir.join("a.txt"), text).unwrap();
        pack(&dir.join(name), &[("里面/a.txt".to_owned(), dir.join("a.txt"))]).unwrap();
        fs::read(dir.join(name)).unwrap()
    };
    let mut t = start("archives", &[("left.zip", make("l.zip", "1\n")), ("right.tar.gz", make("r.tar.gz", "2\n"))]);
    t.saying("用时");
    t.see("left.zip - right.tar.gz");
    // 路径写的是压缩包，不是临时文件夹。
    let shown = t.left.with_file_name("left.zip").display().to_string();
    t.see(&shown);
    t.keys(&["alt+down"]);
    t.see("a.txt");
    t.see("文本内容不一致");
    // 改了写不回去，所以是只读的。
    t.see("左侧只读");
    t.keys(&["enter"]);
    t.see("有 1 处差异");
}
