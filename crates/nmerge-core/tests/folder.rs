use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, SystemTime},
};

use nmerge_core::{Choice, Choices, Filter, FolderComparison, FolderOptions, Method, Options, PluginKind, Plugins, Progress, Side, Status, copy, move_to, rename};

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// 临时文件夹，用完删除。
struct Trees(PathBuf);

impl Trees {
    fn new(left: &[(&str, &str)], right: &[(&str, &str)]) -> Trees {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("nmerge-folder-{}-{n}", std::process::id()));
        for (side, files) in [("l", left), ("r", right)] {
            fs::create_dir_all(dir.join(side)).unwrap();
            for (path, text) in files {
                let path = dir.join(side).join(path);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, text).unwrap();
            }
        }
        Trees(dir)
    }

    fn roots(&self) -> [PathBuf; 2] {
        [self.0.join("l"), self.0.join("r")]
    }

    fn run(&self, options: &FolderOptions) -> FolderComparison {
        FolderComparison::run(self.roots().into(), options, &Progress::default()).unwrap()
    }
}

impl Drop for Trees {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn statuses(c: &FolderComparison) -> Vec<(&str, Status)> {
    c.items.iter().map(|i| (i.paths[if i.info[0].is_some() { 0 } else { 1 }].as_str(), i.status.clone())).collect()
}

#[test]
fn lists_and_judges_every_item() {
    let t = Trees::new(
        &[("same.txt", "a\n"), ("diff.txt", "a\nb\n"), ("sub/left.txt", "x"), ("sub/same.txt", "x"), ("only/a.txt", "1")],
        &[("same.txt", "a\n"), ("diff.txt", "a\nc\n"), ("sub/same.txt", "x"), ("right.txt", "y")],
    );
    let c = t.run(&FolderOptions::default());
    use Status::*;
    assert_eq!(statuses(&c), [
        ("only", Only(Side::Left)),
        ("only/a.txt", Only(Side::Left)),
        ("sub", Different),
        ("sub/left.txt", Only(Side::Left)),
        ("sub/same.txt", Identical),
        ("diff.txt", Different),
        ("right.txt", Only(Side::Right)),
        ("same.txt", Identical),
    ]);
    assert_eq!(c.items[5].details.differences, Some(1));
    assert_eq!((c.items[4].folder(), c.items[4].name(), c.items[4].depth), ("sub", "same.txt", 1));
}

#[test]
fn methods_look_at_different_things() {
    let t = Trees::new(&[("a", "one\n")], &[("a", "two\n")]);
    let day = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
    let set = |side: usize, time| {
        fs::File::options().write(true).open(t.roots()[side].join("a")).unwrap().set_modified(time).unwrap();
    };
    set(0, day);
    set(1, day + Duration::from_secs(2));
    let status = |method, small| {
        let options = FolderOptions { method, ignore_small_time_difference: small, ..FolderOptions::default() };
        t.run(&options).items[0].status.clone()
    };
    assert_eq!(status(Method::FullContents, false), Status::Different);
    assert_eq!(status(Method::QuickContents, false), Status::Different);
    assert_eq!(status(Method::BinaryContents, false), Status::Different);
    assert_eq!(status(Method::Size, false), Status::Identical);
    assert_eq!(status(Method::Existence, false), Status::Identical);
    assert_eq!(status(Method::Date, false), Status::Different);
    assert_eq!(status(Method::Date, true), Status::Identical);
    assert_eq!(status(Method::DateAndSize, true), Status::Identical);
}

#[test]
fn content_options_and_binary_files_count() {
    let t = Trees::new(&[("a.txt", "A  b\r\n"), ("b.bin", "\0a"), ("c.bin", "\0a")], &[("a.txt", "a b\n"), ("b.bin", "\0b"), ("c.bin", "\0a")]);
    let content = Options {
        ignore_case: true,
        ignore_eol: true,
        whitespace: nmerge_core::Whitespace::IgnoreChanges,
        ..Options::default()
    };
    let c = t.run(&FolderOptions { content, ..FolderOptions::default() });
    let got: Vec<_> = c.items.iter().map(|i| (i.status.clone(), i.details.binary)).collect();
    assert_eq!(got, [(Status::Identical, false), (Status::Different, true), (Status::Identical, true)]);
}

#[test]
fn filtered_items_are_skipped() {
    let t = Trees::new(&[("a.c", "1"), ("a.o", "1"), (".git/x.c", "1"), ("src/b.c", "1")], &[]);
    let filter = Filter::new("*.c;!.git\\");
    let c = t.run(&FolderOptions { filter, ..FolderOptions::default() });
    use Status::*;
    assert_eq!(statuses(&c), [
        (".git", Skipped),
        ("src", Only(Side::Left)),
        ("src/b.c", Only(Side::Left)),
        ("a.c", Only(Side::Left)),
        ("a.o", Skipped),
    ]);
}

#[test]
fn masks() {
    let takes = |filter: &str, name: &str| Filter::new(filter).takes_file(name);
    assert!(takes("*.*", "README"));
    assert!(takes("", "x"));
    assert!(takes("*.TXT", "a.b.txt"));
    assert!(takes("a?c*", "abcd"));
    assert!(!takes("a?c", "ac"));
    assert!(!takes("*.c, *.h", "a.cc"));
    assert!(takes("!*.o", "a.c"));
    assert!(!takes("*.*;!*.o", "a.o"));
}

#[test]
fn copying_then_updating_brings_the_sides_together() {
    let t = Trees::new(&[("d/a.txt", "1"), ("d/e/b.txt", "2"), ("z.txt", "3")], &[("z.txt", "4")]);
    let options = FolderOptions::default();
    let mut c = t.run(&options);
    let d = c.items.iter().position(|i| i.name() == "d").unwrap();
    assert_eq!(c.subtree(d), d..d + 4);
    copy(&c.path(d, Side::Left), &c.path(d, Side::Right)).unwrap();
    c.update(&[d], &options, &Progress::default());
    assert!(c.items[c.subtree(d)].iter().all(|i| i.status == Status::Identical));
    assert_eq!(c.items[d].info[0].as_ref().unwrap().size, None);
    // 修改时间也一样。
    let time = |s: Side| fs::metadata(c.path(d, s).join("a.txt")).unwrap().modified().unwrap();
    assert_eq!(time(Side::Left), time(Side::Right));
    // 只更新深处的一个文件，上级跟着变。
    let b = c.items.iter().position(|i| i.name() == "b.txt").unwrap();
    fs::write(c.path(b, Side::Right), "changed").unwrap();
    c.update(&[b], &options, &Progress::default());
    assert_eq!(c.items[d].status, Status::Different);
    // 两侧都删掉后条目消失，其余的上下级关系不乱。
    for s in [Side::Left, Side::Right] {
        fs::remove_dir_all(c.path(d, s)).unwrap();
    }
    c.update(&[d], &options, &Progress::default());
    assert_eq!(statuses(&c), [("z.txt", Status::Different)]);
}

#[test]
fn moving_and_renaming() {
    let t = Trees::new(&[("a/x", "1"), ("b", "2"), ("c", "3")], &[("a/y", "4")]);
    let [l, r] = t.roots();
    move_to(&l.join("a"), &r.join("a")).unwrap();
    assert!(!l.join("a").exists() && r.join("a/x").exists() && r.join("a/y").exists());
    assert!(rename(&l.join("b"), "c").is_err());
    assert!(rename(&l.join("b"), "../b").is_err());
    rename(&l.join("b"), "d").unwrap();
    assert!(Path::exists(&l.join("d")));
}

#[test]
fn stopping_leaves_the_rest_aborted() {
    let t = Trees::new(&[("a", "1")], &[("a", "1")]);
    let options = FolderOptions::default();
    let mut c = t.run(&options);
    let progress = Progress::default();
    progress.stop.store(true, Ordering::Relaxed);
    c.update(&[0], &options, &progress);
    assert_eq!(c.items[0].status, Status::Aborted);
}

/// 三个文件夹：每个文件写成名字和左、中、右的内容，`None` 是没有。
fn three(files: &[(&str, [Option<&str>; 3])]) -> (Trees, Vec<PathBuf>) {
    let t = Trees::new(&[], &[]);
    fs::create_dir_all(t.0.join("m")).unwrap();
    let roots: Vec<PathBuf> = ["l", "r", "m"].iter().map(|n| t.0.join(n)).collect();
    for (name, [left, middle, right]) in files {
        for (root, text) in roots.iter().zip([left, right, middle]) {
            let Some(text) = text else { continue };
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
    }
    (t, roots)
}

#[test]
fn three_folders_tell_which_side_is_the_odd_one() {
    let (a, b, c) = (Some("a\n"), Some("b\n"), Some("c\n"));
    let files = [
        ("all.txt", [a, b, c]),
        ("left.txt", [b, a, a]),
        ("middle.txt", [a, b, a]),
        ("no-left.txt", [None, a, a]),
        ("no-middle.txt", [a, None, b]),
        ("only.txt", [None, a, None]),
        ("right.txt", [a, a, b]),
        ("same.txt", [a, a, a]),
    ];
    let (_t, roots) = three(&files);
    use Side::*;
    let expected = [
        (Status::Different, None),
        (Status::Different, Some(Left)),
        (Status::Different, Some(Middle)),
        (Status::Missing(Left), Some(Left)),
        (Status::Missing(Middle), None),
        (Status::Only(Middle), None),
        (Status::Different, Some(Right)),
        (Status::Identical, None),
    ];
    for method in [Method::FullContents, Method::QuickContents, Method::BinaryContents] {
        let options = FolderOptions { method, ..FolderOptions::default() };
        let mut found = FolderComparison::run(roots.clone(), &options, &Progress::default()).unwrap();
        let judged: Vec<_> = found.items.iter().map(|i| (i.status.clone(), i.details.odd)).collect();
        assert_eq!(judged, expected, "{method:?}");
        found.swap(Left, Middle);
        assert_eq!((&found.items[1].status, found.items[1].details.odd), (&Status::Different, Some(Middle)));
        assert_eq!(found.items[3].status, Status::Missing(Middle));
        assert_eq!(found.items[5].status, Status::Only(Left));
    }
}

#[test]
fn a_folder_sums_up_which_side_differs() {
    let (a, b) = (Some("a\n"), Some("b\n"));
    let (_t, roots) = three(&[
        ("one/x", [b, a, a]),
        ("one/y", [b, a, a]),
        ("one/z", [None, a, a]),
        ("two/x", [b, a, a]),
        ("two/y", [a, a, b]),
        ("gone/x", [a, None, a]),
        ("half/x", [a, None, a]),
        ("half/y", [a, None, None]),
    ]);
    let found = FolderComparison::run(roots, &FolderOptions::default(), &Progress::default()).unwrap();
    let of = |name: &str| {
        let item = found.items.iter().find(|i| i.is_folder && i.name() == name).unwrap();
        (item.status.clone(), item.details.odd)
    };
    assert_eq!(of("one"), (Status::Different, Some(Side::Left)));
    assert_eq!(of("two"), (Status::Different, None));
    assert_eq!(of("gone"), (Status::Missing(Side::Middle), Some(Side::Middle)));
    assert_eq!(of("half"), (Status::Missing(Side::Middle), None));
}

#[test]
fn plugins_take_part_in_the_comparison() {
    let dir = std::env::temp_dir().join(format!("nmerge-core-plugins-{}", std::process::id()));
    for (side, json, log) in [("l", "{\"a\":1}", "1 x\n"), ("r", "{ \"a\" : 1 }\n", "2 x\n")] {
        std::fs::create_dir_all(dir.join(side)).unwrap();
        std::fs::write(dir.join(side).join("a.json"), json).unwrap();
        std::fs::write(dir.join(side).join("b.log"), log).unwrap();
    }
    let run = |options: &FolderOptions| {
        let found = FolderComparison::run(vec![dir.join("l"), dir.join("r")], options, &Progress::default()).unwrap();
        found.items.iter().map(|i| (i.status.clone(), i.details.plugins.clone())).collect::<Vec<_>>()
    };
    let mut options = FolderOptions::default();
    assert!(run(&options).iter().all(|(s, _)| *s == Status::Different));
    let mut plugins = Plugins::default();
    plugins.automatic.insert(PluginKind::Unpack, true);
    options.plugins = plugins.into();
    options.choices.insert(dir.join("r/b.log"), Choices { prediff: Choice::Use("IgnoreLineNumbers".into()), ..Choices::default() });
    let done = run(&options);
    assert_eq!(done[0], (Status::Identical, [Some("FormatJson".into()), None, None]));
    assert_eq!(done[1], (Status::Identical, [None, Some("IgnoreLineNumbers".into()), None]));
    options.choices.insert(dir.join("r/b.log"), Choices { prediff: Choice::Use("Nobody".into()), ..Choices::default() });
    assert!(matches!(run(&options)[1].0, Status::Failed(_)));
}
