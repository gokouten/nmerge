//! 读写文本文件：识别编码、BOM 和换行符，保存时原样还原。

use std::{
    fmt, fs, io,
    io::Write as _,
    path::{Path, PathBuf},
    sync::{LazyLock, PoisonError, RwLock},
    time::SystemTime,
};

use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE};
use imara_diff::{Algorithm, Diff, InternedInput};
use regex::Regex;
use crate::lang::{fill, tr};

/// 一行末尾的换行符。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Eol {
    #[default]
    Lf,
    CrLf,
    Cr,
}

impl Eol {
    pub fn as_str(self) -> &'static str {
        match self {
            Eol::Lf => "\n",
            Eol::CrLf => "\r\n",
            Eol::Cr => "\r",
        }
    }

    /// 本机习惯的换行符。
    pub fn native() -> Eol {
        if cfg!(windows) { Eol::CrLf } else { Eol::Lf }
    }
}

/// 一段文本各个换行是哪种。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Eols {
    All(Eol),
    /// 按行排列。
    Each(Vec<Eol>),
}

impl Eols {
    /// 第 `line` 行末尾的换行符。最后一行没有换行，算作与上一行相同。
    pub fn of_line(&self, line: usize) -> Eol {
        match self {
            Eols::All(eol) => *eol,
            Eols::Each(all) => all.get(line).or(all.last()).copied().unwrap_or_default(),
        }
    }
}

/// 可选的编码：`encoding_rs` 的名字和说明。
pub const ENCODINGS: &[(&str, &str)] = &[
    ("UTF-8", "Unicode (UTF-8)"),
    ("UTF-16LE", "Unicode (UTF-16 小端)"),
    ("UTF-16BE", "Unicode (UTF-16 大端)"),
    ("GBK", "简体中文 (GBK / GB2312)"),
    ("gb18030", "简体中文 (GB18030)"),
    ("Big5", "繁体中文 (Big5)"),
    ("Shift_JIS", "日文 (Shift_JIS)"),
    ("EUC-JP", "日文 (EUC-JP)"),
    ("EUC-KR", "韩文 (EUC-KR)"),
    ("windows-1252", "西欧 (Windows-1252)"),
    ("windows-1250", "中欧 (Windows-1250)"),
    ("windows-1251", "西里尔文 (Windows-1251)"),
    ("KOI8-R", "西里尔文 (KOI8-R)"),
    ("windows-1253", "希腊文 (Windows-1253)"),
    ("windows-1254", "土耳其文 (Windows-1254)"),
    ("windows-1255", "希伯来文 (Windows-1255)"),
    ("windows-1256", "阿拉伯文 (Windows-1256)"),
    ("windows-1258", "越南文 (Windows-1258)"),
    ("windows-874", "泰文 (Windows-874)"),
];

/// 文件在磁盘上的状态，用来发现别的程序改过它。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    modified: Option<SystemTime>,
    len: u64,
}

impl Stamp {
    pub fn of(path: &Path) -> io::Result<Stamp> {
        let meta = fs::metadata(path)?;
        Ok(Stamp { modified: meta.modified().ok(), len: meta.len() })
    }
}

/// 读入的文本文件。`text` 的换行一律是 `\n`。
#[derive(Debug, Clone)]
pub struct TextFile {
    pub text: String,
    encoding: &'static Encoding,
    bom: bool,
    /// 有字节无法按该编码解码；这种文件不能保存，否则会毁掉原内容。
    lossy: bool,
    /// 新行用的换行符：文件中最多的那种。
    eol: Eol,
    /// 每个换行原来是哪种；全文一致时为空。
    mixed: Vec<Eol>,
    /// `mixed` 对应的文本，与 `text` 不同时才有。
    mixed_text: Option<String>,
    /// 改过换行符或编码，还没保存。
    converted: bool,
}

/// 不是 UTF-8、开头也没有标记的文件按哪种编码读。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unknown {
    /// 都看不出来时用的编码。
    pub assume: String,
    /// 先看 XML、网页和资源文件里自己写的编码。
    pub declared: bool,
    /// 再按内容猜；里面是偏向哪个地区的文字，用它的域名，空的不偏向。
    pub guess: Option<&'static str>,
}

static UNKNOWN: RwLock<Unknown> = RwLock::new(Unknown { assume: String::new(), declared: true, guess: Some("") });

impl Unknown {
    fn encoding_of(&self, bytes: &[u8]) -> &'static Encoding {
        if self.declared && let Some(encoding) = declared(bytes) {
            return encoding;
        }
        if let Some(region) = self.guess {
            let mut detector = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Deny);
            detector.feed(bytes, true);
            let region = Some(region.as_bytes()).filter(|r| !r.is_empty());
            return detector.guess(region, chardetng::Utf8Detection::Allow);
        }
        Encoding::for_label(self.assume.as_bytes()).unwrap_or(encoding_rs::WINDOWS_1252)
    }
}

/// 文件开头自己写的编码：`encoding="gbk"`、`charset=gbk`、`#pragma code_page(936)`。
fn declared(bytes: &[u8]) -> Option<&'static Encoding> {
    static WRITTEN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)<\?xml[^>]*\sencoding\s*=\s*["']([\w-]+)|<meta[^>]*\scharset\s*=\s*["']?([\w-]+)|<meta[^>]*content\s*=[^>]*charset=([\w-]+)|#pragma\s+code_page\(\s*(\d+)"#).unwrap()
    });
    // 编码的写法都是单字节的字符，别的字节不影响找它。
    let start: String = bytes.iter().take(4096).map(|b| if b.is_ascii() { char::from(*b) } else { '?' }).collect();
    let found = WRITTEN.captures(&start)?;
    let name = found.iter().skip(1).flatten().next()?.as_str();
    let name = match name {
        "936" => "gbk",
        "950" => "big5",
        "932" => "shift_jis",
        "949" => "euc-kr",
        "65001" => "utf-8",
        n if n.len() == 4 && n.starts_with("125") => &format!("windows-{n}"),
        other => other,
    };
    // 网页写着 UTF-16 却读得到这些字，那就不是。
    Encoding::for_label(name.as_bytes()).filter(|e| e.is_ascii_compatible())
}

#[derive(Debug)]
pub enum LoadError {
    Io(io::Error),
    /// 含有 NUL 字节，不是文本。
    Binary,
}

#[derive(Debug)]
pub enum SaveError {
    Io(io::Error),
    /// 文本里有该编码表示不了的字符。
    Unencodable(&'static str),
    /// 读入时就有无法识别的字节。
    Lossy,
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Io(e) => e.fmt(f),
            LoadError::Binary => f.write_str(tr("这是二进制文件，不能当文本打开")),
        }
    }
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SaveError::Io(e) => e.fmt(f),
            SaveError::Unencodable(name) => f.write_str(&fill!("文本中有 {name} 编码无法表示的字符，未保存", name)),
            SaveError::Lossy => f.write_str(tr("文件中有无法识别的字节，保存会损坏原内容，未保存")),
        }
    }
}

impl std::error::Error for LoadError {}
impl std::error::Error for SaveError {}

impl Default for TextFile {
    fn default() -> Self {
        TextFile {
            text: String::new(),
            encoding: UTF_8,
            bom: false,
            lossy: false,
            eol: Eol::native(),
            mixed: Vec::new(),
            mixed_text: None,
            converted: false,
        }
    }
}

impl TextFile {
    pub fn load(path: &Path) -> Result<(TextFile, Stamp), LoadError> {
        TextFile::load_as(path, None)
    }

    /// 读文件；`name` 指定编码时不再自动识别。
    pub fn load_as(path: &Path, name: Option<&str>) -> Result<(TextFile, Stamp), LoadError> {
        let stamp = Stamp::of(path).map_err(LoadError::Io)?;
        let bytes = fs::read(path).map_err(LoadError::Io)?;
        Ok((TextFile::decode_as(&bytes, name)?, stamp))
    }

    /// 以后读到不是 UTF-8、开头也没有标记的文件时怎么办。整个程序共用。
    pub fn read_unknown_as(unknown: Unknown) {
        *UNKNOWN.write().unwrap_or_else(PoisonError::into_inner) = unknown;
    }

    pub fn decode(bytes: &[u8]) -> Result<TextFile, LoadError> {
        TextFile::decode_as(bytes, None)
    }

    /// 解码；`name` 指定编码时不再自动识别。
    pub fn decode_as(bytes: &[u8], name: Option<&str>) -> Result<TextFile, LoadError> {
        let chosen = name.and_then(|n| Encoding::for_label(n.as_bytes()));
        let (encoding, bom) = match Encoding::for_bom(bytes) {
            Some((encoding, len)) if chosen.is_none_or(|c| c == encoding) => (encoding, len),
            _ if chosen.is_some() => (chosen.unwrap_or(UTF_8), 0),
            None if bytes.contains(&0) => return Err(LoadError::Binary),
            None if std::str::from_utf8(bytes).is_ok() => (UTF_8, 0),
            _ => (UNKNOWN.read().unwrap_or_else(PoisonError::into_inner).encoding_of(bytes), 0),
        };
        let (decoded, lossy) = encoding.decode_without_bom_handling(&bytes[bom..]);
        let (text, eols) = split_eols(&decoded);
        let count = |eol| eols.iter().filter(|e| **e == eol).count();
        let eol = [Eol::CrLf, Eol::Lf, Eol::Cr]
            .into_iter()
            .max_by_key(|e| count(*e))
            .filter(|e| count(*e) > 0)
            .unwrap_or(Eol::native());
        let uniform = eols.iter().all(|e| *e == eol);
        Ok(TextFile {
            text,
            encoding,
            bom: bom > 0,
            lossy,
            eol,
            mixed: if uniform { Vec::new() } else { eols },
            mixed_text: None,
            converted: false,
        })
    }

    /// 用本文件的编码和换行符写出 `text`（换行为 `\n`）。没改过的行保留原来的换行符。
    pub fn encode(&self, text: &str) -> Result<Vec<u8>, SaveError> {
        if self.lossy {
            return Err(SaveError::Lossy);
        }
        let text = self.restore_eols(text);
        let mut out = Vec::with_capacity(text.len() + 3);
        // encoding_rs 只解码 UTF-16，不编码。
        if self.encoding == UTF_16LE || self.encoding == UTF_16BE {
            let little = self.encoding == UTF_16LE;
            let units = self.bom.then_some(0xFEFF).into_iter().chain(text.encode_utf16());
            out.extend(units.flat_map(|u: u16| if little { u.to_le_bytes() } else { u.to_be_bytes() }));
            return Ok(out);
        }
        if self.bom {
            out.extend(b"\xEF\xBB\xBF");
        }
        let (bytes, _, failed) = self.encoding.encode(&text);
        if failed {
            return Err(SaveError::Unencodable(self.encoding.name()));
        }
        out.extend_from_slice(&bytes);
        Ok(out)
    }

    /// 保存到 `path`：先写同目录的临时文件再替换，中途出错不会损坏原文件。
    pub fn save(&self, path: &Path, text: &str) -> Result<Stamp, SaveError> {
        let bytes = self.encode(text)?;
        write_atomically(path, &bytes).map_err(SaveError::Io)?;
        Stamp::of(path).map_err(SaveError::Io)
    }

    /// 以后保存时全部用 `eol`。
    pub fn set_eol(&mut self, eol: Eol) {
        self.converted |= self.eol != eol || self.is_mixed_eol();
        self.eol = eol;
        self.mixed = Vec::new();
        self.mixed_text = None;
    }

    /// 以后保存时用这个编码。
    pub fn set_encoding(&mut self, name: &str, bom: bool) {
        let Some(encoding) = Encoding::for_label(name.as_bytes()) else { return };
        let bom = bom && (encoding == UTF_8 || encoding == UTF_16LE || encoding == UTF_16BE);
        self.converted |= self.encoding != encoding || self.bom != bom;
        (self.encoding, self.bom) = (encoding, bom);
    }

    /// `text` 各个换行是哪种。
    pub fn eols(&self, text: &str) -> Eols {
        if self.mixed.is_empty() { Eols::All(self.eol) } else { Eols::Each(self.carried_eols(text)) }
    }

    /// 从另一个文件复制来的行沿用那边的换行符。`copied` 是 `text` 中的（起始行，各行的换行符）。
    pub fn adopt_eols(&mut self, text: &str, copied: &[(u32, Vec<Eol>)]) {
        let old = self.carried_eols(text);
        let mut all = old.clone();
        for (start, eols) in copied {
            for (slot, eol) in all.iter_mut().skip(*start as usize).zip(eols) {
                *slot = *eol;
            }
        }
        if all == old {
            return;
        }
        self.converted = true;
        match all.first() {
            Some(first) if all.iter().all(|e| e == first) => {
                self.eol = *first;
                self.mixed = Vec::new();
                self.mixed_text = None;
            }
            _ => {
                self.mixed = all;
                self.mixed_text = Some(text.to_owned());
            }
        }
    }

    /// 改过换行符或编码而没保存。
    pub fn is_converted(&self) -> bool {
        self.converted
    }

    /// 保存成功后调用：`text` 成为新的原文，混合换行符随之更新。
    pub fn saved(&mut self, text: &str) {
        if !self.mixed.is_empty() {
            self.mixed = self.carried_eols(text);
        }
        self.mixed_text = None;
        self.text = text.to_owned();
        self.converted = false;
    }

    pub fn eol(&self) -> Eol {
        self.eol
    }

    pub fn is_mixed_eol(&self) -> bool {
        !self.mixed.is_empty()
    }

    pub fn has_bom(&self) -> bool {
        self.bom
    }

    /// 编码在 [`ENCODINGS`] 里的名字。
    pub fn encoding(&self) -> &'static str {
        self.encoding.name()
    }

    pub fn is_lossy(&self) -> bool {
        self.lossy
    }

    /// 编码名，如 `UTF-8`、`UTF-8 (BOM)`、`GB18030`。
    pub fn encoding_name(&self) -> String {
        // encoding_rs 把 GB2312/GBK 都归为 GBK。
        let name = self.encoding.name();
        if self.bom { format!("{name} (BOM)") } else { name.to_owned() }
    }

    fn restore_eols(&self, text: &str) -> String {
        if self.mixed.is_empty() {
            return match self.eol {
                Eol::Lf => text.to_owned(),
                eol => text.replace('\n', eol.as_str()),
            };
        }
        let eols = self.carried_eols(text);
        let mut out = String::with_capacity(text.len() + eols.len());
        for (i, line) in text.split('\n').enumerate() {
            if i > 0 {
                out.push_str(eols[i - 1].as_str());
            }
            out.push_str(line);
        }
        out
    }

    /// `text` 每个换行该用哪种：与原文相同的行沿用原来的，新行用主要的那种。
    fn carried_eols(&self, text: &str) -> Vec<Eol> {
        if self.mixed.is_empty() {
            return vec![self.eol; text.matches('\n').count()];
        }
        let base = self.mixed_text.as_ref().unwrap_or(&self.text);
        if base == text {
            return self.mixed.clone();
        }
        let mut input = InternedInput::<&str>::default();
        input.update_before(base.split('\n'));
        input.update_after(text.split('\n'));
        let breaks = input.after.len() - 1;
        let mut out = vec![self.eol; breaks];
        let diff = Diff::compute(Algorithm::Histogram, &input);
        let (mut old, mut new) = (0, 0);
        let mut keep = |old: usize, new: usize, len: usize| {
            for i in 0..len {
                if let (Some(slot), Some(eol)) = (out.get_mut(new + i), self.mixed.get(old + i)) {
                    *slot = *eol;
                }
            }
        };
        for h in diff.hunks() {
            keep(old, new, h.before.start as usize - old);
            (old, new) = (h.before.end as usize, h.after.end as usize);
        }
        keep(old, new, input.before.len() - old);
        out
    }
}

/// 统一换行为 `\n`，并记下每个换行原来的样子。
fn split_eols(text: &str) -> (String, Vec<Eol>) {
    let mut out = String::with_capacity(text.len());
    let mut eols = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find(['\r', '\n']) {
        out.push_str(&rest[..at]);
        out.push('\n');
        let eol = match &rest[at..] {
            r if r.starts_with("\r\n") => Eol::CrLf,
            r if r.starts_with('\r') => Eol::Cr,
            _ => Eol::Lf,
        };
        rest = &rest[at + eol.as_str().len()..];
        eols.push(eol);
    }
    out.push_str(rest);
    (out, eols)
}

fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    // 符号链接要写到它指向的文件，而不是把链接换成普通文件。
    let target = match fs::canonicalize(path) {
        Ok(real) => real,
        Err(e) if e.kind() == io::ErrorKind::NotFound => path.to_owned(),
        Err(e) => return Err(e),
    };
    let existing = fs::metadata(&target).ok();
    if existing.as_ref().is_some_and(|m| m.permissions().readonly()) {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, tr("文件是只读的")));
    }
    let temp = temp_beside(&target);
    let written = (|| {
        let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        if let Some(meta) = &existing {
            fs::set_permissions(&temp, meta.permissions())?;
        }
        fs::rename(&temp, &target)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }
    written
}

fn temp_beside(target: &Path) -> PathBuf {
    let mut name = std::ffi::OsString::from(".");
    name.push(target.file_name().unwrap_or_default());
    name.push(format!(".nmerge-{}", std::process::id()));
    target.with_file_name(name)
}
