//! 对话框，布局照 WinMerge 的资源尺寸。

mod about;
mod color;
mod encoding;
mod filters;
mod find;
mod folder;
mod font;
mod go_to;
mod open;
mod markers;
mod options;
mod one_line;
mod output;
mod page;
mod plugins;
mod rules;
mod table;

pub use about::about;
pub use encoding::{encoding, folder_encoding};
pub use filters::{FILES, LINES, filters};
pub use find::{find, replace};
pub use folder::{Transfer, columns, confirm_transfer, statistics};
pub use font::font;
pub use go_to::go_to;
pub use markers::markers;
pub use open::open;
pub use one_line::one_line;
pub use output::{patch, report};
pub use page::page;
pub use plugins::{choose_plugin, plugins};
pub use table::{character, table};
pub use options::{algorithm, algorithm_name, options};
