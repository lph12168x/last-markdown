# Last Markdown

基于 Electron 与 React 的桌面 Markdown 编辑器。既支持本地目录，也支持通过 SSH/SFTP 直接编辑远端目录；提供所见即所得、源码、预览三种模式，并带有 Git 集成、大纲面板和按文档记忆的阅读位置。

[English](./README.md) | [简体中文](./README.zh-CN.md)

## 功能

### 工作区

- 通过对话框或拖拽打开本地目录；通过 SSH/SFTP（密码、私钥或 agent）浏览并编辑远端目录。
- 一个窗口可挂多个根目录。每一行工作区条目都能折叠，折叠后它名下的文件树与 Git 面板一起隐藏。
- 从任何入口打开文件时，侧栏会自动定位：切到该文件所属根目录、展开它上层的各级文件夹、并把这一行滚动到可见位置。
- 记住最近使用的目录、文件和 SSH 连接；最近文件可以在 **设置 → Recent Files** 里逐条删除。

### 编辑

- 所见即所得编辑由 [Milkdown](https://milkdown.dev/)（Crepe）驱动。
- 源码编辑由 [CodeMirror](https://codemirror.net/) 6 驱动。
- 预览支持 Mermaid 图表、admonition 容器和代码块语法高亮。
- 图片等二进制文件以只读标签页单独打开。
- 统一的查找栏，在预览、所见即所得和源码模式下都可用。

### 阅读

- 大纲面板在三种模式下都会跟随当前所在标题高亮，点击标题可跳转。
- 阅读位置按**文档 + 模式**分别记忆，切换标签页不会跳到别的文件的位置。
- **File ▸ Restore Last Session** 一键重新打开上次退出时仍处于打开状态的所有文档，并回到各自保存的位置。
- **View ▸ Refresh File**（`F5`）从磁盘重新读取当前文件——被其他程序修改后用它刷新。

### Git

- 仓库状态、暂存/取消暂存、提交、分支切换和 diff 视图。
- 对工作区内任意仓库生效，包括通过 SSH 打开的远端目录。

## 快捷键

| 快捷键 | 作用 |
| --- | --- |
| `Ctrl` + `O` | 打开目录 |
| `Ctrl` + `Shift` + `O` | 打开文件 |
| `Ctrl` + `S` | 保存当前文档 |
| `Ctrl` + `F` | 在当前文档中查找 |
| `F5` | 从磁盘刷新当前文档 |
| `Ctrl` + `B` | 显示/隐藏左侧工作区栏 |
| `Ctrl` + `Shift` + `B` | 显示/隐藏右侧大纲栏 |
| `Ctrl` + `,` | 设置 |
| `Ctrl` + `R` / `Ctrl` + `Shift` + `R` | 重载 / 强制重载窗口 |
| `Ctrl` + `Shift` + `I` | 打开开发者工具 |

双击分栏线可隐藏/显示该栏，拖动可调整宽度。

## 数据存放位置

设置项（最近目录、最近文件、SSH 连接、主题、窗口尺寸、打开的标签页及阅读位置）保存在应用的 user-data 目录：

- Windows：`%APPDATA%\Last Markdown`
- Linux：`~/.config/Last Markdown`
- macOS：`~/Library/Application Support/Last Markdown`

从旧名 *Composer Markdown Editor* 改名后，首次启动会自动把原来的设置文件复制过来，无需重新添加。

## 技术栈

- [Electron](https://www.electronjs.org/)
- [React](https://react.dev/)
- [TypeScript](https://www.typescriptlang.org/)
- [Vite](https://vitejs.dev/) / [electron-vite](https://electron-vite.org/)
- [Tailwind CSS](https://tailwindcss.com/)
- [Zustand](https://github.com/pmndrs/zustand) 状态管理
- [simple-git](https://github.com/steveukx/git-js) Git 操作
- [ssh2](https://github.com/mscdex/ssh2) SSH/SFTP

## 开始使用

### 环境要求

- Node.js 20+
- npm 或 pnpm

### 安装

```bash
cd last-markdown
npm install
```

### 开发

```bash
# 默认启动脚本
npm run dev

# 没有可用 GPU 的 Linux 虚拟机 / rootless 容器
npm run dev:linux
```

### 构建

```bash
npm run build
```

### 打包

```bash
# 当前平台
npm run dist

# 指定平台
npm run dist:win
npm run dist:mac
npm run dist:linux
```

Windows 安装包必须在 Windows 上打（NSIS 限制），macOS 安装包必须在 macOS 上打。GitHub Actions 在每次推送到 `main` 时为三个平台各构建一份，并在 `v*` 标签上发布 GitHub Release。产物命名为 `<产品名>-<版本>-<平台>-<架构>[-<类型>].<ext>`，例如 `Last Markdown-1.0.1-win-x64-setup.exe`。

### 代码检查与格式化

```bash
npm run lint
npm run format
```

> 已知问题：Prettier 格式化 `package.json` 时会丢掉部分字段，而 `npm run format` 作用于整个仓库。建议只对改动过的文件执行 `prettier --write`，或把 `package.json` 排除在外。

## 目录结构

```
src/
├── components/
│   ├── editor/        # 标签栏、所见即所得、源码、预览、图片、diff、查找、大纲
│   ├── sidebar/       # 工作区条目、文件树、右键菜单、行内重命名
│   ├── git/           # Git 面板、分支选择、提交对话框
│   └── modals/        # 设置、SSH 连接、远端文件/目录选择
├── main/              # Electron 主进程
│   ├── git/           # 本地与远端 git 客户端
│   ├── ipc/           # IPC 处理器注册
│   ├── settings/      # 持久化设置存储
│   ├── ssh/           # SSH / SFTP 客户端
│   ├── index.ts       # 入口
│   ├── menu.ts        # 原生应用菜单
│   └── window.ts      # 窗口创建、文件监听
├── preload/           # 暴露给渲染进程的 contextBridge API
├── renderer/          # React 入口
├── services/          # 渲染进程侧的文件/设置/后端服务客户端
├── stores/            # zustand：文档、文件树、工作区、SSH、UI
├── types/             # 共享类型与 IPC 通道名
└── utils/             # Markdown 标题解析、路径、滚动位置记忆
```

## 许可证

本项目采用 GNU Affero General Public License v3.0（AGPL-3.0）授权，详见 [LICENSE](./LICENSE)。
