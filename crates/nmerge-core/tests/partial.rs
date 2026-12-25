use nmerge_core::{Comparison, InlineLevel, Marks, Options, Selected, Side::{self, *}, Unit, apply_edits, copy_part, inline_diff, lines_of};

/// 把左栏 `start..end` 按 `unit` 复制到右栏以后，右栏是什么样。
fn copied(l: &str, r: &str, start: (u32, u32), end: (u32, u32), unit: Unit) -> Option<String> {
    run(l, r, Selected { side: Left, start, end }, unit, Left)
}

fn run(l: &str, r: &str, selected: Selected, unit: Unit, from: Side) -> Option<String> {
    let options = Options::default();
    let c = Comparison::new(l, r, &options);
    let texts = [l, r].map(lines_of);
    let to = if from == Left { Right } else { Left };
    let part = copy_part(&c, &texts.each_ref().map(|t| &t[..]), &options, selected, unit, from, to)?;
    Some(apply_edits(if to == Right { r } else { l }, &part.edits))
}

#[test]
fn only_the_selected_lines_are_copied() {
    let (l, r) = ("a\n1\n2\n3\nz", "a\nx\nz");
    assert_eq!(copied(l, r, (1, 0), (1, 1), Unit::Line).unwrap(), "a\n1\nz");
    // 停在行首的选区不算选中那一行。
    assert_eq!(copied(l, r, (2, 0), (3, 0), Unit::Line).unwrap(), "a\nx\n2\nz");
    assert_eq!(copied(l, r, (1, 0), (4, 1), Unit::Line).unwrap(), l);
    assert_eq!(copied(l, r, (0, 0), (0, 1), Unit::Line), None);
    // 右边多出来的行，从两旁选过去就删掉。
    assert_eq!(copied("a\nz", "a\nx\ny\nz", (0, 0), (1, 1), Unit::Line).unwrap(), "a\nz");
    // 文末。
    assert_eq!(copied("a\nb\nc", "a", (1, 0), (1, 1), Unit::Line).unwrap(), "a\nb");
}

#[test]
fn only_the_selected_inline_differences_are_copied() {
    let (l, r) = ("let one = foo(1);", "let two = foo(2);");
    assert_eq!(copied(l, r, (0, 4), (0, 7), Unit::Inline).unwrap(), "let one = foo(2);");
    assert_eq!(copied(l, r, (0, 14), (0, 15), Unit::Inline).unwrap(), "let two = foo(1);");
    assert_eq!(copied(l, r, (0, 0), (0, 17), Unit::Inline).unwrap(), l);
    // 从右往左，选的是目标那一栏。
    let selected = Selected { side: Left, start: (0, 4), end: (0, 7) };
    assert_eq!(run(l, r, selected, Unit::Inline, Right).unwrap(), "let two = foo(1);");
}

#[test]
fn exactly_the_selected_characters_are_copied() {
    let (l, r) = ("let one = foo(1);", "let another = foo(2);");
    assert_eq!(copied(l, r, (0, 0), (0, 9), Unit::Character).unwrap(), "let one = foo(2);");
    assert_eq!(copied(l, r, (0, 10), (0, 17), Unit::Character).unwrap(), "let another = foo(1);");
    // 对面没有的行，只拿选中的字，另起一行。
    assert_eq!(copied("a\nhello 😀 you\nz", "a\nz", (1, 6), (1, 8), Unit::Character).unwrap(), "a\n😀\nz");
    // 几行一起选，头尾只要一部分。
    assert_eq!(copied("ab\ncd\nef", "12\n34\n56", (0, 1), (2, 1), Unit::Character).unwrap(), "b\ncd\ne");
    // 选了目标里多出来的半行，就只去掉那半行。
    let selected = Selected { side: Right, start: (1, 0), end: (1, 2) };
    assert_eq!(run("a\nz", "a\nx y\nz", selected, Unit::Character, Left).unwrap(), "a\ny\nz");
}

#[test]
fn inline_levels() {
    let at = |inline_level| {
        let options = Options { inline_level, ..Options::default() };
        inline_diff("get_name(old.value)", "get_same(old.values)", &options)
    };
    assert_eq!(at(InlineLevel::Character), (vec![4..5], vec![4..5, 18..19]));
    assert_eq!(at(InlineLevel::Word), (vec![0..19], vec![0..20]));
    assert_eq!(at(InlineLevel::WordAndMarks(Marks::default())), (vec![0..8, 13..18], vec![0..8, 13..19]));
    assert_eq!(at(InlineLevel::WordAndMarks(Marks::new("_"))), (vec![4..19], vec![4..20]));
    // 不相干的单词不拆成零碎的字母。
    assert_eq!(inline_diff("orange", "banana", &Options::default()), (vec![0..6], vec![0..6]));
    assert_eq!(Marks::new("_a.").to_string(), "._");
}
