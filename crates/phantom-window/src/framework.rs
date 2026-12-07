use phantom_core::EngineMode;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GameFrameworkHint {
    Unity,
    UnrealEngine,
    SdlOrGlfw,
    ChromiumOrElectron,
    ValveSource,
    CryEngine,
    Win32OrDirectX,
}

impl GameFrameworkHint {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Unity => "Unity 引擎 (UnityWndClass)",
            Self::UnrealEngine => "Unreal 虚幻引擎 (UnrealWindow)",
            Self::SdlOrGlfw => "SDL / GLFW 游戏窗口",
            Self::ChromiumOrElectron => "Chromium / Electron / WebView2",
            Self::ValveSource => "Valve Source 引擎",
            Self::CryEngine => "CryEngine",
            Self::Win32OrDirectX => "Win32 / DirectX 自绘窗口",
        }
    }
}

pub fn detect_game_framework(class_name: &str, exe_name: &str) -> GameFrameworkHint {
    let cls = class_name.to_ascii_lowercase();
    let exe = exe_name.to_ascii_lowercase();

    if cls.contains("unitywndclass") || exe.contains("unity") {
        GameFrameworkHint::Unity
    } else if cls.contains("unrealwindow") || exe.contains("ue4") || exe.contains("ue5") {
        GameFrameworkHint::UnrealEngine
    } else if cls.contains("sdl_app") || cls.contains("glfw") {
        GameFrameworkHint::SdlOrGlfw
    } else if cls.contains("chrome_widgetwin") || cls.contains("cef") {
        GameFrameworkHint::ChromiumOrElectron
    } else if cls.contains("valve001") {
        GameFrameworkHint::ValveSource
    } else if cls.contains("cryengine") {
        GameFrameworkHint::CryEngine
    } else {
        GameFrameworkHint::Win32OrDirectX
    }
}

pub fn recommend_engine_and_warnings(
    framework: GameFrameworkHint,
    self_elevated: bool,
    target_elevated: Option<bool>,
    is_minimized: bool,
) -> (EngineMode, Vec<String>) {
    let mut warnings = Vec::new();

    if is_minimized {
        warnings.push(
            "目标窗口当前处于最小化状态，多数游戏/渲染窗口在最小化后会暂停消息泵与帧更新；建议保持窗口还原并置于后台即可。".to_string(),
        );
    }

    match target_elevated {
        Some(true) if !self_elevated => {
            warnings.push(
                "UIPI 权限隔离拦截：目标游戏进程以管理员权限运行，而当前 PhantomInput 为普通权限，PostMessage 与 SendInput 将静默失效！请点击「以管理员身份重启」。".to_string(),
            );
        }
        None => {
            warnings.push(
                "无法读取目标进程权限令牌（可能是受保护进程或更高特权级）；若后台输入无响应，请尝试以管理员身份启动或使用硬件级 VHF 模式。".to_string(),
            );
        }
        _ => {}
    }

    let recommended = match framework {
        GameFrameworkHint::Unity | GameFrameworkHint::UnrealEngine => {
            warnings.push(
                "检测到 Unity/Unreal 游戏窗口：部分版本在失去焦点时默认停止响应 WM_KEYDOWN 或仅读取 Raw Input；建议先用「后台连通性测试」检验，若无响应请启用「激活伪装」或切换 Mode C 瞬切复原。".to_string(),
            );
            EngineMode::Win32Background
        }
        GameFrameworkHint::SdlOrGlfw | GameFrameworkHint::ValveSource | GameFrameworkHint::CryEngine => {
            warnings.push(
                "检测到 SDL/GLFW/Source 类游戏窗口，通常优先使用 Raw Input / DirectInput；若 Mode B 后台消息被忽略，请使用 Mode C（瞬切复原）或 Phase 3 UMDF2 VHF 驱动。".to_string(),
            );
            EngineMode::QuickSwitch
        }
        GameFrameworkHint::ChromiumOrElectron | GameFrameworkHint::Win32OrDirectX => {
            EngineMode::Win32Background
        }
    };

    (recommended, warnings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_frameworks_and_uipi_warning() {
        assert_eq!(detect_game_framework("UnityWndClass", "Game.exe"), GameFrameworkHint::Unity);
        assert_eq!(detect_game_framework("UnrealWindow", "Client.exe"), GameFrameworkHint::UnrealEngine);
        assert_eq!(detect_game_framework("SDL_app", "app.exe"), GameFrameworkHint::SdlOrGlfw);

        let (mode, warns) = recommend_engine_and_warnings(
            GameFrameworkHint::Unity,
            false,
            Some(true),
            true,
        );
        assert_eq!(mode, EngineMode::Win32Background);
        assert!(warns.iter().any(|w| w.contains("UIPI")));
        assert!(warns.iter().any(|w| w.contains("最小化")));
    }
}
