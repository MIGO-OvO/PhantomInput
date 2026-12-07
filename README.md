# PhantomInput

Windows pure-software hardware HID emulation and background game automation controller built with Rust, React, TypeScript, and Tauri v2.

## Features

- **Custom frameless desktop UI**: 38px draggable titlebar, zero scrollbars, adaptive compact/wide layout, `PerMonitorV2` high-DPI scaling.
- **Pluggable input engines**:
  - `Win32Background` (Mode B): `PostMessageW` with OEM scan-code `lParam` bitfields, child window hit penetration, `WM_MOUSEWHEEL` screen coordinate conversion, and optional `WM_ACTIVATE` wake.
  - `QuickSwitch` (Mode C): Saves foreground window and cursor position, switches to the target game for hardware scan-code / HID injection, then restores focus.
  - `SendInputFallback`: Foreground `KEYEVENTF_SCANCODE` and multi-monitor virtual desktop coordinates.
  - `VhfHardware` (Mode A1): UMDF2 + Windows Virtual HID Framework (`VhfUm.lib`) driver source (`drivers/vhf-umdf2/`) and real `SetupAPI` / `DeviceIoControl` client.
- **Macro importers (`phantom-importers`)**:
  - Logitech G HUB (`%LOCALAPPDATA%\LGHUB\settings.db` read-only temp snapshot and legacy `settings.json`)
  - Logitech Gaming Software (`.xml`)
  - Logitech `.lua` scripts (static whitelist subset parser without executing Lua code)
  - Razer Synapse 2/3/4 (`.xml` / `.synapse3`)
  - Native `.pmacro.json` export and import
- **Precision scheduler & failsafe**: `timeBeginPeriod(1)` + high-resolution `CreateWaitableTimerExW` + QPC spin loop, optional Gaussian delay humanizer, `ActiveKeyStateTracker` release guard, and global `Ctrl+Alt+F12` emergency stop.
- **GitHub Release auto-updater**: Polls `MIGO-OvO/PhantomInput` latest release, verifies `SHA256SUMS.txt` when present, downloads the NSIS installer, and restarts automatically.

## Development

```powershell
pnpm install
pnpm build
cargo test --workspace
pnpm tauri dev
```

Build the Windows NSIS installer:

```powershell
pnpm tauri build --bundles nsis
```

## UMDF2 Virtual HID Driver (`drivers/vhf-umdf2`)

Building the virtual HID driver requires Windows Driver Kit (WDK) `10.0.26100` matching the installed Windows SDK. See [drivers/vhf-umdf2/README.md](./drivers/vhf-umdf2/README.md) for MSBuild, test-signing, and installation steps.

## Documentation

- [Development Plan](./docs/DEVELOPMENT_PLAN.md)
- [Macro Format Specification](./docs/MACRO_FORMAT_SPEC.md)
- [Design Context](./.impeccable.md)

## License

[MIT](./LICENSE)
