//! 三路对比：由“左对中”和“中对右”两次对比合并而成；还有带冲突标记的文件。

use std::{ops::Range, sync::Arc};

use crate::{
    compare::{Comparison, Context, Hunk, InlineSpan, Odd, Options, Side, lines_of, normalize, usable_sync},
    file::Eols,
    moved::Move,
    table::without,
};

/// 两次对比里互相碰到的几处差异，合成三路的一处。
struct Group {
    middle: Range<u32>,
    /// 在“左对中”“中对右”里各是哪几处。
    pairs: [Range<usize>; 2],
}

impl Comparison {
    /// 对比三段文本（换行须已统一为 `\n`）。`eols` 按左、中、右排，`None` 时不比较换行符；
    /// `sync` 是同步点，也按左、中、右排。
    pub fn three_way(
        [left, middle, right]: [&str; 3],
        options: &Options,
        eols: Option<[Eols; 3]>,
        sync: &[[u32; 3]],
        context: &Context,
    ) -> Comparison {
        let sync = usable_sync(sync, [left, middle, right].map(|t| lines_of(t).len()));
        let pair = |a, b, i: usize| {
            let eols = eols.as_ref().map(|e| [e[i].clone(), e[i + 1].clone()]);
            let sync = sync.iter().map(|p| [p[i], p[i + 1]]).collect();
            let own = if i == 0 { [Side::Left, Side::Middle] } else { [Side::Middle, Side::Right] };
            let two = |texts: &Option<Arc<[String; 3]>>| {
                texts.as_ref().map(|t| Arc::new([t[own[0].index()].clone(), t[own[1].index()].clone(), String::new()]))
            };
            let context = Context {
                eols,
                comments: context.comments,
                sync,
                rules: context.rules.clone(),
                columns: context.columns.as_ref().map(|c| c.pair(i)),
                read_as: two(&context.read_as),
                align_as: two(&context.align_as),
            };
            Comparison::with_context(a, b, options, &context)
        };
        // 下标 0 里中间在右边，下标 1 里中间在左边。
        let pairs = [pair(left, middle, 0), pair(middle, right, 1)];
        let own = |i: usize, h: &Hunk| if i == 0 { h.right.clone() } else { h.left.clone() };
        let outer = |i: usize, h: &Hunk| if i == 0 { h.left.clone() } else { h.right.clone() };

        let texts = match &context.read_as {
            Some(read) => read.each_ref().map(|t| lines_of(t)),
            None => [lines_of(left), lines_of(right), lines_of(middle)],
        };
        let hidden = [Side::Left, Side::Right, Side::Middle]
            .map(|s| context.columns.as_ref().and_then(|c| c.hidden(s, &texts[s.index()])));
        let key = |side: Side, line: u32| {
            // 换行符的顺序是左、中、右。
            let place = match side {
                Side::Left => 0,
                Side::Middle => 1,
                Side::Right => 2,
            };
            let eol = eols.as_ref().filter(|_| !options.ignore_eol).map(|e| e[place].of_line(line as usize));
            let text = texts[side.index()][line as usize];
            let text = match &hidden[side.index()] {
                Some(hidden) => without(text, &hidden[line as usize]),
                None => text.to_owned(),
            };
            (normalize(&text, options).into_owned(), eol)
        };

        let mut result = Comparison { line_counts: texts.each_ref().map(|t| t.len() as u32), ..Comparison::default() };
        // 外侧那一栏的行号减去中间的行号。
        let mut shift = [0_i64; 2];
        let (mut row, mut middle_end) = (0, 0);
        // 两次对比的每一处各归到哪一处。
        let mut homes = [Vec::new(), Vec::new()];
        for group in groups([&pairs[0], &pairs[1]], own, |i, h| {
            // 在第几段。插入点正好在同步点上时，看另一栏才知道是前还是后。
            sync.iter().take_while(|p| h.left.start >= p[i] && h.right.start >= p[i + 1]).count()
        }) {
            let Group { middle, pairs: members } = group;
            let ranges: [Range<u32>; 2] = std::array::from_fn(|i| {
                let start = (i64::from(middle.start) + shift[i]) as u32;
                if let Some(last) = members[i].clone().last() {
                    let h = &pairs[i].hunks[last];
                    shift[i] = i64::from(outer(i, h).end) - i64::from(own(i, h).end);
                }
                start..(i64::from(middle.end) + shift[i]) as u32
            });
            let [l, r] = ranges;
            let changed: [bool; 2] = std::array::from_fn(|i| pairs[i].hunks[members[i].clone()].iter().any(|h| !h.ignored));
            let odd = match changed {
                [true, false] => Odd::One(Side::Left),
                [false, true] => Odd::One(Side::Right),
                _ if l.len() == r.len() && l.clone().zip(r.clone()).all(|(a, b)| key(Side::Left, a) == key(Side::Right, b)) => {
                    Odd::One(Side::Middle)
                }
                _ => Odd::All,
            };
            for i in 0..2 {
                homes[i].extend(members[i].clone().map(|_| result.hunks.len()));
            }
            row += middle.start - middle_end;
            middle_end = middle.end;
            let hunk = Hunk { left: l, right: r, middle, odd, row, ignored: changed == [false; 2] };
            row += hunk.rows();
            result.hunks.push(hunk);
        }
        result.rows = row + (result.line_counts[Side::Middle.index()] - middle_end);

        let moved = |i: usize, side: Side| -> Vec<InlineSpan> {
            pairs[i].inline(side).iter().map(|s| InlineSpan { hunk: homes[i][s.hunk], ..s.clone() }).collect()
        };
        result.inline = [moved(0, Side::Left), moved(1, Side::Right), joined(moved(0, Side::Right), moved(1, Side::Left))];
        let [before, after] = &pairs;
        result.moves = before
            .moves
            .iter()
            .map(|m| Move { left: m.left.clone(), middle: m.right.clone(), right: 0..0 })
            .chain(after.moves.iter().map(|m| Move { left: 0..0, middle: m.left.clone(), right: m.right.clone() }))
            .collect();
        result
    }
}

/// 把两次对比的差异按中间那一栏的位置归到一起。
/// `part` 是一处差异在哪一段，不同段的不会合成一处。
fn groups(
    pairs: [&Comparison; 2],
    own: impl Fn(usize, &Hunk) -> Range<u32>,
    part: impl Fn(usize, &Hunk) -> usize,
) -> Vec<Group> {
    let mut at = [0, 0];
    let mut out: Vec<Group> = Vec::new();
    let mut last_part = 0;
    loop {
        // 中间位置靠前的先来；同一处的插入排在改动前面。
        let next = |i: usize| pairs[i].hunks.get(at[i]).map(|h| (part(i, h), own(i, h)));
        let i = match (next(0), next(1)) {
            (None, None) => return out,
            (Some(_), None) => 0,
            (None, Some(_)) => 1,
            (Some(a), Some(b)) => usize::from((b.0, b.1.start, b.1.end) < (a.0, a.1.start, a.1.end)),
        };
        let hunk = &pairs[i].hunks[at[i]];
        let (middle, here) = (own(i, hunk), part(i, hunk));
        let same_part = std::mem::replace(&mut last_part, here) == here;
        // 同一次对比里的两处可以紧挨着；不同对比的，插入点挨着改动就分不出先后，算一处。
        let touches = out.last().is_some_and(|g| {
            let empty = middle.is_empty() || g.middle.is_empty();
            let across = !g.pairs[1 - i].is_empty();
            same_part && (middle.start < g.middle.end || middle.start == g.middle.end && empty && across)
        });
        if !touches {
            out.push(Group { middle: middle.clone(), pairs: at.map(|n| n..n) });
        }
        at[i] += 1;
        if let Some(g) = out.last_mut() {
            g.middle.end = g.middle.end.max(middle.end);
            g.pairs[i].end = at[i];
        }
    }
}

/// 合并两组行内差异，重叠的连成一段。
fn joined(mut a: Vec<InlineSpan>, b: Vec<InlineSpan>) -> Vec<InlineSpan> {
    a.extend(b);
    a.sort_by_key(|s| (s.line, s.columns.start));
    let mut out: Vec<InlineSpan> = Vec::new();
    for span in a {
        match out.last_mut().filter(|o| o.line == span.line && span.columns.start <= o.columns.end) {
            Some(o) => o.columns.end = o.columns.end.max(span.columns.end),
            None => out.push(span),
        }
    }
    out
}

/// 带冲突标记的文件拆开后的几份内容。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflicts {
    /// `<<<<<<<` 后面的一份和它的名字。
    pub ours: (String, String),
    /// `|||||||` 后面的共同祖先；文件里没写就没有。
    pub base: Option<(String, String)>,
    /// `>>>>>>>` 前面的一份。
    pub theirs: (String, String),
}

/// 拆开 Git、SVN 等留下的冲突标记。没有完整的冲突时返回 `None`。
pub fn conflicts(text: &str) -> Option<Conflicts> {
    #[derive(Clone, Copy, PartialEq)]
    enum Part {
        Common,
        Ours,
        Base,
        Theirs,
    }
    // 标记正好七个字符，后面是行尾或空格加名字。
    let name = |line: &str, mark: &str| {
        let rest = line.strip_prefix(mark)?.trim_end_matches(['\r', '\n']);
        (rest.is_empty() || rest.starts_with(' ')).then(|| rest.trim().to_owned())
    };
    let (mut ours, mut base, mut theirs) = (String::new(), String::new(), String::new());
    let mut names: [Option<String>; 3] = [None, None, None];
    let mut part = Part::Common;
    for line in text.split_inclusive('\n') {
        let mark = match part {
            Part::Common => name(line, "<<<<<<<").map(|n| (0, n, Part::Ours)),
            Part::Ours => name(line, "|||||||").map(|n| (1, n, Part::Base)),
            Part::Theirs => name(line, ">>>>>>>").map(|n| (2, n, Part::Common)),
            Part::Base => None,
        };
        if let Some((i, name, next)) = mark {
            names[i].get_or_insert(name);
            part = next;
            continue;
        }
        if matches!(part, Part::Ours | Part::Base) && name(line, "=======").is_some() {
            part = Part::Theirs;
            continue;
        }
        let common = part == Part::Common;
        for (text, own) in [(&mut ours, Part::Ours), (&mut base, Part::Base), (&mut theirs, Part::Theirs)] {
            if common || part == own {
                text.push_str(line);
            }
        }
    }
    let [Some(a), b, Some(c)] = names else { return None };
    (part == Part::Common).then_some(Conflicts { ours: (a, ours), base: b.map(|b| (b, base)), theirs: (c, theirs) })
}
