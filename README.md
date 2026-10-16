# Last Markdown

A desktop Markdown editor built with Electron and React. It works on local folders **and** remote folders over SSH/SFTP, and combines a WYSIWYG editor, a source editor and a preview with Git integration, an outline panel and per-document reading positions.

[English](./README.md) | [简体中文](./README.zh-CN.md)

## Features

### Workspaces

- Open a local folder through the dialog or by drag-and-drop, or browse a remote folder over SSH/SFTP (password, private key or agent).
- Several roots in one window. Each workspace row collapses, hiding the file tree and the Git panel that belong to it.
- Opening a file from anywhere reveals it in the sidebar: its root is activated, the folders above it expand and its row scrolls into view.
- Recently used folders, files and SSH connections are remembered. Recent files can be removed one by one in **Settings → Recent Files**.

### Editing

- WYSIWYG editing powered by [Milkdown](https://milkdown.dev/) (Crepe).
- Source editing powered by [CodeMirror](https://codemirror.net/) 6.
- Preview with Mermaid diagrams, admonition containers and syntax-highlighted code blocks.
- Images and other binary files open in their own read-only tab.
- One find bar that works across preview, WYSIWYG and source modes.

### Reading

- The outline panel follows the heading currently in view in every mode, and jumps to a heading when you click it.
- Scroll position is remembered **per document and per mode**, so switching tabs never moves you to another file's position.
- **File ▸ Restore Last Session** reopens every document that was open when the app last closed, each at its saved position.
- **View ▸ Refresh File** (`F5`) re-reads the current file from disk — use it after another program has edited the file.

### Git

- Repository status, stage / unstage, commit, branch switching and a diff view.
- Works for any repository inside the opened workspace, including remote folders over SSH.

## Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl` + `O` | Open folder |
| `Ctrl` + `Shift` + `O` | Open file |
| `Ctrl` + `S` | Save current document |
| `Ctrl` + `F` | Find in the current document |
| `F5` | Refresh the current document from disk |
| `Ctrl` + `B` | Show / hide the workspace column |
| `Ctrl` + `Shift` + `B` | Show / hide the outline column |
| `Ctrl` + `,` | Settings |
| `Ctrl` + `R` / `Ctrl` + `Shift` + `R` | Reload / force reload the window |
| `Ctrl` + `Shift` + `I` | Toggle developer tools |

Double-clicking a column divider hides or shows that column; dragging it resizes.

## Data location

Settings (recent folders, recent files, SSH connections, theme, window size, open tabs and reading positions) live in the app's user-data directory:

- Windows: `%APPDATA%\Last Markdown`
- Linux: `~/.config/Last Markdown`
- macOS: `~/Library/Application Support/Last Markdown`

On the first launch after the rename from *Composer Markdown Editor*, the previous settings file is copied over automatically, so nothing has to be re-added by hand.

## Tech Stack

- [Electron](https://www.electronjs.org/)
- [React](https://react.dev/)
- [TypeScript](https://www.typescriptlang.org/)
- [Vite](https://vitejs.dev/) / [electron-vite](https://electron-vite.org/)
- [Tailwind CSS](https://tailwindcss.com/)
- [Zustand](https://github.com/pmndrs/zustand) for state management
- [simple-git](https://github.com/steveukx/git-js) for Git operations
- [ssh2](https://github.com/mscdex/ssh2) for SSH/SFTP

## Getting Started

### Prerequisites

- Node.js 20+
- npm or pnpm

### Install

```bash
cd last-markdown
npm install
```

### Development

```bash
# Default dev script
npm run dev

# Linux VMs / rootless containers without a working GPU
npm run dev:linux
```

### Build

```bash
npm run build
```

### Package

```bash
# Current platform
npm run dist

# Specific platform
npm run dist:win
npm run dist:mac
npm run dist:linux
```

Windows packaging has to run on Windows (NSIS needs it); macOS packaging has to run on macOS. GitHub Actions builds all three on every push to `main`, and publishes a GitHub Release for `v*` tags. Assets are named `<Product>-<version>-<platform>-<arch>[-<kind>].<ext>`, for example `Last Markdown-1.0.1-win-x64-setup.exe`.

### Lint & Format

```bash
npm run lint
npm run format
```

> Known issue: Prettier drops fields from `package.json` when it formats it, and `npm run format` covers the whole repository. Run `prettier --write` on the files you touched instead of the whole tree, or keep `package.json` out of it.

## Project Structure

```
src/
├── components/
│   ├── editor/        # tabs, WYSIWYG, source, preview, image, diff, find, outline
│   ├── sidebar/       # workspace rows, file tree, context menu, inline rename
│   ├── git/           # Git panel, branch selector, commit dialog
│   └── modals/        # settings, SSH connect, remote file / path pickers
├── main/              # Electron main process
│   ├── git/           # local and remote git clients
│   ├── ipc/           # IPC handler registration
│   ├── settings/      # persistent settings store
│   ├── ssh/           # SSH / SFTP clients
│   ├── index.ts       # entry point
│   ├── menu.ts        # native application menu
│   └── window.ts      # window creation, file watching
├── preload/           # contextBridge API exposed to the renderer
├── renderer/          # React entry point
├── services/          # renderer-side clients for fs / settings / providers
├── stores/            # zustand stores: documents, tree, workspace, ssh, ui
├── types/             # shared types and IPC channel names
└── utils/             # markdown heading parsing, paths, scroll memory
```

## License

This project is licensed under the GNU Affero General Public License v3.0 (AGPL-3.0). See [LICENSE](./LICENSE) for details.
