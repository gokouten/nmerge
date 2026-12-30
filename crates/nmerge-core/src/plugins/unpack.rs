//! 自带的插件里把文件解成文字的那些。

use std::io::{Cursor, Read};

use quick_xml::{Reader, Writer, escape::unescape, events::Event};
use zip::ZipArchive;

use super::{
    Own,
    PluginKind::{Edit, Unpack},
    Run,
};
use crate::TextFile;
use crate::lang::{fill, tr};

/// 解开以后最多要这么多，免得一个小文件占满内存。
const LIMIT: u64 = 256 << 20;

pub static PLUGINS: &[Own] = &[
    Own {
        name: "FormatJson",
        title: "整理 JSON",
        about: "每个值占一行，按层次缩进。",
        kinds: &[Unpack, Edit],
        files: "*.json;*.geojson;*.webmanifest",
        arguments: "",
        needs_arguments: false,
        automatic: true,
        run: Run::Text(|text, _| json(text)),
    },
    Own {
        name: "FormatXml",
        title: "整理 XML",
        about: "每个标签占一行，按层次缩进。",
        kinds: &[Unpack, Edit],
        files: "*.xml;*.svg;*.xaml;*.xsl;*.xslt;*.xsd;*.plist;*.csproj;*.vcxproj;*.config",
        arguments: "",
        needs_arguments: false,
        automatic: true,
        run: Run::Text(|text, _| xml(text)),
    },
    Own {
        name: "OfficeText",
        title: "取出 Office 文档的文字",
        about: "Word 每段一行；Excel 每行一行，单元格用制表符隔开；PowerPoint 按页。也认 OpenDocument。",
        kinds: &[Unpack],
        files: "*.docx;*.docm;*.dotx;*.xlsx;*.xlsm;*.xltx;*.pptx;*.pptm;*.potx;*.odt;*.ods;*.odp",
        arguments: "",
        needs_arguments: false,
        automatic: true,
        run: Run::Bytes(office),
    },
    Own {
        name: "Gunzip",
        title: "解开 gz",
        about: "单个用 gzip 压缩的文件。",
        kinds: &[Unpack],
        files: "*.gz;!*.tar.gz",
        arguments: "",
        needs_arguments: false,
        automatic: true,
        run: Run::Bytes(|bytes| {
            let mut out = Vec::new();
            flate2::read::MultiGzDecoder::new(bytes).take(LIMIT).read_to_end(&mut out).map_err(|e| e.to_string())?;
            Ok(TextFile::decode(&out).map_err(|e| e.to_string())?.text)
        }),
    },
];

/// 只重新排版，不改动值的写法。
fn json(text: &str) -> Result<String, String> {
    let mut out = String::with_capacity(text.len() * 2);
    let mut open: Vec<char> = Vec::new();
    let mut all = text.trim_start_matches('\u{feff}').chars().peekable();
    let line = |out: &mut String, depth: usize| {
        out.push('\n');
        out.extend(std::iter::repeat_n("  ", depth));
    };
    while let Some(c) = all.next() {
        match c {
            '{' | '[' => {
                let end = if c == '{' { '}' } else { ']' };
                out.push(c);
                while all.next_if(|c| c.is_whitespace()).is_some() {}
                if all.next_if_eq(&end).is_some() {
                    out.push(end);
                } else {
                    open.push(end);
                    line(&mut out, open.len());
                }
            }
            '}' | ']' => {
                if open.pop() != Some(c) {
                    return Err(fill!("不是正确的 JSON：多了一个 {c}", c));
                }
                line(&mut out, open.len());
                out.push(c);
            }
            ',' => {
                out.push(c);
                line(&mut out, open.len());
            }
            ':' => out.push_str(": "),
            '"' => {
                out.push(c);
                loop {
                    match all.next() {
                        None => return Err(tr("不是正确的 JSON：引号没有成对").to_owned()),
                        Some('\\') => {
                            out.push('\\');
                            out.extend(all.next());
                        }
                        Some(c) => {
                            out.push(c);
                            if c == '"' {
                                break;
                            }
                        }
                    }
                }
            }
            c if c.is_whitespace() => {
                // 几个 JSON 接在一起时，各占一行。
                if open.is_empty() && !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
            }
            c => out.push(c),
        }
    }
    match open.pop() {
        Some(end) => Err(fill!("不是正确的 JSON：少了一个 {end}", end)),
        None => Ok(out.trim_end().to_owned() + "\n"),
    }
}

fn xml(text: &str) -> Result<String, String> {
    let mut reader = Reader::from_str(text);
    let mut after_reference = false;
    let mut writer = Writer::new_with_indent(Vec::new(), ' ', 2);
    loop {
        match reader.read_event().map_err(|e| fill!("不是正确的 XML：{e}", e))? {
            Event::Eof => break,
            // 标签之间的空白是原来的排版，不要；`&amp; &lt;` 中间的要。
            Event::Text(text) if text.as_ref().trim().is_empty() && !(after_reference && !text.as_ref().contains('\n')) => {}
            event => {
                after_reference = matches!(event, Event::GeneralRef(_));
                writer.write_event(event).map_err(|e| e.to_string())?;
            }
        }
    }
    let out = String::from_utf8(writer.into_inner()).map_err(|e| e.to_string())?;
    Ok(out.trim().to_owned() + "\n")
}

type Zip<'a> = ZipArchive<Cursor<&'a [u8]>>;

fn office(bytes: &[u8]) -> Result<String, String> {
    let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(|_| tr("不是新格式的 Office 文档。").to_owned())?;
    let names: Vec<String> = zip.file_names().filter_map(Result::ok).map(Into::into).collect();
    let has = |name: &str| names.iter().any(|n| n == name);
    if has("word/document.xml") {
        return paragraphs(&part(&mut zip, "word/document.xml")?);
    }
    if has("xl/workbook.xml") {
        return workbook(&mut zip, &names);
    }
    if has("content.xml") {
        return paragraphs(&part(&mut zip, "content.xml")?);
    }
    // 幻灯片按文件名里的数字排。
    let number = |n: &str| n.strip_prefix("ppt/slides/slide")?.strip_suffix(".xml")?.parse::<u32>().ok();
    let mut slides: Vec<(u32, &String)> = names.iter().filter_map(|n| Some((number(n)?, n))).collect();
    slides.sort();
    if slides.is_empty() {
        return Err(tr("里面没有认得的内容。").to_owned());
    }
    let mut out = String::new();
    for (n, name) in slides {
        out += &fill!("[第 {n} 页]\n{0}", n, [paragraphs(&part(&mut zip, name)?)?]);
    }
    Ok(out)
}

fn part(zip: &mut Zip, name: &str) -> Result<String, String> {
    let mut text = String::new();
    let file = zip.by_name(name).map_err(|e| fill!("{name}：{e}", name, e))?;
    file.take(LIMIT).read_to_string(&mut text).map_err(|e| fill!("{name}：{e}", name, e))?;
    Ok(text)
}

/// 依次交出每个标签的开头、文字和结尾；名字不带前缀。
fn walk(xml: &str, mut each: impl FnMut(Node)) -> Result<(), String> {
    let mut reader = Reader::from_str(xml);
    loop {
        match reader.read_event().map_err(|e| e.to_string())? {
            Event::Start(tag) => each(Node::Open(tag.local_name().as_ref(), &|name| attribute(&tag, name))),
            Event::Empty(tag) => {
                each(Node::Open(tag.local_name().as_ref(), &|name| attribute(&tag, name)));
                each(Node::Close(tag.local_name().as_ref()));
            }
            Event::End(tag) => each(Node::Close(tag.local_name().as_ref())),
            Event::Text(text) => each(Node::Text(text.as_ref())),
            Event::CData(text) => each(Node::Text(text.as_ref())),
            Event::GeneralRef(name) => {
                if let Ok(text) = unescape(&format!("&{};", name.as_ref())) {
                    each(Node::Text(&text));
                }
            }
            Event::Eof => return Ok(()),
            _ => {}
        }
    }
}

enum Node<'a> {
    Open(&'a str, &'a dyn Fn(&str) -> Option<String>),
    Text(&'a str),
    Close(&'a str),
}

fn attribute(tag: &quick_xml::events::BytesStart, name: &str) -> Option<String> {
    let found = tag.attributes().flatten().find(|a| a.key.local_name().as_ref() == name)?;
    Some(unescape(found.value.as_ref()).ok()?.into_owned())
}

/// 每段一行。Word 和 PowerPoint 的文字都在 `t` 里，段落是 `p`；OpenDocument 的直接在 `p`、`h` 里。
fn paragraphs(xml: &str) -> Result<String, String> {
    let mut out = String::new();
    let plain = xml.contains("urn:oasis:names:tc:opendocument");
    let mut inside = 0;
    walk(xml, |node| match node {
        Node::Open(name, _) => match name {
            "t" if !plain => inside += 1,
            "p" | "h" if plain => inside += 1,
            "tab" => out.push('\t'),
            "s" if plain => out.push(' '),
            "br" | "cr" | "line-break" => out.push('\n'),
            _ => {}
        },
        Node::Text(text) if inside > 0 => out.push_str(text),
        Node::Text(_) => {}
        Node::Close(name) => match name {
            "t" if !plain => inside -= 1,
            "p" | "h" if plain => {
                inside -= 1;
                out.push('\n');
            }
            "p" => out.push('\n'),
            _ => {}
        },
    })?;
    Ok(out)
}

fn workbook(zip: &mut Zip, names: &[String]) -> Result<String, String> {
    // 相同的文字只存一份，单元格里写的是第几个。
    let mut shared: Vec<String> = Vec::new();
    if names.iter().any(|n| n == "xl/sharedStrings.xml") {
        let mut inside = false;
        walk(&part(zip, "xl/sharedStrings.xml")?, |node| match node {
            Node::Open("si", _) => shared.push(String::new()),
            Node::Open("t", _) => inside = true,
            Node::Close("t") => inside = false,
            Node::Text(text) if inside => shared.last_mut().into_iter().for_each(|s| s.push_str(text)),
            _ => {}
        })?;
    }
    let mut sheets: Vec<(String, String)> = Vec::new();
    walk(&part(zip, "xl/workbook.xml")?, |node| {
        if let Node::Open("sheet", get) = node {
            sheets.push((get("name").unwrap_or_default(), get("id").unwrap_or_default()));
        }
    })?;
    let mut places: Vec<(String, String)> = Vec::new();
    walk(&part(zip, "xl/_rels/workbook.xml.rels")?, |node| {
        if let Node::Open("Relationship", get) = node {
            places.push((get("Id").unwrap_or_default(), get("Target").unwrap_or_default()));
        }
    })?;
    let mut out = String::new();
    for (title, id) in sheets {
        let Some((_, target)) = places.iter().find(|p| p.0 == id) else { continue };
        let name = target.strip_prefix('/').map_or_else(|| format!("xl/{target}"), str::to_owned);
        out += &format!("[{title}]\n{}", sheet(&part(zip, &name)?, &shared)?);
    }
    Ok(out)
}

fn sheet(xml: &str, shared: &[String]) -> Result<String, String> {
    let mut out = String::new();
    let (mut row, mut kind, mut value) = (Vec::<String>::new(), None, String::new());
    let (mut inside, mut next_row, mut at) = (false, 1_usize, 0_usize);
    walk(xml, |node| match node {
        Node::Open("row", get) => {
            // 空的行也占一行，但不为一个很远的单元格写出几百万行。
            let number = get("r").and_then(|r| r.parse().ok()).unwrap_or(next_row);
            out.extend(std::iter::repeat_n('\n', number.saturating_sub(next_row).min(10_000)));
            next_row = number + 1;
            row.clear();
        }
        Node::Open("c", get) => {
            kind = get("t");
            // “AB12”里的字母是第几列。
            let letters = get("r").map(|r| r.bytes().take_while(u8::is_ascii_uppercase).fold(0_usize, |n, b| n * 26 + usize::from(b - b'A') + 1));
            at = letters.filter(|n| (1..=16_384).contains(n)).map_or(row.len(), |n| n - 1);
            value.clear();
        }
        Node::Open("v" | "t", _) => inside = true,
        Node::Close("v" | "t") => inside = false,
        Node::Text(text) if inside => value.push_str(text),
        Node::Close("c") => {
            let text = match kind.as_deref() {
                Some("s") => value.parse::<usize>().ok().and_then(|i| shared.get(i)).cloned().unwrap_or_default(),
                Some("b") => if value == "1" { "TRUE" } else { "FALSE" }.to_owned(),
                _ => value.clone(),
            };
            row.resize(row.len().max(at + 1), String::new());
            row[at] = text.replace(['\n', '\t'], " ");
        }
        Node::Close("row") => {
            out += row.join("\t").trim_end_matches('\t');
            out.push('\n');
        }
        _ => {}
    })?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    fn zipped(files: &[(&str, &str)]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, text) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn json_gets_a_line_for_every_value() {
        assert_eq!(json(r#"{"a":[1,{}, "x\"{"],"b":[ ]}"#).unwrap(), "{\n  \"a\": [\n    1,\n    {},\n    \"x\\\"{\"\n  ],\n  \"b\": []\n}\n");
        assert_eq!(json("{}\n{\"a\":1}\n").unwrap(), "{}\n{\n  \"a\": 1\n}\n");
        assert!(json("{]").is_err() && json("[").is_err() && json("\"a").is_err());
    }

    #[test]
    fn xml_is_indented() {
        assert_eq!(xml("<a><b x='1'>t &amp; u</b><c/></a>").unwrap(), "<a>\n  <b x='1'>t &amp; u</b>\n  <c/>\n</a>\n");
    }

    #[test]
    fn office_documents_become_text() {
        let word = zipped(&[("word/document.xml", "<w:d xmlns:w='w'><w:p><w:r><w:t>甲 &amp;</w:t><w:tab/><w:t>乙</w:t></w:r></w:p><w:p/></w:d>")]);
        assert_eq!(office(&word).unwrap(), "甲 &\t乙\n\n");
        let slides = zipped(&[("ppt/slides/slide10.xml", "<a:p><a:t>十</a:t></a:p>"), ("ppt/slides/slide2.xml", "<a:p><a:t>二</a:t></a:p>")]);
        assert_eq!(office(&slides).unwrap(), "[第 2 页]\n二\n[第 10 页]\n十\n");
        let excel = zipped(&[
            ("xl/workbook.xml", "<w xmlns:r='r'><sheet name='表' r:id='rId1'/></w>"),
            ("xl/_rels/workbook.xml.rels", "<r><Relationship Id='rId1' Target='worksheets/sheet1.xml'/></r>"),
            ("xl/sharedStrings.xml", "<s><si><t>名字</t></si></s>"),
            ("xl/worksheets/sheet1.xml", "<s><row r='2'><c r='A2' t='s'><v>0</v></c><c r='C2'><v>1.5</v></c></row></s>"),
        ]);
        assert_eq!(office(&excel).unwrap(), "[表]\n\n名字\t\t1.5\n");
        assert!(office(b"PK").is_err());
    }
}
