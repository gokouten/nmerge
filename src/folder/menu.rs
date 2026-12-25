//! 文件夹对比的菜单，结构、顺序和文字照 WinMerge。没做的列出来但不可选。

use nmerge_core::Side;
use nsh_core::element::desktop::MenuItem;

use super::{Expand, Folder, FolderCommand as F, Show, actions::Target};
use crate::{
    command::Command::{self, *},
    menu::{Row::{self, Line, More, Recent, Run, Todo}, items, todo, window},
    ui::tool_button::ToolSize,
};

const L: Side = Side::Left;
const R: Side = Side::Right;

fn own(label: &'static str, command: F) -> Row {
    Run(label, Command::Folder(command))
}

pub fn menu_bar() -> Vec<Row> {
    vec![
        More("文件(F)", file()),
        More("编辑(E)", vec![Run("全选(A)", SelectAll), Line, Run("选项(O)...", Options)]),
        More("视图(V)", view()),
        More("合并(M)", merge()),
        More("工具(T)", vec![
            own("选择列(C)...", F::Columns),
            own("过滤器(F)...", F::Filters),
            Run("生成补丁(G)...", GeneratePatch),
            Run("生成报告(R)...", GenerateReport),
        ]),
        More("插件(P)", todo(&["经解包插件编辑(U)...", "插件设置(L)...", "重新读取插件(R)"])),
        More("窗口(W)", window()),
        More("帮助(H)", vec![Todo("nmerge 帮助(W)"), Run("关于 nmerge(A)...", About)]),
    ]
}

fn file() -> Vec<Row> {
    let kinds = ["表格(T)", "二进制(B)", "图像(I)", "网页(W)", "文件夹(F)"];
    let mut new = vec![Run("文本(T)", New)];
    new.extend(todo(&kinds));
    let mut new3 = todo(&["文本(T)"]);
    new3.extend(todo(&kinds));
    vec![
        More("新建(N)", new),
        More("新建三路比较", new3),
        Run("打开(O)...", Open),
        Todo("打开带冲突的文件(T)..."),
        Run("打开剪贴板(L)", OpenClipboard),
        Line,
        Todo("打开工程(J)..."),
        Todo("保存工程(V)..."),
        Line,
        More("只读(R)", vec![
            Run("左侧只读(E)", ReadOnly(L)),
            Todo("中间只读(I)"),
            Run("右侧只读(G)", ReadOnly(R)),
        ]),
        Line,
        Todo("文件编码(F)..."),
        Line,
        More("最近比较过的(I)", vec![Recent]),
        Line,
        Run("退出(X)", Exit),
    ]
}

fn view() -> Vec<Row> {
    let compare3 = [
        "显示左侧和中间不同项",
        "显示左侧和右侧不同项",
        "显示中间和右侧不同项",
        "包括只缺左侧的条目",
        "包括只缺中间的条目",
        "包括只缺右侧的条目",
    ];
    vec![
        own("包括相同的条目(I)", F::Show(Show::Identical)),
        own("包括不同的条目(D)", F::Show(Show::Different)),
        own("显示仅左侧的项(L)", F::Show(Show::LeftOnly)),
        Todo("显示仅中间的项"),
        own("显示仅右侧的项(R)", F::Show(Show::RightOnly)),
        own("包括跳过的条目(K)", F::Show(Show::Skipped)),
        own("包括二进制文件(N)", F::Show(Show::Binaries)),
        More("三路比较", todo(&compare3)),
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
            Run("交换左右窗格", SwapPanes(L, R)),
            Todo("交换组2与组3"),
            Todo("交换组1与组3"),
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
        Todo("菜单栏(U)"),
        Todo("显示过滤器栏(Y)"),
        Todo("输出窗格"),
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
        own("删除(D)", F::DeleteBoth),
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
    let [left, right] = counts.exists;
    let transfer = |title: &str, make: fn(Side, Target) -> F| {
        MenuItem::submenu(title, vec![
            numbered("左侧到右侧(R)", counts.copies[0], make(L, Target::OtherSide)),
            numbered("右侧到左侧(L)", counts.copies[1], make(R, Target::OtherSide)),
            MenuItem::separator(),
            numbered("左侧到(E)...", left, make(L, Target::Elsewhere)),
            numbered("右侧到(I)...", right, make(R, Target::Elsewhere)),
        ])
    };
    let rows = |rows: Vec<Row>| items(rows, folder.app);
    let outside = |side: Side| {
        vec![
            own("用默认程序打开(A)", F::OpenOutside { side, folder: false }),
            Todo("用外部编辑器打开(E)"),
            Todo("用其他程序打开(W)..."),
            own("在文件管理器中显示(F)...", F::OpenOutside { side, folder: true }),
        ]
    };
    let kinds = ["文本(T)", "表格(A)", "二进制(B)", "图像(I)", "网页(W)"];
    let deletable = |side: usize, n: usize| if writable[side] { n } else { 0 };
    let both = counts.selected.min(deletable(0, left).max(deletable(1, right)));
    let mut menu = rows(vec![
        own("比较(C)", F::Open),
        Todo("和改名或移动后的条目比较"),
        Todo("另开窗口比较(W)"),
        More("非横向比较", todo(&["第一个左侧条目与第二个左侧条目比较", "第一个右侧条目与第二个右侧条目比较"])),
        More("重新比较为(O)", todo(&kinds)),
        Line,
    ]);
    menu.push(transfer("复制(Y)", F::Copy));
    menu.push(transfer("移动(M)", F::Move));
    menu.push(MenuItem::submenu("删除(D)", vec![
        numbered("左侧(L)", deletable(0, left), F::Delete(L)),
        numbered("右侧(R)", deletable(1, right), F::Delete(R)),
        numbered("两侧(B)", both, F::DeleteBoth),
    ]));
    menu.extend(rows(vec![
        own("改名(N)", F::Rename),
        own("隐藏条目(H)", F::Hide),
        Line,
        More("打开左侧(L)", outside(L)),
        More("打开右侧(R)", outside(R)),
        Line,
        More("复制路径(P)", vec![
            own("左侧(L)", F::CopyPaths(L)),
            own("右侧(R)", F::CopyPaths(R)),
            own("两侧(B)", F::CopyBothPaths),
        ]),
        own("复制文件名(F)", F::CopyNames),
        More("复制条目", todo(&["左侧(L)", "右侧(R)", "两侧(B)"])),
        own("复制整行的各列", F::CopyColumns),
        Line,
        More("Zip(Z)", todo(&["左侧(L)...", "右侧(R)...", "两侧(B)...", "仅差异(D)..."])),
        Line,
        own("刷新选中项(S)", F::RefreshSelected),
        Line,
        Todo("左侧的系统右键菜单"),
        Todo("右侧的系统右键菜单"),
        Line,
        Todo("文件编码(E)..."),
    ]));
    menu
}

/// 列标题的右键菜单。
pub fn header_context(folder: Folder) -> Vec<MenuItem> {
    items(vec![own("选择列(C)...", F::Columns)], folder.app)
}
