# Veyance Browser Extension

Captures downloads and right-clicked links from Chrome, Edge, Brave, Opera, and Firefox straight into Veyance over its authenticated localhost API (`127.0.0.1:6890`). By default, captured downloads open a confirmation dialog in Veyance so you can review the filename, size, and destination folder before starting; this can be toggled in extension **Settings**.

## Browser Requirements

- **Chrome / Chromium:** version `123` or later (`manifest.json`)
- **Firefox:** version `142.0` or later (`manifest.firefox.json`)

## Setup in Veyance

1. Open Veyance → **Settings** → **Browser API**.
2. Enable **Browser API** and click **Copy token**.
3. Open the Veyance extension popup → **Settings**, paste the token, and click **Save**.

## Optional Cookie Forwarding

Cookie forwarding is **off by default** for least-privilege install permissions (`downloads`, `contextMenus`, `storage`, and localhost-only host access).

To forward site cookies and `User-Agent` headers for authenticated downloads:

1. Open the Veyance extension popup → **Settings**.
2. Enable **Forward page cookies (authenticated downloads)**.
3. Approve the browser's runtime permission prompt (optional `cookies` + HTTP/HTTPS host permissions, plus Firefox `websiteContent` data consent).

Turning the toggle off immediately disables cookie forwarding and revokes the optional permissions.

## Load Unpacked in Chrome / Edge / Brave

1. Open `chrome://extensions` and turn on **Developer mode**.
2. Click **Load unpacked** and select `extensions/browser/`.

## Store Packaging & Loading in Firefox

Build Chrome Web Store (`.zip`) and Firefox AMO (`.xpi`) packages with:

```powershell
./scripts/package-extension.ps1
```

Store-listed manifests intentionally omit `update_url` to comply with Chrome Web Store and Firefox AMO policies.

To test the packaged Firefox build locally, open `about:debugging#/runtime/this-firefox` → **Load Temporary Add-on** and select `dist/veyance-extension-0.1.1-firefox.xpi`.

## Privacy

See [PRIVACY.md](PRIVACY.md) for the full extension privacy policy.
