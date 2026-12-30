//! 本机的网页文件由程序自己交给网页组件：界面库不让它直接打开 `file:` 地址。
//!
//! 只在本机的回环地址上听，网址里带一串猜不到的字，只给网页附近的文件，只能读。

use std::{
    collections::hash_map::RandomState,
    hash::{BuildHasher, Hasher},
    io::{BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
    time::Duration,
};
use nmerge_core::lang::tr;

struct Server {
    port: u16,
    roots: Mutex<Vec<Root>>,
}

/// 可以给网页看的一个文件夹。
#[derive(Clone)]
struct Root {
    /// 网址以这串字开头。
    token: String,
    /// 规范过的路径，和用户给的写法。中间有链接、短文件名时两者不同，给人看的用后一种。
    real: PathBuf,
    given: PathBuf,
}

/// 头一次用到时才开始听；听不了就是空的。
static SERVER: LazyLock<Option<Server>> = LazyLock::new(|| {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).inspect_err(|e| log::warn!("本机的网页打不开：{e}")).ok()?;
    let port = listener.local_addr().ok()?.port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || drop(answer(stream)));
        }
    });
    Some(Server { port, roots: Mutex::default() })
});

/// 网页可以用旁边文件夹里的样式和图，所以往上放宽两层，但不到用户的文件夹那么大。
fn root(path: &Path) -> Option<PathBuf> {
    let home = std::env::home_dir().and_then(|h| h.canonicalize().ok());
    let wide = |folder: &Path| folder.parent().is_none() || home.as_ref().is_some_and(|h| h.starts_with(folder));
    let mut root = path.parent()?;
    for _ in 0..2 {
        match root.parent().filter(|p| !wide(p)) {
            Some(above) => root = above,
            None => break,
        }
    }
    Some(root.to_owned())
}

/// 猜不到的一串字：标准库给每个散列表的种子是系统的随机数。
fn secret() -> String {
    (0..2).map(|_| format!("{:016x}", RandomState::new().build_hasher().finish())).collect()
}

/// 本机文件 `path` 的网址。
pub fn url_of(path: &Path) -> Option<String> {
    let (given, path) = (std::path::absolute(path).ok()?, path.canonicalize().ok()?);
    let (server, real) = (SERVER.as_ref()?, root(&path)?);
    let inside = path.strip_prefix(&real).ok()?;
    // 里面这一段两种写法不同的话，只好都用规范过的。
    let same = given.ends_with(inside).then(|| given.ancestors().nth(inside.iter().count())).flatten();
    let given = same.map_or_else(|| plain(real.clone()), Path::to_owned);
    let mut roots = server.roots.lock().ok()?;
    let token = match roots.iter().find(|r| r.real == real && r.given == given) {
        Some(root) => root.token.clone(),
        None => {
            let token = secret();
            roots.push(Root { token: token.clone(), real: real.clone(), given });
            token
        }
    };
    let inside: Vec<String> = inside.iter().map(|part| encoded(&part.to_string_lossy())).collect();
    Some(format!("http://127.0.0.1:{}/{token}/{}", server.port, inside.join("/")))
}

/// [`url_of`] 反过来：网址指的是哪个本机文件。
pub fn path_of(url: &str) -> Option<PathBuf> {
    let server = SERVER.as_ref()?;
    let target = url.strip_prefix(&format!("http://127.0.0.1:{}", server.port))?;
    let (root, path) = server.find(target)?;
    Some(root.given.join(path.strip_prefix(&root.real).ok()?))
}

/// Windows 上规范过的路径带着 `\\?\`，不给人看。
fn plain(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if cfg!(windows) && !rest.starts_with("UNC") => rest.into(),
        _ => path,
    }
}

impl Server {
    /// `/那串字/a/b.html?x#y` 指的文件；不在给的文件夹里就没有。
    fn find(&self, target: &str) -> Option<(Root, PathBuf)> {
        let target = target.split(['?', '#']).next()?;
        let (token, inside) = target.strip_prefix('/')?.split_once('/')?;
        let root = self.roots.lock().ok()?.iter().find(|r| r.token == token)?.clone();
        let mut path = root.real.join(decoded(inside)?).canonicalize().ok()?;
        if path.is_dir() {
            path.push("index.html");
        }
        (path.starts_with(&root.real) && path.is_file()).then_some((root, path))
    }
}

fn encoded(part: &str) -> String {
    let one = |b: u8| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") };
    part.bytes().map(one).collect()
}

fn decoded(text: &str) -> Option<String> {
    let (mut out, mut rest) = (Vec::new(), text.as_bytes());
    while let [first, tail @ ..] = rest {
        if let (b'%', [a, b, after @ ..]) = (first, tail) {
            out.push(u8::from_str_radix(std::str::from_utf8(&[*a, *b]).ok()?, 16).ok()?);
            rest = after;
        } else {
            out.push(*first);
            rest = tail;
        }
    }
    String::from_utf8(out).ok()
}

fn answer(mut stream: TcpStream) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut lines = BufReader::new(stream.try_clone()?.take(64 << 10)).lines();
    let first = lines.next().transpose()?.unwrap_or_default();
    let mut host = String::new();
    for line in lines {
        let line = line?;
        if line.is_empty() {
            break;
        }
        if let Some((_, value)) = line.split_once(':').filter(|l| l.0.eq_ignore_ascii_case("host")) {
            host = value.trim().to_owned();
        }
    }
    let mut parts = first.split(' ');
    let (method, target) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
    // 别的网站把自己的名字指到本机来，也读不走。
    let ours = SERVER.as_ref().filter(|s| host == format!("127.0.0.1:{}", s.port) && matches!(method, "GET" | "HEAD"));
    let found = ours.and_then(|s| s.find(target)).and_then(|(_, p)| Some((kind(&p), std::fs::read(&p).ok()?)));
    let (status, (kind, body)) = match found {
        Some(found) => ("200 OK", found),
        None => ("404 Not Found", ("text/plain", tr("没有这个文件").into())),
    };
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}{}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
        charset(kind, &body),
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    if method != "HEAD" {
        stream.write_all(&body)?;
    }
    stream.flush()
}

/// 网页没说自己是什么编码，又正好是 UTF-8 时，替它说。
fn charset(kind: &str, body: &[u8]) -> &'static str {
    let start = String::from_utf8_lossy(&body[..body.len().min(1024)]).to_ascii_lowercase();
    let silent = kind.starts_with("text/") && !start.contains("charset") && !start.contains("encoding=");
    if silent && std::str::from_utf8(body).is_ok() { "; charset=utf-8" } else { "" }
}

/// 文件的类型。
fn kind(path: &Path) -> &'static str {
    let extension = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    match extension.as_str() {
        "html" | "htm" => "text/html",
        "xhtml" | "xht" => "application/xhtml+xml",
        "xml" => "text/xml",
        "css" => "text/css",
        "js" | "mjs" => "text/javascript",
        "json" | "map" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "bmp" => "image/bmp",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "wasm" => "application/wasm",
        "pdf" => "application/pdf",
        "txt" | "md" | "log" => "text/plain",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(url: &str, host: Option<&str>) -> String {
        let (server, target) = url.strip_prefix("http://").unwrap().split_once('/').unwrap();
        let mut stream = TcpStream::connect(server).unwrap();
        write!(stream, "GET /{target} HTTP/1.1\r\nHost: {}\r\n\r\n", host.unwrap_or(server)).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    }

    #[test]
    fn only_files_near_the_page_are_served() {
        let base = std::env::temp_dir().join(format!("nmerge-serve-{}", std::process::id()));
        let page = base.join("a/b/c/网 页.html");
        std::fs::create_dir_all(page.parent().unwrap()).unwrap();
        std::fs::write(&page, "<p>你好").unwrap();
        std::fs::write(base.join("a/near.css"), "p{}").unwrap();
        std::fs::write(base.join("far.txt"), "far").unwrap();
        let url = url_of(&page).unwrap();
        assert_eq!(path_of(&format!("{url}?x=1#y")).unwrap(), page);
        assert_eq!(path_of("http://127.0.0.1:1/x"), None);

        let served = get(&url, None);
        assert!(served.starts_with("HTTP/1.1 200") && served.contains("text/html") && served.ends_with("<p>你好"));
        let root = url.split('/').take(4).collect::<Vec<_>>().join("/");
        assert!(get(&format!("{root}/near.css"), None).contains("text/css"));
        for bad in [format!("{root}/../far.txt"), format!("{root}/%2E%2E/far.txt"), format!("{root}/b"), url.replace(&root[root.len() - 32..], "0")] {
            assert!(get(&bad, None).starts_with("HTTP/1.1 404"), "{bad}");
        }
        assert!(get(&url, Some("evil.example")).starts_with("HTTP/1.1 404"));
        std::fs::remove_dir_all(base).unwrap();
    }
}
