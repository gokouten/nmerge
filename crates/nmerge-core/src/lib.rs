//! nmerge 的对比引擎。
//!
//! 只处理文本和文件，不认识任何界面类型。行号从 0 开始；一行之内的列用 UTF-16
//! 单元计数，与编辑器控件一致。

mod align;
mod archive;
mod bytes;
mod comments;
mod compare;
mod condition;
mod drawing;
mod file;
mod files;
mod filter;
mod folder;
mod image;
mod inline;
pub mod lang;
mod line_filter;
mod mark;
mod merge;
mod moved;
mod partial;
mod plugins;
mod patch;
mod project;
mod properties;
mod renames;
mod result;
mod rules;
mod table;
mod three;

pub use archive::{is_archive, pack, unpack};
pub use bytes::{ByteComparison, Bytes};
pub use comments::CommentStyle;
pub use compare::{Comparison, Context, DiffAlgorithm, Ghost, Hunk, InlineSpan, Odd, Options, Side, Skip, Whitespace, lines_of, usable_sync};
pub use condition::{Condition, Facts};
pub use file::{ENCODINGS, Eol, Eols, LoadError, SaveError, Stamp, TextFile, Unknown};
pub use files::{Backup, copy, move_to, remove, rename};
pub use filter::{Filter, FilterFile};
pub use folder::{Details, FolderComparison, FolderOptions, Info, Item, Method, Progress, Status, name_of};
pub use image::{Detection, ImageComparison, ImageError, ImageFile, ImageOptions, Picture, Region, Turn, distance};
pub use inline::{InlineLevel, Marks, inline_diff, inline_pairs};
pub use line_filter::{LineFilter, Lines};
pub use mark::{Marker, definition, word_at};
pub use merge::{Edit, apply_edits, auto_merge, copy_all, copy_hunks};
pub use moved::Move;
pub use partial::{Part, Selected, Unit, copy_part};
pub use patch::{PatchFile, PatchStyle, html_escape, html_report, patch};
pub use plugins::{Choice, Choices, Plugin, PluginKind, Plugins, Work};
pub use project::{Project, is_project, load_project, save_project};
pub use properties::{PROPERTIES, Property, VERSION};
pub use renames::{RenameKey, Renames};
pub use regex::escape;
pub use rules::{Replacement, Rules};
pub use result::{Labels, Line, MergeResult, Origin, Output, Protected};
pub use table::{Cell, Columns, Table};
pub use three::{Conflicts, conflicts};
