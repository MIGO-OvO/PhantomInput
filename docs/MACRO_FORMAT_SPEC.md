# PhantomInput 宏中间表示与外设格式解析规范

> **版本**：`v1.0`  
> **适用范围**：`phantom-core`（统一 IR 与键码体系）、`phantom-importers`（Logitech / Razer 导入适配器）

---

## 第 1 章：统一宏中间表示 (Phantom Macro IR v1 — `.pmacro.json`)

为屏蔽各外设驱动格式差异并支持多输入引擎（VHF / MCU / Win32-BG / QuickSwitch）交叉执行，所有宏在导入或创建后均归一化为 `.pmacro.json` 中间表示。

### 1.1 JSON Schema 完整结构示例

```json
{
  "schema_version": 1,
  "id": "8e4f2c1a-7c90-4a8e-b3d1-901234abcdef",
  "name": "Quick Combo",
  "source": {
    "vendor": "razer",
    "format": "synapse3_xml",
    "original_guid": "a1b2c3d4-e5f6-7890-abcd-ef0123456789",
    "imported_at": "2026-12-07T11:20:00Z"
  },
  "trigger": {
    "mode": "RepeatCount",
    "count": 1,
    "interval_ms": 0
  },
  "target_hint": {
    "coord_space": "WindowClient",
    "recommended_backend": "Win32Background"
  },
  "humanize_override": {
    "enabled": false,
    "delay_sigma_ms": 0.0,
    "mouse_bezier": false
  },
  "actions": [
    { "type": "KeyDown", "key": "KeyQ" },
    { "type": "Delay", "duration_us": 45000 },
    { "type": "KeyUp", "key": "KeyQ" },
    { "type": "MouseMoveRel", "dx": 120, "dy": -35 },
    { "type": "MouseButtonDown", "button": "Left" },
    { "type": "Delay", "duration_us": 30000 },
    { "type": "MouseButtonUp", "button": "Left" }
  ]
}
```

### 1.2 Rust 核心模型定义 (`phantom-core`)

```rust
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(tag = "type")]
pub enum MacroAction {
    KeyDown { key: CanonicalKey },
    KeyUp { key: CanonicalKey },
    MouseButtonDown { button: MouseButton },
    MouseButtonUp { button: MouseButton },
    MouseMoveRel { dx: i32, dy: i32 },
    MouseMoveAbs { x: f64, y: f64, coord_space: CoordSpace },
    MouseWheel { delta_x: i32, delta_y: i32 },
    Delay { duration_us: u64 },
    TextInput { text: String },
    /// 适配罗技 G HUB 三段式宏（按下段 / 按住循环段 / 松开段）
    Section { phase: MacroSectionPhase, actions: Vec<MacroAction> },
}

pub enum TriggerMode {
    Once,
    RepeatCount { count: u32 },
    WhileHolding,
    Toggle,
    Interval { period_ms: u64 },
}

pub enum CoordSpace {
    ScreenPhysical,    // 物理屏幕像素坐标
    WindowClient,      // 目标窗口客户区物理像素坐标
    WindowNormalized,  // 目标窗口客户区归一化坐标 [0.0, 1.0]
}
```

---

## 第 2 章：规范键码体系 (`CanonicalKey`) 与跨平台映射矩阵

系统以 **USB HID Usage Page `0x07`（Keyboard/Keypad）** 作为内部唯一权威编码，确保在硬件 HID 报告、Win32 扫描码、罗技键名与雷蛇 Makecode 之间无损双向转换。

### 2.1 核心键位四向映射表

| `CanonicalKey` | USB HID (`0x07`) | PS/2 Set-1 ScanCode (Ext) | Win32 VK (`u16`) | Logitech G HUB / Lua | Razer `Makecode` (Ext) |
| :--- | :---: | :---: | :---: | :--- | :---: |
| `KeyA` .. `KeyZ` | `0x04` .. `0x1D` | `0x1E` .. `0x2C` (按美式布局) | `0x41` .. `0x5A` | `KEY_A` / `"a"` | 对应 Set-1 (例 `A=30, Q=16`) |
| `Digit1` .. `Digit0` | `0x1E` .. `0x27` | `0x02` .. `0x0B` | `0x31` .. `0x30` | `KEY_1` / `"1"` | `2` .. `11` (`false`) |
| `Enter` | `0x28` | `0x1C` (`false`) | `0x0D` (`VK_RETURN`) | `KEY_ENTER` / `"enter"` | `28` (`false`) |
| `Escape` | `0x29` | `0x01` (`false`) | `0x1B` (`VK_ESCAPE`) | `KEY_ESCAPE` / `"escape"` | `1` (`false`) |
| `Backspace` | `0x2A` | `0x0E` (`false`) | `0x08` (`VK_BACK`) | `KEY_BACKSPACE` | `14` (`false`) |
| `Tab` | `0x2B` | `0x0F` (`false`) | `0x09` (`VK_TAB`) | `KEY_TAB` / `"tab"` | `15` (`false`) |
| `Space` | `0x2C` | `0x39` (`false`) | `0x20` (`VK_SPACE`) | `KEY_SPACE` / `"spacebar"` | `57` (`false`) |
| `CapsLock` | `0x39` | `0x3A` (`false`) | `0x14` (`VK_CAPITAL`) | `KEY_CAPS_LOCK` | `58` (`false`) |
| `F1` .. `F12` | `0x3A` .. `0x45` | `0x3B`..`0x44`, `0x57`..`0x58` | `0x70` .. `0x7B` | `KEY_F1` / `"f1"` | `59`..`68`, `87`..`88` |
| `Insert` / `Delete` | `0x49` / `0x4C` | `0x52` / `0x53` (**`true`**) | `0x2D` / `0x2E` | `KEY_INSERT` / `KEY_DELETE` | `82` / `83` (**`true`**) |
| `Home` / `End` | `0x4A` / `0x4D` | `0x47` / `0x4F` (**`true`**) | `0x24` / `0x23` | `KEY_HOME` / `KEY_END` | `71` / `79` (**`true`**) |
| `PageUp` / `PageDown` | `0x4B` / `0x4E` | `0x49` / `0x51` (**`true`**) | `0x21` / `0x22` | `KEY_PAGE_UP` / `KEY_PAGE_DOWN` | `73` / `81` (**`true`**) |
| `ArrowRight/Left/Down/Up` | `0x4F` .. `0x52` | `0x4D/0x4B/0x50/0x48` (**`true`**) | `0x27/0x25/0x28/0x26` | `KEY_RIGHT` / `"right"` 等 | `77/75/80/72` (**`true`**) |
| `Numpad0` .. `Numpad9` | `0x62`, `0x59`..`0x61` | `0x52`, `0x4F`..`0x49` (`false`) | `0x60` .. `0x69` | `KEY_NUMPAD_0` 等 | `82`, `79`..`73` (`false`) |
| `NumpadEnter` | `0x58` | `0x1C` (**`true`**) | `0x0D` (Ext) | `KEY_NUMPAD_ENTER` | `28` (**`true`**) |
| `LControl` / `RControl` | `0xE0` / `0xE4` | `0x1D` (`false` / **`true`**) | `0xA2` / `0xA3` | `KEY_LEFT_CTRL` / `RIGHT` | `29` (`false` / **`true`**) |
| `LShift` / `RShift` | `0xE1` / `0xE5` | `0x2A` / `0x36` (`false`) | `0xA0` / `0xA1` | `KEY_LEFT_SHIFT` / `RIGHT` | `42` / `54` (`false`) |
| `LAlt` / `RAlt` | `0xE2` / `0xE6` | `0x38` (`false` / **`true`**) | `0xA4` / `0xA5` | `KEY_LEFT_ALT` / `RIGHT` | `56` (`false` / **`true`**) |
| `LWin` / `RWin` | `0xE3` / `0xE7` | `0x5B` / `0x5C` (**`true`**) | `0x5B` / `0x5C` | `KEY_LEFT_WIN` / `RIGHT` | `91` / `92` (**`true`**) |
| `VolumeUp` / `VolumeDown` | Consumer `0xE9`/`0xEA` | 扩展多媒体码 | `0xAF` / `0xAE` | `KEY_VOLUME_UP` / `DOWN` | `57392` / `57390` (`true`) |

> **注**：鼠标按键统一映射为 `MouseButton::{Left, Right, Middle, X1, X2}`，不混入键盘 `CanonicalKey` 枚举。

---

## 第 3 章：Logitech（罗技）解析器规范

### 3.1 G HUB `settings.db` 只读快照扫描
现代 Logitech G HUB 不提供独立单宏文件导出按钮，所有宏集中存储在本地 SQLite 数据库中：
- **默认路径**：`%LOCALAPPDATA%\LGHUB\settings.db`（同时支持用户手动选择备份的 `settings.db` 或早期版本明文 `settings.json`）。
- **只读快照协议**：
  1. 拷贝 `settings.db` 至 `%TEMP%\phantom_ghub_<uuid>.db`（防止 G HUB 运行期文件锁冲突，严禁以读写模式打开原库）。
  2. 使用 `rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY` 打开副本，读取 `Data` 表中的 JSON BLOB（字段名随版本兼容探测 `FILE` / `DATA` 文本列）。
  3. 遍历根节点下的 `"cards"` 与 `"macros"` 数组，筛选 `attribute == "MACRO_PLAYBACK"` 或包含 `"macro"` 子对象的条目。
- **字段映射规则**：
  - `macro.name` → `name`；`id` → `source.original_guid`。
  - `macro.repeat.type`：`NONE` → `Once`；`WHILE_HOLDING` → `WhileHolding`；`TOGGLE` → `Toggle`；`SEQUENCE` → 拆解分段宏。
  - `macro.sequence[]` / `toggleSequence`（支持 `onPress` / `whileHolding` / `onRelease` 三段节点转为 `MacroAction::Section`）：
    - `action.keystroke.key` + `state ("PRESSED" | "RELEASED")` → `KeyDown` / `KeyUp`
    - `action.mouseButton` / `mouse` 事件 → `MouseButtonDown` / `MouseButtonUp` / `MouseMoveRel`
    - `action.delay.durationMs`（或 `useDefaultDelay == true` 时取默认 `25ms`）→ `Delay { duration_us: ms * 1000 }`

### 3.2 LGS `.xml` 配置文件解析
针对 Logitech Gaming Software 导出的 Profile XML，使用 `quick-xml` 流式扫描 `<macros><macro name="..." guid="...">`，识别 `<keystroke>`、`<mousefunction>`、`<delay milliseconds="..."/>` 与 `<text>` 节点（`<text>` 直接转为 `MacroAction::TextInput`）。

### 3.3 社区 `.lua` 宏脚本安全静态子集解析
社区大量流传罗技 `.lua` 脚本。为保证零安全风险，**严禁嵌入 Lua 虚拟机执行未知脚本**，而是通过词法/正则 AST 匹配静态白名单指令：
- **白名单支持函数**：
  - `PressKey("...")` / `ReleaseKey("...")` / `PressAndReleaseKey("...")`
  - `PressMouseButton(1..5)` / `ReleaseMouseButton(1..5)` / `PressAndReleaseMouseButton(1..5)`
  - `MoveMouseRelative(dx, dy)` / `MoveMouseTo(x, y)`（注意 LGS Lua 中 `MoveMouseTo` 为 `0..65535` 归一化空间，导入时换算为 `WindowNormalized [0.0, 1.0]`）
  - `Sleep(ms)` 与简单静态常量 `for i = 1, N do ... end` 展开（最大展开上限 `1000` 步以防内存炸弹）。
- **非白名单拦截**：遇到 `os.*`、`io.*`、动态变量运算、条件像素分支（`GetMousePosition` / `IsMouseButtonPressed` 复杂控制流）时，跳过对应行并在 `ImportReport.unsupported_actions` 记录精确行号与告警说明。

---

## 第 4 章：Razer（雷蛇 Synapse 3 / 4）解析器规范

### 4.1 Synapse 3 / 2 `.xml` / `.synapse3` 宏文件结构
雷蛇导出的标准 UTF-8（需兼容带 BOM 的 UTF-8）XML 根结构为 `<Macro>`，核心节点映射如下：

```xml
<Macro>
  <Name>Example</Name>
  <Guid>a1b2c3d4-...</Guid>
  <MacroEvents>
    <MacroEvent>
      <Type>1</Type>
      <Delay>50</Delay>
      <KeyEvent>
        <Makecode>16</Makecode>
        <State>0</State>
        <IsExtended>false</IsExtended>
      </KeyEvent>
    </MacroEvent>
  </MacroEvents>
</Macro>
```

| `<MacroEvent><Type>` | 子节点结构 | 字段解析规则 | 转换目标 `MacroAction` |
| :---: | :--- | :--- | :--- |
| **`1`** (键盘) | `<KeyEvent>` | `<Makecode>`（PS/2 Set-1 扫描码或扩展多媒体码如 `57392`）+ `<IsExtended>`（`true`/`false`）+ `<State>`（`0`=按下，`1`=松开） | 若前置 `<Delay> > 0`，先插入 `Delay`；随后生成 `KeyDown` 或 `KeyUp` |
| **`2`** (鼠标按键) | `<MouseEvent>` | `<MouseButton>`：`1=Left`, `2=Right`, `3=Middle`, `4=X1`, `5=X2`；`<State>`：`0`=按下，`1`=松开 | `MouseButtonDown` / `MouseButtonUp` |
| **`3`** (鼠标移动) | `<MouseMovement>` / `<MouseMovementEvent>` | 读取 `<X>`、`<Y>` 整数值 | 依据数值分布与用户确认映射为 `MouseMoveRel` 或 `MouseMoveAbs` |
| **全局前置延时** | `<Delay>` | 单位毫秒（`u64`），位于各 `<MacroEvent>` 内部并在该事件之前执行 | 合并相邻 `Delay` 后转为 `duration_us = ms * 1000` |

### 4.2 Synapse 4 兼容策略
Razer Synapse 4 引入了更新的容器与云同步导出结构，部分新版导出或旧版 XML 互导存在字段变体：
1. `FormatDetector` 通过魔数与结构特征识别标准 XML、带外层包装的 `.synapse3` 归档及 Synapse 4 JSON/XML 容器。
2. 对未知 `<Type>` 或新增标签采用宽松忽略策略，绝不因单个非关键字段导致整份宏导入失败，并将未识别片段完整记录到 `ImportReport`。

---

## 第 5 章：导入诊断报告 (`ImportReport`) 与容错校验标准

每次执行外部宏解析时，除返回 `Vec<PhantomMacro>` 外，必须同步返回强类型 `ImportReport` 供前端向导展示：

```rust
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct ImportReport {
    pub source_format: String,
    pub imported_macros: usize,
    pub warnings: Vec<ImportWarning>,
    pub unsupported_actions: Vec<UnsupportedItem>,
    pub coord_mode_ambiguous: bool, // 存在鼠标坐标且无法自动判定绝对/相对时置 true
}
```

### 导入前安全校验规则（Auto-Sanitizer）
1. **未闭合按键检测**：扫描末尾仍处于 `Down` 状态而无配对 `Up` 的按键，给出警告并由用户勾选“自动在末尾补全释放”。
2. **坐标空间启发式提醒**：当雷蛇 `Type 3` 坐标同时出现负值或微小增量时默认推为相对位移 (`MouseMoveRel`)；若全为正数且跨度接近屏幕分辨率，置 `coord_mode_ambiguous = true` 弹窗请用户确认 `Rel` vs `Abs`。
3. **极端数值保护**：单步 `Delay` 超过 `300_000_000 us`（5 分钟）或循环展开超过上限时触发安全提示，防止误导入死循环或异常延时。
