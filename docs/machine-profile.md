# Machine & Environment Profile

Captured directly from the host system for reference during architecture, design, and testing.
All components built in `kitty-pro-max` must discover capabilities at runtime through swappable adapters rather than hardcoding to these exact binaries, drivers, or desktop services.

## OS, Kernel & Desktop

- **Distro:** CachyOS Linux (`ID=cachyos`, `ID_LIKE=arch`)
- **Kernel:** `7.3.4-1-cachyos` (`x86_64`)
- **Desktop / Compositor:** KDE Plasma Wayland (`XDG_CURRENT_DESKTOP=KDE`, `XDG_SESSION_TYPE=wayland`, `kwin_wayland`)
- **Display:** `eDP-1`, `2560x1600@165.00Hz`, geometry `2048x1280`, scale `1.25`
- **Desktop control interfaces:** `qdbus6`, `kscreen-doctor`
- **Clipboard:** `wl-copy` (Wayland)
- **Audio stack:** PipeWire `1.6.11` with WirePlumber (`wpctl`, `pactl`)

## Hardware

- **CPU:** Intel Core i7-14650HX (16 cores, 24 threads)
- **Memory:** 31 GiB RAM, 31 GiB swap
- **GPU:** NVIDIA GeForce RTX 4060 Laptop GPU (8188 MiB VRAM, driver `620.70.06`)
- **Sysfs / DRM interfaces:** `/sys/class/drm` (`card1`, `renderD128`), `/sys/class/hwmon` (`hwmon0`-`hwmon8`)

## Terminal & Fonts

- **Kitty:** `0.51.0`
- **Installed user configs (preserve non-destructively):**
  - `~/.config/kitty/kitty.conf`
  - `~/.config/kitty/kde_workspace.conf`
  - `~/.config/kitty/dark-theme.auto.conf`
- **Remote control:** Not yet enabled in `~/.config/kitty/*.conf`
- **Fonts:** `JetBrainsMono Nerd Font` (Mono / Propo / NL), `FantasqueSansM Nerd Font`, `Fira Sans`

## Existing User Tools & Runtimes

- **AI CLIs:** `agy` (`~/.local/bin/agy`), `claude` (`~/.local/bin/claude`), plus `codex` target support
- **Terminal browser:** `kb` (`~/.local/bin/kb`, state in `~/.kittybrowser`), supporting `--name`, `--headless`, `--dark`/`--light`, `--devtools`, `kb ctl`, and `kb mcp`
- **Terminal editors:** `micro` `2.0.15` (mouse-friendly, non-modal), `nvim`, `vim`, `nano`
- **Desktop IDE:** `code` (VS Code)
- **System / resource tools:** `btop` `1.4.8` (built with `GPU_SUPPORT=true`), `nvidia-smi`
- **Containers:** Docker `29.10.0`
- **Mobile / Game / Web toolchains:** `flutter`, `dart`, `adb`, `~/.local/bin/emulator` (wraps Android SDK emulator with `QT_QPA_PLATFORM=xcb`), `godot`, `godot-mono` (`4.7.2`), `unity`, `blender`, `node` `v24.20.0`, `pnpm`, `bun`, `python3` (`3.14.10`), `uv`, `rustc` (`1.100.0`), `cargo`

## Portability & Non-Destructive Constraints

- **Swappable providers:** Telemetry (CPU/RAM/net via `/proc` & `/sys`, GPU via vendor-neutral adapter supporting NVIDIA/AMD/Intel/DRM), containers (Docker/Podman socket or CLI), browser (`kb` or external), editor (`micro`, `hx`, `nvim`, `nano`, or `$EDITOR`), file manager, and window launcher (KWin/XDG/generic Wayland) must sit behind small adapter interfaces.
- **No destructive config edits:** Never overwrite `~/.config/kitty/kitty.conf` silently; isolate Kitty overrides into an explicit opt-in include or wrapper socket/session config.
