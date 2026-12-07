use phantom_core::{
    BackendCapabilities, BackendHealth, CanonicalKey, CoordSpace, EngineMode, MouseButton,
};
use phantom_window::inspector::hwnd_from_raw;
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, KEYEVENTF_UNICODE, MOUSEEVENTF_ABSOLUTE,
    MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN,
    MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
    MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL, MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT,
    VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN,
};

use crate::{InputBackend, InputError, InputPrimitive, TargetContext};

pub struct SendInputBackend;

impl SendInputBackend {
    pub fn new() -> Self {
        Self
    }

    fn send_one(input: INPUT) -> Result<(), InputError> {
        let sent = unsafe { SendInput(&[input], std::mem::size_of::<INPUT>() as i32) };
        if sent != 1 {
            return Err(InputError::Win32("SendInput 发送返回 0（可能被 UIPI 拦截）".to_string()));
        }
        Ok(())
    }

    fn key_scancode_input(key: CanonicalKey, is_up: bool) -> INPUT {
        let (sc, extended) = key.to_scancode();
        let mut flags = KEYEVENTF_SCANCODE;
        if extended {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        if is_up {
            flags |= KEYEVENTF_KEYUP;
        }
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0),
                    wScan: sc,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    fn normalize_virtual_screen(screen_x: i32, screen_y: i32) -> (i32, i32) {
        unsafe {
            let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
            let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);
            let nx = (((screen_x - vx) as f64) * 65535.0 / (vw - 1).max(1) as f64).round() as i32;
            let ny = (((screen_y - vy) as f64) * 65535.0 / (vh - 1).max(1) as f64).round() as i32;
            (nx.clamp(0, 65535), ny.clamp(0, 65535))
        }
    }

    fn resolve_screen_xy(ctx: &TargetContext, x: f64, y: f64, space: CoordSpace) -> (i32, i32) {
        match space {
            CoordSpace::ScreenPhysical => (x.round() as i32, y.round() as i32),
            CoordSpace::WindowClient | CoordSpace::WindowNormalized => {
                let Some(raw) = ctx.hwnd else {
                    return (x.round() as i32, y.round() as i32);
                };
                let hwnd = hwnd_from_raw(raw);
                let mut pt = if space == CoordSpace::WindowClient {
                    POINT {
                        x: x.round() as i32,
                        y: y.round() as i32,
                    }
                } else {
                    let mut rect = RECT::default();
                    unsafe {
                        let _ = GetClientRect(hwnd, &mut rect);
                    }
                    let w = (rect.right - rect.left).max(1) as f64;
                    let h = (rect.bottom - rect.top).max(1) as f64;
                    POINT {
                        x: (x.clamp(0.0, 1.0) * w).round() as i32,
                        y: (y.clamp(0.0, 1.0) * h).round() as i32,
                    }
                };
                unsafe {
                    let _ = ClientToScreen(hwnd, &mut pt);
                }
                (pt.x, pt.y)
            }
        }
    }
}

impl Default for SendInputBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl InputBackend for SendInputBackend {
    fn mode(&self) -> EngineMode {
        EngineMode::SendInputFallback
    }

    fn capabilities(&self) -> BackendCapabilities {
        BackendCapabilities {
            is_hardware_level: false,
            supports_background: false,
            supports_abs_mouse: true,
            supports_unicode_text: true,
        }
    }

    fn health_check(&self) -> BackendHealth {
        BackendHealth::Ready {
            detail: "SendInput 硬件扫描码模式就绪（仅限当前前台窗口）".to_string(),
        }
    }

    fn send_event(&self, ctx: &TargetContext, ev: &InputPrimitive) -> Result<(), InputError> {
        match *ev {
            InputPrimitive::KeyDown(k) => Self::send_one(Self::key_scancode_input(k, false)),
            InputPrimitive::KeyUp(k) => Self::send_one(Self::key_scancode_input(k, true)),
            InputPrimitive::MouseButtonDown(b) | InputPrimitive::MouseButtonUp(b) => {
                let is_up = matches!(ev, InputPrimitive::MouseButtonUp(_));
                let (flags, data) = match (b, is_up) {
                    (MouseButton::Left, false) => (MOUSEEVENTF_LEFTDOWN, 0),
                    (MouseButton::Left, true) => (MOUSEEVENTF_LEFTUP, 0),
                    (MouseButton::Right, false) => (MOUSEEVENTF_RIGHTDOWN, 0),
                    (MouseButton::Right, true) => (MOUSEEVENTF_RIGHTUP, 0),
                    (MouseButton::Middle, false) => (MOUSEEVENTF_MIDDLEDOWN, 0),
                    (MouseButton::Middle, true) => (MOUSEEVENTF_MIDDLEUP, 0),
                    (MouseButton::X1, false) => (MOUSEEVENTF_XDOWN, 1),
                    (MouseButton::X1, true) => (MOUSEEVENTF_XUP, 1),
                    (MouseButton::X2, false) => (MOUSEEVENTF_XDOWN, 2),
                    (MouseButton::X2, true) => (MOUSEEVENTF_XUP, 2),
                };
                Self::send_one(INPUT {
                    r#type: INPUT_MOUSE,
                    Anonymous: INPUT_0 {
                        mi: MOUSEINPUT {
                            dx: 0,
                            dy: 0,
                            mouseData: data,
                            dwFlags: flags,
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                })
            }
            InputPrimitive::MouseMoveRel { dx, dy } => Self::send_one(INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx,
                        dy,
                        mouseData: 0,
                        dwFlags: MOUSEEVENTF_MOVE,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            }),
            InputPrimitive::MouseMoveAbs { x, y, coord_space } => {
                let (sx, sy) = Self::resolve_screen_xy(ctx, x, y, coord_space);
                let (nx, ny) = Self::normalize_virtual_screen(sx, sy);
                Self::send_one(INPUT {
                    r#type: INPUT_MOUSE,
                    Anonymous: INPUT_0 {
                        mi: MOUSEINPUT {
                            dx: nx,
                            dy: ny,
                            mouseData: 0,
                            dwFlags: MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                })
            }
            InputPrimitive::MouseWheel { delta_x, delta_y } => {
                if delta_y != 0 {
                    Self::send_one(INPUT {
                        r#type: INPUT_MOUSE,
                        Anonymous: INPUT_0 {
                            mi: MOUSEINPUT {
                                dx: 0,
                                dy: 0,
                                mouseData: delta_y as u32,
                                dwFlags: MOUSEEVENTF_WHEEL,
                                time: 0,
                                dwExtraInfo: 0,
                            },
                        },
                    })?;
                }
                if delta_x != 0 {
                    Self::send_one(INPUT {
                        r#type: INPUT_MOUSE,
                        Anonymous: INPUT_0 {
                            mi: MOUSEINPUT {
                                dx: 0,
                                dy: 0,
                                mouseData: delta_x as u32,
                                dwFlags: MOUSEEVENTF_HWHEEL,
                                time: 0,
                                dwExtraInfo: 0,
                            },
                        },
                    })?;
                }
                Ok(())
            }
            InputPrimitive::TextChar(ch) => {
                let down = INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: VIRTUAL_KEY(0),
                            wScan: ch,
                            dwFlags: KEYEVENTF_UNICODE,
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                };
                let up = INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: VIRTUAL_KEY(0),
                            wScan: ch,
                            dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                };
                Self::send_one(down)?;
                Self::send_one(up)
            }
        }
    }

    fn release_all(&self, _ctx: &TargetContext) -> Result<(), InputError> {
        Ok(())
    }
}
