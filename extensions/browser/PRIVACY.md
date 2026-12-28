# Veyance Browser Extension Privacy Policy

Last updated: 2026-12-28

The Veyance browser extension hands off browser downloads and right-clicked links to the Veyance desktop application running on your own computer.

## Data Processed

- **Download handoff metadata (required for core functionality):** Download URLs, page referrer URLs, and suggested filenames for downloads you start or links you explicitly send to Veyance.
- **Authenticated download headers (optional, off by default):** Site cookies and browser `User-Agent` headers are read and forwarded only if you explicitly enable **Forward page cookies (authenticated downloads)** in the extension Settings and grant the browser's optional cookie, host, and Firefox `websiteContent` permissions.

## Local-Only Transmission

- All data is transmitted strictly to your local Veyance desktop app over `http://127.0.0.1` or `http://localhost` using the Bearer token you configure in Settings.
- The extension never sends data to external or remote servers.
- The extension contains no analytics, telemetry, crash reporting, tracking, or advertising, and never sells or shares user data with third parties.

## Local Storage

- Extension settings (localhost server URL, Bearer token, interception rules, excluded domains, and cookie forwarding preference) are stored locally in your browser via `storage.local` (`chrome.storage.local` / `browser.storage.local`) and never synced externally by the extension.

## Managing and Revoking Permissions

You can disable cookie forwarding and revoke the optional cookie and host permissions at any time:

- **In the extension:** Open the Veyance popup → **Settings** and toggle off **Forward page cookies (authenticated downloads)**. The extension disables cookie forwarding and immediately calls the browser API to revoke optional permissions.
- **In your browser:** Manage or revoke optional permissions from `chrome://extensions` (Chromium browsers) or `about:addons` → Veyance → **Permissions and data** (Firefox). The extension automatically detects revocation and turns cookie forwarding off.

## Contact

Source code and issue tracker: <https://github.com/d0nj/veyance>
