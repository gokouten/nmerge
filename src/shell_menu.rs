//! Windows 资源管理器里右键点文件时的那个菜单。

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    ptr::null_mut,
    sync::{Mutex, OnceLock, mpsc},
};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        System::{LibraryLoader::GetModuleHandleW, Ole::OleInitialize},
        UI::{
            Input::KeyboardAndMouse::{GetKeyState, VK_SHIFT},
            Shell::{
                BHID_SFUIObject, CMF_EXTENDEDVERBS, CMF_NORMAL, CMIC_MASK_PTINVOKE, CMINVOKECOMMANDINFOEX, Common::ITEMIDLIST,
                IContextMenu, IContextMenu2, IContextMenu3, ILFree, SEE_MASK_UNICODE, SHCreateShellItemArrayFromIDLists, SHParseDisplayName,
            },
            WindowsAndMessaging::*,
        },
    },
    core::{HSTRING, Interface, PCSTR, PCWSTR, Result, w},
};
use nmerge_core::lang::tr;

/// 菜单里的编号从这里开始；0 表示没有选。
const FIRST: u32 = 1;
const SHOW: u32 = WM_APP;

type Answer = std::result::Result<(), String>;
type Request = (Vec<PathBuf>, mpsc::Sender<Answer>);

thread_local! {
    /// 正开着的菜单。它的子菜单、图标要靠窗口消息现画。
    static OPEN: RefCell<Option<IContextMenu>> = const { RefCell::new(None) };
}

/// 等着弹菜单的一批文件。
static WAITING: Mutex<Option<Request>> = Mutex::new(None);

/// 在鼠标那里弹出 `paths` 的系统菜单，等到选完才返回，所以不要在界面线程里调用。
pub fn show(paths: Vec<PathBuf>) -> Answer {
    // 系统不给不同文件夹里的几个文件合成一个菜单。
    if paths.iter().any(|p| p.parent() != paths[0].parent()) {
        return Err(tr("选中的文件不在同一个文件夹里，系统没有它们共同的菜单。").to_owned());
    }
    let window = window()?;
    let (answer, answered) = mpsc::channel();
    *WAITING.lock().unwrap_or_else(|e| e.into_inner()) = Some((paths, answer));
    // SAFETY: 窗口一直开到程序退出。
    unsafe { PostMessageW(Some(HWND(window as *mut _)), SHOW, WPARAM(0), LPARAM(0)) }.map_err(|e| e.message())?;
    answered.recv().map_err(|e| e.to_string())?
}

/// 系统菜单要有自己的线程和窗口。选了“属性”以后，那个对话框还要这个线程收消息，所以线程不结束。
fn window() -> std::result::Result<isize, String> {
    static WINDOW: OnceLock<std::result::Result<isize, String>> = OnceLock::new();
    WINDOW
        .get_or_init(|| {
            let (made, window) = mpsc::channel();
            std::thread::spawn(move || {
                let opened = create();
                let _ = made.send(opened.as_ref().map(|w| w.0 as isize).map_err(|e| e.message()));
                if opened.is_ok() {
                    let mut message = MSG::default();
                    // SAFETY: `message` 在整个循环里都有效。
                    while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
                        unsafe {
                            let _ = TranslateMessage(&message);
                            DispatchMessageW(&message);
                        }
                    }
                }
            });
            window.recv().map_err(|e| e.to_string())?
        })
        .clone()
}

/// 一个看不见的窗口。
fn create() -> Result<HWND> {
    let name = w!("nmerge system menu");
    // SAFETY: 名字是静态的；`answer` 的签名符合要求。
    unsafe {
        OleInitialize(None)?;
        let module = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(answer), hInstance: module, lpszClassName: name, ..Default::default() });
        CreateWindowExW(WS_EX_TOOLWINDOW, name, PCWSTR::null(), WS_POPUP, 0, 0, 0, 0, None, None, Some(module), None)
    }
}

unsafe extern "system" fn answer(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        SHOW => {
            let request = WAITING.lock().unwrap_or_else(|e| e.into_inner()).take();
            if let Some((paths, done)) = request {
                let _ = done.send(pop_up(window, &paths).map_err(|e| e.message()));
            }
            return LRESULT(0);
        }
        WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR => {
            // 处理的时候可能又来消息，所以先把菜单取出来再调用。
            let open = OPEN.with_borrow(Clone::clone);
            let mut result = LRESULT(0);
            // SAFETY: 参数原样转交。
            let taken = open.is_some_and(|menu| unsafe {
                if let Ok(menu) = menu.cast::<IContextMenu3>() {
                    menu.HandleMenuMsg2(message, w, l, Some(&mut result)).is_ok()
                } else if let Ok(menu) = menu.cast::<IContextMenu2>() {
                    menu.HandleMenuMsg(message, w, l).is_ok()
                } else {
                    false
                }
            });
            if taken {
                return result;
            }
        }
        _ => {}
    }
    // SAFETY: 参数原样转交。
    unsafe { DefWindowProcW(window, message, w, l) }
}

/// 用完就释放的菜单。
struct Popup(HMENU);

impl Drop for Popup {
    fn drop(&mut self) {
        // SAFETY: 菜单是自己建的，只在这里释放。
        let _ = unsafe { DestroyMenu(self.0) };
    }
}

/// 问系统这些文件的菜单里有什么。
fn ask(paths: &[PathBuf], extended: bool) -> Result<(IContextMenu, Popup)> {
    let ids = paths.iter().map(|p| Id::of(p)).collect::<Result<Vec<_>>>()?;
    let list: Vec<*const ITEMIDLIST> = ids.iter().map(|i| i.0.cast_const()).collect();
    // SAFETY: 编号在调用期间都没有释放。
    unsafe {
        let menu: IContextMenu = SHCreateShellItemArrayFromIDLists(&list)?.BindToHandler(None, &BHID_SFUIObject)?;
        let popup = Popup(CreatePopupMenu()?);
        let flags = if extended { CMF_NORMAL | CMF_EXTENDEDVERBS } else { CMF_NORMAL };
        menu.QueryContextMenu(popup.0, 0, FIRST, 0x7fff, flags).ok()?;
        Ok((menu, popup))
    }
}

/// 系统给一个路径编的号。
struct Id(*mut ITEMIDLIST);

impl Id {
    fn of(path: &Path) -> Result<Id> {
        let path = std::path::absolute(path)?;
        let mut id = null_mut();
        // SAFETY: `id` 在调用期间有效。
        unsafe { SHParseDisplayName(&HSTRING::from(path.as_path()), None, &mut id, 0, None)? };
        Ok(Id(id))
    }
}

impl Drop for Id {
    fn drop(&mut self) {
        // SAFETY: 编号由 `SHParseDisplayName` 分配，只在这里释放。
        unsafe { ILFree(Some(self.0)) };
    }
}

fn pop_up(window: HWND, paths: &[PathBuf]) -> Result<()> {
    // SAFETY: 各个指针在调用期间都有效。
    unsafe {
        let (menu, popup) = ask(paths, GetKeyState(VK_SHIFT.0.into()) < 0)?;
        let mut at = POINT::default();
        GetCursorPos(&mut at)?;
        OPEN.set(Some(menu.clone()));
        // 窗口不在最前面的话，点别处时菜单不会收起来。
        let before = GetForegroundWindow();
        let _ = SetForegroundWindow(window);
        let chosen = TrackPopupMenuEx(popup.0, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, at.x, at.y, window, None).0 as u32;
        let _ = SetForegroundWindow(before);
        OPEN.set(None);
        if chosen < FIRST {
            return Ok(());
        }
        // 编号当作指针传，低 16 位有效。
        let verb = (chosen - FIRST) as usize;
        let command = CMINVOKECOMMANDINFOEX {
            cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
            fMask: SEE_MASK_UNICODE | CMIC_MASK_PTINVOKE,
            hwnd: before,
            lpVerb: PCSTR(verb as *const u8),
            lpVerbW: PCWSTR(verb as *const u16),
            nShow: SW_SHOWNORMAL.0,
            ptInvoke: at,
            ..Default::default()
        };
        // 用户在确认框里点“取消”也算出错，不必再说一遍。
        let _ = menu.InvokeCommand((&raw const command).cast());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 菜单不弹出来，只看里面有东西。
    #[test]
    fn the_system_has_a_menu_for_files() {
        // SAFETY: 这个线程只在这里用。
        unsafe { OleInitialize(None) }.unwrap();
        let files = [PathBuf::from("Cargo.toml"), PathBuf::from("README.md")];
        for files in [&files[..1], &files] {
            let (_, popup) = ask(files, false).unwrap_or_else(|e| panic!("{files:?}：{e}"));
            assert!(unsafe { GetMenuItemCount(Some(popup.0)) } > 2);
        }
        assert!(ask(&[PathBuf::from("没有这个文件")], false).is_err());
        assert!(show(vec!["Cargo.toml".into(), "src/lib.rs".into()]).is_err());
    }
}
