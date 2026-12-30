//! 认出图里的文字。用各系统自带的本事：Windows 的 `Windows.Media.Ocr`，macOS 的 Vision，Linux 上要装 Tesseract。

use nmerge_core::Picture;

use super::settings::OcrResult;

/// 左、上、右、下，单位是像素。
type Place = [u32; 4];

#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub place: Place,
}

/// 一行里从左到右的词。
pub type Line = Vec<Word>;

/// 认出 `picture` 里的字。要等上一会儿，不要在界面线程里调用。
pub fn read(picture: &Picture) -> Result<Vec<Line>, String> {
    if picture.is_empty() {
        return Ok(Vec::new());
    }
    system::read(&picture.covering([255; 3]))
}

/// 写成拿去比较的文字。
pub fn describe(lines: &[Line], result: OcrResult) -> String {
    let item = |text: &str, [l, t, r, b]: Place| {
        let text = text.replace('\\', "\\\\").replace('"', "\\\"");
        format!("- text: \"{text}\"\n  rect: [{l}, {t}, {r}, {b}]\n")
    };
    let one = |line: &Line| match result {
        OcrResult::Text => joined(line) + "\n",
        OcrResult::Lines => item(&joined(line), around(line)),
        OcrResult::Words => line.iter().map(|w| item(&w.text, w.place)).collect(),
    };
    lines.iter().filter(|l| !l.is_empty()).map(one).collect()
}

/// 词之间加空格，汉字之间不加。
fn joined(line: &Line) -> String {
    let mut text = String::new();
    for word in line {
        let tight = text.chars().last().is_none_or(wide) || word.text.chars().next().is_none_or(wide);
        if !tight {
            text.push(' ');
        }
        text.push_str(&word.text);
    }
    text
}

/// 汉字、假名和全角标点。
fn wide(c: char) -> bool {
    matches!(c, '\u{2e80}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ff60}' | '\u{20000}'..='\u{3ffff}')
}

fn around(line: &Line) -> Place {
    line.iter().map(|w| w.place).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]).unwrap_or_default()
}

#[cfg(windows)]
mod system {
    use nmerge_core::{Picture, lang::tr};
    use windows::{
        Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
        Media::Ocr::OcrEngine,
        Storage::Streams::DataWriter,
    };

    use super::{Line, Word};

    pub fn read(picture: &Picture) -> Result<Vec<Line>, String> {
        let engine = OcrEngine::TryCreateFromUserProfileLanguages()
            .map_err(|_| tr("Windows 里没有装能认字的语言包。请到“设置 → 时间和语言 → 语言和区域”给用的语言加上“光学字符识别”。"))?;
        recognize(&engine, picture).map_err(|e| e.message())
    }

    fn recognize(engine: &OcrEngine, picture: &Picture) -> windows::core::Result<Vec<Line>> {
        // 太大的图它不收，先缩小，认完再把位置换算回去。
        let most = OcrEngine::MaxImageDimension()?.max(1);
        let times = picture.width.max(picture.height).div_ceil(most).max(1);
        let small = picture.reduced(times);
        let writer = DataWriter::new()?;
        writer.WriteBytes(&small.pixels.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], 255]).collect::<Vec<u8>>())?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
            &writer.DetachBuffer()?,
            BitmapPixelFormat::Bgra8,
            small.width as i32,
            small.height as i32,
        )?;
        let mut lines = Vec::new();
        for line in engine.RecognizeAsync(&bitmap)?.join()?.Lines()? {
            let mut words = Line::new();
            for word in line.Words()? {
                let r = word.BoundingRect()?;
                let place = [r.X, r.Y, r.X + r.Width, r.Y + r.Height].map(|v| v.round() as u32 * times);
                words.push(Word { text: word.Text()?.to_string_lossy(), place });
            }
            lines.push(words);
        }
        Ok(lines)
    }
}

#[cfg(target_os = "macos")]
mod system {
    use std::process::Command;

    use nmerge_core::Picture;

    use super::{Line, Word};

    /// Vision 只说一行在哪里，词的位置要再问一次。它的坐标从左下角算起，占全图的几分之几。
    const SCRIPT: &str = r"ObjC.import('Vision');
        function run([path]) {
            const handler = $.VNImageRequestHandler.alloc.initWithURLOptions($.NSURL.fileURLWithPath(path), $.NSDictionary.dictionary);
            const request = $.VNRecognizeTextRequest.alloc.init;
            request.recognitionLanguages = $(['zh-Hans', 'en-US']);
            if (!handler.performRequestsError($([request]), $())) throw new Error('Vision 没有认成');
            const found = request.results, lines = [];
            for (let i = 0; i < found.count; i++) {
                const best = found.objectAtIndex(i).topCandidates(1).objectAtIndex(0);
                const text = best.string.js, words = [];
                for (const word of text.matchAll(/\S+/g)) {
                    const box = best.boundingBoxForRangeError($.NSMakeRange(word.index, word[0].length), $()).boundingBox;
                    words.push([word[0], box.origin.x, 1 - box.origin.y - box.size.height, box.origin.x + box.size.width, 1 - box.origin.y]);
                }
                lines.push(words);
            }
            return JSON.stringify(lines);
        }";

    pub fn read(picture: &Picture) -> Result<Vec<Line>, String> {
        let file = super::kept(picture)?;
        let output = Command::new("osascript").args(["-l", "JavaScript", "-e", SCRIPT]).arg(&file).output();
        let _ = std::fs::remove_file(&file);
        let output = output.map_err(|e| e.to_string())?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
        }
        let lines: Vec<Vec<(String, f32, f32, f32, f32)>> = serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
        let (w, h) = (picture.width as f32, picture.height as f32);
        let word = |(text, l, t, r, b): (String, f32, f32, f32, f32)| Word { text, place: [l * w, t * h, r * w, b * h].map(|v| v.round() as u32) };
        Ok(lines.into_iter().map(|l| l.into_iter().map(word).collect()).collect())
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod system {
    use std::process::Command;

    use nmerge_core::{Picture, lang::tr};

    use super::Line;

    pub fn read(picture: &Picture) -> Result<Vec<Line>, String> {
        let missing = |_| tr("认字要用 Tesseract，没有找到。请先安装 tesseract-ocr，认中文再装 tesseract-ocr-chi-sim。").to_owned();
        let known = Command::new("tesseract").arg("--list-langs").output().map_err(missing)?;
        let known = String::from_utf8_lossy(&known.stdout).into_owned();
        let wanted: Vec<&str> = ["chi_sim", "eng"].into_iter().filter(|l| known.lines().any(|k| k.trim() == *l)).collect();
        let file = super::kept(picture)?;
        let mut run = Command::new("tesseract");
        run.arg(&file).arg("stdout");
        if !wanted.is_empty() {
            run.args(["-l", &wanted.join("+")]);
        }
        let output = run.arg("tsv").output();
        let _ = std::fs::remove_file(&file);
        let output = output.map_err(missing)?;
        if output.status.success() {
            Ok(super::from_table(&String::from_utf8_lossy(&output.stdout)))
        } else {
            Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
        }
    }
}

/// 存成临时的 PNG，交给别的程序看。
#[cfg(not(windows))]
fn kept(picture: &Picture) -> Result<std::path::PathBuf, String> {
    let folder = crate::app::scratch();
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let file = folder.join("ocr.png");
    std::fs::write(&file, picture.png().ok_or(nmerge_core::lang::tr("图像太大"))?).map_err(|e| e.to_string())?;
    Ok(file)
}

/// Tesseract 的表格：第 2 到 5 列是页、块、段、行的编号，第 7 到 10 列是左、上、宽、高，最后是文字。
#[cfg(any(test, not(any(windows, target_os = "macos"))))]
fn from_table(table: &str) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    let mut last = Vec::new();
    for row in table.lines().skip(1) {
        let cells: Vec<&str> = row.split('\t').collect();
        let [level, .., text] = &*cells else { continue };
        if cells.len() < 12 || *level != "5" || text.trim().is_empty() {
            continue;
        }
        let number = |n: usize| cells[n].parse::<u32>().unwrap_or(0);
        let word = Word { text: (*text).to_owned(), place: [number(6), number(7), number(6) + number(8), number(7) + number(9)] };
        let place: Vec<u32> = (1..5).map(number).collect();
        match lines.last_mut() {
            Some(line) if place == last => line.push(word),
            _ => lines.push(vec![word]),
        }
        last = place;
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n\
        4\t1\t1\t1\t1\t0\t5\t6\t90\t12\t-1\t\n\
        5\t1\t1\t1\t1\t1\t5\t6\t40\t12\t96\tHello\n\
        5\t1\t1\t1\t1\t2\t50\t7\t45\t10\t96\t\"2026\"\n\
        5\t1\t1\t1\t2\t1\t5\t30\t10\t12\t90\t比\n\
        5\t1\t1\t1\t2\t2\t16\t30\t10\t12\t90\t较\n";

    #[test]
    fn words_are_put_back_into_lines() {
        let lines = from_table(TABLE);
        assert_eq!(describe(&lines, OcrResult::Text), "Hello \"2026\"\n比较\n");
        assert_eq!(
            describe(&lines, OcrResult::Lines),
            "- text: \"Hello \\\"2026\\\"\"\n  rect: [5, 6, 95, 18]\n- text: \"比较\"\n  rect: [5, 30, 26, 42]\n"
        );
        assert_eq!(describe(&lines, OcrResult::Words).matches("rect").count(), 4);
    }
}
