pub mod framework;
pub mod inspector;

pub use framework::{detect_game_framework, GameFrameworkHint};
pub use inspector::{
    inspect_hwnd, is_current_process_elevated, is_pid_elevated, is_window_alive,
    list_visible_windows, pick_window_at_cursor, relaunch_as_admin,
    resolve_child_window_at_client_pos, CursorPickResult, WindowInfo,
};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum WindowError {
    #[error("无效窗口句柄: {0}")]
    InvalidHwnd(isize),

    #[error("Win32 调用失败: {0}")]
    Win32(String),
}
