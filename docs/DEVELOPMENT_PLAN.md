# PhantomInput 详细开发方案

> **技术栈**：Rust (`1.98.0`) + Tauri v2 + React 19 + TypeScript 5 (`Node v24.14.0` / `pnpm 11.24.0`)  
> **目标平台**：Windows 10 / Windows 11 (x64)

> [!IMPORTANT]
> **已确认项目决策（2026-12-07）**
> - **项目名称**：`PhantomInput`
> - **硬件仿真路线**：**纯软件优先**（首选 Windows UMDF2 + `VhfUm.lib` 虚拟复合 HID 驱动；外置 MCU 硬件桥降级为可选后续扩展）。因本机当前具备 MSVC 2022 + Windows SDK `10.0.26100.0` 但尚未安装 WDK (`vhf.h`)，Phase 1 先行完成 VHF 客户端协议、报告结构与驱动安装检测，待 Phase 3 安装 WDK `10.0.26100` 后编译驱动本体。
> - **核心目标窗口**：**游戏窗口**（DirectX / Unity / Unreal / SDL / 无边框窗口化），Phase 1 优先强化游戏框架指纹识别、UIPI 管理员权限拦截、`lParam` 扫描码位域、可选激活伪装，并将 **Mode C（瞬切硬件/扫描码复原 `QuickSwitch`）** 前移至 Phase 1 立即交付。

---

## 第 1 章：项目定位、核心目标与边界

### 1.1 项目定位
PhantomInput 是一款面向 **桌面自动化、辅助功能测试、无障碍交互及多窗口效率工作流** 的本地化输入控制平台。软件结合 **硬件级 HID 仿真** 与 **Win32/UIA 后台窗口消息投递**，提供可视化宏编排、主流外设驱动宏无损导入与亚毫秒级定时调度能力。

### 1.2 安全与合规边界
- **不涉及任何侵入式操作**：不进行目标进程内存读写、不注入远程 DLL、不挂钩受保护内核结构、不绕过或对抗第三方反作弊/DRM 机制。
- **使用透明且可控的 OS 公开接口**：仅使用 Windows WDK Virtual HID Framework (VHF)、标准 USB HID 设备协议、Win32 Window Messaging、Windows UI Automation (UIA) 及 `SendInput`。
- **数据完全本地化**：所有宏文件、窗口配置、日志均存储于本地 SQLite 与加密/普通配置文件，不联网遥测。

### 1.3 核心需求拆解
1. **真硬件级模拟输入**：驱动层或外置硬件桥发送标准 HID 报告，无 `LLKHF_INJECTED` / `LLMHF_INJECTED` 标志，兼容 Raw Input、DirectInput 与系统全局快捷键。
2. **主流外设宏文件导入**：支持 **Logitech（罗技 G HUB / LGS / 安全静态 Lua 子集）** 与 **Razer（雷蛇 Synapse 3 / Synapse 4）** 宏导入，并输出详尽的兼容性诊断报告。
3. **后台窗口无干扰输入**：目标窗口被遮挡或非激活状态下仍可精准接收按键、点击、滚轮与文本输入，不抢占用户当前正在操作的鼠标焦点。
4. **工程级高可用保障**：亚毫秒调度精度、多任务并发仲裁、全局紧急急停（Failsafe）与防卡键自动抬起保护。

---

## 第 2 章：核心技术可行性与 Windows 输入栈剖析

### 2.1 Windows 两条独立输入链路（前置架构结论）
在工程落地前，必须明确 Windows 输入子系统的底层路由机制：

```mermaid
flowchart TD
    subgraph HW["链路一：硬件 HID 输入栈（真硬件级）"]
        A1["物理 USB / 外置 MCU (RP2040/ESP32-S3)"] --> B["hidclass.sys"]
        A2["自研 UMDF2 + VHF (vhf.sys)"] --> B
        B --> C["kbdclass.sys / mouclass.sys"]
        C --> D["win32k.sys Raw Input Thread (RIT)"]
        D -->|"严格路由至当前前台焦点 / 光标窗口"| E["前台窗口 (WM_INPUT / DirectInput / GetAsyncKeyState)"]
    end

    subgraph BG["链路二：后台窗口消息栈（无干扰后台）"]
        F["PhantomInput 调度器"] -->|"PostMessageW / SendMessageW"| G["目标 HWND 线程消息队列"]
        F -->|"IUIAutomation Pattern"| H["目标控件自动化接口"]
        G --> I["后台 / 被遮挡窗口 (WM_KEYDOWN / WM_LBUTTONDOWN / WM_CHAR)"]
        H --> I
    end
```

**核心架构结论**：  
在 **Windows 原生单桌面** 环境下，**不存在单一 API 能同时满足“走硬件 HID 内核栈（无注入标志）”且“定向投递给被遮挡的后台 `HWND`”**。原因是 `win32k.sys` 的 Raw Input Thread (RIT) 强制将 HID 设备流路由给当前前台会话的活动焦点窗口。因此，必须采用 **“统一中间表示（IR） + 多模式可插拔输入引擎”** 架构，根据目标窗口特性按需切换或自动推荐引擎。

### 2.2 五模式分层可插拔引擎对比矩阵

| 模式 | 底层技术路线 | 真硬件级 (无 `INJECTED`) | 后台/遮挡可用 | 不抢占用户键鼠 | 典型适用场景与局限 |
| :--- | :--- | :---: | :---: | :---: | :--- |
| **Mode A1** | **自研 UMDF2 + VHF (`VhfUm.lib`)** | 是 | 否（仅前台） | 否 | 全屏游戏、DirectInput/Raw Input 前台宏；需测试模式或 EV/WHQL 驱动签名 |
| **Mode A2** | **外置 USB HID 硬件桥 (RP2040/ESP32-S3/CH9329)** | 是 | 否（单机仅前台） | 否 | 零签名成本、零蓝屏风险、防检测最高；需几十元外设硬件模块 |
| **Mode A3** | **Interception 内核过滤驱动（可选插件）** | 是 | 否（仅前台） | 否 | 仅作为老旧环境兼容可选项（驱动已停更，不作为核心依赖） |
| **Mode B** | **Win32 后台消息 + 子窗口递归 + UIA** | 否 | **是** | **是** | 办公软件、浏览器/Electron、WPF/Qt/Win32 工具多开后台；纯 Raw Input 应用可能拒收 |
| **Mode C** | **瞬切硬件复原 (`QuickSwitch`)** | 是 | 伪后台（毫秒瞬切） | 局部干扰 | 拒收 `PostMessage` 的低频定时任务；切换瞬时会短暂夺取焦点后复原 |
| **Mode D** | **隔离环境真硬件后台（进阶）** | **是** | **是（宿主机真后台）** | **是** | 宿主机通过串口/局域网驱动 VM / Hyper-V 内的 HID 或 USB 透传 MCU，唯一双满足终极方案 |
| **Fallback** | **Win32 `SendInput`** | 否（带 `INJECTED`） | 否（仅前台） | 否 | 开箱零依赖调试与基础兜底 |

---

## 第 3 章：总体技术栈与 Cargo Workspace 架构

### 3.1 技术栈选型（对齐本机已验证环境）
- **桌面壳层**：`Tauri v2`（`tauri-plugin-dialog`, `tauri-plugin-fs`, `tauri-plugin-global-shortcut`, `tauri-plugin-notification`）。
- **前端工程**：`React 19` + `TypeScript 5` + `Vite` + `Tailwind CSS v4` + `shadcn/ui`；状态管理 `Zustand`；万级轨迹事件列表虚拟化 `@tanstack/react-virtual`；拖拽排序 `@dnd-kit/core`。
- **Rust 核心依赖**：
  - `windows` crate（`Win32_UI_Input_KeyboardAndMouse`, `Win32_UI_WindowsAndMessaging`, `Win32_UI_Accessibility`, `Win32_System_Threading`, `Win32_Security`, `Win32_Devices_HumanInterfaceDevice`）。
  - `rusqlite`（启用 `bundled` 特性，兼顾本地配置持久化与罗技 `settings.db` 只读提取）。
  - `quick-xml`（高性能流式解析雷蛇及 LGS XML 宏文件）。
  - `serialport`（对接外置 USB HID MCU 串口协议）。
  - `ts-rs`（编译期从 Rust Struct/Enum 自动导出 TypeScript 类型定义，保证 IPC 契约零漂移）。
  - `tokio`（仅用于异步 IPC 与串口 I/O，**禁止在 Tokio 线程池执行毫秒级定时阻塞**）、`tracing` + `tracing-appender`。

### 3.2 目录与 Workspace 结构

```text
PhantomInput/
├── docs/
│   ├── DEVELOPMENT_PLAN.md          # 本文档
│   └── MACRO_FORMAT_SPEC.md         # 宏中间表示与驱动格式解析规范
├── src/                             # React + TypeScript 前端界面
│   ├── stores/                      # Zustand 状态管理
│   ├── pages/                       # Runner / Targeter / Studio / Importer / Settings
│   ├── components/                  # 准星拾取器、时间轴编辑器、诊断面板
│   └── bindings/                    # ts-rs 自动生成的 Rust DTO TS 类型
├── src-tauri/                       # Tauri v2 宿主应用与 IPC 命令边界
│   ├── src/commands/                # #[tauri::command] 薄封装层
│   └── tauri.conf.json
├── crates/                          # 纯 Rust 核心 Workspace
│   ├── phantom-core/                # 统一 IR、CanonicalKey、错误模型与特征定义
│   ├── phantom-importers/           # Logitech / Razer / 通用格式解析与诊断报告
│   ├── phantom-window/              # 窗口探测、UIPI 检测、DPI 转换、连通性诊断
│   ├── phantom-input/               # VHF / MCU / Win32-BG / UIA / QuickSwitch / SendInput
│   ├── phantom-scheduler/           # 高精度定时线程、InputArbiter、ActiveKeyStateTracker
│   └── phantom-storage/             # SQLite 持久化与版本迁移
├── drivers/                         # 硬件驱动与固件工程（独立编译，不阻塞主程序）
│   ├── vhf-umdf2/                   # C/C++ UMDF2 + VhfUm.lib 虚拟复合 HID 驱动 + INF
│   └── mcu-hid-firmware/            # RP2040 / ESP32-S3 TinyUSB 串口转 USB HID 固件
└── tests/fixtures/                  # 脱敏的 G HUB / LGS / Synapse 宏测试样本
```

---

## 第 4 章：核心引擎模块详细设计

### 4.1 统一输入抽象 (`phantom-input`)
所有输入后端均实现统一的异步安全边界与确定性状态机接口：

```rust
pub struct BackendCapabilities {
    pub is_hardware_level: bool,     // 是否经 HID 栈（无 LLKHF_INJECTED 标志）
    pub supports_background: bool,   // 是否支持遮挡/非激活后台窗口
    pub supports_abs_mouse: bool,    // 是否支持绝对坐标鼠标定位
    pub supports_unicode_text: bool, // 是否原生支持 Unicode 文本直投
}

#[async_trait::async_trait]
pub trait InputBackend: Send + Sync {
    fn id(&self) -> &'static str;
    fn capabilities(&self) -> BackendCapabilities;
    async fn connect(&mut self) -> Result<(), InputError>;
    async fn send_event(&self, ctx: &TargetContext, ev: &InputPrimitive) -> Result<(), InputError>;
    async fn release_all(&self, ctx: &TargetContext) -> Result<(), InputError>;
    async fn health_check(&self) -> BackendHealth;
}
```

### 4.2 硬件级输入实现细节

#### 路线 A1：UMDF2 + Virtual HID Framework (`drivers/vhf-umdf2` + `backend_vhf`)
- **为何选择 UMDF2 而非 KMDF**：UMDF2 驱动运行在用户态宿主进程 `WUDFHost.exe` 中，即使异常也仅重启驱动服务而不会触发系统蓝屏（BSOD），同时通过 `VhfUm.lib` 复用了微软签名的系统内建内核总线驱动 `vhf.sys` 创建标准 HID 设备节点（PDO），系统层与硬件 USB 设备完全等价。
- **复合 HID 描述符设计（3 个 Report ID）**：
  - `Report ID 1`（Keyboard）：1B Modifier 位掩码 + 1B Reserved + 6B Key Array（或 NKRO Bitmask），映射 USB HID Usage Page `0x07`。
  - `Report ID 2`（Relative Mouse）：1B Buttons（左/右/中/X1/X2）+ `int16 dx` + `int16 dy` + `int8 wheel` + `int8 hwheel`。
  - `Report ID 3`（Absolute Digitizer/Mouse）：1B Buttons + `uint16 abs_x (0..32767)` + `uint16 abs_y (0..32767)`，确保多屏与高 DPI 下精准绝对点击。
- **用户态桥接通信**：驱动暴露自定义设备接口 GUID；Rust 后端通过 `SetupDiGetClassDevsW` 枚举设备路径，打开句柄并采用 Overlapped 异步 `DeviceIoControl` 下发报告结构体，驱动内调用 `VhfReadReportSubmit` 注入 `vhf.sys`。
- **驱动签名策略**：开发期需开启 `bcdedit /set testsigning on` 并导入测试根证书；正式公开发行须使用 EV 代码签名证书提交 Microsoft Partner Center 完成 WHQL / Attestation 签名，方可适配开启安全启动（Secure Boot）的 Windows 10/11 环境。

#### 路线 A2：外置 USB HID 硬件桥 (`drivers/mcu-hid-firmware` + `backend_mcu`)
- **硬件选型**：Raspberry Pi Pico (RP2040) / ESP32-S3（基于 TinyUSB Composite HID + CDC 串口）或即插即用 CH9329 串口转 USB HID 芯片。
- **紧凑串口二进制帧协议**（115200 / 921600 bps）：
  - 帧格式：`[0xAA, 0x55, cmd: u8, len: u8, payload: [u8; len], crc8: u8]`。
  - 核心指令：`0x01 PING`（心跳与延迟测算）、`0x02 VERSION`、`0x10 KBD_REPORT`、`0x11 MOUSE_REL_REPORT`、`0x12 MOUSE_ABS_REPORT`、`0xFF CMD_RELEASE_ALL`（强制全键/全鼠标按键抬起）。
- **工程优势**：**零驱动签名门槛、零蓝屏风险、硬件物理隔离**，且天然兼容将 USB HID 端接入 VM/Hyper-V/副机以实现 **Mode D（真硬件 + 宿主机全后台）**。

### 4.3 后台无干扰输入引擎 (`backend_win32_bg`)

#### 键盘消息 `lParam` 精确位域构造
许多桌面应用和引擎会校验 `WM_KEYDOWN` / `WM_KEYUP` 的 `lParam` 扫描码与状态位，直接传 `0` 会导致按键被忽略。必须严格按 Win32 规范位域拼装：
- `bits 0..15`：Repeat count = `1`。
- `bits 16..23`：通过 `MapVirtualKeyExW(vk, MAPVK_VK_TO_VSC_EX, target_hkl)` 获取目标线程键盘布局对应的 OEM ScanCode。
- `bit 24`：Extended key 标志（方向键、Insert/Delete/Home/End/PgUp/PgDn、右 Ctrl/右 Alt、小键盘 Enter/除号置 `1`）。
- `bit 29`：Context code（仅 `WM_SYSKEYDOWN`/`WM_SYSKEYUP` 且 Alt 按下时置 `1`）。
- `bit 30`：Previous key state（Down 置 `0`，Up 置 `1`）。
- `bit 31`：Transition state（Down 置 `0`，Up 置 `1`）。
- **组合键与文本特化**：由于 `PostMessageW` 不自动更新目标线程内部 `GetKeyState` 修饰键缓存，对多键组合优先尝试 `WM_CHAR`（文本直投）或 `IUIAutomation` 语义模式；**默认禁止跨进程调用 `AttachThreadInput`**，以防止目标线程卡死导致本程序消息循环连带死锁。

#### 鼠标消息与子窗口递归命中
- 客户区消息（`WM_MOUSEMOVE`, `WM_LBUTTONDOWN/UP`, `WM_RBUTTONDOWN/UP`, `WM_MBUTTONDOWN/UP`, `WM_XBUTTONDOWN/UP`）将窗口内相对坐标打包为 `MAKELPARAM(client_x, client_y)`；`XBUTTON` 高位需携带 `XBUTTON1`/`XBUTTON2` 掩码。
- **关键坑点规避**：`WM_MOUSEWHEEL` 与 `WM_MOUSEHWHEEL` 的 `lParam` **必须使用屏幕绝对坐标 (`ClientToScreen`)** 而非客户区坐标，否则目标窗口滚动会命中偏移或失效。
- **嵌套渲染控件穿透**：针对 Electron / Chromium / WebView2 / 复杂框架，不能只向顶层窗口投递，必须将目标坐标逐级转换为客户区坐标后递归调用 `ChildWindowFromPointEx(..., CWP_SKIPINVISIBLE | CWP_SKIPTRANSPARENT)` 与 `RealChildWindowFromPoint`，精确锁定最内层接收窗口（例如 `Chrome_RenderWidgetHostHWND`）。
- **前置激活伪装（可选开关）**：部分控件拒收未激活窗口的鼠标事件，引擎支持在点击前可选投递 `WM_ACTIVATE(WA_ACTIVE)`、`WM_NCHITTEST` 与 `WM_SETCURSOR`。

#### UI Automation (`IUIAutomation`) 后台补充
针对标准 Win32 / WPF / UWP / WinUI 3 控件，提供基于控件树路径的语义后台操作：`InvokePattern::Invoke()`（无坐标点击）、`ValuePattern::SetValue()`（无乱码直填文本框）及 `SelectionItemPattern::Select()`。

### 4.4 窗口探测、权限与 DPI 适配 (`phantom-window`)
- **交互式拾取与自动重绑**：提供类 Spy++ 准星拖拽拾取器，记录窗口的「进程名 + 窗口类名 + 标题正则 + 控件路径」组合指纹，目标程序重启后支持自动重新匹配 `HWND`。
- **UIPI（用户界面特权隔离）检测**：通过 `OpenProcessToken` + `GetTokenInformation(TokenElevation)` 对比自身与目标进程权限。若目标为管理员权限而 PhantomInput 为普通用户权限，Win32 规定 `PostMessageW` 与 `SendInput` 将**静默失败**；界面层立即标红阻断并提供“以管理员身份重启”引导按钮。
- **PerMonitorV2 DPI 与三套坐标空间**：应用清单强制开启 `PerMonitorV2`。所有坐标支持 `Screen`（物理屏幕像素）、`WindowClient`（客户区物理像素）与 `WindowNormalized`（`0.0..1.0` 归一化比例，跨分辨率/窗口缩放不变形）三种存储与换算。
- **一键后台连通性诊断器**：自动读取目标进程模块与窗口类名，识别框架类型（Win32 / Electron / WPF / Qt / DirectX / Unity / Unreal），按预设探针检验后台消息可达性并推荐最优模式（Mode B / Mode C / Mode A）。

---

## 第 5 章：主流外设驱动宏导入引擎 (`phantom-importers`) 概要

采用 `FormatDetector` 自动嗅探 + 统一 `MacroImporter` trait 架构，所有外部宏均转为统一的中间表示 `.pmacro.json`（完整字段与键码表见 [MACRO_FORMAT_SPEC.md](./MACRO_FORMAT_SPEC.md)）：
1. **Logitech（罗技）适配**：
   - **G HUB**：由于 G HUB 不提供官方单宏独立导出文件，内置一键扫描 `%LOCALAPPDATA%\LGHUB\settings.db`；为规避运行中数据库锁与损坏风险，**强制先拷贝只读临时快照**，再用 `rusqlite` 读取 JSON BLOB 中的 `cards` / `macro` / `sequence` 节点（绝不写回原库）。
   - **旧版配置与脚本**：支持旧版 `settings.json`、LGS `.xml` 配置文件，以及社区常见 `.lua` 宏脚本的**安全静态 AST 子集解析**（白名单映射 `PressKey`/`ReleaseKey`/`Sleep`/`MoveMouseRelative` 等，绝不执行任意 Lua 代码）。
2. **Razer（雷蛇）适配**：
   - 原生解析 Synapse 3 / Synapse 2 导出的 `.xml` / `.synapse3` 宏文件（`<MacroEvent>` Type 1 键盘 `Makecode`+`IsExtended`、Type 2 鼠标 `MouseButton` 1~5、Type 3 坐标 `MouseMovement` 与 `<Delay>`）。
   - 兼容 Synapse 4 新容器的格式嗅探，遇到不支持节点时降级跳过并生成可追溯的 `ImportReport` 警告列表。
3. **预留扩展位**：接口预留 SteelSeries GG、Corsair iCUE、通用 JSON/CSV 动作序列导入器。

---

## 第 6 章：高精度调度引擎、并发仲裁与安全保护 (`phantom-scheduler`)

### 6.1 亚毫秒时间轴回放
- **独立高优先级调度线程**：Windows 默认系统时钟节拍为 `15.6ms`，且 Tokio 异步工作线程不适合纳秒/微秒级硬定时。每个活跃运行器绑定独立 `THREAD_PRIORITY_HIGHEST` OS 线程。
- **混合定时机制 + 绝对时间轴补偿**：使用 `timeBeginPeriod(1)` RAII Guard + `CreateWaitableTimerExW(..., CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, ...)` 挂起等待至目标时间点前 `1.5ms`，剩余窗口采用 `QueryPerformanceCounter` + `std::hint::spin_loop()` 精确定时。所有延时均基于 `target_ts = start_ts + cumulative_offset_us` 计算，彻底消除循环累乘带来的长序列时间漂移。

### 6.2 并发任务仲裁 (`InputArbiter`)
- **Mode B（后台消息）**：不同 `HWND` 之间互不干扰，支持**多窗口真正并发**执行。
- **Mode A / Mode C（硬件独占）**：多个宏同时请求硬件通道时，经由 `InputArbiter` 进行优先级抢占、串口/设备互斥锁保护与队列排队，防止光标或按键流交错混乱。

### 6.3 卡键保护 (`ActiveKeyStateTracker`) 与全局紧急急停
- **全状态追踪与 Drop Guard**：运行时实时记录当前处于按下状态的 `CanonicalKey` 与鼠标按键集合。无论是正常结束、用户暂停、目标窗口突然销毁，还是发生异常 Panic，RAII `Drop` 守卫自动按逆序补发全套 `KeyUp`/`MouseUp`，硬件引擎额外下发 `CMD_RELEASE_ALL`。
- **全局硬件急停热键（Failsafe）**：启动独立低级监听线程注册不可屏蔽急停组合键（默认 `Ctrl+Alt+Pause` 或 `F12` 可配），触发后立即向所有调度线程广播原子中止标志并执行全键释放。

### 6.4 拟人化管线（可选）
默认关闭以保证工业测试与确定性回放精度；开启后支持可复现随机种子的截断高斯延时微调与二阶贝塞尔鼠标轨迹插值。

---

## 第 7 章：前端 UI/UX 与 Tauri IPC 通信设计

### 7.1 五大核心界面模块 (`src/pages/`)
1. **运行控制台 (`RunnerDashboard`)**：多任务卡片列表（绑定宏、目标窗口缩略状态、当前引擎模式徽章）、实时执行进度条、全局总控启停与紧急急停醒目横幅、实时执行日志流。
2. **窗口探测器 (`WindowTargeter`)**：类 Spy++ 准星拖拽拾取、窗口/子控件层级树、`HWND` 属性面板（PID/进程/DPI/权限状态）、**一键后台连通性诊断面板**及推荐引擎提示。
3. **宏工作室 (`MacroStudio`)**：
   - 基于 `@tanstack/react-virtual` 的虚拟化动作列表（流畅承载 10,000+ 条鼠标轨迹点不卡顿）。
   - 支持 `@dnd-kit/core` 拖拽排序、动作参数就地编辑、相对/绝对坐标拾取、时间轴总览以及内置轻量级键鼠录制器。
4. **驱动宏导入向导 (`ImporterWizard`)**：
   - 支持拖拽 `.xml` / `.synapse3` / `.lua` / `.json` 文件，或一键自动定位本机 G HUB `settings.db` 列出全部宏卡片。
   - 导入前展示树状动作预览与 `ImportReport` 差异/警告清单（例如“坐标已转换为相对增量”、“存在未受支持脚本函数”），确认后一键入库。
5. **引擎与安全设置 (`EngineSettings`)**：VHF 驱动安装与健康探针、MCU 串口端口选择与 Ping 测试、全局急停热键绑定、默认拟人化参数及 UAC 提权重启入口。

### 7.2 Tauri v2 IPC 通信契约 (`ts-rs` 强类型生成)
- **核心 Commands（前端调用 Rust）**：
  - 窗口管理：`pick_window_at_cursor`, `list_windows`, `inspect_window_hierarchy`, `diagnose_window_backend`, `relaunch_as_admin`
  - 宏与导入：`scan_local_ghub_macros`, `preview_import_macro`, `confirm_import_macro`, `list_macros`, `save_macro`, `delete_macro`
  - 调度与引擎：`start_task`, `stop_task`, `emergency_stop_all`, `get_engine_health`, `test_mcu_connection`, `send_probe_input`
- **核心 Events（Rust 异步推送前端）**：
  - `runner:status`（任务启动/暂停/完成/目标窗口丢失）
  - `runner:progress`（节流至 `10Hz` 推送当前执行步骤索引与循环次数，避免高频宏刷爆 WebView IPC）
  - `engine:health`（串口断开、VHF 驱动未就绪状态变更）
  - `failsafe:triggered`（急停热键触发及释放按键列表审计）

---

## 第 8 章：本地持久化与配置模型 (`phantom-storage`)

基于 `rusqlite`（SQLite WAL 模式）统一管理本地状态：

| 数据表 | 核心字段与用途 |
| :--- | :--- |
| `macros` | `id (UUID)`, `name`, `source_vendor`, `trigger_json`, `ir_json`, `updated_at` — 存放统一 `.pmacro.json` 数据 |
| `macro_revisions` | `id`, `macro_id`, `snapshot_json`, `created_at` — 宏修改历史快照，支持一键回滚 |
| `window_profiles` | `id`, `alias`, `exe_name`, `class_name`, `title_regex`, `child_path_json`, `coord_space` — 持久化窗口匹配规则 |
| `task_bindings` | `id`, `macro_id`, `window_profile_id`, `engine_mode`, `hotkey`, `humanize_json`, `enabled` — 宏-窗口-引擎绑定关系 |
| `engine_configs` | `key`, `value_json` — MCU 串口号/波特率、VHF 参数、急停快捷键、日志级别 |
| `execution_logs` | `id`, `task_id`, `started_at`, `ended_at`, `status`, `error_code`, `summary` — 执行与故障排查审计 |

---

## 第 9 章：风险清单与关键工程坑点 (Pitfalls)

| 风险 / 坑点 | 影响后果 | 工程应对策略 |
| :--- | :--- | :--- |
| **1. 单桌面硬件输入无法后台定向** | 误以为虚拟驱动能直接向被遮挡窗口发硬件键 | 架构文档与 UI 明确区分“真硬件前台 (Mode A)”、“后台消息 (Mode B)”与“VM 硬件隔离 (Mode D)” |
| **2. 目标窗口最小化导致停止响应** | 多数桌面/渲染框架最小化后会暂停消息泵与帧渲染 | 诊断器提示“勿最小化”，建议将后台窗口保持普通态置于底层、副屏或透明/半移出可视区 |
| **3. UIPI 特权级隔离** | 目标为管理员窗口时，普通权限下消息与 `SendInput` 静默丢弃 | 绑定前强制比对进程 Token 提权状态，未提权时界面阻断并引导 UAC 提权重启 |
| **4. `WM_MOUSEWHEEL` 坐标系陷阱** | 将客户区坐标传给滚轮消息导致滚动位置严重错位 | 引擎层强制对滚轮消息执行 `ClientToScreen` 转换，单测覆盖校验 |
| **5. Electron/Chrome 顶层窗口拒收点击** | 直接向主窗口 `HWND` 发鼠标消息无反应 | 递归调用 `ChildWindowFromPointEx` 穿透至 `Chrome_RenderWidgetHostHWND` 等真实渲染子句柄 |
| **6. G HUB 运行时文件锁** | 直接读写 `%LOCALAPPDATA%\LGHUB\settings.db` 导致 SQLite 锁死或配置损坏 | 导入前先拷贝至临时目录创建只读快照再解析，严禁写入原文件 |
| **7. Windows 默认 `15.6ms` 时钟粒度** | `std::thread::sleep(5ms)` 实际睡 `15~30ms`，连招/轨迹宏节奏失真 | 采用 `timeBeginPeriod(1)` + 高分辨率 `WaitableTimer` + `QPC` 末段自旋 + 绝对时间轴补偿 |
| **8. 内核/UMDF2 驱动签名与安全软件误报** | 无 EV/WHQL 签名的驱动在 Secure Boot 下无法加载 | 硬件线优先推荐 **RP2040/ESP32-S3 USB HID 硬件桥** 免签名落地；VHF 驱动作为独立插件分阶段交付 |

---

## 第 10 章：分阶段开发里程碑 (Roadmap) 与测试验证策略

### 10.1 里程碑规划（已按「纯软件 + 游戏窗口优先」调整）
1. **Phase 1：基础骨架、游戏后台 MVP 与瞬切引擎（2–3 周）**
   - 搭建 Tauri v2 + Cargo Workspace + React/Tailwind 脚手架。
   - 实现 `phantom-core` 统一 IR 与 `CanonicalKey` 映射、`phantom-window` 游戏框架指纹/UIPI/DPI 检测、`backend_win32_bg`、`backend_sendinput`（纯 ScanCode 模式）、**`backend_quick_switch`（Mode C 瞬切复原）**、`backend_vhf` 客户端骨架与 `phantom-scheduler` 高精度定时器/防卡键急停，打通端到端游戏测试闭环。
2. **Phase 2：主流驱动宏导入生态（2 周）**
   - 实现 `phantom-importers`：G HUB `settings.db` 只读扫描、LGS XML、Lua 安全静态子集、Razer Synapse 3/4 XML 解析器及 `ImportReport` 诊断。
   - 完成前端导入向导与万级事件虚拟化宏工作室界面，补全脱敏样本测试集。
3. **Phase 3：纯软件 UMDF2 VHF 真硬件驱动与 UIA 增强（3–4 周）**
   - 安装同版本 WDK `10.0.26100`，交付 `drivers/vhf-umdf2`（UMDF2 + `VhfUm.lib` 测试签名版本）并与 `backend_vhf` 联调（与 Mode C 无缝衔接实现无 `INJECTED` 标志真硬件仿真）。
   - 补充 `IUIAutomation` 控件级后台交互；外置 `mcu-hid-firmware` 保留为可选硬件扩展位。
4. **Phase 4：压测、打包与发布打磨（1–2 周）**
   - 多屏高 DPI 缩放回归测试、系统托盘常驻、异常断连恢复测试、Tauri 安装包与驱动/签名文档完善。

### 10.2 测试与质量验证策略
- **单元测试（CI 常驻）**：`CanonicalKey` 四向映射完备性、Win32 `lParam` 位域精确构造、Razer XML / G HUB JSON / Lua 子集脱敏样本解析与 `ImportReport` 断言。
- **定时精度基准测试**：在负载条件下连续回放 1,000 次 `10ms` 步长事件，统计 P95/P99 误差，目标 **P99 误差 < 0.5ms**、累计漂移 < 1ms。
- **靶场集成测试**：自建 Win32 原生窗口、Electron/WebView2 窗口、WPF 窗口与管理员权限靶场应用，自动化验证遮挡状态下点击、滚轮、组合键、中文输入及急停全键释放行为。
