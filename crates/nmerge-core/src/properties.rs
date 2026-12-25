//! 文件的附加属性：校验值、程序的版本、图像的大小、照片和音频里记的东西、文档的作者。
//! 每个平台读出来的都一样，不靠系统。

use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{BufReader, Read},
    path::Path,
};

use lofty::{
    file::{AudioFile, TaggedFileExt},
    tag::Accessor,
};
use md5::{Digest, Md5};
use quick_xml::{Reader, events::Event};

pub struct Property {
    /// 保存设置用。
    pub key: &'static str,
    pub title: &'static str,
    pub group: &'static str,
}

/// 属性的名字和值，读不出来的不在里面。
pub type Values = BTreeMap<&'static str, String>;

/// 程序文件的版本号，列表里另有专门的列。
pub const VERSION: &str = "version";

const HASHES: &str = "校验值";
const PROGRAM: &str = "程序文件";
const IMAGE: &str = "图像";
const PHOTO: &str = "照片";
const AUDIO: &str = "音频";
const DOCUMENT: &str = "文档";

const fn property(key: &'static str, title: &'static str, group: &'static str) -> Property {
    Property { key, title, group }
}

/// 可以选的属性，同一组的挨在一起。
pub static PROPERTIES: [Property; 33] = [
    property("md5", "MD5", HASHES),
    property("sha1", "SHA-1", HASHES),
    property("sha256", "SHA-256", HASHES),
    property("product_version", "产品版本", PROGRAM),
    property("product_name", "产品名称", PROGRAM),
    property("file_description", "文件说明", PROGRAM),
    property("company", "公司", PROGRAM),
    property("copyright", "版权", PROGRAM),
    property("original_name", "原始文件名", PROGRAM),
    property("image_size", "图像尺寸", IMAGE),
    property("image_width", "图像宽度", IMAGE),
    property("image_height", "图像高度", IMAGE),
    property("photo_taken", "拍摄时间", PHOTO),
    property("photo_maker", "相机厂商", PHOTO),
    property("photo_model", "相机型号", PHOTO),
    property("photo_aperture", "光圈", PHOTO),
    property("photo_exposure", "曝光时间", PHOTO),
    property("photo_iso", "感光度", PHOTO),
    property("photo_focal", "焦距", PHOTO),
    property("audio_title", "曲名", AUDIO),
    property("audio_artist", "演唱者", AUDIO),
    property("audio_album", "专辑", AUDIO),
    property("audio_genre", "流派", AUDIO),
    property("audio_length", "时长", AUDIO),
    property("audio_bitrate", "比特率", AUDIO),
    property("audio_rate", "采样频率", AUDIO),
    property("audio_channels", "声道数", AUDIO),
    property("doc_title", "文档标题", DOCUMENT),
    property("doc_subject", "文档主题", DOCUMENT),
    property("doc_author", "作者", DOCUMENT),
    property("doc_editor", "上次保存者", DOCUMENT),
    property("doc_created", "文档创建时间", DOCUMENT),
    property("doc_modified", "文档保存时间", DOCUMENT),
];

/// 从一个文件里读出要的属性。只打开用得着的部分；读不懂的文件没有值。
pub fn read(path: &Path, wanted: &[&'static str]) -> Values {
    let mut values = Values::new();
    let any = |group: &str| PROPERTIES.iter().any(|p| p.group == group && wanted.contains(&p.key));
    if any(HASHES) {
        let _ = hashes(path, wanted, &mut values);
    }
    if any(PROGRAM) || wanted.contains(&VERSION) {
        let _ = program(path, &mut values);
    }
    if any(IMAGE) && let Ok((width, height)) = image::image_dimensions(path) {
        values.insert("image_size", format!("{width} x {height}"));
        values.insert("image_width", width.to_string());
        values.insert("image_height", height.to_string());
    }
    if any(PHOTO) {
        photo(path, &mut values);
    }
    if any(AUDIO) {
        audio(path, &mut values);
    }
    if any(DOCUMENT) {
        document(path, &mut values);
    }
    values.retain(|key, value| wanted.contains(key) && !value.is_empty());
    values
}

fn hashes(path: &Path, wanted: &[&str], values: &mut Values) -> std::io::Result<()> {
    let on = |key| wanted.contains(&key);
    let mut md5 = on("md5").then(Md5::new);
    let mut sha1 = on("sha1").then(sha1::Sha1::new);
    let mut sha256 = on("sha256").then(sha2::Sha256::new);
    let mut file = File::open(path)?;
    let mut block = vec![0; 1 << 16];
    loop {
        let read = file.read(&mut block)?;
        if read == 0 {
            break;
        }
        let block = &block[..read];
        md5.iter_mut().for_each(|h| h.update(block));
        sha1.iter_mut().for_each(|h| h.update(block));
        sha256.iter_mut().for_each(|h| h.update(block));
    }
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    values.extend(md5.map(|h| ("md5", hex(&h.finalize()))));
    values.extend(sha1.map(|h| ("sha1", hex(&h.finalize()))));
    values.extend(sha256.map(|h| ("sha256", hex(&h.finalize()))));
    Ok(())
}

/// Windows 程序和库里的版本资源。资源里先是一份定长的版本号，后面是一串“名字、值”。
fn program(path: &Path, values: &mut Values) -> std::io::Result<()> {
    let mut start = [0; 2];
    File::open(path)?.read_exact(&mut start)?;
    if start != *b"MZ" {
        return Ok(());
    }
    let bytes = fs::read(path)?;
    let Some(at) = find(&bytes, &wide("VS_VERSION_INFO")) else { return Ok(()) };
    // 名字前面是三个两字节的数，第一个是整块的长度。
    let Some(from) = at.checked_sub(6) else { return Ok(()) };
    let length = usize::from(u16::from_le_bytes([bytes[from], bytes[from + 1]]));
    let block = &bytes[from..(from + length).min(bytes.len())];
    if let Some(fixed) = find(block, &0xFEEF_04BD_u32.to_le_bytes()).and_then(|at| block.get(at..at + 24)) {
        let number = |at: usize| u32::from_le_bytes(fixed[at..at + 4].try_into().expect("正好四个字节"));
        let version = |high: u32, low: u32| format!("{}.{}.{}.{}", high >> 16, high & 0xffff, low >> 16, low & 0xffff);
        values.insert(VERSION, version(number(8), number(12)));
        values.insert("product_version", version(number(16), number(20)));
    }
    let names = [
        ("ProductName", "product_name"),
        ("FileDescription", "file_description"),
        ("CompanyName", "company"),
        ("LegalCopyright", "copyright"),
        ("OriginalFilename", "original_name"),
    ];
    for (name, key) in names {
        let name = wide(name);
        let Some(at) = find(block, &name) else { continue };
        // 值从四字节对齐的地方开始。
        let value = block[(at + name.len()).next_multiple_of(4).min(block.len())..].chunks_exact(2);
        let units: Vec<u16> = value.map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|u| *u != 0).collect();
        values.insert(key, String::from_utf16_lossy(&units).trim().to_owned());
    }
    Ok(())
}

/// 带结尾零的 UTF-16。
fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

fn find(bytes: &[u8], what: &[u8]) -> Option<usize> {
    bytes.windows(what.len()).position(|w| w == what)
}

fn photo(path: &Path, values: &mut Values) {
    let Ok(file) = File::open(path) else { return };
    let Ok(exif) = exif::Reader::new().read_from_container(&mut BufReader::new(file)) else { return };
    let field = |tag| exif.get_field(tag, exif::In::PRIMARY);
    let text = |tag| match &field(tag)?.value {
        exif::Value::Ascii(parts) => Some(String::from_utf8_lossy(parts.first()?).trim_end_matches(['\0', ' ']).to_owned()),
        _ => None,
    };
    let shown = |tag| field(tag).map(|f| f.display_value().with_unit(&exif).to_string());
    // 原来写成“2024:05:06 07:08:09”。
    values.extend(text(exif::Tag::DateTimeOriginal).map(|t| ("photo_taken", t.replacen(':', "/", 2))));
    values.extend(text(exif::Tag::Make).map(|t| ("photo_maker", t)));
    values.extend(text(exif::Tag::Model).map(|t| ("photo_model", t)));
    values.extend(shown(exif::Tag::FNumber).map(|t| ("photo_aperture", t)));
    values.extend(shown(exif::Tag::ExposureTime).map(|t| ("photo_exposure", t)));
    values.extend(shown(exif::Tag::PhotographicSensitivity).map(|t| ("photo_iso", t)));
    values.extend(shown(exif::Tag::FocalLength).map(|t| ("photo_focal", t)));
}

fn audio(path: &Path, values: &mut Values) {
    let Ok(file) = lofty::read_from_path(path) else { return };
    let about = file.properties();
    let seconds = about.duration().as_secs();
    values.insert("audio_length", format!("{}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60));
    values.extend(about.audio_bitrate().map(|n| ("audio_bitrate", format!("{n} kbps"))));
    values.extend(about.sample_rate().map(|n| ("audio_rate", format!("{n} Hz"))));
    values.extend(about.channels().map(|n| ("audio_channels", n.to_string())));
    let Some(tag) = file.primary_tag().or(file.first_tag()) else { return };
    values.extend(tag.title().map(|t| ("audio_title", t.into_owned())));
    values.extend(tag.artist().map(|t| ("audio_artist", t.into_owned())));
    values.extend(tag.album().map(|t| ("audio_album", t.into_owned())));
    values.extend(tag.genre().map(|t| ("audio_genre", t.into_owned())));
}

/// Word、Excel、PowerPoint 文件是压缩包，这些写在其中一个 XML 里。
fn document(path: &Path, values: &mut Values) {
    let Ok(file) = File::open(path) else { return };
    let Ok(mut archive) = zip::ZipArchive::new(BufReader::new(file)) else { return };
    let mut xml = String::new();
    let Ok(core) = archive.by_name("docProps/core.xml") else { return };
    if core.take(1 << 20).read_to_string(&mut xml).is_err() {
        return;
    }
    let mut reader = Reader::from_str(&xml);
    let mut key = None;
    while let Ok(event) = reader.read_event() {
        match event {
            Event::Start(tag) => {
                key = match tag.local_name().as_ref() {
                    "title" => Some("doc_title"),
                    "subject" => Some("doc_subject"),
                    "creator" => Some("doc_author"),
                    "lastModifiedBy" => Some("doc_editor"),
                    "created" => Some("doc_created"),
                    "modified" => Some("doc_modified"),
                    _ => None,
                }
            }
            Event::Text(text) => {
                if let Some(key) = key {
                    values.entry(key).or_default().push_str(text.as_ref());
                }
            }
            // `&amp;` 这样的写法单独成一段。
            Event::GeneralRef(name) => {
                if let Some(key) = key
                    && let Ok(text) = quick_xml::escape::unescape(&format!("&{};", name.as_ref()))
                {
                    values.entry(key).or_default().push_str(&text);
                }
            }
            Event::End(_) => key = None,
            Event::Eof => break,
            _ => {}
        }
    }
    // 文档里的时间是世界时，换成本地的写法。
    for key in ["doc_created", "doc_modified"] {
        if let Some(value) = values.get_mut(key)
            && let Ok(time) = chrono::DateTime::parse_from_rfc3339(value)
        {
            *value = time.with_timezone(&chrono::Local).format("%Y/%m/%d %H:%M:%S").to_string();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    fn sample(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("nmerge-properties-{}-{name}", std::process::id()));
        fs::write(&path, bytes).unwrap();
        path
    }

    fn of(path: &Path) -> Values {
        let mut all: Vec<_> = PROPERTIES.iter().map(|p| p.key).collect();
        all.push(VERSION);
        read(path, &all)
    }

    #[test]
    fn hashes_are_the_published_ones() {
        let values = of(&sample("abc", b"abc"));
        assert_eq!(values["md5"], "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(values["sha1"], "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(values["sha256"], "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(values.len(), 3);
    }

    #[test]
    fn a_program_tells_its_version() {
        let mut block = vec![0; 6];
        block.extend(wide("VS_VERSION_INFO"));
        block.resize(block.len().next_multiple_of(4), 0);
        for n in [0xFEEF_04BD_u32, 0x10000, 1 << 16 | 2, 3 << 16 | 4, 5 << 16 | 6, 7 << 16 | 8] {
            block.extend(n.to_le_bytes());
        }
        block.extend([0; 6]);
        block.extend(wide("ProductName"));
        block.resize(block.len().next_multiple_of(4), 0);
        block.extend(wide("例子"));
        let length = block.len() as u16;
        block[..2].copy_from_slice(&length.to_le_bytes());
        let mut bytes = b"MZ".to_vec();
        bytes.extend([1; 30]);
        bytes.extend(block);
        let values = of(&sample("app.exe", &bytes));
        assert_eq!((values[VERSION].as_str(), values["product_version"].as_str()), ("1.2.3.4", "5.6.7.8"));
        assert_eq!(values["product_name"], "例子");
        assert!(!values.contains_key("company"));
    }

    #[test]
    fn a_document_tells_its_author() {
        let path = sample("a.docx", b"");
        let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
        zip.start_file("docProps/core.xml", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all("<c:p xmlns:c='c' xmlns:d='d'><d:title>甲 &amp; 乙</d:title><d:creator>某人</d:creator></c:p>".as_bytes()).unwrap();
        zip.finish().unwrap();
        let values = of(&path);
        assert_eq!((values["doc_title"].as_str(), values["doc_author"].as_str()), ("甲 & 乙", "某人"));
    }

    #[test]
    fn sound_tells_its_length() {
        // 一秒的单声道 WAV，每秒 8000 个采样，每个一字节。
        let mut wav = b"RIFF".to_vec();
        wav.extend((36_u32 + 8000).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16_u32.to_le_bytes());
        wav.extend([1, 0, 1, 0]);
        wav.extend(8000_u32.to_le_bytes());
        wav.extend(8000_u32.to_le_bytes());
        wav.extend([1, 0, 8, 0]);
        wav.extend(b"data");
        wav.extend(8000_u32.to_le_bytes());
        wav.resize(wav.len() + 8000, 128);
        let values = of(&sample("a.wav", &wav));
        assert_eq!((values["audio_length"].as_str(), values["audio_rate"].as_str()), ("0:00:01", "8000 Hz"));
        assert_eq!(values["audio_channels"], "1");
    }
}
