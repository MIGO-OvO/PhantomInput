use std::ffi::c_void;

use parking_lot::Mutex;
use phantom_core::{
    BackendCapabilities, BackendHealth, CanonicalKey, CoordSpace, EngineMode, MouseButton,
};
use phantom_window::inspector::hwnd_from_raw;
use windows::core::{GUID, PCWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
    SetupDiGetDeviceInterfaceDetailW, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT,
    SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W,
};
use windows::Win32::Foundation::{
    CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE, POINT, RECT,
};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN,
};

use crate::{InputBackend, InputError, InputPrimitive, TargetContext};

/// 与 `drivers/vhf-umdf2/PhantomVhf.h` 完全对齐的设备接口 GUID。
pub const PHANTOM_VHF_GUID: GUID = GUID::from_u128(0xA7E4C910_5B3F_4D28_9A11_3F8E0C2D1001);

pub const IOCTL_PHANTOM_SUBMIT_KBD: u32 = 0x0022_2004;
pub const IOCTL_PHANTOM_SUBMIT_MOUSE_REL: u32 = 0x0022_2008;
pub const IOCTL_PHANTOM_SUBMIT_MOUSE_ABS: u32 = 0x0022_200C;
pub const IOCTL_PHANTOM_RELEASE_ALL: u32 = 0x0022_2010;

/// Report ID 1：标准 HID 6KRO 键盘输入报告（9 字节）。
#[repr(C, packed)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VhfKeyboardReport {
    pub report_id: u8,
    pub modifiers: u8,
    pub reserved: u8,
    pub keys: [u8; 6],
}

/// Report ID 2：相对鼠标输入报告（7 字节）。
#[repr(C, packed)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VhfRelMouseReport {
    pub report_id: u8,
    pub buttons: u8,
    pub dx: i16,
    pub dy: i16,
    pub wheel: i8,
}

/// Report ID 3：绝对坐标指针报告（0..32767，6 字节）。
#[repr(C, packed)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VhfAbsMouseReport {
    pub report_id: u8,
    pub buttons: u8,
    pub abs_x: u16,
    pub abs_y: u16,
}

#[derive(Default)]
struct VhfHidState {
    modifiers: u8,
    keys: [u8; 6],
    buttons: u8,
    handle: Option<isize>,
}

impl Drop for VhfHidState {
    fn drop(&mut self) {
        if let Some(raw) = self.handle.take() {
            unsafe {
                let _ = CloseHandle(HANDLE(raw as *mut c_void));
            }
        }
    }
}

pub struct VhfBackend {
    state: Mutex<VhfHidState>,
}

impl VhfBackend {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(VhfHidState::default()),
        }
    }

    pub fn find_device_path() -> Option<Vec<u16>> {
        unsafe {
            let dev_info = SetupDiGetClassDevsW(
                Some(&PHANTOM_VHF_GUID),
                PCWSTR::null(),
                None,
                DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
            )
            .ok()?;

            let mut iface_data = SP_DEVICE_INTERFACE_DATA {
                cbSize: std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
                ..Default::default()
            };

            let ok = SetupDiEnumDeviceInterfaces(
                dev_info,
                None,
                &PHANTOM_VHF_GUID,
                0,
                &mut iface_data,
            );
            if ok.is_err() {
                let _ = SetupDiDestroyDeviceInfoList(dev_info);
                return None;
            }

            let mut req_size = 0u32;
            let _ = SetupDiGetDeviceInterfaceDetailW(
                dev_info,
                &iface_data,
                None,
                0,
                Some(&mut req_size),
                None,
            );
            if req_size < 8 {
                let _ = SetupDiDestroyDeviceInfoList(dev_info);
                return None;
            }

            let mut buf = vec![0u8; req_size as usize];
            let detail = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            (*detail).cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;

            let ok2 = SetupDiGetDeviceInterfaceDetailW(
                dev_info,
                &iface_data,
                Some(detail),
                req_size,
                None,
                None,
            );
            let _ = SetupDiDestroyDeviceInfoList(dev_info);
            if ok2.is_err() {
                return None;
            }

            let path_ptr = (*detail).DevicePath.as_ptr();
            let mut len = 0usize;
            while *path_ptr.add(len) != 0 {
                len += 1;
            }
            let mut wide = std::slice::from_raw_parts(path_ptr, len).to_vec();
            wide.push(0);
            Some(wide)
        }
    }

    pub fn is_driver_present() -> bool {
        Self::find_device_path().is_some()
    }

    fn ensure_handle(state: &mut VhfHidState) -> Result<HANDLE, InputError> {
        if let Some(raw) = state.handle {
            return Ok(HANDLE(raw as *mut c_void));
        }
        let path = Self::find_device_path().ok_or_else(|| {
            InputError::NotReady("UMDF2 VHF 驱动设备未安装或未启动".to_string())
        })?;
        unsafe {
            let h = CreateFileW(
                PCWSTR(path.as_ptr()),
                GENERIC_READ.0 | GENERIC_WRITE.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                None,
            )
            .map_err(|e| InputError::NotReady(format!("打开 VHF 设备失败: {e}")))?;
            if h == INVALID_HANDLE_VALUE {
                return Err(InputError::NotReady("VHF 设备句柄无效".to_string()));
            }
            state.handle = Some(h.0 as isize);
            Ok(h)
        }
    }

    fn send_ioctl<T>(handle: HANDLE, code: u32, payload: &T) -> Result<(), InputError> {
        let mut bytes_ret = 0u32;
        unsafe {
            DeviceIoControl(
                handle,
                code,
                Some(payload as *const T as *const c_void),
                std::mem::size_of::<T>() as u32,
                None,
                0,
                Some(&mut bytes_ret),
                None,
            )
            .map_err(|e| InputError::Win32(format!("VHF IOCTL 失败: {e}")))
        }
    }

    fn modifier_bit(key: CanonicalKey) -> Option<u8> {
        match key {
            CanonicalKey::LControl => Some(0x01),
            CanonicalKey::LShift => Some(0x02),
            CanonicalKey::LAlt => Some(0x04),
            CanonicalKey::LWin => Some(0x08),
            CanonicalKey::RControl => Some(0x10),
            CanonicalKey::RShift => Some(0x20),
            CanonicalKey::RAlt => Some(0x40),
            CanonicalKey::RWin => Some(0x80),
            _ => None,
        }
    }

    fn button_bit(btn: MouseButton) -> u8 {
        match btn {
            MouseButton::Left => 0x01,
            MouseButton::Right => 0x02,
            MouseButton::Middle => 0x04,
            MouseButton::X1 => 0x08,
            MouseButton::X2 => 0x10,
        }
    }
}

impl Default for VhfBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl InputBackend for VhfBackend {
    fn mode(&self) -> EngineMode {
        EngineMode::VhfHardware
    }

    fn capabilities(&self) -> BackendCapabilities {
        BackendCapabilities {
            is_hardware_level: true,
            supports_background: false,
            supports_abs_mouse: true,
            supports_unicode_text: false,
        }
    }

    fn health_check(&self) -> BackendHealth {
        if Self::is_driver_present() {
            BackendHealth::Ready {
                detail: "UMDF2 VHF 虚拟 HID 在线".to_string(),
            }
        } else {
            BackendHealth::NotInstalled {
                detail: "未安装 drivers/vhf-umdf2（需 WDK 10.0.26100 编译加载）".to_string(),
            }
        }
    }

    fn send_event(&self, ctx: &TargetContext, ev: &InputPrimitive) -> Result<(), InputError> {
        let mut st = self.state.lock();
        let handle = Self::ensure_handle(&mut st)?;

        match *ev {
            InputPrimitive::KeyDown(k) | InputPrimitive::KeyUp(k) => {
                let down = matches!(ev, InputPrimitive::KeyDown(_));
                if let Some(bit) = Self::modifier_bit(k) {
                    if down {
                        st.modifiers |= bit;
                    } else {
                        st.modifiers &= !bit;
                    }
                } else {
                    let hid = k.to_hid_usage();
                    if down {
                        if !st.keys.contains(&hid) {
                            if let Some(slot) = st.keys.iter_mut().find(|x| **x == 0) {
                                *slot = hid;
                            }
                        }
                    } else {
                        for slot in &mut st.keys {
                            if *slot == hid {
                                *slot = 0;
                            }
                        }
                    }
                }
                let report = VhfKeyboardReport {
                    report_id: 1,
                    modifiers: st.modifiers,
                    reserved: 0,
                    keys: st.keys,
                };
                Self::send_ioctl(handle, IOCTL_PHANTOM_SUBMIT_KBD, &report)
            }
            InputPrimitive::MouseButtonDown(b) | InputPrimitive::MouseButtonUp(b) => {
                let bit = Self::button_bit(b);
                if matches!(ev, InputPrimitive::MouseButtonDown(_)) {
                    st.buttons |= bit;
                } else {
                    st.buttons &= !bit;
                }
                let report = VhfRelMouseReport {
                    report_id: 2,
                    buttons: st.buttons,
                    dx: 0,
                    dy: 0,
                    wheel: 0,
                };
                Self::send_ioctl(handle, IOCTL_PHANTOM_SUBMIT_MOUSE_REL, &report)
            }
            InputPrimitive::MouseMoveRel { dx, dy } => {
                let report = VhfRelMouseReport {
                    report_id: 2,
                    buttons: st.buttons,
                    dx: dx.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
                    dy: dy.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
                    wheel: 0,
                };
                Self::send_ioctl(handle, IOCTL_PHANTOM_SUBMIT_MOUSE_REL, &report)
            }
            InputPrimitive::MouseMoveAbs { x, y, coord_space } => {
                let (sx, sy) = resolve_screen_point(ctx, x, y, coord_space);
                let (ax, ay) = normalize_hid_abs(sx, sy);
                let report = VhfAbsMouseReport {
                    report_id: 3,
                    buttons: st.buttons,
                    abs_x: ax,
                    abs_y: ay,
                };
                Self::send_ioctl(handle, IOCTL_PHANTOM_SUBMIT_MOUSE_ABS, &report)
            }
            InputPrimitive::MouseWheel { delta_y, .. } => {
                let step = (delta_y / 120).clamp(-127, 127) as i8;
                let report = VhfRelMouseReport {
                    report_id: 2,
                    buttons: st.buttons,
                    dx: 0,
                    dy: 0,
                    wheel: step,
                };
                Self::send_ioctl(handle, IOCTL_PHANTOM_SUBMIT_MOUSE_REL, &report)
            }
            InputPrimitive::TextChar(_) => Err(InputError::Win32(
                "VHF HID 后端不支持直接 Unicode 文本消息".to_string(),
            )),
        }
    }

    fn release_all(&self, _ctx: &TargetContext) -> Result<(), InputError> {
        let mut st = self.state.lock();
        st.modifiers = 0;
        st.keys = [0; 6];
        st.buttons = 0;
        if let Some(raw) = st.handle {
            let dummy: u32 = 0;
            let _ = Self::send_ioctl(HANDLE(raw as *mut c_void), IOCTL_PHANTOM_RELEASE_ALL, &dummy);
        }
        Ok(())
    }
}

fn resolve_screen_point(ctx: &TargetContext, x: f64, y: f64, space: CoordSpace) -> (i32, i32) {
    match space {
        CoordSpace::ScreenPhysical => (x.round() as i32, y.round() as i32),
        CoordSpace::WindowClient | CoordSpace::WindowNormalized => {
            let Some(raw) = ctx.hwnd else {
                return (x.round() as i32, y.round() as i32);
            };
            let hwnd = hwnd_from_raw(raw);
            let mut pt = if space == CoordSpace::WindowClient {
                POINT { x: x.round() as i32, y: y.round() as i32 }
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

fn normalize_hid_abs(screen_x: i32, screen_y: i32) -> (u16, u16) {
    unsafe {
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);
        let nx = (((screen_x - vx) as f64) * 32767.0 / (vw - 1).max(1) as f64).round() as i32;
        let ny = (((screen_y - vy) as f64) * 32767.0 / (vh - 1).max(1) as f64).round() as i32;
        (nx.clamp(0, 32767) as u16, ny.clamp(0, 32767) as u16)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vhf_report_packed_sizes_match_hid_descriptor() {
        assert_eq!(std::mem::size_of::<VhfKeyboardReport>(), 9);
        assert_eq!(std::mem::size_of::<VhfRelMouseReport>(), 7);
        assert_eq!(std::mem::size_of::<VhfAbsMouseReport>(), 6);
    }
}
