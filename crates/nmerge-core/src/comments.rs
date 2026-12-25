//! 去掉注释，用来判断一处差异是不是只差在注释里。
//!
//! 只认识注释和字符串的写法，不做完整的语法分析。

/// 一类语言的注释写法。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommentStyle {
    line: &'static [&'static str],
    block: Option<(&'static str, &'static str)>,
    /// 引号里的注释记号不算注释。
    quotes: &'static [char],
}

const C: CommentStyle = CommentStyle { line: &["//"], block: Some(("/*", "*/")), quotes: &['"'] };
const JS: CommentStyle = CommentStyle { line: &["//"], block: Some(("/*", "*/")), quotes: &['"', '\'', '`'] };
const PHP: CommentStyle = CommentStyle { line: &["//", "#"], block: Some(("/*", "*/")), quotes: &['"', '\''] };
const CSS: CommentStyle = CommentStyle { line: &[], block: Some(("/*", "*/")), quotes: &['"', '\''] };
const HASH: CommentStyle = CommentStyle { line: &["#"], block: None, quotes: &['"', '\''] };
const SQL: CommentStyle = CommentStyle { line: &["--"], block: Some(("/*", "*/")), quotes: &['\''] };
const LUA: CommentStyle = CommentStyle { line: &["--"], block: Some(("--[[", "]]")), quotes: &['"', '\''] };
const XML: CommentStyle = CommentStyle { line: &[], block: Some(("<!--", "-->")), quotes: &[] };
const INI: CommentStyle = CommentStyle { line: &[";", "#"], block: None, quotes: &['"'] };
const LISP: CommentStyle = CommentStyle { line: &[";"], block: None, quotes: &['"'] };
const TEX: CommentStyle = CommentStyle { line: &["%"], block: None, quotes: &[] };
const BASIC: CommentStyle = CommentStyle { line: &["'"], block: None, quotes: &['"'] };
const PASCAL: CommentStyle = CommentStyle { line: &["//"], block: Some(("{", "}")), quotes: &['\''] };

impl CommentStyle {
    /// 按文件扩展名（不含点，大小写不限）查注释写法。
    pub fn of_extension(extension: &str) -> Option<CommentStyle> {
        Some(match extension.to_lowercase().as_str() {
            "c" | "h" | "cc" | "cpp" | "cxx" | "hpp" | "hxx" | "inl" | "cs" | "java" | "rs" | "go" | "swift"
            | "kt" | "kts" | "scala" | "dart" | "m" | "mm" | "d" | "v" | "sv" | "rc" | "proto" | "jsonc" => C,
            "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" | "groovy" | "gradle" => JS,
            "php" => PHP,
            "css" | "scss" | "less" => CSS,
            "py" | "pyw" | "sh" | "bash" | "zsh" | "rb" | "pl" | "pm" | "tcl" | "r" | "yml" | "yaml" | "toml"
            | "mk" | "cmake" | "ps1" | "conf" => HASH,
            "sql" => SQL,
            "lua" => LUA,
            "xml" | "html" | "htm" | "xhtml" | "svg" | "xaml" | "vue" | "csproj" | "vcxproj" => XML,
            "ini" | "inf" | "reg" | "properties" => INI,
            "lisp" | "el" | "scm" | "clj" | "asm" | "s" => LISP,
            "tex" | "sty" => TEX,
            "bas" | "vb" | "vbs" | "frm" | "cls" => BASIC,
            "pas" | "dpr" => PASCAL,
            _ => return None,
        })
    }

    /// 每行去掉注释后的内容；块注释可以跨行。
    pub(crate) fn strip(&self, lines: &[&str]) -> Vec<String> {
        let mut in_block = false;
        lines.iter().map(|line| self.strip_line(line, &mut in_block)).collect()
    }

    fn strip_line(&self, line: &str, in_block: &mut bool) -> String {
        let mut out = String::with_capacity(line.len());
        let mut rest = line;
        let mut quote = None;
        while let Some(c) = rest.chars().next() {
            if let (true, Some((_, end))) = (*in_block, self.block) {
                let Some(at) = rest.find(end) else { return out };
                rest = &rest[at + end.len()..];
                *in_block = false;
                continue;
            }
            if quote.is_none() {
                // 先试块注释：Lua 的 `--[[` 也以行注释记号开头。
                if let Some((start, _)) = self.block
                    && let Some(after) = rest.strip_prefix(start)
                {
                    rest = after;
                    *in_block = true;
                    continue;
                }
                if self.line.iter().any(|l| rest.starts_with(l)) {
                    return out;
                }
            }
            out.push(c);
            rest = &rest[c.len_utf8()..];
            match quote {
                // 转义的字符不结束字符串。
                Some(_) if c == '\\' => {
                    if let Some(escaped) = rest.chars().next() {
                        out.push(escaped);
                        rest = &rest[escaped.len_utf8()..];
                    }
                }
                Some(q) if c == q => quote = None,
                None if self.quotes.contains(&c) => quote = Some(c),
                _ => {}
            }
        }
        out
    }
}
