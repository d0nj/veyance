# Veyance

A fast, tiny desktop download manager built in Rust and rendered on the GPU with [Rune](https://github.com/anomalyco/rune).

No Electron, no JVM, and no 300 MB idle tax. Just parallel range transfers, dynamic work-stealing so the last 5% doesn't crawl, fixed 128 KB write buffers, and an interface that stays out of your way.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/hero-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/hero-light.png">
    <img src="docs/screenshots/hero-dark.png" alt="Veyance showing multi-segment HTTP Range downloads and live throughput" width="100%">
  </picture>
</p>

<p align="center">
  <img src="docs/screenshots/hero-light.png" alt="Veyance light theme" width="49%">
  <img src="docs/screenshots/batch-composer.png" alt="Batch wildcard URL composer" width="49%">
</p>

<p align="center">
  <img src="docs/screenshots/settings.png" alt="Settings, queue scheduler, proxy, and browser API" width="100%">
</p>

## Install

Grab the latest Windows installer (`x64` or `arm64`) or portable zip from [GitHub Releases](https://github.com/d0nj/veyance/releases/latest).

The installer is a standalone native Rust Win32 setup binary (`veyance-setup.exe`). It installs per-user into `%LOCALAPPDATA%\Programs\Veyance` with no admin prompt, adds Start Menu and `veyance://` protocol integration, and supports unattended installs:

```powershell
# Silent install with desktop shortcut and launch
.\veyance-0.1.0-windows-x64-setup.exe --silent --desktop-shortcut --launch

# Custom directory (NSIS-compatible flags also work)
.\veyance-0.1.0-windows-x64-setup.exe /S /D=D:\Tools\Veyance
```

Veyance checks `d0nj/veyance` releases in-app, verifies every downloaded update against the release `SHA256SUMS.txt`, and upgrades silently on restart.

To uninstall later, use Windows Settings → Apps or run:

```powershell
& "$env:LOCALAPPDATA\Programs\Veyance\veyance.exe" --uninstall
```

Your downloaded files stay untouched.

## What it does

- **Multi-lane HTTP/HTTPS engine**: Splits range downloads across up to 16 connections. When a fast lane finishes early, it bisects the slowest remaining segment and helps finish it.
- **Multi-source mirrors**: Give a download extra mirror URLs and workers spread across them, failing over automatically on timeouts, rate limits, or bad range responses.
- **Refresh expired links**: If a signed CDN link expires at 80%, swap in a fresh URL from the inspector and pick up right where your `.part` file left off.
- **Batch patterns and file drops**: Paste `https://cdn.example.com/pkg-[01-20].tar.zst` (or `[a-f]`, or stepped ranges like `[0-100:5]`) to queue a whole set at once, or drop `.txt` and Windows `.url` files onto the window.
- **Queues and scheduling**: Split work across Main and Night queues with per-queue concurrency, time windows (including overnight windows like `22:00` to `06:00`), priority ordering, and optional post-queue actions (`Notify`, `Sleep`, `Shutdown`).
- **Low RAM by design**: Uses a single shared positional file handle, NTFS sparse pre-allocation so multi-GB files don't stall, zero-CPU idle polling, and releases GPU memory while minimized to the system tray.
- **Proxies, headers, and checksums**: System, direct, or manual HTTP/HTTPS/SOCKS5 proxies, per-transfer `Referer` and custom headers, category subfolders, and streaming SHA-256 / SHA-512 verification.

## Shortcuts

`Ctrl+N` Add URL · `Ctrl+F` Filter · `Ctrl+I` Inspector · `Ctrl+B` Collapse sidebar · `Space` Pause / resume · `Right-click` / `Menu` Context menu · `Up` / `Down` Navigate · `Delete` Remove · `Escape` Dismiss

## Browser extension (Chrome & Firefox)

Capture browser downloads automatically or right-click any link with **Download with Veyance** (`extensions/browser/`).

1. Turn on **Browser API** in Veyance Settings and copy your Bearer token.
2. **Chrome / Edge / Brave:** open `chrome://extensions`, enable Developer mode, and load `extensions/browser/` (or grab `veyance-extension-*-chrome.zip` from Releases).
3. **Firefox:** grab `veyance-extension-*-firefox.xpi` from Releases (or run `./scripts/package-extension.ps1`) and load it in `about:debugging`.
4. Paste your Bearer token in the extension popup Settings.

## Local API

The same localhost endpoint (`127.0.0.1:6890`) works from scripts and CLIs too:

```bash
curl -X POST http://127.0.0.1:6890/api/v1/downloads \
  -H "Authorization: Bearer <token>" \
  -H "Content-Type: application/json" \
  -d '{"url":"https://example.com/archive.tar.zst","mirrors":["https://mirror.example.com/archive.tar.zst"]}'
```

Also exposes `GET /api/v1/health`, `GET /api/v1/downloads`, and `POST /api/v1/downloads/{id}/{pause,resume,retry}`, plus `pause-all` / `resume-all`.

## Build from source

Requires Rust `1.99+` with the Windows MSVC toolchain (`x86_64-pc-windows-msvc`):

```powershell
# Run in dev mode
cargo run

# Preview built-in scenes (empty, active, add-url, batch, collapsed, settings, light)
cargo run -- --fixture active

# Build release binary, portable zip, .tar.zst payload, custom setup EXE, and SHA256SUMS
./scripts/package.ps1 -Profile release
```

[Releases](https://github.com/d0nj/veyance/releases) · [CI](https://github.com/d0nj/veyance/actions/workflows/ci.yml) · [Changelog](CHANGELOG.md) · [License](LICENSE)

MIT.
