# OneDrive Tray for WinRust

A Windows x64 [WinRust command mod](https://github.com/HuhDept/WinRust/blob/v0.9.0/mods/README.md) written in Rust. It asks OneDrive to register its own tray icons again and reports process and pin status. The interface is in Simplified Chinese. No resident process or network access is required by the mod.

在 WinRust 顶栏找回 OneDrive 的原生云朵图标。悬停提示、点击后的面板和各账户的同步状态仍由 OneDrive 提供。模组只在执行命令时运行，不读取同步文件或账户信息。

## 安装和使用

适用于 Windows x64 和 WinRust v0.9.0 的默认安装路径。需要启用 topbar 和 rs-launcher。程序未做代码签名。

1. 从 [GitHub Releases](https://github.com/Thesecondman/winrust-onedrive-tray/releases/latest) 下载 `winrust-onedrive-tray-windows-x64.zip` 并解压。可用 `Get-FileHash .\winrust-onedrive-tray-windows-x64.zip` 核对发布页上的 SHA-256。
2. 用普通用户双击解压后的 `onedrive-tray.exe`，确认安装。若从 WinRust Store 安装，也需要在解压目录中运行一次。安装只写入当前用户的模组目录。
3. 按 `Alt + Space`，搜索 `OneDrive`，选择「显示或刷新托盘图标」。如果云朵还在展开区，按住 Ctrl 左击云朵即可固定，也可以等到下次登录。

「检查运行状态」只读检查当前登录会话的 OneDrive 进程和 WinRust 显示配置。刷新成功表示已发送请求，实际显示和同步情况请在顶栏确认。OneDrive 未启动时，模组会保存显示设置，等你下次启动客户端。

## 权限和还原

- 安装会写入 `%APPDATA%\WinRust\mods\onedrive-tray.txt` 和同目录的 `data\onedrive-tray.exe`。原 PowerShell 版可以直接升级，继续使用 `data\onedrive-tray.json` 中的还原记录。旧脚本不再执行。
- 「显示或刷新」会检查 `%APPDATA%\topbar-hide-tray-icons.txt`。如果其中有手动隐藏 `onedrive.exe` 的规则，程序会提示并停止。固定列表位于 `%APPDATA%\topbar-tray.txt`。首次创建时会读取 Windows 11 通知区域已有的固定项。
- WinRust 默认可隐藏 OneDrive。需要修改 `%ProgramFiles%\topbar\topbar.cfg` 时，显示或还原操作会单独请求 UAC 授权。这个开关影响整台电脑。提权子进程只负责该文件中的 `hide_onedrive` 项，原文件不存在时可以创建它。拒绝授权会中止操作。
- 刷新使用 `TaskbarCreated` 消息，只发给当前会话的 OneDrive 窗口。模组不会重启 OneDrive、顶栏或资源管理器。

在**解压目录**打开终端，按需运行下列命令。卸载前请保留解压目录或重新下载同一版本。使用 Store 时，先执行卸载命令，再移除 Store 中的项目。

```powershell
.\onedrive-tray.exe restore     # 还原模组记录的配置和固定项，保留搜索命令
.\onedrive-tray.exe uninstall   # 还原后移除搜索命令和已安装的程序
```

还原只移除模组添加的固定项和设置。若模组创建的文件仍保持初始内容，程序会删除该文件。已注册的图标可能到下次登录时才更新。

## 从源码构建

在 Windows x64 上使用稳定版 Rust 和对应的链接工具。构建结果为 `target\release\onedrive-tray.exe`，命令清单已嵌入程序。

```powershell
cargo fmt --check
cargo clippy --release --locked --all-targets -- -D warnings
cargo test --release --locked
cargo build --release --locked
```

可用 `install`、`show`、`status`、`restore` 或 `uninstall` 调用对应操作。追加 `--console` 可将结果写入标准输出，适用于管道调用。

[MIT License](LICENSE) · 本项目由社区独立维护。
