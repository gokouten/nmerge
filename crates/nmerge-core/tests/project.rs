//! 项目文件。

use std::{fs, path::PathBuf};

use nmerge_core::{Project, is_project, load_project, save_project};

fn place(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nmerge-project-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

/// 项目里存的是完整路径，各系统的写法不同。
fn at(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(name)
}

#[test]
fn what_is_saved_comes_back() {
    let file = place("a.WinMerge");
    assert!(is_project(&file));
    let two = Project { paths: vec![(at("a & b/<左>"), false), (at("右"), true)], filter: Some("*.rs;!a&b".into()), subfolders: Some(false) };
    let three = Project { paths: vec![(at("1"), true), (at("2"), false), (at("3"), false)], filter: None, subfolders: None };
    save_project(&file, &[two.clone(), three.clone()]).unwrap();
    assert_eq!(load_project(&file).unwrap(), [two, three]);
}

#[test]
fn relative_paths_start_beside_the_project() {
    let file = place("b.WinMerge");
    let text = "\u{feff}<?xml version=\"1.0\"?><project><paths><left>x\\y&#x41;</left><right-readonly>1</right-readonly><right>z</right><unknown>1</unknown></paths></project>";
    fs::write(&file, text).unwrap();
    let home = file.parent().unwrap();
    let paths = vec![(home.join("x\\yA"), false), (home.join("z"), true)];
    assert_eq!(load_project(&file).unwrap(), [Project { paths, ..Project::default() }]);
}

#[test]
fn a_broken_project_says_so() {
    for (name, text) in [("c.WinMerge", "<project><paths></project>"), ("d.WinMerge", "<project/>")] {
        fs::write(place(name), text).unwrap();
        assert!(load_project(&place(name)).is_err());
    }
}
