# 0001. Rust and Ratatui on Top of Kitty

Status: accepted

We build `kitty-pro-max` in Rust using Ratatui on top of Kitty (`kitty @` remote control and isolated session config), rather than Python Textual, an Electron/Tauri wrapper, or a C fork of Kitty. Kitty stays the untouched GPU terminal engine, while Rust delivers instant startup, low memory overhead, and single-binary UI chrome around native Kitty panes.
