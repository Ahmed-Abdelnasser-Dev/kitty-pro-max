# Tony The Cat

A Wave-inspired developer **Cockpit** built with Tauri, React, TypeScript, xterm.js, and Rust.

## Features

- **Workspace Sidebar**: Create, filter, inline-rename (`F2` or double-click), switch, and remove **Workspaces** (including 0-workspace state) backed by `~/.config/tony-the-cat/workspaces.toml`, with expanded **Pane** trees showing running and attention indicators.
- **Native Folder Picker**: Browse and pick any project folder via the system file dialog inside the New Workspace modal, alongside auto-detected project suggestions.
- **Top Bar & Command Palette (`Ctrl+K`)**: Workspace switcher, fuzzy command palette, one-click AI CLI launchers (`Claude`, `Gemini`, `Codex`; `Shift+Click` for a duplicate terminal), `New Pane` menu, `70/30 Split`, `50/50 Split`, and `Focus` layout presets, plus Dark/Light theme toggle.
- **Cockpit Canvas & Panes**:
  - **Terminal & Agent Panes**: Embedded `xterm.js` backed by `portable-pty` (`tony-pty`), with active child-process close guards and inline restart controls on exit.
  - **File Explorer & Text Editor**: Project directory browser paired with a scroll-synchronized editor (`Ctrl+S` save and unsaved-changes close protection).
  - **System & Containers**: Live CPU, memory, GPU/VRAM, top processes, and Docker container Start/Stop controls.
  - **Webpage Preview**: Embedded HTTP/HTTPS preview pane with URL validation.
- **Status Bar**: Live workspace, git branch, CPU, memory, GPU, and Docker summary bar.

## Keyboard Shortcuts

- `Ctrl+K`: Open Command Palette
- `Ctrl+B`: Toggle Sidebar
- `Ctrl+Alt+[` / `]`: Previous / Next **Workspace**
- `Ctrl+Alt+F`: Toggle Focus layout
- `Ctrl+Alt+R`: Open System & Containers **Pane**
- `Ctrl+S`: Save active file in Text Editor **Pane**
- `F2`: Inline rename focused **Workspace** in Sidebar

## Build & Run

Prerequisites: Node.js + `pnpm`, Rust toolchain, and Tauri system dependencies (`webkit2gtk-4.1`, `gtk3`).

```bash
cd apps/cockpit && pnpm install && pnpm build
cd ../..
cargo build --release -p tony-the-cat-desktop --features custom-protocol
./target/release/tony-the-cat-desktop
```

Install binary and desktop entry (`Tony The Cat`):

```bash
install -Dm755 target/release/tony-the-cat-desktop ~/.local/bin/tony-the-cat-desktop
ln -sf ~/.local/bin/tony-the-cat-desktop ~/.local/bin/tony-the-cat
install -Dm644 assets/tony-the-cat.png ~/.local/share/icons/tony-the-cat.png
sed "s#^Exec=.*#Exec=$HOME/.local/bin/tony-the-cat#" assets/tony-the-cat.desktop > ~/.local/share/applications/tony-the-cat.desktop
```

## Verification

```bash
cd apps/cockpit && pnpm test -- --run && pnpm build
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```
