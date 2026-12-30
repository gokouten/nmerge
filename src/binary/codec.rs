//! 二进制比较的编码解码、模板和读回导出的文字。

use base64::{Engine as _, engine::general_purpose::STANDARD};

use super::{bytes_of, parse_hex, parse_offset};
use nmerge_core::lang::{fill, tr};

/// 一种编码。前四种不带参数，后三种要。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Codec {
    Base64,
    Digits,
    Percent,
    Rot13,
    Xor,
    Add,
    Rotate,
}

pub const CODECS: [Codec; 7] = [Codec::Base64, Codec::Digits, Codec::Percent, Codec::Rot13, Codec::Xor, Codec::Add, Codec::Rotate];

impl Codec {
    pub fn title(self) -> &'static str {
        match self {
            Codec::Base64 => "Base64",
            Codec::Digits => tr("十六进制文字"),
            Codec::Percent => tr("网址里的百分号"),
            Codec::Rot13 => tr("ROT13：字母挪 13 位"),
            Codec::Xor => tr("异或，参数是密钥，如 0F 3C"),
            Codec::Add => tr("每个字节加一个数，参数是这个数"),
            Codec::Rotate => tr("每个字节循环左移，参数是移几位"),
        }
    }

    pub fn run(self, bytes: &[u8], argument: &str, decode: bool) -> Result<Vec<u8>, &'static str> {
        let number = || argument.trim().parse::<i64>().ok().or_else(|| parse_offset(argument).map(|n| n as i64)).ok_or(tr("参数要填一个数"));
        let each = |f: &dyn Fn(u8) -> u8| Ok(bytes.iter().map(|b| f(*b)).collect());
        match self {
            Codec::Base64 if decode => {
                let packed: Vec<u8> = bytes.iter().copied().filter(|b| !b.is_ascii_whitespace()).collect();
                STANDARD.decode(packed).map_err(|_| tr("选中的不是 Base64"))
            }
            Codec::Base64 => Ok(STANDARD.encode(bytes).into_bytes()),
            Codec::Digits if decode => std::str::from_utf8(bytes).ok().and_then(parse_hex).ok_or(tr("选中的不是十六进制文字")),
            Codec::Digits => Ok(bytes.iter().flat_map(|b| format!("{b:02X}").into_bytes()).collect()),
            Codec::Percent if decode => unescaped(bytes).ok_or(tr("百分号后面不是十六进制数")),
            Codec::Percent => Ok(bytes.iter().flat_map(|b| escaped(*b)).collect()),
            Codec::Rot13 => each(&|b| match b {
                b'a'..=b'z' => (b - b'a' + 13) % 26 + b'a',
                b'A'..=b'Z' => (b - b'A' + 13) % 26 + b'A',
                _ => b,
            }),
            Codec::Xor => {
                let key = bytes_of(argument).filter(|k| !k.is_empty()).ok_or(tr("参数要填密钥，如 0F 3C 或 \"abc\""))?;
                Ok(bytes.iter().zip(key.iter().cycle()).map(|(b, k)| b ^ k).collect())
            }
            Codec::Add => {
                let by = number()?.rem_euclid(256) as u8;
                each(&|b| if decode { b.wrapping_sub(by) } else { b.wrapping_add(by) })
            }
            Codec::Rotate => {
                let by = number()?.rem_euclid(8) as u32;
                each(&|b| if decode { b.rotate_right(by) } else { b.rotate_left(by) })
            }
        }
    }
}

fn escaped(byte: u8) -> Vec<u8> {
    if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) { vec![byte] } else { format!("%{byte:02X}").into_bytes() }
}

fn unescaped(bytes: &[u8]) -> Option<Vec<u8>> {
    let digit = |i: usize| char::from(*bytes.get(i)?).to_digit(16);
    let (mut out, mut at) = (Vec::with_capacity(bytes.len()), 0);
    while let Some(byte) = bytes.get(at) {
        if *byte == b'%' {
            out.push((digit(at + 1)? * 16 + digit(at + 2)?) as u8);
            at += 3;
        } else {
            out.push(*byte);
            at += 1;
        }
    }
    Some(out)
}

/// 读回“导出成文字”写的东西：带位置的，或者只有十六进制数的。
pub fn undump(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        // 开头是八位的位置，隔两个空格；十六进制数后面隔两个空格是字符。
        let placed = line.split_once("  ").filter(|(at, _)| at.len() == 8 && at.bytes().all(|b| b.is_ascii_hexdigit()));
        let digits = placed.map_or(line, |(_, rest)| rest.split_once("  ").map_or(rest, |(digits, _)| digits));
        out.extend(parse_hex(digits)?);
    }
    (!out.is_empty()).then_some(out)
}

/// 照模板从 `start` 起读出一个个变量，一行一个。
///
/// 模板每句是 `类型 名字;` 或 `类型 名字[个数];`，`//` 和 `/* */` 里的不算。
pub fn template(source: &str, bytes: &[u8], start: usize, big: bool) -> Result<Vec<String>, String> {
    let (mut out, mut at) = (Vec::new(), 0);
    for sentence in without_comments(source).split(';').map(str::trim).filter(|s| !s.is_empty()) {
        let wrong = || fill!("看不懂这一句：{sentence}", sentence);
        let (head, count) = match sentence.split_once('[') {
            Some((head, rest)) => (head, Some(rest.trim().strip_suffix(']').and_then(parse_offset).ok_or_else(wrong)?)),
            None => (sentence, None),
        };
        let (kind, name) = head.trim().rsplit_once(char::is_whitespace).ok_or_else(wrong)?;
        let kind = kind.split_whitespace().collect::<Vec<_>>().join(" ").to_ascii_lowercase();
        let (size, show): (usize, fn(u64) -> String) = match kind.as_str() {
            "char" => (1, |v| char_shown(v as u8)),
            "byte" | "uint8" | "unsigned char" => (1, |v| format!("{v} (0x{v:02X})")),
            "int8" | "signed char" => (1, |v| (v as i8).to_string()),
            "word" | "uint16" | "unsigned short" => (2, |v| format!("{v} (0x{v:04X})")),
            "int16" | "short" => (2, |v| (v as i16).to_string()),
            "dword" | "uint32" | "unsigned int" | "unsigned long" => (4, |v| format!("{v} (0x{v:08X})")),
            "int32" | "int" | "long" => (4, |v| (v as i32).to_string()),
            "qword" | "uint64" => (8, |v| format!("{v} (0x{v:016X})")),
            "int64" | "longlong" => (8, |v| (v as i64).to_string()),
            "float" => (4, |v| f32::from_bits(v as u32).to_string()),
            "double" => (8, |v| f64::from_bits(v).to_string()),
            _ => return Err(fill!("不认识的类型：{kind}", kind)),
        };
        let mut values = Vec::new();
        let place = start + at;
        for _ in 0..count.unwrap_or(1) {
            let Some(part) = bytes.get(at..at + size) else {
                out.push(format!("{place:08X}  {}", fill!("{name}：文件到这里就结束了", name)));
                return Ok(out);
            };
            let add = |all: u64, b: &u8| all << 8 | u64::from(*b);
            values.push(show(if big { part.iter().fold(0, add) } else { part.iter().rev().fold(0, add) }));
            at += size;
        }
        // 一串字符连起来写。
        let shown = if kind == "char" { format!("\"{}\"", values.concat()) } else { values.join(tr("，")) };
        out.push(format!("{place:08X}  {name} = {shown}"));
    }
    if out.is_empty() { Err(tr("模板里没有变量").to_owned()) } else { Ok(out) }
}

fn char_shown(byte: u8) -> String {
    if (0x20..0x7F).contains(&byte) { char::from(byte).to_string() } else { format!("\\x{byte:02X}") }
}

fn without_comments(source: &str) -> String {
    let (mut out, mut rest) = (String::new(), source);
    while let Some(at) = rest.find("//").into_iter().chain(rest.find("/*")).min() {
        out.push_str(&rest[..at]);
        out.push(' ');
        let (end, skip) = if rest[at..].starts_with("//") { ("\n", 1) } else { ("*/", 2) };
        rest = rest[at + 2..].find(end).map_or("", |n| &rest[at + 2 + n + skip..]);
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::binary::edit;

    #[test]
    fn every_codec_undoes_itself() {
        let all: Vec<u8> = (0..=255).collect();
        for codec in CODECS {
            let coded = codec.run(&all, "3", false).unwrap();
            assert_ne!(coded, all, "{codec:?}");
            assert_eq!(codec.run(&coded, "3", true).unwrap(), all, "{codec:?}");
        }
    }

    #[test]
    fn known_results_and_bad_input() {
        let run = |c: Codec, text: &str, arg: &str, decode| c.run(text.as_bytes(), arg, decode).map(|b| String::from_utf8(b).unwrap());
        assert_eq!(run(Codec::Base64, "nmerge", "", false).unwrap(), "bm1lcmdl");
        assert_eq!(run(Codec::Base64, "bm1l\r\ncmdl", "", true).unwrap(), "nmerge");
        assert_eq!(run(Codec::Percent, "a b/汉", "", false).unwrap(), "a%20b%2F%E6%B1%89");
        assert_eq!(run(Codec::Rot13, "Hello", "", false).unwrap(), "Uryyb");
        assert_eq!(run(Codec::Add, "bcd", "-1", false).unwrap(), "abc");
        assert!(run(Codec::Percent, "%4", "", true).is_err());
        assert!(run(Codec::Xor, "a", "", false).is_err());
        assert!(run(Codec::Add, "a", "x", false).is_err());
    }

    #[test]
    fn a_dump_reads_back() {
        let all: Vec<u8> = (0..=255).chain(0..=20).collect();
        for row in [1, 7, 16] {
            assert_eq!(undump(&edit::dump(&all, 0x40, row)), Some(all.clone()), "{row}");
        }
        assert_eq!(undump("0A0b\n0C"), Some(vec![10, 11, 12]));
        // 字符那一栏里有连着的空格和像数字的字。
        assert_eq!(undump(&edit::dump(b"  12  34", 0, 16)), Some(b"  12  34".to_vec()));
        assert_eq!((undump("hello"), undump("\n")), (None, None));
    }

    #[test]
    fn a_template_names_the_bytes() {
        let source = "// 头\nchar tag[4]; WORD width; /* 中间 */ unsigned short high;\nint8 bias; float f;";
        let mut bytes = b"RIFF\x10\x00\x00\x01\xFF".to_vec();
        bytes.extend(1.5_f32.to_le_bytes());
        assert_eq!(
            template(source, &bytes, 16, false).unwrap(),
            ["00000010  tag = \"RIFF\"", "00000014  width = 16 (0x0010)", "00000016  high = 256 (0x0100)", "00000018  bias = -1", "00000019  f = 1.5"],
        );
        assert_eq!(template("WORD w[2];", &[1, 2, 3, 4], 0, true).unwrap(), ["00000000  w = 258 (0x0102)，772 (0x0304)"]);
        assert_eq!(template("DWORD d;", &[1], 0, false).unwrap(), ["00000000  d：文件到这里就结束了"]);
        assert!(template("thing x;", &[1], 0, false).is_err());
        assert!(template("// 空的", &[1], 0, false).is_err());
    }
}
