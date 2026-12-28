# Veyance Browser Extension

Captures downloads and right-clicked links from Chrome, Edge, Brave, Opera, and Firefox straight into Veyance over its authenticated localhost API (`127.0.0.1:6890`).

## Setup in Veyance

1. Open Veyance → **Settings** → **Browser API**.
2. Enable **Browser API** and click **Copy token**.
3. Open the Veyance extension popup → Settings, paste the token, and click **Save**.

## Load unpacked in Chrome / Edge / Brave

1. Open `chrome://extensions` and turn on **Developer mode**.
2. Click **Load unpacked** and select `extensions/browser/`.

## Load in Firefox

Package the Firefox `.xpi` (or swap `manifest.firefox.json` as `manifest.json`):

```powershell
./scripts/package-extension.ps1
```

Then open `about:debugging#/runtime/this-firefox` → **Load Temporary Add-on** and select `dist/veyance-extension-0.1.0-firefox.xpi`.
