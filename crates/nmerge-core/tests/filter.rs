//! 过滤器的条件、改名识别和压缩包。

use std::{fs, path::{Path, PathBuf}};

use nmerge_core::{Condition, Filter, FilterFile, FolderComparison, FolderOptions, Method, Progress, RenameKey, Renames, Side, Status, pack, unpack};

fn dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nmerge-filter-{}-{name}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(root: &Path, files: &[(&str, &str)]) {
    for (name, text) in files {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

fn run(root: &Path, options: &FolderOptions) -> FolderComparison {
    let roots = vec![root.join("l"), root.join("r")];
    FolderComparison::run(roots, options, &Progress::default()).unwrap()
}

fn passing(found: &FolderComparison, filter: &str) -> Vec<String> {
    let filter = Filter::parse(filter, &[]).unwrap();
    let takes = |i: &usize| filter.takes(found.items[*i].name(), found.items[*i].is_folder, &found.facts(*i));
    (0..found.items.len()).filter(takes).map(|i| found.items[i].name().to_owned()).collect()
}

#[test]
fn conditions_choose_files() {
    let root = dir("conditions");
    let big = "x".repeat(2000);
    put(&root.join("l"), &[("a.txt", "one\ntwo TODO\n"), ("b.rs", &big), (".hid", "h"), ("full/c.txt", "c")]);
    put(&root.join("r"), &[("a.txt", "one\n"), ("b.rs", "small")]);
    fs::create_dir_all(root.join("l/empty")).unwrap();
    let found = run(&root, &FolderOptions::default());
    // 没有写哪一侧时，有一侧符合就算。文件夹不受 fe: 影响。
    assert_eq!(passing(&found, "fe:Size > 1KB"), ["empty", "full", "b.rs"]);
    assert_eq!(passing(&found, "fe:RightSize > 1KB"), ["empty", "full"]);
    assert_eq!(passing(&found, "!*\\|fe:contains(Content, \"todo\")"), ["a.txt"]);
    assert_eq!(passing(&found, "!*\\|*.txt;*.rs|!fe:LineCount >= 2 and Name = \"A.TXT\""), ["c.txt", "b.rs"]);
    assert_eq!(passing(&found, "!*\\|fe:Hidden || LeftSize = 2000"), if cfg!(windows) { vec!["b.rs"] } else { vec![".hid", "b.rs"] });
    assert_eq!(passing(&found, "!*|de:Items = 0"), ["empty"]);
    assert_eq!(passing(&found, "!*\\|*.rs|fe:Date >= today() - days(1) and Date > \"2020-01-31\""), ["b.rs"]);
    assert_eq!(passing(&found, "!*\\|fe:contains(lastLines(Content, 1), \"one\")"), ["a.txt"]);
    assert_eq!(passing(&found, "!*\\|fe:Date < startOfYear(startOfYear(today()) - days(1))"), Vec::<String>::new());
}

#[test]
fn wrong_conditions_say_why() {
    for (text, why) in [("fe:Size >", "没有写完"), ("fe:Sise > 1", "Sise"), ("fe:Size > 1XB", "XB"), ("fe:contains(Name)", "2 个参数"), ("fe:Name = \"a", "引号")] {
        let said = Filter::parse(text, &[]).unwrap_err();
        assert!(said.contains(why), "{text}: {said}");
    }
    assert!(Filter::parse(&format!("fe:{}1", "(".repeat(100_000)), &[]).is_err());
}

#[test]
fn the_comparison_filter_understands_conditions() {
    let root = dir("walk");
    put(&root.join("l"), &[("a.txt", "12345"), ("b.txt", "1")]);
    put(&root.join("r"), &[("a.txt", "1234")]);
    let options = FolderOptions { filter: Filter::new("*.txt|fe:Size >= 4B"), ..FolderOptions::default() };
    let found = run(&root, &options);
    let status: Vec<_> = found.items.iter().map(|i| i.status.clone()).collect();
    assert_eq!(status, [Status::Different, Status::Skipped]);
}

#[test]
fn renamed_and_moved_files_are_found() {
    let root = dir("renames");
    put(&root.join("l"), &[("old.txt", "same"), ("x/deep.txt", "moved"), ("e1", ""), ("twice1", "dup"), ("twice2", "dup")]);
    put(&root.join("r"), &[("new.txt", "same"), ("y/deep.txt", "moved"), ("e2", ""), ("twice3", "dup")]);
    let with = |renamed, moved, merge| {
        let renames = Renames { renamed, moved, merge, keys: Vec::new() };
        run(&root, &FolderOptions { renames, ..FolderOptions::default() })
    };
    let moved = |found: &FolderComparison| -> Vec<(String, String)> {
        found.items.iter().filter_map(|i| Some((i.paths[0].clone(), i.moved[Side::Right.index()].clone()?))).collect()
    };
    let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    assert_eq!(moved(&with(true, false, false)), [pair("old.txt", "new.txt")]);
    assert_eq!(moved(&with(false, true, false)), [pair("x/deep.txt", "y/deep.txt")]);
    assert_eq!(moved(&with(false, false, false)), []);
    let both = with(true, true, false);
    let new = both.items.iter().find(|i| i.name() == "new.txt").unwrap();
    assert_eq!((new.moved[0].as_deref(), &new.status), (Some("old.txt"), &Status::Only(Side::Right)));

    let mut merged = with(true, true, true);
    let at = merged.items.iter().position(|i| i.name() == "old.txt").unwrap();
    assert_eq!((&merged.items[at].paths[1][..], &merged.items[at].status), ("new.txt", &Status::Identical));
    assert!(merged.items[at].is_renamed());
    assert!(!merged.items.iter().any(|i| i.name() == "new.txt"));
    // 改了内容以后仍按这一对比较。
    fs::write(root.join("r/new.txt"), "other").unwrap();
    merged.update(&[at], &FolderOptions::default(), &Progress::default());
    assert_eq!(merged.items[at].status, Status::Different);
}

#[test]
fn a_moved_file_can_be_found_by_name() {
    let root = dir("names");
    put(&root.join("l"), &[("a/File.txt", "1")]);
    put(&root.join("r"), &[("b/file.TXT", "2")]);
    let renames = Renames { renamed: false, moved: true, merge: true, keys: vec![RenameKey::Name] };
    let found = run(&root, &FolderOptions { renames, method: Method::FullContents, ..FolderOptions::default() });
    let file = found.items.iter().find(|i| !i.is_folder).unwrap();
    assert_eq!((&file.status, &file.paths[1][..]), (&Status::Different, "b/file.TXT"));
}

#[test]
fn archives_come_back_the_same() {
    let root = dir("archives");
    put(&root.join("l"), &[("a.txt", "a"), ("子/深/b.txt", "bb"), ("空文件", "")]);
    fs::create_dir_all(root.join("l/空")).unwrap();
    for name in ["x.zip", "x.tar", "x.tar.gz"] {
        let archive = root.join(name);
        let items = ["a.txt", "子", "空文件", "空"].map(|n| (n.to_owned(), root.join("l").join(n)));
        pack(&archive, &items).unwrap();
        let out = root.join("r");
        let _ = fs::remove_dir_all(&out);
        unpack(&archive, &out).unwrap();
        let found = run(&root, &FolderOptions::default());
        assert_eq!(found.items.len(), 6, "{name}");
        assert!(found.items.iter().all(|i| i.status == Status::Identical), "{name}: {:?}", found.items);
    }
    assert!(!root.join("x.zip.part").exists());
    fs::write(root.join("bad.zip"), "不是压缩包").unwrap();
    assert!(unpack(&root.join("bad.zip"), &root.join("bad")).is_err());
}

#[test]
fn an_archive_cannot_write_outside() {
    let root = dir("slip");
    let archive = root.join("bad.zip");
    pack(&archive, &[("../../出来了.txt".to_owned(), PathBuf::from(file!()).file_name().map(|n| Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join(n)).unwrap()), ("好.txt".to_owned(), Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"))]).unwrap();
    unpack(&archive, &root.join("in/deep")).unwrap();
    assert!(!root.join("出来了.txt").exists());
    assert!(root.join("in/deep/好.txt").exists());
}

#[test]
fn filter_files_can_be_used_by_name() {
    let rust = "## 说明\nname: Rust 源码\ndesc: 只看源码\ndef: exclude\nf: \\.rs$ ## 源码\nf!: ^build\nfe: Size < 3B\n";
    let tidy = "name: Tidy\ndef: include\nf: \\.bak$\nd: \\\\target$\n";
    let files = [FilterFile::new("a", rust.to_owned()), FilterFile::new("b", tidy.to_owned()), FilterFile::new("c", String::new())];
    assert_eq!((files[0].name.as_str(), files[0].about(), files[2].name.as_str()), ("Rust 源码", "只看源码", "c"));

    let root = dir("flt");
    put(&root.join("l"), &[("a.rs", "long"), ("build.rs", "long"), ("b.txt", "long"), ("c.txt", "x"), ("d.bak", "x"), ("target/e.rs", "x")]);
    fs::create_dir_all(root.join("r")).unwrap();
    let names = |text: &str| {
        let found = run(&root, &FolderOptions { filter: Filter::parse(text, &files).unwrap(), ..FolderOptions::default() });
        found.items.iter().filter(|i| i.status != Status::Skipped).map(|i| i.paths[0].clone()).collect::<Vec<_>>()
    };
    assert_eq!(names("[F:rust 源码]"), ["target", "target/e.rs", "a.rs", "c.txt", "d.bak"]);
    assert_eq!(names("[F:Tidy]"), ["a.rs", "b.txt", "build.rs", "c.txt"]);
    assert_eq!(names("[F:Tidy]|*.txt"), ["b.txt", "c.txt"]);
    assert!(Filter::parse("[F:nothing]", &files).unwrap_err().contains("nothing"));
    let broken = [FilterFile::new("broken", "f: (".to_owned())];
    assert!(Filter::parse("[F:broken]", &broken).is_err());
}

#[test]
fn same_contents_can_still_differ_by_an_added_condition() {
    let root = dir("also");
    put(&root.join("l"), &[("a.txt", "one\n"), ("b.txt", "same\n")]);
    put(&root.join("r"), &[("a.txt", "one\r\n"), ("b.txt", "same\n")]);
    let mut options = FolderOptions::default();
    options.content.ignore_eol = true;
    let status = |options: &FolderOptions| run(&root, options).items.iter().map(|i| i.status.clone()).collect::<Vec<_>>();
    assert_eq!(status(&options), [Status::Identical, Status::Identical]);
    options.also = Some(Condition::of_files("leftSize = rightSize").unwrap());
    assert_eq!(status(&options), [Status::Different, Status::Identical]);
}
