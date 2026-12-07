use std::ffi::c_void;
use std::path::Path;

use phantom_core::EngineMode;
use serde::{Deserialize, Serialize};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    ChildWindowFromPointEx, EnumWindows, GetAncestor, GetClassNameW, GetClientRect, GetCursorPos,
    GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow,
    IsWindowVisible, RealChildWindowFromPoint, WindowFromPoint, CWP_SKIPINVISIBLE,
    CWP_SKIPTRANSPARENT, GA_ROOT, SW_SHOWNORMAL,
};

use crate::framework::{detect_game_framework, recommend_engine_and_warnings, GameFrameworkHint};
use crate::WindowError;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowInfo {
    pub hwnd: isize,
    pub title: String,
    pub class_name: String,
    pub pid: u32,
    pub exe_name: String,
    pub exe_path: String,
    pub dpi: u32,
    pub client_width: i32,
    pub client_height: i32,
    pub is_minimized: bool,
    pub is_elevated: Option<bool>,
    pub framework_hint: GameFrameworkHint,
    pub recommended_mode: EngineMode,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CursorPickResult {
    pub root_window: WindowInfo,
    pub child_hwnd: isize,
    pub screen_x: i32,
    pub screen_y: i32,
    pub client_x: i32,
    pub client_y: i32,
    pub norm_x: f64,
    pub norm_y: f64,
}

#[inline]
pub fn hwnd_from_raw(raw: isize) -> HWND {
    HWND(raw as *mut c_void)
}

#[inline]
pub fn is_window_alive(raw: isize) -> bool {
    if raw == 0 {
        return false;
    }
    unsafe { IsWindow(hwnd_from_raw(raw)).as_bool() }
}

pub fn is_current_process_elevated() -> bool {
    let pid = unsafe { GetCurrentProcessId() };
    is_pid_elevated(pid).unwrap_or(false)
}

pub fn is_pid_elevated(pid: u32) -> Option<bool> {
    unsafe {
        let proc_handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut token_handle = Default::default();
        let res = OpenProcessToken(proc_handle, TOKEN_QUERY, &mut token_handle);
        if res.is_err() {
            let _ = CloseHandle(proc_handle);
            return None;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            token_handle,
            TokenElevation,
            Some(&mut elevation as *mut _ as *mut c_void),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        );
        let _ = CloseHandle(token_handle);
        let _ = CloseHandle(proc_handle);
        if ok.is_ok() {
            Some(elevation.TokenIsElevated != 0)
        } else {
            None
        }
    }
}

fn read_process_image(pid: u32) -> (String, String) {
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return ("受保护/未知进程".to_string(), String::new());
        };
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(handle);
        if ok.is_err() || len == 0 {
            return ("未知进程".to_string(), String::new());
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        let name = Path::new(&path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown.exe")
            .to_string();
        (name, path)
    }
}

fn read_window_title(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        let copied = GetWindowTextW(hwnd, &mut buf);
        String::from_utf16_lossy(&buf[..copied as usize])
    }
}

fn read_window_class(hwnd: HWND) -> String {
    unsafe {
        let mut buf = vec![0u16; 256];
        let copied = GetClassNameW(hwnd, &mut buf);
        String::from_utf16_lossy(&buf[..copied as usize])
    }
}

pub fn inspect_hwnd(hwnd_raw: isize) -> Result<WindowInfo, WindowError> {
    if !is_window_alive(hwnd_raw) {
        return Err(WindowError::InvalidHwnd(hwnd_raw));
    }
    let hwnd = hwnd_from_raw(hwnd_raw);
    let title = read_window_title(hwnd);
    let class_name = read_window_class(hwnd);

    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    let (exe_name, exe_path) = read_process_image(pid);
    let is_elevated = is_pid_elevated(pid);
    let self_elevated = is_current_process_elevated();

    let mut rect = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut rect);
    }
    let client_width = (rect.right - rect.left).max(0);
    let client_height = (rect.bottom - rect.top).max(0);
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    let is_minimized = unsafe { IsIconic(hwnd).as_bool() };

    let framework_hint = detect_game_framework(&class_name, &exe_name);
    let (recommended_mode, warnings) =
        recommend_engine_and_warnings(framework_hint, self_elevated, is_elevated, is_minimized);

    Ok(WindowInfo {
        hwnd: hwnd_raw,
        title,
        class_name,
        pid,
        exe_name,
        exe_path,
        dpi,
        client_width,
        client_height,
        is_minimized,
        is_elevated,
        framework_hint,
        recommended_mode,
        warnings,
    })
}

pub fn list_visible_windows() -> Result<Vec<WindowInfo>, WindowError> {
    struct EnumCtx {
        self_pid: u32,
        hwnds: Vec<isize>,
    }
    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut EnumCtx);
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == ctx.self_pid {
            return BOOL(1);
        }
        if GetWindowTextLengthW(hwnd) <= 0 {
            return BOOL(1);
        }
        let mut rect = RECT::default();
        if GetClientRect(hwnd, &mut rect).is_ok()
            && !IsIconic(hwnd).as_bool()
            && (rect.right - rect.left <= 0 || rect.bottom - rect.top <= 0)
        {
            return BOOL(1);
        }
        ctx.hwnds.push(hwnd.0 as isize);
        BOOL(1)
    }

    let mut ctx = EnumCtx {
        self_pid: unsafe { GetCurrentProcessId() },
        hwnds: Vec::new(),
    };
    unsafe {
        let _ = EnumWindows(Some(callback), LPARAM(&mut ctx as *mut _ as isize));
    }

    let mut list = Vec::with_capacity(ctx.hwnds.len());
    for raw in ctx.hwnds {
        if let Ok(info) = inspect_hwnd(raw) {
            list.push(info);
        }
    }
    Ok(list)
}

pub fn pick_window_at_cursor() -> Result<CursorPickResult, WindowError> {
    unsafe {
        let mut pt = POINT::default();
        GetCursorPos(&mut pt).map_err(|e| WindowError::Win32(e.to_string()))?;
        let hit = WindowFromPoint(pt);
        if hit.0.is_null() {
            return Err(WindowError::InvalidHwnd(0));
        }
        let root = GetAncestor(hit, GA_ROOT);
        let root_hwnd = if root.0.is_null() { hit } else { root };
        let root_info = inspect_hwnd(root_hwnd.0 as isize)?;

        let mut client_pt = pt;
        let _ = ScreenToClient(root_hwnd, &mut client_pt);
        let norm_x = if root_info.client_width > 0 {
            (client_pt.x as f64 / root_info.client_width as f64).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let norm_y = if root_info.client_height > 0 {
            (client_pt.y as f64 / root_info.client_height as f64).clamp(0.0, 1.0)
        } else {
            0.0
        };

        Ok(CursorPickResult {
            root_window: root_info,
            child_hwnd: hit.0 as isize,
            screen_x: pt.x,
            screen_y: pt.y,
            client_x: client_pt.x,
            client_y: client_pt.y,
            norm_x,
            norm_y,
        })
    }
}

/// 从顶层窗口客户区坐标递归解析最深层的子渲染窗口（穿透 Chromium/Electron/嵌套控件）。
pub fn resolve_child_window_at_client_pos(
    root_hwnd_raw: isize,
    client_x: i32,
    client_y: i32,
) -> (isize, i32, i32) {
    unsafe {
        let mut current = hwnd_from_raw(root_hwnd_raw);
        let mut pt = POINT { x: client_x, y: client_y };
        let _ = ClientToScreen(current, &mut pt);

        for _ in 0..8 {
            let mut local = pt;
            let _ = ScreenToClient(current, &mut local);
            let mut child = ChildWindowFromPointEx(
                current,
                local,
                CWP_SKIPINVISIBLE | CWP_SKIPTRANSPARENT,
            );
            if child.0.is_null() || child == current {
                child = RealChildWindowFromPoint(current, local);
            }
            if child.0.is_null() || child == current {
                return (current.0 as isize, local.x, local.y);
            }
            current = child;
        }
        let mut local = pt;
        let _ = ScreenToClient(current, &mut local);
        (current.0 as isize, local.x, local.y)
    }
}

pub fn relaunch_as_admin() -> Result<(), WindowError> {
    let exe_path = std::env::current_exe().map_err(|e| WindowError::Win32(e.to_string()))?;
    let mut wide_path: Vec<u16> = exe_path.as_os_str().to_string_lossy().encode_utf16().collect();
    wide_path.push(0);
    let verb: Vec<u16> = "runas\0".encode_utf16().collect();

    let hinst = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(wide_path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if (hinst.0 as isize) <= 32 {
        return Err(WindowError::Win32("用户取消 UAC 提权或启动管理员实例失败".to_string()));
    }
    Ok(())
}
