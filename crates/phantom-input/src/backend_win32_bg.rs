use parking_lot::Mutex;
use phantom_core::{
    BackendCapabilities, BackendHealth, CanonicalKey, CoordSpace, EngineMode, MouseButton,
};
use phantom_window::inspector::{hwnd_from_raw, is_window_alive, resolve_child_window_at_client_pos};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, MapVirtualKeyExW, MAPVK_VK_TO_VSC_EX,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetWindowThreadProcessId, PostMessageW, WA_ACTIVE, WM_ACTIVATE, WM_CHAR,
    WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP,
    WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_XBUTTONDOWN,
    WM_XBUTTONUP,
};

use crate::lparam::{build_key_lparam, pack_point_lparam};
use crate::{InputBackend, InputError, InputPrimitive, TargetContext};

const MK_LBUTTON_FLAG: usize = 0x0001;
const MK_RBUTTON_FLAG: usize = 0x0002;
const MK_MBUTTON_FLAG: usize = 0x0010;
const MK_XBUTTON1_FLAG: usize = 0x0020;
const MK_XBUTTON2_FLAG: usize = 0x0040;
const XBUTTON1_ID: usize = 0x0001;
const XBUTTON2_ID: usize = 0x0002;

pub struct Win32BackgroundBackend {
    last_client_pos: Mutex<(i32, i32)>,
}

impl Win32BackgroundBackend {
    pub fn new() -> Self {
        Self {
            last_client_pos: Mutex::new((0, 0)),
        }
    }

    fn require_hwnd(ctx: &TargetContext) -> Result<HWND, InputError> {
        let raw = ctx.hwnd.ok_or(InputError::InvalidTargetWindow(0))?;
        if !is_window_alive(raw) {
            return Err(InputError::InvalidTargetWindow(raw));
        }
        Ok(hwnd_from_raw(raw))
    }

    fn to_client_coords(hwnd: HWND, x: f64, y: f64, space: CoordSpace) -> (i32, i32) {
        unsafe {
            match space {
                CoordSpace::WindowClient => (x.round() as i32, y.round() as i32),
                CoordSpace::ScreenPhysical => {
                    let mut pt = POINT {
                        x: x.round() as i32,
                        y: y.round() as i32,
                    };
                    let _ = ScreenToClient(hwnd, &mut pt);
                    (pt.x, pt.y)
                }
                CoordSpace::WindowNormalized => {
                    let mut rect = RECT::default();
                    let _ = GetClientRect(hwnd, &mut rect);
                    let w = (rect.right - rect.left).max(1) as f64;
                    let h = (rect.bottom - rect.top).max(1) as f64;
                    ((x.clamp(0.0, 1.0) * w).round() as i32, (y.clamp(0.0, 1.0) * h).round() as i32)
                }
            }
        }
    }

    fn post_key(hwnd: HWND, key: CanonicalKey, is_up: bool) -> Result<(), InputError> {
        let vk = key.to_vk();
        let (fallback_sc, fallback_ext) = key.to_scancode();
        unsafe {
            let tid = GetWindowThreadProcessId(hwnd, None);
            let hkl = GetKeyboardLayout(tid);
            let mapped = MapVirtualKeyExW(vk as u32, MAPVK_VK_TO_VSC_EX, hkl);
            let (sc, ext) = if mapped != 0 {
                let sc = (mapped & 0xFF) as u16;
                let is_ext = ((mapped >> 8) & 0xFF) == 0xE0 || fallback_ext;
                (sc, is_ext)
            } else {
                (fallback_sc, fallback_ext)
            };
            let lp = build_key_lparam(sc, ext, is_up, false);
            let msg = if is_up { WM_KEYUP } else { WM_KEYDOWN };
            PostMessageW(hwnd, msg, WPARAM(vk as usize), LPARAM(lp))
                .map_err(|e| InputError::Win32(format!("PostMessageW 键盘消息失败: {e}")))
        }
    }
}

impl Default for Win32BackgroundBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl InputBackend for Win32BackgroundBackend {
    fn mode(&self) -> EngineMode {
        EngineMode::Win32Background
    }

    fn capabilities(&self) -> BackendCapabilities {
        BackendCapabilities {
            is_hardware_level: false,
            supports_background: true,
            supports_abs_mouse: true,
            supports_unicode_text: true,
        }
    }

    fn health_check(&self) -> BackendHealth {
        BackendHealth::Ready {
            detail: "Win32 后台消息引擎就绪（支持子窗口穿透与扫描码 lParam）".to_string(),
        }
    }

    fn prepare_target(&self, ctx: &TargetContext) -> Result<(), InputError> {
        let hwnd = Self::require_hwnd(ctx)?;
        if ctx.spoof_activate {
            unsafe {
                let _ = PostMessageW(hwnd, WM_ACTIVATE, WPARAM(WA_ACTIVE as usize), LPARAM(0));
            }
        }
        Ok(())
    }

    fn send_event(&self, ctx: &TargetContext, ev: &InputPrimitive) -> Result<(), InputError> {
        let root = Self::require_hwnd(ctx)?;
        match *ev {
            InputPrimitive::KeyDown(k) => Self::post_key(root, k, false),
            InputPrimitive::KeyUp(k) => Self::post_key(root, k, true),
            InputPrimitive::MouseMoveAbs { x, y, coord_space } => {
                let (cx, cy) = Self::to_client_coords(root, x, y, coord_space);
                *self.last_client_pos.lock() = (cx, cy);
                let (child_raw, lx, ly) = resolve_child_window_at_client_pos(root.0 as isize, cx, cy);
                unsafe {
                    PostMessageW(
                        hwnd_from_raw(child_raw),
                        WM_MOUSEMOVE,
                        WPARAM(0),
                        LPARAM(pack_point_lparam(lx, ly)),
                    )
                    .map_err(|e| InputError::Win32(e.to_string()))
                }
            }
            InputPrimitive::MouseMoveRel { dx, dy } => {
                let (cx, cy) = {
                    let mut pos = self.last_client_pos.lock();
                    pos.0 += dx;
                    pos.1 += dy;
                    *pos
                };
                let (child_raw, lx, ly) = resolve_child_window_at_client_pos(root.0 as isize, cx, cy);
                unsafe {
                    PostMessageW(
                        hwnd_from_raw(child_raw),
                        WM_MOUSEMOVE,
                        WPARAM(0),
                        LPARAM(pack_point_lparam(lx, ly)),
                    )
                    .map_err(|e| InputError::Win32(e.to_string()))
                }
            }
            InputPrimitive::MouseButtonDown(btn) | InputPrimitive::MouseButtonUp(btn) => {
                let is_up = matches!(ev, InputPrimitive::MouseButtonUp(_));
                let (cx, cy) = *self.last_client_pos.lock();
                let (child_raw, lx, ly) = resolve_child_window_at_client_pos(root.0 as isize, cx, cy);
                let (msg, wparam) = match (btn, is_up) {
                    (MouseButton::Left, false) => (WM_LBUTTONDOWN, MK_LBUTTON_FLAG),
                    (MouseButton::Left, true) => (WM_LBUTTONUP, 0),
                    (MouseButton::Right, false) => (WM_RBUTTONDOWN, MK_RBUTTON_FLAG),
                    (MouseButton::Right, true) => (WM_RBUTTONUP, 0),
                    (MouseButton::Middle, false) => (WM_MBUTTONDOWN, MK_MBUTTON_FLAG),
                    (MouseButton::Middle, true) => (WM_MBUTTONUP, 0),
                    (MouseButton::X1, false) => (WM_XBUTTONDOWN, (XBUTTON1_ID << 16) | MK_XBUTTON1_FLAG),
                    (MouseButton::X1, true) => (WM_XBUTTONUP, XBUTTON1_ID << 16),
                    (MouseButton::X2, false) => (WM_XBUTTONDOWN, (XBUTTON2_ID << 16) | MK_XBUTTON2_FLAG),
                    (MouseButton::X2, true) => (WM_XBUTTONUP, XBUTTON2_ID << 16),
                };
                unsafe {
                    PostMessageW(
                        hwnd_from_raw(child_raw),
                        msg,
                        WPARAM(wparam),
                        LPARAM(pack_point_lparam(lx, ly)),
                    )
                    .map_err(|e| InputError::Win32(e.to_string()))
                }
            }
            InputPrimitive::MouseWheel { delta_x, delta_y } => {
                // 坑点修正：WM_MOUSEWHEEL 的 lParam 必须为屏幕绝对坐标
                let (cx, cy) = *self.last_client_pos.lock();
                let (child_raw, lx, ly) = resolve_child_window_at_client_pos(root.0 as isize, cx, cy);
                let target = hwnd_from_raw(child_raw);
                let mut screen_pt = POINT { x: lx, y: ly };
                unsafe {
                    let _ = ClientToScreen(target, &mut screen_pt);
                    if delta_y != 0 {
                        let wp = ((delta_y as i16 as u16) as usize) << 16;
                        PostMessageW(
                            target,
                            WM_MOUSEWHEEL,
                            WPARAM(wp),
                            LPARAM(pack_point_lparam(screen_pt.x, screen_pt.y)),
                        )
                        .map_err(|e| InputError::Win32(e.to_string()))?;
                    }
                    if delta_x != 0 {
                        let wp = ((delta_x as i16 as u16) as usize) << 16;
                        PostMessageW(
                            target,
                            WM_MOUSEHWHEEL,
                            WPARAM(wp),
                            LPARAM(pack_point_lparam(screen_pt.x, screen_pt.y)),
                        )
                        .map_err(|e| InputError::Win32(e.to_string()))?;
                    }
                }
                Ok(())
            }
            InputPrimitive::TextChar(ch) => unsafe {
                PostMessageW(root, WM_CHAR, WPARAM(ch as usize), LPARAM(1))
                    .map_err(|e| InputError::Win32(e.to_string()))
            },
        }
    }

    fn release_all(&self, _ctx: &TargetContext) -> Result<(), InputError> {
        Ok(())
    }
}
