//! Keep system caption gestures on the Windows path, separate from paper tab drags.
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
type Proc = unsafe extern "system" fn(isize, u32, usize, isize, usize, usize) -> isize;
#[link(name = "comctl32")]
unsafe extern "system" {
    fn SetWindowSubclass(h: isize, callback: Proc, id: usize, data: usize) -> i32;
    fn RemoveWindowSubclass(h: isize, callback: Proc, id: usize) -> i32;
    fn DefSubclassProc(h: isize, msg: u32, wp: usize, lp: isize) -> isize;
}
#[link(name = "user32")]
unsafe extern "system" {
    fn DefWindowProcW(h: isize, msg: u32, wp: usize, lp: isize) -> isize;
    fn IsZoomed(h: isize) -> i32;
    fn PostMessageW(h: isize, msg: u32, wp: usize, lp: isize) -> i32;
}
const HTCAPTION: usize = 2;
const WM_NCLBUTTONDOWN: u32 = 0xa1;
const WM_NCLBUTTONDBLCLK: u32 = 0xa3;
const WM_NCDESTROY: u32 = 0x82;
const WM_SYSCOMMAND: u32 = 0x112;
const SC_MAXIMIZE: usize = 0xf030;
const SC_RESTORE: usize = 0xf120;
unsafe extern "system" fn caption(
    h: isize,
    msg: u32,
    wp: usize,
    lp: isize,
    id: usize,
    _: usize,
) -> isize {
    // No Rust state is retained. The procedure is installed and removed on the owner thread.
    unsafe {
        match (msg, wp) {
            (WM_NCLBUTTONDOWN, HTCAPTION) => return DefWindowProcW(h, msg, wp, lp),
            (WM_NCLBUTTONDBLCLK, HTCAPTION) => {
                PostMessageW(
                    h,
                    WM_SYSCOMMAND,
                    if IsZoomed(h) != 0 {
                        SC_RESTORE
                    } else {
                        SC_MAXIMIZE
                    },
                    0,
                );
                return 0;
            }
            (WM_NCDESTROY, _) => {
                RemoveWindowSubclass(h, caption, id);
            }
            _ => {}
        }
        DefSubclassProc(h, msg, wp, lp)
    }
}
pub fn install(w: &gpui::Window) {
    if let Ok(handle) = HasWindowHandle::window_handle(w) {
        if let RawWindowHandle::Win32(h) = handle.as_raw() {
            if unsafe { SetWindowSubclass(h.hwnd.get(), caption, 1, 0) } == 0 {
                eprintln!(
                    "Cannot install native caption handling: {}",
                    std::io::Error::last_os_error()
                );
            }
        }
    }
}

