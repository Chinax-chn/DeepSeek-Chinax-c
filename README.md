# DeepSeek-Chinax-c

DeepSeek 对话网站（https://chat.deepseek.com/）的 Windows 桌面客户端。基于 Tauri 2 + WebView2 构建，安装包约 2 MB：复用系统自带的 WebView2 运行时渲染页面，不打包浏览器内核。

作者：Chinax-c

## 功能

- **窗口直连官网**：打开即是 DeepSeek 对话页面，官方功能原样保留
- **本地文件问答**：支持把本地 .pdf/.docx 等文件拖入对话（Rust 侧文件桥接，见 `src/lib.rs` 中的 `INIT_SCRIPT`）
- **多窗口共存**：页面内新开链接在独立窗口打开，主窗口与子窗口互不影响，子窗口独立存活
- **任务栏实时标题**：窗口标题自动同步页面标题，任务栏按钮随页面内容更新
- **地址可漫游**：首页地址保存在配置文件（`%APPDATA%\com.chinaxc.deepseek\settings.json`），启动时自动探测候选地址；官网域名变更时自动切换到可用地址并回写配置，程序不会因官网搬家而失效
- **托盘常驻**：托盘图标左键打开主窗口，右键菜单：显示主窗口 / 地址与行为设置 / 退出
- **开机自启动**：可开关，写入注册表 HKCU Run
- **最小化/关闭行为可设置**：最小化到任务栏或托盘；关闭时最小化到托盘或退出应用
- **深浅色跟随系统**：系统主题切换后自动重载页面

## 目录结构

```
├── dist/                    # 设置窗口页面（经自定义协议 dsset 提供）
├── installer.nsi            # NSIS 安装包脚本（含 WebView2 运行时检测与自动安装）
├── src-tauri/
│   ├── src/lib.rs           # 主程序：窗口、文件桥接、托盘、标题同步、地址漫游
│   ├── src/settings.rs      # 设置持久化、自启动注册表、地址探测
│   ├── src/main.rs
│   ├── capabilities/        # Tauri 2 权限声明（含 remote 页面放行）
│   ├── icons/icon.ico.b64   # 图标母文件（base64，见下方"首次构建"）
│   ├── build.rs
│   ├── Cargo.toml
│   └── tauri.conf.json
└── tools/gen_icons.py       # 从 icon.ico 重建全部 PNG 图标
```

## 首次构建

图标二进制以 base64 形式入库（`icon.ico.b64`），构建前先还原并生成其余尺寸：

```bash
python tools/gen_icons.py        # 需要 Pillow：pip install pillow
cd src-tauri
cargo build --release            # 首次构建会自动生成 Cargo.lock
```

打包 NSIS 安装包（需要 NSIS 3.x）：

```bash
makensis installer.nsi
```

## 安装包特性

- per-user 安装到 `%LOCALAPPDATA%\Programs\DeepSeek`，无需管理员权限
- 安装时检测 WebView2 运行时（查注册表三处 EdgeUpdate Clients）；缺失时自动从微软官方地址下载安装
- 桌面快捷方式指向 exe 内嵌图标
