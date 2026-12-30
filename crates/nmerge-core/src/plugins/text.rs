//! 自带的插件里处理文字的那些。

use std::{collections::HashMap, ops::RangeInclusive};

use regex::Regex;

use super::{
    Own,
    PluginKind::{Align, Edit, Prediff, Unpack},
    Run,
};
use crate::lang::{fill, tr};

macro_rules! own {
    ($name:literal, $title:literal, $about:literal, $kinds:expr, $arguments:literal, $needs:literal, $run:expr) => {
        Own { name: $name, title: $title, about: $about, kinds: $kinds, files: "", arguments: $arguments, needs_arguments: $needs, automatic: false, run: Run::Text($run) }
    };
}

pub static PLUGINS: &[Own] = &[
    own!("IgnoreColumns", "不看某几列字符", "参数是第几个字符，例如 1-5,10。", &[Prediff, Align], "1-1", true, |t, a| columns(t, a)),
    own!("IgnoreFields", "不看某几个字段", "参数是第几个字段和分隔符，例如 1,3 \";\"；分隔符不写就是逗号，tab 是制表符。", &[Prediff, Align], "1", true, |t, a| fields(t, a)),
    own!("IgnoreLineNumbers", "不看行首的行号", "行首的数字和后面的冒号、点、空白不参加比较。", &[Prediff, Align], "", false, |t, _| drop(t, r"^\s*\d+[:.)\]]?\s*")),
    own!("IgnoreTimes", "不看日期和时间", "像 2024-05-06、07:08:09.123 这样的部分不参加比较，看日志时有用。", &[Prediff, Align], "", false, |t, _| {
        drop(t, r"\d{4}[-/.]\d{1,2}[-/.]\d{1,2}[T ]?|\d{1,2}:\d{2}(:\d{2}([.,]\d+)?)?(Z|[+-]\d{2}:?\d{2})?")
    }),
    own!("IgnoreMatches", "不看符合正则的部分", "参数是正则表达式。", &[Prediff, Align], "", true, |t, a| match a {
        [pattern, ..] => drop(t, pattern),
        [] => Err("要写一个正则表达式。".into()),
    }),
    own!("Upper", "变成大写", "", &[Edit, Prediff, Unpack], "", false, |t, _| Ok(t.to_uppercase())),
    own!("Lower", "变成小写", "", &[Edit, Prediff, Unpack], "", false, |t, _| Ok(t.to_lowercase())),
    own!("TrimEnds", "去掉行尾空白", "", &[Edit, Prediff, Unpack], "", false, |t, _| Ok(each(t, |l| l.trim_end().to_owned()))),
    own!("TabsToSpaces", "制表符换成空格", "参数是制表符多宽。", &[Edit, Prediff, Unpack], "4", false, |t, a| spaces(t, a)),
    own!("SortUp", "按行从小到大排", "", &[Edit, Unpack], "", false, |t, _| Ok(whole(t, |l| l.sort_unstable()))),
    own!("SortDown", "按行从大到小排", "", &[Edit, Unpack], "", false, |t, _| Ok(whole(t, |l| l.sort_unstable_by(|a, b| b.cmp(a))))),
    own!("Reverse", "行的次序倒过来", "", &[Edit, Unpack], "", false, |t, _| Ok(whole(t, |l| l.reverse()))),
    own!("Unique", "去掉重复的行", "留下每种行的第一个。", &[Edit, Unpack], "", false, |t, _| {
        let mut seen = std::collections::HashSet::new();
        Ok(whole(t, |l| l.retain(|line| seen.insert(*line))))
    }),
    own!("CountLines", "数每种行有几个", "每种行只留一个，前面写上有几个。", &[Edit, Unpack], "", false, |t, _| Ok(count(t))),
    own!("NumberLines", "加上行号", "参数是从几开始。", &[Edit, Unpack], "1", false, |t, a| {
        let first: i64 = a.first().map_or(Ok(1), |n| n.parse()).map_err(|_| "参数要是一个数。")?;
        let mut n = first - 1;
        Ok(each(t, |line| {
            n += 1;
            format!("{n}\t{line}")
        }))
    }),
    own!("Keep", "只留符合正则的行", "参数是正则表达式。", &[Edit, Unpack], "", true, |t, a| {
        let pattern = pattern(a.first())?;
        Ok(whole(t, |l| l.retain(|line| pattern.is_match(line))))
    }),
    own!("Remove", "去掉符合正则的行", "参数是正则表达式。", &[Edit, Unpack], "", true, |t, a| {
        let pattern = pattern(a.first())?;
        Ok(whole(t, |l| l.retain(|line| !pattern.is_match(line))))
    }),
    own!("Replace", "替换", "参数是找什么和换成什么；前面加 -r 按正则表达式。", &[Edit, Prediff, Align, Unpack], "", true, |t, a| match a {
        [flag, find, with, ..] if flag == "-r" => Ok(self::pattern(Some(find))?.replace_all(t, with.as_str()).into_owned()),
        [find, with, ..] if !find.is_empty() => Ok(t.replace(find.as_str(), with)),
        _ => Err("要写找什么和换成什么。".into()),
    }),
    own!("PickFields", "只留某几个字段", "参数是第几个字段和分隔符，按写的次序，例如 3,1 \";\"。", &[Edit, Unpack], "1", true, |t, a| {
        let (numbers, separator) = (numbers(a.first())?, separator(a.get(1)));
        Ok(each(t, |line| {
            let all: Vec<&str> = line.split(separator.as_str()).collect();
            let picked = numbers.iter().flat_map(|r| r.clone()).map_while(|n| if n > all.len() + 1000 { None } else { Some(all.get(n - 1)) });
            picked.flatten().copied().collect::<Vec<_>>().join(&separator)
        }))
    }),
];

fn each(text: &str, mut change: impl FnMut(&str) -> String) -> String {
    // 末尾的换行后面不算一行。
    let (body, end) = text.strip_suffix('\n').map_or((text, ""), |t| (t, "\n"));
    body.split('\n').map(&mut change).collect::<Vec<_>>().join("\n") + end
}

/// 整个行表一起改。
fn whole<'a>(text: &'a str, change: impl FnOnce(&mut Vec<&'a str>)) -> String {
    let (body, end) = text.strip_suffix('\n').map_or((text, ""), |t| (t, "\n"));
    let mut lines: Vec<&str> = body.split('\n').collect();
    change(&mut lines);
    if lines.is_empty() { String::new() } else { lines.join("\n") + end }
}

fn pattern(text: Option<&String>) -> Result<Regex, String> {
    let text = text.filter(|t| !t.is_empty()).ok_or(tr("要写一个正则表达式。"))?;
    Regex::new(text).map_err(|e| fill!("正则表达式写错了：{e}", e))
}

fn drop(text: &str, pattern: &str) -> Result<String, String> {
    let pattern = Regex::new(pattern).map_err(|e| fill!("正则表达式写错了：{e}", e))?;
    Ok(each(text, |line| pattern.replace_all(line, "").into_owned()))
}

/// “1-5,10”这样的一串，从 1 数起；“10-”一直到末尾。
fn numbers(text: Option<&String>) -> Result<Vec<RangeInclusive<usize>>, String> {
    let wrong = || tr("要写第几个，例如 1-5,10。").to_owned();
    let number = |t: &str| t.trim().parse::<usize>().ok().filter(|n| *n > 0).ok_or_else(wrong);
    let one = |part: &str| match part.split_once('-') {
        Some((from, "")) => Ok(number(from)?..=usize::MAX),
        Some((from, to)) => Ok(number(from)?..=number(to)?),
        None => number(part).map(|n| n..=n),
    };
    text.ok_or_else(wrong)?.split(',').map(one).collect()
}

fn separator(text: Option<&String>) -> String {
    match text.map(String::as_str) {
        None | Some("") => ",".to_owned(),
        Some("tab" | "\\t") => "\t".to_owned(),
        Some(other) => other.to_owned(),
    }
}

fn columns(text: &str, arguments: &[String]) -> Result<String, String> {
    let hidden = numbers(arguments.first())?;
    let seen = |(i, _): &(usize, char)| !hidden.iter().any(|h| h.contains(&(i + 1)));
    Ok(each(text, |line| line.chars().enumerate().filter(seen).map(|c| c.1).collect()))
}

fn fields(text: &str, arguments: &[String]) -> Result<String, String> {
    let (hidden, separator) = (numbers(arguments.first())?, separator(arguments.get(1)));
    let seen = |(i, _): &(usize, &str)| !hidden.iter().any(|h| h.contains(&(i + 1)));
    Ok(each(text, |line| line.split(separator.as_str()).enumerate().filter(seen).map(|f| f.1).collect::<Vec<_>>().join(&separator)))
}

fn spaces(text: &str, arguments: &[String]) -> Result<String, String> {
    let width: usize = arguments.first().map_or(Ok(4), |n| n.parse()).ok().filter(|n| (1..=64).contains(n)).ok_or(tr("制表符的宽度要在 1 到 64 之间。"))?;
    Ok(each(text, |line| {
        let mut out = String::with_capacity(line.len());
        let mut at = 0;
        for c in line.chars() {
            if c == '\t' {
                let more = width - at % width;
                out.extend(std::iter::repeat_n(' ', more));
                at += more;
            } else {
                out.push(c);
                at += 1;
            }
        }
        out
    }))
}

fn count(text: &str) -> String {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    let (body, end) = text.strip_suffix('\n').map_or((text, ""), |t| (t, "\n"));
    let mut order = Vec::new();
    for line in body.split('\n') {
        let n = counts.entry(line).or_default();
        if *n == 0 {
            order.push(line);
        }
        *n += 1;
    }
    order.iter().map(|line| format!("{}\t{line}", counts[line])).collect::<Vec<_>>().join("\n") + end
}

#[cfg(test)]
mod tests {
    use crate::plugins::{PluginKind, Plugins};

    fn run(pipeline: &str, text: &str) -> String {
        Plugins::default().apply(PluginKind::Edit, pipeline, text).unwrap()
    }

    #[test]
    fn parts_of_a_line_are_left_out() {
        assert_eq!(run("IgnoreColumns 1-2,4", "abcde\n一二三"), "ce\n三");
        assert_eq!(run("IgnoreColumns 3-", "abcde"), "ab");
        assert_eq!(run("IgnoreFields 2", "a,b,c\nx"), "a,c\nx");
        assert_eq!(run("IgnoreFields 1 tab", "a\tb"), "b");
        assert_eq!(run("IgnoreLineNumbers", "  12: x\n3) y"), "x\ny");
        assert_eq!(run("IgnoreTimes", "[2024-05-06T07:08:09.123Z] ok 07:08"), "[] ok ");
    }

    #[test]
    fn lines_are_rearranged() {
        assert_eq!(run("SortUp", "b\na\n"), "a\nb\n");
        assert_eq!(run("SortDown | NumberLines 5", "a\nb"), "5\tb\n6\ta");
        assert_eq!(run("CountLines", "a\nb\na\n"), "2\ta\n1\tb\n");
        assert_eq!(run("Keep ^a", "ab\nba\n"), "ab\n");
        assert_eq!(run("Remove .", "ab\nba\n"), "");
        assert_eq!(run("Replace -r (a)(b) $2$1", "ab"), "ba");
        assert_eq!(run("PickFields 3,1 ;", "a;b;c"), "c;a");
        assert_eq!(run("PickFields 2-", "a,b,c"), "b,c");
        assert_eq!(run("TabsToSpaces 4", "a\tb"), "a   b");
    }
}
