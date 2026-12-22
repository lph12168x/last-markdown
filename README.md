<p align="center"><img src="build/icon.png" width="76" height="76" alt=""></p>

# Last Markdown

[![Native desktop](https://github.com/lph12168x/last-markdown/actions/workflows/build.yml/badge.svg?branch=main)](https://github.com/lph12168x/last-markdown/actions/workflows/build.yml) · [AGPL-3.0](LICENSE) · English · [简体中文](README.zh-CN.md)

Last Markdown is a native Markdown editor for reading large manuals and editing files on your computer or over SSH. Open a remote folder, jump to a numbered section, edit the text, and review the Git diff in the same window.

## Get the app

| Version | Where to get it |
| --- | --- |
| **Rust 2.x** · `main` | [GitHub Actions builds](https://github.com/lph12168x/last-markdown/actions/workflows/build.yml?query=branch%3Amain) for Windows, Linux and macOS, or build from source below. |
| **Electron 1.x** · [electron branch](https://github.com/lph12168x/last-markdown/tree/electron) | [Download v1.0.1](https://github.com/lph12168x/last-markdown/releases/tag/v1.0.1) for the previous desktop app. |

For a Rust build, sign in to GitHub, open a successful **Native desktop** run on `main`, and download the **Artifacts** archive for your OS. Extract the archive before launching the executable. On Linux and macOS you may need to restore the executable bit with `chmod +x`.

The Rust app uses eframe, egui and OpenGL. It runs without a browser engine or Node.js. On first launch it can import your previous workspace, recent items and theme. It writes settings to `Last Markdown/native.json` in the OS configuration directory and leaves the old settings intact.

## Read a long document

The preview lays out blocks near the viewport. Images, Mermaid diagrams and syntax highlighting are processed in the background.

- **Navigate by section.** Only Markdown headings that start with a number appear in the outline. For example, `## 2.3 Registers` appears under chapter 2. Scrolling through a table of contents at the start of the file leaves the sidebar in place. The highlight follows the actual headings in the body.
- **Find your place.** Filter by chapter number or title and press Enter to open the first match. Click the locate button to clear the filter and return to the current chapter. Use F11 for focused reading.
- **Adjust scrolling.** Wheel speed defaults to 3× and ranges from 1× to 6× in Settings. Pixel scrolling and zoom gestures keep their normal sensitivity.

## Edit local and remote files

1. Open a local folder or click **SSH** and enter a host, user and port. Leave the folder blank to start at the remote home directory. Use an SSH agent, a default key, a password or a private key with an optional passphrase. Passwords and passphrases stay in memory.
2. Choose a folder to add to the workspace. The top bar controls where the next file opens. The status bar identifies the current file. Switching hosts leaves each tab's save destination unchanged.
3. Switch between preview, rich text and Markdown source. Files larger than 64 KiB open in block editing or 160-line source pages. Use the toolbar to switch to continuous editing. The editor checks for external changes before overwriting a file.
4. Select a workspace root to switch the file tree and Git panel. Inspect diffs, stage changes, write multiline commits, view history or switch branches. Save pending edits before disconnecting. Disconnecting closes that host’s tabs and removes its workspace roots.

Use the recent menu to restore the previous session. Drag files or folders into the window, or use the tree's context menu to manage them. Deletion is permanent and limited to files and empty folders.

On macOS, use Command for the Ctrl shortcuts listed below.

| Action | Shortcut |
| --- | --- |
| Add folder / open files | `Ctrl+O` / `Ctrl+Shift+O` |
| Search / next / previous | `Ctrl+F` / `Enter` / `Shift+Enter` |
| Save / save a local copy | `Ctrl+S` / `Ctrl+Shift+S` |
| Apply a block edit / reload | `Ctrl+Enter` / `F5` |
| Toggle workspace / outline | `Ctrl+B` / `Ctrl+Shift+B` |
| Focus mode / fullscreen | `F11` / `Ctrl+Shift+F11` |
| Settings / close tab | `Ctrl+,` / `Ctrl+W` |

### Remote requirements

Install OpenSSH locally and Git on each host where you use Git features. The first connection accepts a new host key. A changed key blocks reconnection.

| Mode | Server requirements |
| --- | --- |
| SSH | POSIX shell, GNU findutils, coreutils and `cmp`. Saving needs write access to the containing directory. |
| SFTP only | SFTP v3 and `posix-rename@openssh.com` for safe replacement. No shell is required. Remote Git is unavailable. |

### Preview limits

Use UTF-8 files. The preview does not fetch HTTP images. Code blocks above 32 KiB or 512 lines use plain text. Complex block editing, HTML/CSS and Mermaid rendering may differ from the Electron version. See the [feature comparison](docs/electron-parity.zh-CN.md) in Chinese.

## Build from source

Install stable Rust and a system linker. On Windows use Visual Studio C++ Build Tools or MinGW. On macOS install the Xcode Command Line Tools. On Linux use X11 or Wayland with OpenGL.

<details>
<summary>Ubuntu dependencies for building and running desktop tests</summary>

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
cargo run --locked --release -- README.md
~~~

The executable is `target/release/last-markdown` (`.exe` on Windows). For a per-user Windows installer, install NSIS 3, create the `dist` directory and run `makensis build/windows.nsi` after building.

## Tests and benchmarks

~~~sh
cargo test --locked --release
python3 tests/regression.py --desktop
~~~

Use `python` on Windows. The [regression guide](tests/README.md) covers setup, optional SSH tests and dedicated scratch directories. Run the window benchmark against a local file or a remote manual.

~~~sh
cargo run --locked --release -- --bench run.json README.md
cargo run --locked --release -- --bench remote.json --ssh user@host /absolute/path/manual.md
~~~

The benchmark uses isolated settings. It measures first visible layout and three 155-frame passes for scrollbar dragging, continuous reading and section jumps. Times are in milliseconds and exclude physical display latency. Add `snap` to the report name for screenshots or `dark` for dark mode. For timing comparisons, omit screenshots. Keep reports and their `.toc` files private when they contain sensitive headings.
