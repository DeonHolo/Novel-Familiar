# Novel Familiar for Windows: native development shell

The Tauri 2 window displays the same Rust/Leptos reader and private local host as the browser build. It adds a Windows desktop window without putting your book or model files into the executable; the packaged startup HTML is only a generic screen. No native shell/filesystem IPC, plugins, notifications, telemetry, remote release service, or automatic update controls are enabled.

## Current local build

The supported Tauri toolchain on Windows is Microsoft C++ Build Tools + Rust MSVC + Edge WebView2. The existing isolated Windows GNU experiment (`Build-Windows.ps1`) encountered an access violation in Tauri's build script; use the official MSVC route. On the prepared Windows PC, after Build Tools and SDK installation completes, run `Build-Windows-Msvc.ps1 -Fetch` for the native debug shell (or `-Release` for release). Rust itself and downloaded dependency artifacts remain in the isolated project toolchain. `Start-Reading-Room.cmd` opens the compiled shell after the shared backend/frontend build has succeeded. The normal browser preview on 8788 is independent.

The independent `host-check` crate compiles the exact native process manager without Tauri. Its local disposable-profile check passed: refuses an occupied 8789, verifies engine PID and health, closes the owned process, releases 8789, leaves 8788 alone. That does not prove that a Tauri WebView2 window renders.

A complete portable archive must have the executable beside a `reader/` runtime containing the shared compiled frontend, Node server, all local-engine runtime JS files, native importer and evidence binaries, and the included Node/PDF helper runtimes. It must exclude private fixtures, novels, model weights, caches and developer runtime profiles. The development shell is not in itself a distributable portable bundle. No installer is currently built by this crate.

## Safety and data

- Dedicated IPv4 loopback 8789, independent from browser preview 8788. Refuses to start on an occupied port, never kills other listeners.
- Launches only the app's known Node host. Confirms its exact Windows listener PID and service/instance/worktree health before loading the URL. No native privileged API exposed to web content.
- Windows Job Object keeps the app-owned host and subprocesses together. On application exit the operating system closes that process group, not any separately opened browser preview.
- Data and WebView2 profile: `%LOCALAPPDATA%\IggyReadingRoom\reader-v1` and `%LOCALAPPDATA%\IggyReadingRoom\WebView2`. No automatic migration of browser shelf, test corpus, or reading progress. Existing Windows user folder permissions apply. The portable runtime's model directory is `%LOCALAPPDATA%\IggyReadingRoom\inference`. In the project development worktree only, the shell may reuse `.tools/inference` or a trusted launch environment's `READER_INFERENCE_DIR` pointing to an existing canonical absolute local-drive directory. No network path, model copying, or bypass of model/validator verification.
- Navigation is restricted to the same loopback origin. Original PDF links open a separately constrained in-app window. Do not assume the original PDF viewer works until tested in WebView2.

Automatic updates are a later signed release capability. A release repository/channel and trusted signing key are required; no placeholder update menu, unsigned download-and-execute or app-data replacement. Portable ZIP update packaging must be tested separately from the standard Tauri installer-channel updater.