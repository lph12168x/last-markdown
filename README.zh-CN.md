<p align="center"><img src="build/icon.png" width="76" height="76" alt=""></p>

# Last Markdown

[![Native desktop](https://github.com/lph12168x/last-markdown/actions/workflows/build.yml/badge.svg?branch=main)](https://github.com/lph12168x/last-markdown/actions/workflows/build.yml) · [AGPL-3.0](LICENSE) · [English](README.md) · 简体中文

Last Markdown 是一款用 Rust 编写的桌面 Markdown 编辑器，适合阅读长篇手册、维护项目文档。你可以直接打开本机或 SSH 服务器上的目录，按章节跳转，编辑文件，再对照 Git 差异提交修改。

## 获取应用

| 版本 | 下载与源码 |
| --- | --- |
| **Rust 2.x** · `main` | 从 [GitHub Actions](https://github.com/lph12168x/last-markdown/actions/workflows/build.yml?query=branch%3Amain) 获取 Windows、Linux 或 macOS 测试版，也可按下文步骤编译。 |
| **Electron 1.x** · [electron 分支](https://github.com/lph12168x/last-markdown/tree/electron) | 旧版安装包见 [v1.0.1 发布页](https://github.com/lph12168x/last-markdown/releases/tag/v1.0.1)。 |

下载 Rust 版时，请登录 GitHub，打开 `main` 分支上一次成功的 **Native desktop** 构建，在 **Artifacts** 中选择对应系统的压缩包。解压后运行程序。Linux 和 macOS 如缺少执行权限，可用 `chmod +x` 为可执行文件添加权限。

Rust 版使用 eframe、egui 和 OpenGL，运行时无需 Node.js 或 WebView。首次启动时会尝试导入旧版工作区、最近项、阅读会话和主题。新版设置保存在系统配置目录的 `Last Markdown/native.json`，旧版配置会保留。由于排版变化，导入的阅读位置可能略有偏差。

## 阅读长篇手册

预览只排版可视区域附近的内容，图片、Mermaid 图和代码高亮在后台处理。

- **按编号定位。** 右侧目录只收录以数字编号开头的 Markdown 标题。例如，`## 2.3 寄存器` 会按编号层级显示在第 2 章下。浏览文档开头自带的目录页时，右栏保持原位。读到正文标题后，右栏开始跟随并高亮当前章节。
- **快速跳转。** 点击文内目录链接或右栏标题即可跳转。按编号或标题筛选后，按 Enter 打开首个结果。点击定位按钮可清空筛选并回到当前章节。按 F11 可进入专注阅读。
- **调整滚动速度。** 鼠标滚轮默认 3 倍，可在设置中调到 1 至 6 倍。触控板的像素滚动和缩放手势保留原有灵敏度。设置中还可选择各模式独立记忆位置或跨模式跟随。

## 编辑本地和远程文件

1. 打开本机目录，或点击 **SSH** 填写主机、用户名和端口。起始目录留空时进入远端主目录。支持默认密钥、SSH 代理、密码或指定私钥。登录密码与私钥口令仅在进程内使用。
2. 浏览目录或输入绝对路径，点击“打开此目录”加入工作区。顶栏决定下次从哪里打开，底栏显示当前文件的位置。切换主机不会改变已打开标签的保存目标。
3. 在预览、富文本和 Markdown 源码之间切换。超过 64 KiB 的文件默认使用段落编辑或每页 160 行的源码编辑，可在工具栏切换为连续编辑。保存前会检查外部修改，避免覆盖他人改动。
4. 选中工作区目录后，文件树和 Git 面板随之切换。可以查看差异和历史、暂存、填写多行提交信息或切换分支。断开 SSH 前请先保存修改。断开后会关闭对应标签、移出工作区目录并清除本次认证信息。

可以从最近菜单恢复上次会话，也可以将文件或文件夹拖入窗口。右键点击文件树可新建、刷新、重命名或删除。删除仅限文件和空文件夹，操作永久生效。将目录移出工作区会保留磁盘文件和已打开的标签。

macOS 下请用 Command 代替下表中的 Ctrl。

| 操作 | 快捷键 |
| --- | --- |
| 添加目录 / 打开文件 | `Ctrl+O` / `Ctrl+Shift+O` |
| 查找 / 下一项 / 上一项 | `Ctrl+F` / `Enter` / `Shift+Enter` |
| 保存 / 另存本机副本 | `Ctrl+S` / `Ctrl+Shift+S` |
| 应用段落修改 / 重新加载 | `Ctrl+Enter` / `F5` |
| 显示或隐藏工作区 / 文档目录 | `Ctrl+B` / `Ctrl+Shift+B` |
| 专注阅读 / 系统全屏 | `F11` / `Ctrl+Shift+F11` |
| 设置 / 关闭标签 | `Ctrl+,` / `Ctrl+W` |

### 远程环境

本机需要 OpenSSH 客户端。在哪台主机使用 Git，就在哪台主机安装 Git。首次连接会接受并记录新的主机密钥，已知主机的密钥变化时会拒绝连接。

| 模式 | 服务端要求 |
| --- | --- |
| SSH | 需要 POSIX shell、GNU findutils、coreutils 和 `cmp`。保存时需有所在目录的写入权限。 |
| 仅 SFTP | 使用 SFTP v3，安全替换文件需要 `posix-rename@openssh.com` 扩展。无需远端 shell，此模式下无法使用远程 Git。 |

### 预览限制

文档使用 UTF-8 编码。预览不会自动下载 HTTP 图片。单个代码块超过 32 KiB 或 512 行时显示纯文本。复杂块编辑、HTML/CSS 和 Mermaid 的渲染效果可能与旧版不同，详见 [Electron 功能移植清单](docs/electron-parity.zh-CN.md)。

## 从源码构建

请安装稳定版 Rust 和系统链接器。Windows 可使用 Visual Studio C++ Build Tools 或 MinGW，macOS 使用 Xcode Command Line Tools，Linux 需要 X11 或 Wayland 以及 OpenGL。

<details>
<summary>Ubuntu 构建与桌面测试依赖</summary>

~~~sh
sudo apt-get update
sudo apt-get install -y build-essential pkg-config libxkbcommon-dev libxkbcommon-x11-0 \
  libwayland-dev libgl1-mesa-dev libx11-dev libgl1-mesa-dri xvfb xauth \
  fonts-noto-cjk fonts-noto-core fonts-dejavu-core
~~~

</details>

~~~sh
git clone https://github.com/lph12168x/last-markdown.git
cd last-markdown
cargo build --locked --release
cargo run --locked --release -- README.zh-CN.md
~~~

生成的程序位于 `target/release/last-markdown`，Windows 下文件名带 `.exe`。制作 Windows 安装包时，先安装 NSIS 3，完成 Release 构建后创建 `dist` 目录，再运行 `makensis build/windows.nsi`，生成 `dist/Last-Markdown-Rust-Setup.exe`。

## 回归测试和性能测量

~~~sh
cargo test --locked --release
python3 tests/regression.py --desktop
~~~

Windows 可使用 `python`。远程读写测试需要显式启用并指定专用临时目录，详见[回归测试指南](tests/README.md)。以下命令可分别测量本机文档和远程手册。

~~~sh
cargo run --locked --release -- --bench run.json README.zh-CN.md
cargo run --locked --release -- --bench remote.json --ssh user@host /absolute/path/manual.md
~~~

基准测试使用隔离配置，在真实窗口中依次执行快速拖动、连续阅读和章节跳转，每轮 155 帧。报告中的 `open_ms` 表示文档就绪时间，`first_visible_layout_ms` 表示首次排版出可见内容的时间，单位均为毫秒，不含显示器呈现时间。报告名含 `snap` 时保存截图，含 `dark` 时使用深色主题，含 `snap-source` 时还会记录源码与预览切换。性能对比时请关闭截图。报告及 `.toc` 文件可能包含私有文档标题，请妥善保管。
