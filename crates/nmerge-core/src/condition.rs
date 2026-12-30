//! 过滤器里的条件，例如 `fe:Size >= 1KB`、`fe:contains(Content, "TODO")`。

use std::{cell::RefCell, collections::HashMap, path::PathBuf};

use chrono::{DateTime, Datelike, Days, Duration, Local, NaiveDate, TimeZone};
use regex::{Regex, RegexBuilder};

use crate::{Info, Side, TextFile, files::totals, folder::name_of};
use crate::lang::{fill, tr};

/// 条件问的东西：一个条目，或对齐后的一行。
pub(crate) trait Subject {
    fn sides(&self) -> Vec<Side>;
    fn property(&self, side: Side, name: &str) -> Value;
}

/// 条件要问的那个条目。
pub struct Facts<'a> {
    /// 各侧的相对路径、完整路径和信息，没有的一侧是空的。
    pub sides: Vec<(Side, &'a str, PathBuf, &'a Info)>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Value {
    Flag(bool),
    /// 数字、大小；日期是从 1970 年起的秒数，时长也是秒数。
    Number(f64),
    Text(String),
    /// 读不到，和什么比都不成立。
    Missing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Operator {
    Or,
    And,
    Equal,
    Unequal,
    Less,
    LessEqual,
    More,
    MoreEqual,
    Add,
    Subtract,
}

#[derive(Clone, Debug, PartialEq)]
enum Expression {
    Value(Value),
    /// 指定了哪一侧时只看那一侧。
    Property(Option<Side>, &'static str),
    Not(Box<Expression>),
    Pair(Operator, Box<Expression>, Box<Expression>),
    Call(&'static str, Vec<Expression>),
}

/// 文件和文件夹的条件能问的。
pub(crate) const OF_ITEMS: &[&str] = &[
    "Name", "Extension", "Folder", "Size", "Date", "CreationTime", "ReadOnly", "Hidden", "System", "Content", "LineCount",
    "Files", "Items", "TotalSize",
];

/// 函数和它要几个参数。
const FUNCTIONS: [(&str, usize); 22] = [
    ("now", 0), ("today", 0), ("days", 1), ("hours", 1), ("startOfWeek", 1), ("startOfMonth", 1), ("startOfYear", 1),
    ("date", 1), ("contains", 2), ("matches", 2), ("firstLines", 2), ("lastLines", 2), ("lineCount", 1), ("lower", 1),
    ("not", 1), ("length", 1), ("number", 1), ("upper", 1), ("trim", 1), ("squeeze", 1), ("replace", 3), ("regexReplace", 3),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Condition(Expression);

// 只放常数和名字，没有 NaN。
impl Eq for Condition {}

impl Condition {
    /// 文件的条件。
    pub fn of_files(text: &str) -> Result<Condition, String> {
        Condition::parse(text, OF_ITEMS)
    }

    pub(crate) fn parse(text: &str, properties: &[&'static str]) -> Result<Condition, String> {
        let tokens = tokens(text)?;
        let mut parser = Parser { tokens: &tokens, at: 0, properties };
        let expression = parser.binary(0)?;
        match parser.tokens.get(parser.at) {
            None => Ok(Condition(expression)),
            Some(extra) => Err(fill!("看不懂“{0}”", [extra.shown()])),
        }
    }

    /// 没有写明哪一侧时，有一侧符合就算。
    pub(crate) fn holds(&self, subject: &dyn Subject) -> bool {
        let now = Local::now();
        subject.sides().into_iter().any(|here| Look { subject, here, now }.value(&self.0) == Value::Flag(true))
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Word(String),
    Number(f64),
    Text(String),
    Sign(&'static str),
}

impl Token {
    fn shown(&self) -> String {
        match self {
            Token::Word(w) | Token::Text(w) => w.clone(),
            Token::Number(n) => n.to_string(),
            Token::Sign(s) => (*s).to_owned(),
        }
    }
}

fn tokens(text: &str) -> Result<Vec<Token>, String> {
    const SIGNS: [&str; 15] = ["<=", ">=", "!=", "<>", "==", "&&", "||", "=", "<", ">", "(", ")", ",", "+", "-"];
    let (mut rest, mut out) = (text.trim_start(), Vec::new());
    while let Some(first) = rest.chars().next() {
        if first == '"' {
            // 引号里要写引号就写两个。
            let (mut inside, mut end) = (String::new(), None);
            let mut chars = rest[1..].char_indices().peekable();
            while let Some((i, c)) = chars.next() {
                if c != '"' {
                    inside.push(c);
                } else if chars.next_if(|n| n.1 == '"').is_some() {
                    inside.push('"');
                } else {
                    end = Some(i + 2);
                    break;
                }
            }
            rest = &rest[end.ok_or(tr("引号没有配对"))?..];
            out.push(Token::Text(inside));
        } else if first.is_ascii_digit() {
            let digits = rest.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(rest.len());
            let number: f64 = rest[..digits].parse().map_err(|_| fill!("“{0}”不是数字", [&rest[..digits]]))?;
            rest = &rest[digits..];
            let unit = rest.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(rest.len());
            let times = match rest[..unit].to_ascii_uppercase().as_str() {
                "" | "B" => 1.0,
                "K" | "KB" => 1024.0,
                "M" | "MB" => 1024.0 * 1024.0,
                "G" | "GB" => 1024.0 * 1024.0 * 1024.0,
                "T" | "TB" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
                other => return Err(fill!("不认识单位“{other}”", other)),
            };
            rest = &rest[unit..];
            out.push(Token::Number(number * times));
        } else if first.is_alphabetic() || first == '_' {
            let end = rest.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(rest.len());
            out.push(Token::Word(rest[..end].to_owned()));
            rest = &rest[end..];
        } else {
            let sign = SIGNS.iter().find(|s| rest.starts_with(**s)).ok_or_else(|| fill!("看不懂“{first}”", first))?;
            out.push(Token::Sign(sign));
            rest = &rest[sign.len()..];
        }
        rest = rest.trim_start();
    }
    Ok(out)
}

struct Parser<'a> {
    tokens: &'a [Token],
    at: usize,
    properties: &'a [&'static str],
}

impl Parser<'_> {
    fn next(&mut self) -> Option<&Token> {
        self.at += 1;
        self.tokens.get(self.at - 1)
    }

    fn take(&mut self, sign: &str) -> bool {
        let found = matches!(self.tokens.get(self.at), Some(Token::Sign(s)) if *s == sign);
        self.at += usize::from(found);
        found
    }

    fn expect(&mut self, sign: &str) -> Result<(), String> {
        if self.take(sign) { Ok(()) } else { Err(fill!("缺少“{sign}”", sign)) }
    }

    /// 下一个是不是这一级的运算符。级别从松到紧：或、且、比较、加减。
    fn operator(&self, level: usize) -> Option<Operator> {
        let word = |w: &str, name: &str| w.eq_ignore_ascii_case(name);
        let (of, operator) = match self.tokens.get(self.at)? {
            Token::Word(w) if word(w, "or") => (0, Operator::Or),
            Token::Word(w) if word(w, "and") => (1, Operator::And),
            Token::Sign(sign) => match *sign {
                "||" => (0, Operator::Or),
                "&&" => (1, Operator::And),
                "=" | "==" => (2, Operator::Equal),
                "!=" | "<>" => (2, Operator::Unequal),
                "<" => (2, Operator::Less),
                "<=" => (2, Operator::LessEqual),
                ">" => (2, Operator::More),
                ">=" => (2, Operator::MoreEqual),
                "+" => (3, Operator::Add),
                "-" => (3, Operator::Subtract),
                _ => return None,
            },
            _ => return None,
        };
        (of == level).then_some(operator)
    }

    fn binary(&mut self, level: usize) -> Result<Expression, String> {
        if level > 3 {
            return self.single();
        }
        let mut left = self.binary(level + 1)?;
        while let Some(operator) = self.operator(level) {
            self.at += 1;
            let right = self.binary(level + 1)?;
            left = Expression::Pair(operator, left.into(), right.into());
        }
        Ok(left)
    }

    fn single(&mut self) -> Result<Expression, String> {
        // 防止一长串括号把栈用完。
        const DEEPEST: usize = 300;
        if self.at > DEEPEST {
            return Err(tr("条件太长").to_owned());
        }
        let word = match self.next().cloned().ok_or(tr("条件没有写完"))? {
            Token::Number(n) => return Ok(Expression::Value(Value::Number(n))),
            Token::Text(t) => return Ok(Expression::Value(Value::Text(t))),
            Token::Sign("(") => {
                let inside = self.binary(0)?;
                self.expect(")")?;
                return Ok(inside);
            }
            Token::Sign(s) => return Err(fill!("“{s}”前面缺少内容", s)),
            Token::Word(w) => w,
        };
        if word.eq_ignore_ascii_case("not") {
            return Ok(Expression::Not(self.binary(2)?.into()));
        }
        if word.eq_ignore_ascii_case("true") || word.eq_ignore_ascii_case("false") {
            return Ok(Expression::Value(Value::Flag(word.eq_ignore_ascii_case("true"))));
        }
        if self.take("(") {
            let (name, count) =
                FUNCTIONS.iter().find(|f| f.0.eq_ignore_ascii_case(&word)).ok_or_else(|| fill!("没有函数“{word}”", word))?;
            let mut arguments = Vec::new();
            while !self.take(")") {
                if !arguments.is_empty() {
                    self.expect(",")?;
                }
                arguments.push(self.binary(0)?);
            }
            if arguments.len() != *count {
                return Err(fill!("{name} 要 {count} 个参数", name, count));
            }
            return Ok(Expression::Call(name, arguments));
        }
        let find = |name: &str| self.properties.iter().find(|p| p.eq_ignore_ascii_case(name)).copied();
        if let Some(name) = find(&word) {
            return Ok(Expression::Property(None, name));
        }
        for (prefix, side) in [("left", Side::Left), ("middle", Side::Middle), ("right", Side::Right)] {
            if word.get(..prefix.len()).is_some_and(|p| p.eq_ignore_ascii_case(prefix))
                && let Some(name) = find(&word[prefix.len()..])
            {
                return Ok(Expression::Property(Some(side), name));
            }
        }
        Err(fill!("不认识“{word}”", word))
    }
}

impl Subject for Facts<'_> {
    fn sides(&self) -> Vec<Side> {
        self.sides.iter().map(|s| s.0).collect()
    }

    fn property(&self, side: Side, name: &str) -> Value {
        let Some((_, relative, path, info)) = self.sides.iter().find(|s| s.0 == side) else { return Value::Missing };
        let seconds = |time: Option<std::time::SystemTime>| {
            time.map_or(Value::Missing, |t| Value::Number(DateTime::<Local>::from(t).timestamp() as f64))
        };
        let file = name_of(relative);
        match name {
            "Name" => Value::Text(file.to_owned()),
            "Extension" => Value::Text(file.rsplit_once('.').map_or("", |(_, e)| e).to_owned()),
            "Folder" => Value::Text(relative.rsplit_once('/').map_or("", |(f, _)| f).to_owned()),
            "Size" => info.size.map_or(Value::Missing, |s| Value::Number(s as f64)),
            "Date" => seconds(info.modified),
            "CreationTime" => seconds(info.created),
            "ReadOnly" => Value::Flag(info.read_only),
            "Hidden" => Value::Flag(info.hidden),
            "System" => Value::Flag(info.system),
            "Content" => TextFile::load(path).map_or(Value::Missing, |(file, _)| Value::Text(file.text)),
            "LineCount" => TextFile::load(path).map_or(Value::Missing, |(file, _)| Value::Number(lines(&file.text) as f64)),
            _ => {
                let (files, folders, size) = totals(path);
                Value::Number(match name {
                    "Files" => files,
                    "Items" => files + folders,
                    _ => size,
                } as f64)
            }
        }
    }
}

/// 站在某一侧求值。
struct Look<'a> {
    subject: &'a dyn Subject,
    here: Side,
    now: DateTime<Local>,
}

impl Look<'_> {
    fn value(&self, expression: &Expression) -> Value {
        match expression {
            Expression::Value(value) => value.clone(),
            Expression::Property(side, name) => self.subject.property(side.unwrap_or(self.here), name),
            Expression::Not(inside) => match self.value(inside) {
                Value::Flag(on) => Value::Flag(!on),
                _ => Value::Missing,
            },
            Expression::Pair(operator, left, right) => self.pair(*operator, left, right),
            Expression::Call(name, arguments) => self.call(name, arguments),
        }
    }

    fn pair(&self, operator: Operator, left: &Expression, right: &Expression) -> Value {
        use Operator::*;
        let left = self.value(left);
        // 前一半已经定了结果，就不用读文件算后一半。
        match (operator, &left) {
            (Or, Value::Flag(true)) => return Value::Flag(true),
            (And, Value::Flag(false) | Value::Missing) => return Value::Flag(false),
            _ => {}
        }
        let right = self.value(right);
        if matches!(operator, Or | And) {
            return Value::Flag(right == Value::Flag(true));
        }
        let order = match (&left, &right) {
            (Value::Number(a), Value::Number(b)) => match operator {
                Add => return Value::Number(a + b),
                Subtract => return Value::Number(a - b),
                _ => a.partial_cmp(b),
            },
            // 名字这类文字不分大小写。
            (Value::Text(a), Value::Text(b)) => Some(a.to_lowercase().cmp(&b.to_lowercase())),
            // `Date >= "2024-01-31"`
            (Value::Number(a), Value::Text(b)) => day(b).and_then(|b| a.partial_cmp(&b)),
            (Value::Flag(a), Value::Flag(b)) => Some(a.cmp(b)),
            _ => None,
        };
        let Some(order) = order else { return Value::Missing };
        Value::Flag(match operator {
            Equal => order.is_eq(),
            Unequal => order.is_ne(),
            Less => order.is_lt(),
            LessEqual => order.is_le(),
            More => order.is_gt(),
            MoreEqual => order.is_ge(),
            _ => return Value::Missing,
        })
    }

    fn call(&self, name: &str, arguments: &[Expression]) -> Value {
        let values: Vec<Value> = arguments.iter().map(|a| self.value(a)).collect();
        let start = |time: f64, step: fn(NaiveDate) -> NaiveDate| {
            let day = Local.timestamp_opt(time as i64, 0).single().map(|t| step(t.date_naive()));
            day.and_then(midnight).map_or(Value::Missing, Value::Number)
        };
        match (name, &values[..]) {
            ("now", _) => Value::Number(self.now.timestamp() as f64),
            ("today", _) => start(self.now.timestamp() as f64, |d| d),
            ("days", [Value::Number(n)]) => Value::Number(n * Duration::days(1).num_seconds() as f64),
            ("hours", [Value::Number(n)]) => Value::Number(n * Duration::hours(1).num_seconds() as f64),
            ("startOfWeek", [Value::Number(t)]) => {
                start(*t, |d| d - Days::new(u64::from(d.weekday().num_days_from_sunday())))
            }
            ("startOfMonth", [Value::Number(t)]) => start(*t, |d| d.with_day(1).unwrap_or(d)),
            ("startOfYear", [Value::Number(t)]) => start(*t, |d| NaiveDate::from_ymd_opt(d.year(), 1, 1).unwrap_or(d)),
            ("date", [Value::Text(t)]) => day(t).map_or(Value::Missing, Value::Number),
            ("contains", [Value::Text(text), Value::Text(part)]) => {
                Value::Flag(text.to_lowercase().contains(&part.to_lowercase()))
            }
            ("matches", [Value::Text(text), Value::Text(pattern)]) => {
                regex(pattern).map_or(Value::Missing, |r| Value::Flag(r.is_match(text)))
            }
            ("firstLines", [Value::Text(text), Value::Number(n)]) => {
                Value::Text(text.lines().take(*n as usize).collect::<Vec<_>>().join("\n"))
            }
            ("lastLines", [Value::Text(text), Value::Number(n)]) => {
                let all: Vec<&str> = text.lines().collect();
                Value::Text(all[all.len().saturating_sub(*n as usize)..].join("\n"))
            }
            ("lineCount", [Value::Text(text)]) => Value::Number(lines(text) as f64),
            ("lower", [Value::Text(text)]) => Value::Text(text.to_lowercase()),
            ("length", [Value::Text(text)]) => Value::Number(text.chars().count() as f64),
            ("upper", [Value::Text(text)]) => Value::Text(text.to_uppercase()),
            ("trim", [Value::Text(text)]) => Value::Text(text.trim().to_owned()),
            // 连着的空白并成一个空格。
            ("squeeze", [Value::Text(text)]) => Value::Text(text.split_whitespace().collect::<Vec<_>>().join(" ")),
            ("replace", [Value::Text(text), Value::Text(from), Value::Text(to)]) => Value::Text(text.replace(from.as_str(), to)),
            ("regexReplace", [Value::Text(text), Value::Text(from), Value::Text(to)]) => {
                regex(from).map_or(Value::Missing, |r| Value::Text(r.replace_all(text, to.as_str()).into_owned()))
            }
            // 千位的逗号不算。
            ("number", [Value::Text(text)]) => text.trim().replace(',', "").parse().map_or(Value::Missing, Value::Number),
            ("not", [Value::Flag(on)]) => Value::Flag(!on),
            _ => Value::Missing,
        }
    }
}

/// 同一个条件要对许多行算，正则只编一次。
fn regex(pattern: &str) -> Option<Regex> {
    thread_local!(static MADE: RefCell<HashMap<String, Option<Regex>>> = RefCell::default());
    MADE.with_borrow_mut(|made| {
        if let Some(regex) = made.get(pattern) {
            return regex.clone();
        }
        if made.len() > 100 {
            made.clear();
        }
        let regex = RegexBuilder::new(pattern).case_insensitive(true).multi_line(true).build().ok();
        made.insert(pattern.to_owned(), regex.clone());
        regex
    })
}

fn lines(text: &str) -> usize {
    text.lines().count()
}

fn midnight(day: NaiveDate) -> Option<f64> {
    let time = Local.from_local_datetime(&day.and_hms_opt(0, 0, 0)?).earliest()?;
    Some(time.timestamp() as f64)
}

/// `2024-01-31` 或 `2024/1/31` 那天的零点。
fn day(text: &str) -> Option<f64> {
    let mut parts = text.trim().split(['-', '/']).map(|p| p.parse::<u32>().ok());
    let (year, month, date) = (parts.next()??, parts.next()??, parts.next()??);
    midnight(NaiveDate::from_ymd_opt(year as i32, month, date).filter(|_| parts.next().is_none())?)
}
