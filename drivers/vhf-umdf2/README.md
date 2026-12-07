# PhantomInput UMDF2 Virtual HID Driver

User-mode driver (UMDF2) built on Windows Virtual HID Framework (`vhf.sys` + `VhfUm.lib`).

## Prerequisites

- Visual Studio 2022 (Desktop C++ workload)
- Windows SDK `10.0.26100.0`
- Windows Driver Kit (WDK) `10.0.26100`

## Build (x64 Release)

Open **Developer Command Prompt for VS 2022**:

```cmd
msbuild PhantomVhf.vcxproj /p:Configuration=Release /p:Platform=x64
```

## Test Signing & Installation (Development)

```cmd
bcdedit /set testsigning on
pnputil /add-driver x64\Release\PhantomVhf\PhantomVhf.inf /install
devcon install x64\Release\PhantomVhf\PhantomVhf.inf Root\PhantomVhfHid
```

Once installed, restart PhantomInput and `VhfHardware` (`Mode A1`) plus `QuickSwitch` (`Mode C`) automatically switch to the kernel HID path.
