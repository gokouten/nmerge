//! 文件夹对比的菜单，结构、顺序和文字照 WinMerge。没做的列出来但不可选。

use nmerge_core::{PluginKind, Side};
use nsh_core::element::desktop::MenuItem;

use super::{Expand, Folder, FolderCommand as F, Pack, Show, actions::Target};
use crate::{
    app::Kind,
    command::Command::{self, *},
    menu::{Row::{self, Line, More, Recent, Run, Todo}, help, items, plugin_rows, window},
    plugins::{Listed, PluginCommand},
    store::side_name,
    ui::tool_button::ToolSize,
};
use nmerge_core::lang::{fill, tr};

const L: Side = Side::Left;
const M: Side = Side::Middle;
const R: Side = Side::Right;

fn own(label: &'static str, command: F) -> Row {
    Run(label, Command::Folder(command))
}

/// `three` 时比较的是三个文件夹。
pub fn menu_bar(three: bool) -> Vec<Row> {
    vec![
        More("文件(F)", file()),
        More("编辑(E)", vec![Run("全选(A)", SelectAll), Line, Run("选项(O)...", Options)]),
        More("视图(V)", view(three)),
        More("合并(M)", merge()),
        More("工具(T)", vec![
            own("选择列(C)...", F::Columns),
            own("过滤器(F)...", F::Filters),
            Run("生成补丁(G)...", GeneratePatch),
            Run("生成报告(R)...", GenerateReport),
        ]),
        More("插件(P)", plugin_rows(false)),
        More("窗口(W)", window(false)),
        More("帮助(H)", help()),
    ]
}

fn file() -> Vec<Row> {
    let kinds = |text, three| {
        let mut kinds = vec![
            Run("文本(T)", text),
            Run("表格(T)", NewTable(three)),
            Run("二进制(B)", NewBinary(three)),
            Run("图像(I)", NewImage(three)),
        ];
        kinds.extend([Run("网页(W)", NewWeb(three)), Run("文件夹(F)", NewFolder(three))]);
        kinds
    };
    let (new, new3) = (kinds(New, false), kinds(New3, true));
    vec![
        More("新建(N)", new),
        More("新建三路比较", new3),
        Run("打开(O)...", Open),
        Run("打开带冲突的文件(T)...", OpenConflict),
        Run("打开剪贴板(L)", OpenClipboard),
        Line,
        Run("打开项目(J)...", OpenProject),
        Run("保存项目(V)...", SaveProject),
        Line,
        More("只读(R)", vec![
            Run("左侧只读(E)", ReadOnly(L)),
            Run("中间只读(I)", ReadOnly(M)),
            Run("右侧只读(G)", ReadOnly(R)),
        ]),
        Line,
        own("文件编码(F)...", F::Encoding),
        Line,
        More("最近的项目", vec![Row::RecentProjects]),
        More("最近的文件或文件夹(I)", vec![Recent, Line, Run("清除所有最近的条目", ForgetRecent)]),
        Line,
        Run("退出(X)", Exit),
    ]
}

fn view(three: bool) -> Vec<Row> {
    let compare3 = vec![
        own("包括只有左侧不同的条目", F::Show(Show::Odd(L))),
        own("包括只有中间不同的条目", F::Show(Show::Odd(M))),
        own("包括只有右侧不同的条目", F::Show(Show::Odd(R))),
        own("包括只缺左侧的条目", F::Show(Show::Missing(L))),
        own("包括只缺中间的条目", F::Show(Show::Missing(M))),
        own("包括只缺右侧的条目", F::Show(Show::Missing(R))),
    ];
    vec![
        own("包括相同的条目(I)", F::Show(Show::Identical)),
        own("包括不同的条目(D)", F::Show(Show::Different)),
        own("显示仅左侧的项(L)", F::Show(Show::Only(L))),
        own("显示仅中间的项", F::Show(Show::Only(M))),
        own("显示仅右侧的项(R)", F::Show(Show::Only(R))),
        own("包括跳过的条目(K)", F::Show(Show::Skipped)),
        own("包括二进制文件(N)", F::Show(Show::Binaries)),
        More("三路比较", compare3),
        own("包括隐藏的条目(H)", F::Show(Show::Hidden)),
        Line,
        own("树状模式(E)", F::Show(Show::Tree)),
        More("展开子文件夹", vec![
            own("展开全部子文件夹(X)", F::Expand(Expand::All)),
            own("展开不同的子目录", F::Expand(Expand::Different)),
            own("展开相同的子目录", F::Expand(Expand::Identical)),
        ]),
        own("收起全部子文件夹(C)", F::Collapse),
        own("包括空文件夹", F::Show(Show::EmptyFolders)),
        Line,
        Run("选择字体(F)...", SelectFont),
        Run("使用默认字体", DefaultFont),
        Line,
        More("交换窗格(A)", vec![
            Run("交换组1与组2", SwapPanes(L, if three { M } else { R })),
            Run("交换组2与组3", SwapPanes(M, R)),
            if three { Run("交换组1与组3", SwapPanes(L, R)) } else { Todo("交换组1与组3") },
        ]),
        Line,
        Run("标签栏(B)", TabBar),
        More("工具栏(T)", vec![
            Run("无(N)", Toolbar(ToolSize::Hidden)),
            Run("小(S)", Toolbar(ToolSize::Small)),
            Run("中(M)", Toolbar(ToolSize::Medium)),
            Run("大(B)", Toolbar(ToolSize::Big)),
            Run("特大(H)", Toolbar(ToolSize::Huge)),
        ]),
        Run("菜单栏(U)", MenuBar),
        own("过滤器栏(Y)", F::FilterBar),
        Run("输出窗格", OutputPane),
        Run("状态栏(S)", StatusBar),
        Line,
        own("比较结果统计(P)...", F::Statistics),
        Line,
        Run("刷新(R)", Refresh),
        own("刷新选中项", F::RefreshSelected),
    ]
}

fn merge() -> Vec<Row> {
    vec![
        own("比较(C)", F::Open),
        Line,
        Run("下一处差异(N)", Next),
        Run("上一处差异(P)", Previous),
        Line,
        Run("第一处差异(F)", First),
        Run("当前差异(C)", Current),
        Run("最后一处差异(L)", Last),
        Line,
        Run("复制到右侧(R)", CopyFrom(L)),
        Run("复制到左侧(E)", CopyFrom(R)),
        Line,
        own("删除(D)", F::DeleteAll),
    ]
}

/// 列表的右键菜单。带数目的写成“处理得了几个 / 选中几个”。
pub fn context(folder: Folder) -> Vec<MenuItem> {
    let counts = folder.counts.get_untracked();
    let writable = folder.read_only.map(|r| !r.get_untracked());
    // 菜单只活一小会儿，每次右键都要新做带数目的文字，换成 'static 会一直漏内存，
    // 所以这几项单独做，其余的走共用的 `items`。
    let numbered = |label: &str, n: usize, command: F| {
        let command = Command::Folder(command);
        let label = format!("{label} ({n} / {})", counts.selected);
        MenuItem::new(label).disabled(!command.enabled(folder.app)).on_select(move || command.run(folder.app))
    };
    let sides = folder.sides();
    let key = |side: Side| match side {
        Side::Left => tr("左侧(L)"),
        Side::Middle => tr("中间(M)"),
        Side::Right => tr("右侧(R)"),
    };
    let every = if folder.three { tr("全部(A)") } else { tr("两侧(B)") };
    // 从每一侧到别的各侧，再到另选的文件夹，一侧一组。
    let transfer = |title: &str, make: fn(Side, Target) -> F| {
        let mut menu = Vec::new();
        for &from in sides {
            for &to in sides.iter().filter(|to| **to != from) {
                let label = fill!("{0}到{1}", [side_name(from), side_name(to)]);
                menu.push(numbered(&label, counts.copies(from, to), make(from, Target::Side(to))));
            }
        }
        menu.push(MenuItem::separator());
        for &from in sides {
            menu.push(numbered(&fill!("{0}到...", [side_name(from)]), counts.exists[from.index()], make(from, Target::Elsewhere)));
        }
        MenuItem::submenu(title, menu)
    };
    let rows = |rows: Vec<Row>| items(rows, folder.app);
    let outside = |side: Side| {
        vec![
            own("用默认程序打开(A)", F::OpenOutside { side, folder: false }),
            own("用外部编辑器打开(E)", F::Edit(side)),
            own("用其他程序打开(W)...", F::OpenWith(side)),
            own("在文件管理器中显示(F)...", F::OpenOutside { side, folder: true }),
        ]
    };
    let deletable = |side: Side| if writable[side.index()] { counts.exists[side.index()] } else { 0 };
    let both = counts.selected.min(sides.iter().map(|s| deletable(*s)).max().unwrap_or(0));
    let mut delete: Vec<MenuItem> = sides.iter().map(|&s| numbered(key(s), deletable(s), F::Delete(s))).collect();
    delete.push(numbered(every, both, F::DeleteAll));
    let crosswise = sides.iter().map(|&s| {
        own(match s {
            Side::Left => tr("左侧的两个条目互相比较"),
            Side::Middle => tr("中间的两个条目互相比较"),
            Side::Right => tr("右侧的两个条目互相比较"),
        }, F::Crosswise(s))
    });
    let crosswise = crosswise.collect();
    let mut packs: Vec<Row> = sides.iter().map(|&s| {
        own(match s {
            Side::Left => tr("左侧(L)..."),
            Side::Middle => tr("中间(M)..."),
            Side::Right => tr("右侧(R)..."),
        }, F::Pack(Pack::Side(s)))
    }).collect();
    packs.push(own(if folder.three { tr("全部(A)...") } else { tr("两侧(B)...") }, F::Pack(Pack::Every)));
    packs.push(own("只要不同的(D)...", F::Pack(Pack::Different)));
    let mut menu = rows(vec![
        own("比较(C)", F::Open),
        own("和改名或移动后的条目比较", F::OpenMoved),
        own("另开窗口比较(W)", F::OpenWindow),
        More("非横向比较", crosswise),
        More("重新比较为(O)", vec![
            own("文本(T)", F::OpenAs(Kind::Text)),
            own("表格(A)", F::OpenAsTable),
            own("二进制(B)", F::OpenAs(Kind::Binary)),
            own("图像(I)", F::OpenAs(Kind::Image)),
            own("网页(W)", F::OpenAs(Kind::Web)),
            own("压缩包(R)", F::OpenArchives),
        ]),
        Line,
    ]);
    menu.push(transfer(tr("复制(Y)"), F::Copy));
    menu.push(transfer(tr("移动(M)"), F::Move));
    menu.push(MenuItem::submenu(tr("删除(D)"), delete));
    let mut paths: Vec<Row> = sides.iter().map(|&s| own(key(s), F::CopyPaths(s))).collect();
    paths.push(own(every, F::CopyAllPaths));
    let mut files: Vec<MenuItem> = sides.iter().map(|&s| numbered(key(s), counts.exists[s.index()], F::CopyFiles(s))).collect();
    files.push(rows(vec![own(every, F::CopyAllFiles)]).remove(0));
    let open = |&side: &Side| {
        let title = match side {
            Side::Left => tr("打开左侧(L)"),
            Side::Middle => tr("打开中间"),
            Side::Right => tr("打开右侧(R)"),
        };
        More(title, outside(side))
    };
    menu.extend(rows(vec![
        own("改名(N)", F::Rename),
        own("隐藏条目(H)", F::Hide),
        Line,
    ]));
    menu.extend(rows(sides.iter().map(open).collect()));
    menu.extend(rows(vec![
        Line,
        More("复制路径(P)", paths),
        own("复制文件名(F)", F::CopyNames),
    ]));
    menu.push(MenuItem::submenu(tr("复制条目"), files));
    menu.extend(rows(vec![
        own("复制整行的各列", F::CopyColumns),
        Line,
        More("Zip(Z)", packs),
        Line,
        own("刷新选中项(S)", F::RefreshSelected),
        Line,
    ]));
    let system = |&side: &Side| {
        own(match side {
            Side::Left => tr("左侧的系统右键菜单"),
            Side::Middle => tr("中间的系统右键菜单"),
            Side::Right => tr("右侧的系统右键菜单"),
        }, F::SystemMenu(side))
    };
    menu.extend(rows(sides.iter().map(system).collect()));
    menu.extend(rows(vec![
        Line,
        own("文件编码(E)...", F::Encoding),
        More("解包插件", with_ask(PluginKind::Unpack)),
        More("预比较插件", with_ask(PluginKind::Prediff)),
        More("对齐插件", with_ask(PluginKind::Align)),
    ]));
    menu
}

/// 选中的文件用哪个插件。
fn with_ask(kind: PluginKind) -> Vec<Row> {
    vec![Row::Plugins(Listed::Choose(kind)), Line, Run("指定...", Command::Plugin(PluginCommand::Ask(kind)))]
}

/// 列标题的右键菜单。
pub fn header_context(folder: Folder) -> Vec<MenuItem> {
    items(vec![own("选择列(C)...", F::Columns)], folder.app)
}
