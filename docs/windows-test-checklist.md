# Windows Manual Test Checklist

Run this on the dual-boot Windows 11 against a CI-built artifact. Tick each item and use the `Notes:` line for anything that failed or looked odd (error text, screenshot name, what you expected).

## Where to get the build

1. Open the `release.yml` run: https://github.com/Ahmed-Abdelnasser-Dev/tony-the-cat/actions/runs/46409126430
2. Download the artifact `tony-the-cat-windows` and unzip it. It contains `TonyTheCat_<version>_x64-setup.exe` and `TonyTheCat_<version>_x64_portable.zip`.
3. The binaries are unsigned. If SmartScreen blocks the first run, click **More info**, then **Run anyway**.

## Installer

- [ ] The installer runs with no UAC (administrator) prompt and adds a Start menu entry.
  Notes:
- [ ] The app launches with no console window.
  Notes:

## Terminal and Panes

- [ ] A new terminal **Pane** opens PowerShell and `echo $PSVersionTable.PSVersion` renders.
  Notes:
- [ ] Resizing the window reflows the terminal.
  Notes:
- [ ] Agent **Pane**: if an npm-installed agent CLI (for example `claude`) is present, it is found and starts.
  Notes:
- [ ] With no agent CLI installed, an agent **Pane** opens PowerShell showing the yellow "CLI not found on PATH" notice.
  Notes:

- [ ] Close an idle terminal **Pane**: no "process running" confirmation.
  Notes:
- [ ] In a terminal **Pane** run `ping -t 127.0.0.1`, then close the **Pane**: the confirmation appears.
  Notes:

## File explorer

- [ ] The file explorer goes to `C:\Users`, then up to `C:\`, and stops there.
  Notes:

## System monitor

- [ ] The system monitor shows nonzero CPU and RAM, and the real GPU if you have an NVIDIA card. (The process list may be empty on the first sample and fills on the next poll.)
  Notes:
- [ ] Watch 30 seconds of telemetry: no console windows flash.
  Notes:

## Webpage preview and links

- [ ] The webpage preview loads `https://example.com`.
  Notes:
- [ ] "Open externally" on `https://example.com/?a=1&b=2` opens the browser on exactly that URL.
  Notes:
- [ ] After opening a URL externally, no `cmd` or PowerShell window flashes.
  Notes:

## Integrations

- [ ] If Neovim or micro is installed, launching it from the integrations menu opens it in a visible console window.
  Notes:

## Portable

- [ ] The portable exe launches from `C:\Users\<you>\Downloads\Tony The Cat\` (a folder with spaces).
  Notes:

## Persistence and uninstall

- [ ] Create a **Workspace**, close the app, relaunch: the **Workspace** persists and `%APPDATA%\tony-the-cat\workspaces.toml` exists.
  Notes:
- [ ] Uninstalling from Settings > Apps removes the app.
  Notes:

## How to report results

Comment on draft PR #21 (https://github.com/Ahmed-Abdelnasser-Dev/tony-the-cat/pull/21) with the failing items and their notes, or open a new GitHub issue per failure. Include the Windows version (`winver`) and whether you used the installer or the portable zip.
