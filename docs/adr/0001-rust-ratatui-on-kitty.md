# 0001. Rust and Ratatui on Top of Kitty

Status: superseded by ADR 0003 (Tauri + React Desktop Cockpit)

We originally built `tony-the-cat` (formerly `kitty-pro-max`) in Rust using Ratatui on top of Kitty (`kitty @` remote control and isolated session config), rather than Python Textual, an Electron/Tauri wrapper, or a C fork of Kitty. Kitty stayed the GPU terminal engine while Rust delivered UI chrome around native Kitty panes.
