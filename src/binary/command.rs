//! 右键菜单里成段修改字节的命令，和它们的对话框。

use std::ops::Range;

use nmerge_core::Bytes;
use nsh_core::{element::AnyElement, prelude::*};

use super::{Binaries, bytes_of, edit::{self, Mix}, parse_offset, tools};
use crate::{
    command::Command::Hex,
    menu::Row::{self, Line, Run},
    ui::form::{check, choice, close, field, group, label, open_dialog, push},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HexCommand {
    Fill,
    Bits,
    Decimal,
    Reverse,
    Move,
    Append,
    SelectBlock,
    PasteWith,
    InsertFile,
    SaveSelection,
    Dump,
    Values,
    View,
    Mode,
    InsertMode,
    ToggleBookmark,
    AddBookmark,
    Bookmarks,
    NextBookmark(bool),
    ClearBookmarks,
    Codec,
    Template,
    ReadDump,
}

use HexCommand::*;
use nmerge_core::lang::{fill, tr};

/// 右键菜单里“编辑字节”下面的。
pub fn rows() -> Vec<Row> {
    vec![
        Run("填充选区(F)...", Hex(Fill)),
        Run("按位编辑(B)...", Hex(Bits)),
        Run("写入十进制数(D)...", Hex(Decimal)),
        Run("反转字节(R)...", Hex(Reverse)),
        Run("移动或复制字节(M)...", Hex(Move)),
        Run("接在末尾(A)...", Hex(Append)),
        Run("带选项粘贴(P)...", Hex(PasteWith)),
        Line,
        Run("插入文件(I)...", Hex(InsertFile)),
        Run("把选区另存为(S)...", Hex(SaveSelection)),
        Run("导出成文字(E)...", Hex(Dump)),
        Run("读回导出的文字(U)...", Hex(ReadDump)),
        Line,
        Run("编码和解码(C)...", Hex(Codec)),
        Run("套用模板(L)...", Hex(Template)),
        Line,
        Run("选一段(K)...", Hex(SelectBlock)),
        Run("在十六进制和字符之间切换(H)", Hex(Mode)),
        Run("插入时不盖掉原来的(N)", Hex(InsertMode)),
        Line,
        Run("看看是什么数(V)...", Hex(Values)),
        Run("显示设置(T)...", Hex(View)),
    ]
}

/// 右键菜单里“书签”下面的。带名字的在“全部书签”里挑。
pub fn bookmark_rows() -> Vec<Row> {
    vec![
        Run("在光标处加上或去掉(T)", Hex(ToggleBookmark)),
        Run("添加(A)...", Hex(AddBookmark)),
        Run("全部书签(R)...", Hex(Bookmarks)),
        Run("去掉全部书签(C)", Hex(ClearBookmarks)),
        Line,
        Run("下一个书签(N)", Hex(NextBookmark(true))),
        Run("上一个书签(P)", Hex(NextBookmark(false))),
    ]
}

impl Binaries {
    pub(super) fn hex_enabled(&self, command: HexCommand) -> bool {
        let side = self.files.active.get();
        let some = !self.chosen().is_empty();
        let writable = !self.files.slot(side).read_only.get();
        match command {
            Fill | Bits | Reverse | Move => some && writable,
            Decimal | Append | PasteWith | InsertFile | ReadDump => writable,
            Codec => writable && !self.bytes(side).is_empty(),
            SaveSelection | Dump | Values | Template => some,
            SelectBlock => !self.bytes(side).is_empty(),
            View | Mode | InsertMode | ToggleBookmark | AddBookmark => true,
            Bookmarks | NextBookmark(_) | ClearBookmarks => self.bookmarks.with(|b| !b.is_empty()),
        }
    }

    pub(super) fn run_hex(&self, command: HexCommand) {
        let b = *self;
        match command {
            Fill => fill(b),
            Bits => bits(b),
            Decimal => decimal(b),
            Reverse => reverse(b),
            Move => move_bytes(b),
            Append => append(b),
            SelectBlock => select(b),
            PasteWith => paste(b),
            InsertFile => b.insert_file(),
            SaveSelection => b.save_as(|b| b.taken().1),
            Dump => dump(b),
            Values => values(b),
            View => shown(b),
            Mode => b.in_text.update(|t| *t = !*t),
            InsertMode => b.inserting.update(|i| *i = !*i),
            ToggleBookmark => b.toggle_bookmark(),
            AddBookmark => tools::add_bookmark(b),
            Bookmarks => tools::bookmarks(b),
            NextBookmark(forward) => b.next_bookmark(forward),
            ClearBookmarks => b.bookmarks.set(Vec::new()),
            Codec => tools::codec(b),
            Template => tools::template(b),
            ReadDump => tools::read_dump(b),
        }
    }

    /// 选中的（没有选区时是光标处的）字节，和它们从哪里开始。
    pub(super) fn taken(&self) -> (Range<usize>, Vec<u8>) {
        untracked(|| {
            let range = self.chosen();
            (range.clone(), self.bytes(self.files.active.get()).slice(range))
        })
    }

    pub(super) fn all(&self) -> Vec<u8> {
        let bytes = untracked(|| self.bytes(self.files.active.get()));
        bytes.slice(0..bytes.len())
    }

    pub(super) fn select(&self, range: Range<usize>) {
        if !range.is_empty() {
            self.move_to(range.start, false);
            self.move_to(range.end - 1, true);
            self.anchor.set(Some(range.start));
        }
    }

    fn insert_file(&self) {
        let b = *self;
        self.app.start(async move {
            let Ok(Some(path)) = file_dialog().title(tr("插入哪个文件")).open_file().await else { return };
            match Bytes::load(&path) {
                Ok((bytes, _)) => {
                    let at = b.caret.get_untracked();
                    b.replace(at..at, &bytes.slice(0..bytes.len()));
                }
                Err(e) => b.files.say(fill!("读不出 {0}：{e}", e, [path.display()])),
            }
        });
    }

    fn save_as(&self, content: impl FnOnce(&Binaries) -> Vec<u8> + 'static) {
        let b = *self;
        self.app.start(async move {
            let Ok(Some(path)) = file_dialog().title(tr("存到哪里")).save_file().await else { return };
            let done = std::fs::write(&path, content(&b));
            b.files.say(match done {
                Ok(()) => fill!("已写到 {0}", [path.display()]),
                Err(e) => fill!("写不了 {0}：{e}", e, [path.display()]),
            });
        });
    }
}

pub(super) fn hex(at: usize) -> String {
    format!("0x{at:X}")
}

pub(super) fn number(value: Signal<String>) -> Option<usize> {
    parse_offset(&value.get_untracked())
}

/// 两头都算在内的一段，不能超出文件。
fn span(b: Binaries, from: Signal<String>, to: Signal<String>) -> Option<Range<usize>> {
    let len = untracked(|| b.bytes(b.files.active.get()).len());
    let (from, to) = (number(from)?, number(to)?);
    (from <= to && to < len).then_some(from..to + 1)
}

/// 标题、大小、内容和最下面的一行提示。`go` 返回做不成的原因。
pub(super) fn form(
    id: &'static str,
    title: &'static str,
    (width, height): (f32, f32),
    content: impl Fn() -> (Vec<AnyElement>, Box<dyn Fn() -> Result<(), &'static str>>) + 'static,
) {
    open_dialog(id, title, (width, height), move || {
        let wrong = signal("");
        let (rows, go) = content();
        let go = std::rc::Rc::new(move || match go() {
            Ok(()) => close(),
            Err(reason) => wrong.set(reason),
        });
        let ok = go.clone();
        view()
            .flex_1()
            .children(rows)
            .child(label((7.0, height - 19.0, width - 122.0, 10.0), move || SharedString::from(wrong.get())))
            .child(push((width - 111.0, height - 21.0, 50.0, 14.0), "确定", true, move || ok()))
            .child(push((width - 57.0, height - 21.0, 50.0, 14.0), "取消", false, close))
    });
}

const NO_BYTES: &str = "请填十六进制数，或引号里的文字";
const NO_SPAN: &str = "位置不对，或者超出了文件";
const NO_NUMBER: &str = "请填数字";

fn fill(b: Binaries) {
    let (range, _) = b.taken();
    form("hex-fill", tr("填充选区"), (374.0, 118.0), move || {
        let (what, from, to) = (signal("00".to_owned()), signal(hex(range.start)), signal(hex(range.end - 1)));
        let mix = signal(Mix::Set);
        let fits = move || {
            let own = bytes_of(&what.get()).map_or(0, |w| w.len());
            let size = parse_offset(&to.get()).zip(parse_offset(&from.get())).map_or(0, |(t, f)| (t + 1).saturating_sub(f));
            SharedString::from(match own {
                0 => tr(NO_BYTES).to_owned(),
                _ => fill!("一共 {size} 个字节，填 {0} 遍，余 {1}", size, [size / own, size % own]),
            })
        };
        let ways = [(Mix::Set, tr("直接写入")), (Mix::Or, tr("按位或")), (Mix::And, tr("按位与")), (Mix::Xor, tr("按位异或"))];
        let mut rows = vec![
            label((7.0, 9.0, 45.0, 10.0), tr("用什么填：")).into_element(),
            field((55.0, 7.0, 312.0, 14.0), "用什么填", what, true, || {}).into_element(),
            group((7.0, 28.0, 180.0, 62.0), "选区").into_element(),
            label((13.0, 42.0, 40.0, 10.0), tr("从：")).into_element(),
            field((55.0, 40.0, 80.0, 14.0), "从", from, false, || {}).into_element(),
            label((13.0, 58.0, 40.0, 10.0), tr("到：")).into_element(),
            field((55.0, 56.0, 80.0, 14.0), "到", to, false, || {}).into_element(),
            label((13.0, 76.0, 170.0, 10.0), fits).into_element(),
            group((195.0, 28.0, 100.0, 62.0), "和原来的怎么合").into_element(),
        ];
        rows.extend(ways.iter().enumerate().map(|(i, &(way, title))| {
            choice((203.0, 40.0 + i as f32 * 11.0, 85.0, 10.0), title, move || mix.get() == way, move || mix.set(way)).into_element()
        }));
        let go = move || {
            let pattern = bytes_of(&what.get_untracked()).ok_or(tr(NO_BYTES))?;
            let range = span(b, from, to).ok_or(tr(NO_SPAN))?;
            let old = untracked(|| b.bytes(b.files.active.get())).slice(range.clone());
            b.replace(range.clone(), &edit::filled(&old, &pattern, mix.get_untracked()));
            b.select(range);
            Ok(())
        };
        (rows, Box::new(go))
    });
}

fn bits(b: Binaries) {
    let at = b.taken().0.start;
    let old = untracked(|| b.bytes(b.files.active.get()).get(at)).unwrap_or(0);
    form("hex-bits", tr("按位编辑"), (177.0, 90.0), move || {
        let value = signal(old);
        let mut rows = vec![label((7.0, 7.0, 163.0, 10.0), fill!("位置 {0} 的字节：", [hex(at)])).into_element()];
        for i in 0..8_u8 {
            let (x, bit) = (17.0 + 18.0 * f32::from(7 - i), 1 << i);
            rows.push(label((x + 2.0, 19.0, 14.0, 9.0), (i + 1).to_string()).into_element());
            rows.push(
                check((x, 29.0, 14.0, 10.0), "", move || value.get() & bit != 0, move |on| {
                    value.update(|v| *v = if on { *v | bit } else { *v & !bit });
                })
                .into_element(),
            );
            rows.push(label((x, 40.0, 18.0, 9.0), bit.to_string()).into_element());
        }
        rows.push(
            label((7.0, 54.0, 163.0, 10.0), move || {
                let v = value.get();
                SharedString::from(fill!("值：0x{0}，{v}，带符号 {1}", v, [format!("{v:02X}"), v as i8]))
            })
            .into_element(),
        );
        let go = move || {
            b.replace(at..at + 1, &[value.get_untracked()]);
            b.move_to(at, false);
            Ok(())
        };
        (rows, Box::new(go))
    });
}

fn decimal(b: Binaries) {
    form("hex-decimal", tr("写入十进制数"), (233.0, 106.0), move || {
        let (value, at, times) = (signal(String::new()), signal(hex(b.caret.get_untracked())), signal("1".to_owned()));
        let size = signal(1_usize);
        let sizes = [(1, tr("8 位")), (2, tr("16 位")), (4, tr("32 位")), (8, tr("64 位"))];
        let mut rows = vec![
            label((7.0, 7.0, 98.0, 9.0), tr("十进制数：")).into_element(),
            field((7.0, 16.0, 97.0, 13.0), "十进制数", value, true, || {}).into_element(),
            label((7.0, 31.0, 97.0, 9.0), tr("写到哪里：")).into_element(),
            field((7.0, 40.0, 97.0, 13.0), "写到哪里", at, false, || {}).into_element(),
            label((7.0, 55.0, 97.0, 9.0), tr("写几遍：")).into_element(),
            field((7.0, 64.0, 97.0, 13.0), "写几遍", times, false, || {}).into_element(),
            group((113.0, 7.0, 113.0, 58.0), "占多大").into_element(),
        ];
        rows.extend(sizes.iter().enumerate().map(|(i, &(n, title))| {
            choice((122.0, 18.0 + i as f32 * 11.0, 97.0, 10.0), title, move || size.get() == n, move || size.set(n)).into_element()
        }));
        let go = move || {
            let size = size.get_untracked();
            let number_: i128 = value.get_untracked().trim().parse().map_err(|_| tr(NO_NUMBER))?;
            let bits = size as u32 * 8;
            if number_ >= 1_i128 << bits || number_ < -(1_i128 << (bits - 1)) {
                return Err(tr("这个数放不下"));
            }
            let at = number(at).filter(|at| *at <= untracked(|| b.bytes(b.files.active.get()).len())).ok_or(tr(NO_SPAN))?;
            let times = number(times).filter(|n| (1..=1 << 20).contains(n)).ok_or(tr(NO_NUMBER))?;
            let mut one = number_.to_le_bytes()[..size].to_vec();
            if b.big_endian() {
                one.reverse();
            }
            let new = one.repeat(times);
            b.replace(at..at + new.len(), &new);
            Ok(())
        };
        (rows, Box::new(go))
    });
}

/// 填两个位置的对话框。
fn two(id: &'static str, title: &'static str, b: Binaries, go: fn(Binaries, Range<usize>)) {
    let (range, _) = b.taken();
    form(id, title, (230.0, 82.0), move || {
        let (from, to) = (signal(hex(range.start)), signal(hex(range.end.max(range.start + 1) - 1)));
        let rows = vec![
            label((7.0, 7.0, 216.0, 9.0), tr("第一个字节的位置：")).into_element(),
            field((7.0, 16.0, 162.0, 13.0), "第一个字节的位置", from, true, || {}).into_element(),
            label((7.0, 32.0, 216.0, 9.0), tr("最后一个字节的位置：")).into_element(),
            field((7.0, 41.0, 162.0, 13.0), "最后一个字节的位置", to, false, || {}).into_element(),
        ];
        let done = move || {
            go(b, span(b, from, to).ok_or(tr(NO_SPAN))?);
            Ok(())
        };
        (rows, Box::new(done))
    });
}

fn reverse(b: Binaries) {
    two("hex-reverse", "反转字节", b, |b, range| {
        let mut bytes = untracked(|| b.bytes(b.files.active.get())).slice(range.clone());
        bytes.reverse();
        b.replace(range.clone(), &bytes);
        b.select(range);
    });
}

fn select(b: Binaries) {
    two("hex-select", "选一段", b, |b, range| b.select(range));
}

fn move_bytes(b: Binaries) {
    let (range, _) = b.taken();
    form("hex-move", tr("移动或复制字节"), (246.0, 106.0), move || {
        let (from, to, place) = (signal(hex(range.start)), signal(hex(range.end - 1)), signal(hex(range.start)));
        let copying = signal(false);
        let rows = vec![
            choice((7.0, 7.0, 58.0, 10.0), "移动", move || !copying.get(), move || copying.set(false)).into_element(),
            choice((70.0, 7.0, 58.0, 10.0), "复制", move || copying.get(), move || copying.set(true)).into_element(),
            label((7.0, 24.0, 110.0, 10.0), tr("第一个字节的位置：")).into_element(),
            field((120.0, 22.0, 119.0, 14.0), "第一个字节的位置", from, true, || {}).into_element(),
            label((7.0, 42.0, 110.0, 10.0), tr("最后一个字节的位置：")).into_element(),
            field((120.0, 40.0, 119.0, 14.0), "最后一个字节的位置", to, false, || {}).into_element(),
            label((7.0, 60.0, 110.0, 10.0), tr("放到从哪里开始：")).into_element(),
            field((120.0, 58.0, 119.0, 14.0), "放到从哪里开始", place, false, || {}).into_element(),
        ];
        let go = move || {
            let range = span(b, from, to).ok_or(tr(NO_SPAN))?;
            let place = number(place).ok_or(tr(NO_SPAN))?;
            let old = b.all();
            if copying.get_untracked() {
                if place > old.len() {
                    return Err(tr(NO_SPAN));
                }
                b.replace(place..place, &old[range.clone()]);
            } else {
                let new = edit::shifted(&old, range.clone(), place).ok_or(tr(NO_SPAN))?;
                b.replace(0..old.len(), &new);
            }
            b.select(place..place + range.len());
            Ok(())
        };
        (rows, Box::new(go))
    });
}

fn append(b: Binaries) {
    form("hex-append", tr("接在末尾"), (200.0, 58.0), move || {
        let count = signal("1".to_owned());
        let rows = vec![
            label((7.0, 7.0, 186.0, 9.0), tr("末尾加多少个零字节：")).into_element(),
            field((7.0, 17.0, 140.0, 13.0), "末尾加多少个零字节", count, true, || {}).into_element(),
        ];
        let go = move || {
            let count = number(count).filter(|n| (1..=1 << 28).contains(n)).ok_or(tr(NO_NUMBER))?;
            let len = untracked(|| b.bytes(b.files.active.get()).len());
            b.replace(len..len, &vec![0; count]);
            Ok(())
        };
        (rows, Box::new(go))
    });
}

fn paste(b: Binaries) {
    b.app.start(async move {
        let copied = clipboard_text().await;
        form("hex-paste", tr("带选项粘贴"), (291.0, 118.0), move || {
            let text = signal(copied.clone());
            let (times, skip) = (signal("1".to_owned()), signal("0".to_owned()));
            let (insert, plain) = (signal(b.inserting.get_untracked()), signal(b.in_text.get_untracked()));
            let rows = vec![
                label((7.0, 7.0, 96.0, 9.0), tr("剪贴板里的文字：")).into_element(),
                field((7.0, 18.0, 277.0, 14.0), "剪贴板里的文字", text, true, || {}).into_element(),
                group((7.0, 38.0, 64.0, 40.0), "怎么粘贴").into_element(),
                choice((14.0, 50.0, 50.0, 10.0), "改写", move || !insert.get(), move || insert.set(false)).into_element(),
                choice((14.0, 61.0, 50.0, 10.0), "插入", move || insert.get(), move || insert.set(true)).into_element(),
                label((80.0, 40.0, 110.0, 10.0), tr("粘贴几遍：")).into_element(),
                field((217.0, 38.0, 67.0, 13.0), "粘贴几遍", times, false, || {}).into_element(),
                label((80.0, 56.0, 135.0, 10.0), tr("每两遍之间跳过几个字节：")).into_element(),
                field((217.0, 54.0, 67.0, 13.0), "每两遍之间跳过几个字节", skip, false, || {}).into_element(),
                check((80.0, 70.0, 200.0, 10.0), "当作普通文字，不看成十六进制数", move || plain.get(), move |on| plain.set(on)).into_element(),
            ];
            let go = move || {
                let text = text.get_untracked();
                let data = if plain.get_untracked() { Some(text.into_bytes()) } else { bytes_of(&text) };
                let data = data.filter(|d| !d.is_empty()).ok_or(tr(NO_BYTES))?;
                let times = number(times).filter(|n| (1..=1 << 20).contains(n)).ok_or(tr(NO_NUMBER))?;
                let skip = number(skip).ok_or(tr(NO_NUMBER))?;
                let at = b.taken().0.start;
                let (old, new) = edit::repeated(&b.all(), at, &data, times, skip, insert.get_untracked());
                b.replace(at..at + old, &new);
                Ok(())
            };
            (rows, Box::new(go))
        });
    });
}

fn dump(b: Binaries) {
    let (range, _) = b.taken();
    // 没有选区时导出整个文件。
    let range = if b.anchor.get_untracked().is_some() { range } else { 0..b.all().len() };
    form("hex-dump", tr("导出成文字"), (240.0, 128.0), move || {
        let (from, to) = (signal(hex(range.start)), signal(hex(range.end - 1)));
        let (file, digits) = (signal(true), signal(false));
        let rows = vec![
            label((7.0, 9.0, 60.0, 10.0), tr("从：")).into_element(),
            field((70.0, 7.0, 134.0, 13.0), "从", from, true, || {}).into_element(),
            label((7.0, 25.0, 60.0, 10.0), tr("到：")).into_element(),
            field((70.0, 23.0, 134.0, 13.0), "到", to, false, || {}).into_element(),
            group((7.0, 42.0, 83.0, 40.0), "导出到").into_element(),
            choice((14.0, 54.0, 63.0, 10.0), "文件", move || file.get(), move || file.set(true)).into_element(),
            choice((14.0, 65.0, 67.0, 10.0), "剪贴板", move || !file.get(), move || file.set(false)).into_element(),
            group((98.0, 42.0, 134.0, 40.0), "写成什么样").into_element(),
            choice((106.0, 54.0, 111.0, 10.0), "和画面上一样", move || !digits.get(), move || digits.set(false)).into_element(),
            choice((106.0, 65.0, 113.0, 10.0), "只要十六进制数", move || digits.get(), move || digits.set(true)).into_element(),
        ];
        let go = move || {
            let range = span(b, from, to).ok_or(tr(NO_SPAN))?;
            let bytes = untracked(|| b.bytes(b.files.active.get())).slice(range.clone());
            let text = if digits.get_untracked() {
                bytes.iter().map(|b| format!("{b:02X}")).collect::<String>()
            } else {
                edit::dump(&bytes, range.start, untracked(|| b.row()))
            };
            if file.get_untracked() {
                b.save_as(move |_| text.into_bytes());
            } else {
                let _ = set_clipboard_text(text);
            }
            Ok(())
        };
        (rows, Box::new(go))
    });
}

fn values(b: Binaries) {
    let at = b.taken().0.start;
    form("hex-values", tr("看看是什么数"), (230.0, 122.0), move || {
        let big = signal(b.big_endian());
        let first = untracked(|| b.bytes(b.files.active.get())).slice(at..at + 8);
        let mut rows = vec![
            label((7.0, 7.0, 216.0, 10.0), fill!("从位置 {0} 开始的字节：", [hex(at)])).into_element(),
            check((7.0, 88.0, 216.0, 10.0), "高位在前", move || big.get(), move |on| big.set(on)).into_element(),
        ];
        for i in 0..6 {
            let first = first.clone();
            let line = move || {
                let (name, value) = edit::values(&first, big.get()).swap_remove(i);
                SharedString::from(fill!("{name}：{value}", name, value))
            };
            rows.push(label((7.0, 20.0 + 11.0 * i as f32, 216.0, 10.0), line).into_element());
        }
        (rows, Box::new(|| Ok(())))
    });
}

fn shown(b: Binaries) {
    form("hex-view", tr("显示设置"), (230.0, 84.0), move || {
        let settings = b.app.shared.binary;
        let row = signal(settings.with_untracked(|s| s.row).to_string());
        let big = signal(b.big_endian());
        let rows = vec![
            label((7.0, 7.0, 216.0, 9.0), tr("每行多少个字节（1 到 64）：")).into_element(),
            field((7.0, 16.0, 68.0, 13.0), "每行多少个字节", row, true, || {}).into_element(),
            label((7.0, 36.0, 60.0, 10.0), tr("多字节的数：")).into_element(),
            choice((70.0, 36.0, 65.0, 10.0), "低位在前", move || !big.get(), move || big.set(false)).into_element(),
            choice((140.0, 36.0, 65.0, 10.0), "高位在前", move || big.get(), move || big.set(true)).into_element(),
        ];
        let go = move || {
            let row = number(row).filter(|n| (1..=64).contains(n)).ok_or(tr("请填 1 到 64"))?;
            settings.update(|s| (s.row, s.big_endian) = (row, big.get_untracked()));
            b.move_to(b.caret.get_untracked(), false);
            Ok(())
        };
        (rows, Box::new(go))
    });
}
