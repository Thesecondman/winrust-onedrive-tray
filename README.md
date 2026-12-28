# OneDrive Tray for WinRust

[English](#english) | [简体中文](#简体中文)

## English

A Windows x64 [WinRust command mod](https://github.com/HuhDept/WinRust/blob/v0.9.0/mods/README.md) written in Rust. It asks OneDrive to register its native tray icons again, checks process and icon status, and reports pin status. The mod runs only when a command is invoked; it does not start a resident process or access the network.

### What's new in v1.1.0

- **Automatic English / Simplified Chinese UI.** Reads `%ProgramData%\WinRust\lang.txt` first (`zh`, `zh-CN`, `zh_TW`, etc. select Chinese), then falls back to the Windows UI language when the file is missing or empty. Other languages use English.
- **Protected configuration edits and rollback.** `install`, `uninstall`, `show`, and `restore` take a per-user lock. File updates are staged in the same directory. Existing configuration and pin lists are checked for outside changes before replacement, and failed undo-record or configuration steps roll back the attempted change.
- **Uninstall after WinRust is removed.** `uninstall`, `restore`, and the elevated cleanup operations still work when `%ProgramFiles%\topbar\topbar.exe` no longer exists. Cleanup only touches `topbar.cfg` if it is still present.
- **Targeted refresh with verification.** The mod locates only OneDrive account windows owned by a local `OneDrive.exe` process in the current session, posts `TaskbarCreated` to those windows instead of broadcasting to all top-level windows, and verifies tray icon registration with `Shell_NotifyIconGetRect`.
- **Smaller release binary.** Release builds use size optimization, fat LTO, one codegen unit, symbol stripping, and abort-on-panic.
- **GitHub Actions.** [The Windows workflow](.github/workflows/windows.yml) runs formatting, Clippy with warnings denied, tests, a locked release build, and uploads the x64 executable artifact.

### Install and use

For Windows x64 and WinRust v0.9.0's default paths. Enable the `topbar` and `rs-launcher` components. The executable is not code-signed.

1. Download `winrust-onedrive-tray-windows-x64.zip` from [GitHub Releases](https://github.com/Thesecondman/winrust-onedrive-tray/releases/latest), extract it, and compare `Get-FileHash .\winrust-onedrive-tray-windows-x64.zip` with the SHA-256 on the release page.
2. Run `onedrive-tray.exe` from the extracted folder and confirm installation. The installer writes only under the current user's WinRust mods directory. Store installations also need one run from the extracted folder.
3. Press `Alt + Space`, search for `OneDrive`, and choose **Show or refresh tray icons**. If the cloud icon is still in the overflow, Ctrl-click it to pin it or wait for the next sign-in.
4. **Check status** checks this session's OneDrive processes, confirmed tray icons, and WinRust display configuration without changing them.

A successful refresh request means the message was queued; the confirmed icon count reports registration verified through the shell. If OneDrive is not running, the display preference is saved for the next client start.

### Permissions, files, and undo

- Installs `%APPDATA%\WinRust\mods\onedrive-tray.txt` and `%APPDATA%\WinRust\mods\data\onedrive-tray.exe`; the Chinese or English command file is selected automatically. Existing v1.0 PowerShell undo records remain compatible. The legacy script is not executed.
- Uses `%APPDATA%\topbar-hide-tray-icons.txt`, `%APPDATA%\topbar-tray.txt`, and `%APPDATA%\winrust-onedrive-tray.lock`. It stops if an explicit OneDrive hide rule is present. When first creating the pin list, it reads Windows 11's existing pinned notification-area items.
- Reads WinRust's language file and Windows UI language. It also reads process names and IDs in the current terminal session to find OneDrive clients and checks tray icon registration.
- When `%ProgramFiles%\topbar\topbar.cfg` must be changed, a separate UAC-elevated child process edits only the `hide_onedrive` option. It accepts no target path from arguments or the environment. Declining UAC aborts the operation.
- Refresh does not restart OneDrive, the topbar, or Explorer.

To restore or uninstall, open a terminal in the extracted release folder (keep it or download the same version again):

```powershell
.\onedrive-tray.exe restore     # restore recorded settings and pins; keep search commands
.\onedrive-tray.exe uninstall   # restore, then remove search commands and installed executable
```

Restore removes only items added by the mod and deletes files still in their initial state. Tray changes may require the next sign-in. `uninstall` refuses to run from the installed copy; run it from the extracted folder. If WinRust was already removed, uninstall still deletes the mod's commands and executable and only restores `topbar.cfg` when that file exists.

### Build and CI

On Windows x64 with stable Rust and the matching linker:

```powershell
cargo fmt --check
cargo clippy --release --locked --all-targets -- -D warnings
cargo test --release --locked
cargo build --release --locked
```

The binary is `target\release\onedrive-tray.exe`. The GitHub Actions workflow runs the same checks and uploads `onedrive-tray-windows-x64`. Commands `install`, `show`, `status`, `restore`, and `uninstall` are supported; append `--console` to print output to stdout for pipes.

## 简体中文

一个用 Rust 编写的 Windows x64 [WinRust 命令模组](https://github.com/HuhDept/WinRust/blob/v0.9.0/mods/README.md)。它让 OneDrive 重新注册原生托盘图标，检查进程与图标状态，并报告固定状态。模组只在执行命令时运行，不驻留后台，也不访问网络。

### v1.1.0 更新

- **中英文自动切换。** 优先读取 `%ProgramData%\WinRust\lang.txt`（`zh`、`zh-CN`、`zh_TW` 等选择中文），文件缺失或为空时回退到 Windows 界面语言；其他语言使用英文。
- **配置编辑保护与失败回滚。** `install`、`uninstall`、`show`、`restore` 会获取当前用户的互斥锁；文件先写入同目录临时文件再替换。修改已有配置或固定列表前检查外部改动，撤销记录或配置步骤失败时回滚本次尝试的修改。
- **卸载不依赖 WinRust。** 即使 `%ProgramFiles%\topbar\topbar.exe` 已不存在，`uninstall`、`restore` 及提权清理步骤仍可执行；只有 `topbar.cfg` 仍存在时才尝试还原其中对应项。
- **精准刷新并校验。** 只定位当前会话中由本地 `OneDrive.exe` 进程拥有的 OneDrive 账户窗口，向这些窗口投递 `TaskbarCreated`，不再向全部顶层窗口广播；随后用 `Shell_NotifyIconGetRect` 校验图标是否已注册。
- **发布体积瘦身。** 发布配置启用体积优化、fat LTO、单编译单元、符号剥离，以及 panic 时直接中止。
- **GitHub Actions。** [Windows 工作流](.github/workflows/windows.yml) 自动运行格式检查、将警告视为错误的 Clippy、测试、锁定依赖的发布构建，并上传 x64 可执行文件产物。

### 安装和使用

适用于 Windows x64 和 WinRust v0.9.0 的默认安装路径，需要启用 `topbar` 和 `rs-launcher`。程序未做代码签名。

1. 从 [GitHub Releases](https://github.com/Thesecondman/winrust-onedrive-tray/releases/latest) 下载并解压 `winrust-onedrive-tray-windows-x64.zip`，用 `Get-FileHash .\winrust-onedrive-tray-windows-x64.zip` 核对发布页上的 SHA-256。
2. 在解压目录运行 `onedrive-tray.exe` 并确认安装。安装只写入当前用户的 WinRust 模组目录。通过 WinRust Store 安装后，也需要从解压目录运行一次。
3. 按 `Alt + Space`，搜索 `OneDrive`，选择「显示或刷新托盘图标」。若云朵仍在展开区，按住 Ctrl 左击云朵可固定，也可等到下次登录。
4. 「检查运行状态」只读检查当前会话的 OneDrive 进程、已确认的托盘图标及 WinRust 显示配置。

刷新成功表示请求已入队；已确认图标数表示通过系统 Shell 校验到图标注册。OneDrive 未启动时，模组会保存显示设置，等下次启动客户端。

### 权限、文件和还原

- 安装 `%APPDATA%\WinRust\mods\onedrive-tray.txt` 和 `%APPDATA%\WinRust\mods\data\onedrive-tray.exe`，并按语言自动选择写入的中英文命令文件。兼容 v1.0 PowerShell 版留下的还原记录，旧脚本不再执行。
- 使用 `%APPDATA%\topbar-hide-tray-icons.txt`、`%APPDATA%\topbar-tray.txt` 和 `%APPDATA%\winrust-onedrive-tray.lock`。存在显式隐藏 OneDrive 的规则时会停止。首次创建固定列表时读取 Windows 11 通知区域已有的固定项。
- 读取 WinRust 语言文件和 Windows 界面语言；为定位 OneDrive，只读查看当前终端会话内的进程名和进程 ID，并校验托盘图标注册状态。
- 需要修改 `%ProgramFiles%\topbar\topbar.cfg` 时，由单独的 UAC 提权子进程只修改 `hide_onedrive` 项；该进程不从参数或环境变量接收目标路径。拒绝授权会中止操作。
- 刷新不会重启 OneDrive、顶栏或资源管理器。

还原或卸载前，请在解压目录打开终端（保留该目录或重新下载同一版本）：

```powershell
.\onedrive-tray.exe restore     # 还原模组记录的配置和固定项，保留搜索命令
.\onedrive-tray.exe uninstall   # 还原后移除搜索命令和已安装的程序
```

还原只移除模组添加的项，并在文件仍保持初始状态时删除文件。托盘图标变化可能到下次登录才生效。`uninstall` 不允许从已安装的副本自身执行，请从解压目录运行；若 WinRust 已先卸载，它仍会清理模组命令和程序，只在 `topbar.cfg` 尚存在时还原该项。

### 构建与 CI

在带稳定版 Rust 及对应链接工具的 Windows x64 上：

```powershell
cargo fmt --check
cargo clippy --release --locked --all-targets -- -D warnings
cargo test --release --locked
cargo build --release --locked
```

生成文件为 `target\release\onedrive-tray.exe`。GitHub Actions 工作流运行同样的检查并上传 `onedrive-tray-windows-x64`。支持 `install`、`show`、`status`、`restore`、`uninstall` 子命令；追加 `--console` 可把结果写入标准输出，便于管道调用。

[MIT License](LICENSE) · 本项目由社区独立维护 / Independently maintained by the community.
