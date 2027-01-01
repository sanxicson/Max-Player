//! Small Win32 helpers for embedding engine-owned video windows.
//!
//! Both mpv (`--wid`) and VLC (`--drawable-hwnd`) create their video output as
//! a child of the Max Player main window. The Tauri WebView is transparent and
//! kept above that child, which lets the HTML interface draw controls and
//! panels on top of the native video surface.

#![cfg(windows)]

use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GetClientRect, GetParent, GetWindowLongPtrW, GetWindowThreadProcessId,
    IsWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_STYLE, HWND_BOTTOM, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE, WS_CLIPCHILDREN,
};

fn hwnd_from_isize(v: isize) -> HWND {
    HWND(v as *mut core::ffi::c_void)
}

pub fn is_window(hwnd: isize) -> bool {
    if hwnd == 0 {
        return false;
    }
    unsafe { IsWindow(hwnd_from_isize(hwnd)).as_bool() }
}

/// Ensure the host window clips child painting. libvlc recommends this for
/// embedded HWNDs and it also avoids mpv flicker during window resizes.
pub fn ensure_clip_children(hwnd: isize) {
    if !is_window(hwnd) {
        return;
    }
    unsafe {
        let h = hwnd_from_isize(hwnd);
        let style = GetWindowLongPtrW(h, GWL_STYLE);
        let new_style = style | (WS_CLIPCHILDREN.0 as isize);
        if new_style != style {
            SetWindowLongPtrW(h, GWL_STYLE, new_style);
        }
    }
}

struct EnumCtx {
    main: HWND,
    pid: u32,
    visible: bool,
    matched: usize,
}

unsafe extern "system" fn enum_child_proc(hwnd: HWND, lparam: LPARAM) -> windows::Win32::Foundation::BOOL {
    let ctx = &mut *(lparam.0 as *mut EnumCtx);
    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid as *mut u32));
    if pid == ctx.pid {
        // Only operate on direct children. Deeper windows belong to engine
        // internals (menus, dialogs, sub-windows) and must be left alone.
        if let Ok(parent) = GetParent(hwnd) {
            if parent == ctx.main {
                ctx.matched += 1;
                if ctx.visible {
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    let _ = SetWindowPos(
                        hwnd,
                        HWND_BOTTOM,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                    );
                } else {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
            }
        }
    }
    windows::Win32::Foundation::BOOL(1)
}

/// Show/hide and lower all direct child windows owned by `pid`.
/// Returns the number of windows touched.
pub fn set_engine_windows(hwnd: isize, pid: u32, visible: bool) -> usize {
    if !is_window(hwnd) || pid == 0 {
        return 0;
    }
    let main = hwnd_from_isize(hwnd);
    let mut ctx = EnumCtx {
        main,
        pid,
        visible,
        matched: 0,
    };
    unsafe {
        let _ = EnumChildWindows(
            main,
            Some(enum_child_proc),
            LPARAM(&mut ctx as *mut EnumCtx as isize),
        );
    }
    ctx.matched
}

/// Size of the host window's client area, used for diagnostics.
#[allow(dead_code)]
pub fn client_size(hwnd: isize) -> (i32, i32) {
    if !is_window(hwnd) {
        return (0, 0);
    }
    let mut rect = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd_from_isize(hwnd), &mut rect);
    }
    (rect.right - rect.left, rect.bottom - rect.top)
}
