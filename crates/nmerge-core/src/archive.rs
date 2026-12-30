//! 压缩包：解开成文件夹来比较，把文件打成压缩包。

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};
use crate::lang::tr;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Zip,
    Tar,
    TarGz,
    SevenZip,
}

fn format_of(path: &Path) -> Option<Format> {
    let name = path.file_name()?.to_string_lossy().to_lowercase();
    let ends = |all: &[&str]| all.iter().any(|e| name.ends_with(e));
    if ends(&[".tar.gz", ".tgz"]) {
        Some(Format::TarGz)
    } else if ends(&[".tar"]) {
        Some(Format::Tar)
    } else if ends(&[".7z"]) {
        Some(Format::SevenZip)
    } else {
        ends(&[".zip", ".jar", ".war", ".ear", ".xpi", ".apk", ".nupkg", ".epub"]).then_some(Format::Zip)
    }
}

/// 按名字看是不是认识的压缩包。
pub fn is_archive(path: &Path) -> bool {
    format_of(path).is_some()
}

/// 解到 `folder`。包里想写到外面去的路径不理会。
pub fn unpack(archive: &Path, folder: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let file = fs::File::open(archive)?;
    match format_of(archive).ok_or_else(unknown)? {
        Format::Zip => unzip(file, folder),
        Format::Tar => tar::Archive::new(io::BufReader::new(file)).unpack(folder),
        Format::TarGz => tar::Archive::new(flate2::read::GzDecoder::new(io::BufReader::new(file))).unpack(folder),
        Format::SevenZip => un7z(archive, folder),
    }
}

fn unknown() -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, tr("不认识这种压缩包"))
}

fn unzip(file: fs::File, folder: &Path) -> io::Result<()> {
    let mut zip = ZipArchive::new(io::BufReader::new(file))?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let Some(name) = entry.enclosed_name() else { continue };
        let to = folder.join(name);
        // 链接照样解会指到外面去，跳过。
        if entry.is_symlink() {
            continue;
        }
        let modified = entry.last_modified().and_then(local);
        write(&to, entry.is_dir(), &mut entry, modified)?;
    }
    Ok(())
}

fn un7z(archive: &Path, folder: &Path) -> io::Result<()> {
    let mut reader = sevenz_rust2::ArchiveReader::open(archive, sevenz_rust2::Password::empty()).map_err(io::Error::other)?;
    let each = |entry: &sevenz_rust2::ArchiveEntry, content: &mut dyn io::Read| {
        let name = Path::new(entry.name());
        let inside = name.components().all(|c| matches!(c, std::path::Component::Normal(_)));
        if inside {
            let modified = entry.has_last_modified_date.then(|| entry.last_modified_date().into());
            write(&folder.join(name), entry.is_directory(), content, modified)?;
        } else {
            // 每个文件的数据连在一起，不要的也得读过去。
            io::copy(content, &mut io::sink())?;
        }
        Ok(true)
    };
    reader.for_each_entries(each).map_err(io::Error::other)
}

fn write(to: &Path, is_folder: bool, content: &mut dyn io::Read, modified: Option<std::time::SystemTime>) -> io::Result<()> {
    if is_folder {
        return fs::create_dir_all(to);
    }
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = fs::File::create(to)?;
    io::copy(content, &mut file)?;
    if let Some(time) = modified {
        let _ = file.set_modified(time);
    }
    Ok(())
}

/// 压缩包里记的是当地时间。
fn local(time: zip::DateTime) -> Option<std::time::SystemTime> {
    let day = chrono::NaiveDate::from_ymd_opt(time.year().into(), time.month().into(), time.day().into())?;
    let time = day.and_hms_opt(time.hour().into(), time.minute().into(), time.second().into())?;
    Some(time.and_local_timezone(chrono::Local).earliest()?.into())
}

/// 把文件和文件夹打成压缩包，每项是包里的名字（`/` 分隔）和来源。按扩展名选格式。
pub fn pack(archive: &Path, items: &[(String, PathBuf)]) -> io::Result<()> {
    let format = format_of(archive).filter(|f| *f != Format::SevenZip).ok_or_else(unknown)?;
    // 先写在旁边，成了再换上，中途失败不会毁掉原来的。
    let mut beside = archive.as_os_str().to_owned();
    beside.push(".part");
    let beside = PathBuf::from(beside);
    let write = || -> io::Result<()> {
        let file = io::BufWriter::new(fs::File::create(&beside)?);
        match format {
            Format::Zip => zip(file, items),
            Format::Tar => tar_up(file, items).and_then(|w| w.into_inner().map(drop).map_err(|e| e.into_error())),
            _ => {
                let packed = tar_up(flate2::write::GzEncoder::new(file, flate2::Compression::default()), items)?;
                packed.finish()?.into_inner().map(drop).map_err(|e| e.into_error())
            }
        }
    };
    let done = write().and_then(|()| fs::rename(&beside, archive));
    if done.is_err() {
        let _ = fs::remove_file(&beside);
    }
    done
}

fn tar_up<W: io::Write>(to: W, items: &[(String, PathBuf)]) -> io::Result<W> {
    let mut tar = tar::Builder::new(to);
    for (name, path) in items {
        if path.is_dir() { tar.append_dir_all(name, path)? } else { tar.append_path_with_name(path, name)? }
    }
    tar.into_inner()
}

fn zip(to: io::BufWriter<fs::File>, items: &[(String, PathBuf)]) -> io::Result<()> {
    let mut zip = ZipWriter::new(to);
    let mut left: Vec<(String, PathBuf)> = items.iter().rev().cloned().collect();
    while let Some((name, path)) = left.pop() {
        let meta = fs::metadata(&path)?;
        let mut options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated).large_file(meta.len() >= u64::from(u32::MAX));
        if let Some(time) = meta.modified().ok().and_then(stamp) {
            options = options.last_modified_time(time);
        }
        if meta.is_dir() {
            zip.add_directory(&name, options)?;
            let mut inside: Vec<_> = fs::read_dir(&path)?.collect::<io::Result<_>>()?;
            inside.sort_by_key(|e| std::cmp::Reverse(e.file_name()));
            for entry in inside {
                // 不跟着文件夹的链接走，免得绕圈。
                if entry.file_type()?.is_symlink() && entry.path().is_dir() {
                    continue;
                }
                left.push((format!("{name}/{}", entry.file_name().to_string_lossy()), entry.path()));
            }
        } else {
            zip.start_file(&name, options)?;
            io::copy(&mut fs::File::open(&path)?, &mut zip)?;
        }
    }
    zip.finish()?.into_inner().map(drop).map_err(|e| e.into_error())
}

fn stamp(time: std::time::SystemTime) -> Option<zip::DateTime> {
    use chrono::{Datelike, Timelike};
    let t = chrono::DateTime::<chrono::Local>::from(time);
    let small = |n: u32| u8::try_from(n).ok();
    let year = u16::try_from(t.year()).ok()?;
    zip::DateTime::from_date_and_time(year, small(t.month())?, small(t.day())?, small(t.hour())?, small(t.minute())?, small(t.second())?).ok()
}
