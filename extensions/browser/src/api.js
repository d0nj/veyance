export const ext = globalThis.browser ?? globalThis.chrome;

export const DEFAULT_SETTINGS = {
  serverUrl: "http://127.0.0.1:6890",
  token: "",
  intercept: true,
  confirmBeforeDownload: true,
  forwardCookies: false,
  defaultQueue: "main",
  minSizeMb: 5,
  excludedDomains: "",
};

export const COOKIE_HOST_ORIGINS = ["http://*/*", "https://*/*"];

export function isFirefox() {
  return typeof globalThis.browser !== "undefined";
}

export function cookiePermissionDescriptor(includeDataCollection = isFirefox()) {
  return {
    permissions: ["cookies"],
    origins: COOKIE_HOST_ORIGINS,
    ...(includeDataCollection ? { data_collection: ["websiteContent"] } : {}),
  };
}

export async function hasCookiePermission() {
  if (!ext.permissions || !ext.permissions.contains) {
    return false;
  }
  try {
    return Boolean(await ext.permissions.contains(cookiePermissionDescriptor()));
  } catch {
    if (!isFirefox()) {
      return false;
    }
    try {
      return Boolean(await ext.permissions.contains(cookiePermissionDescriptor(false)));
    } catch {
      return false;
    }
  }
}

export async function requestCookiePermission() {
  if (!ext.permissions || !ext.permissions.request) {
    return false;
  }
  try {
    return Boolean(await ext.permissions.request(cookiePermissionDescriptor()));
  } catch {
    if (!isFirefox()) {
      return false;
    }
    try {
      return Boolean(await ext.permissions.request(cookiePermissionDescriptor(false)));
    } catch {
      return false;
    }
  }
}

export async function revokeCookiePermission() {
  if (!ext.permissions || !ext.permissions.remove) {
    return false;
  }
  try {
    return Boolean(await ext.permissions.remove(cookiePermissionDescriptor()));
  } catch {
    if (!isFirefox()) {
      return false;
    }
    try {
      return Boolean(await ext.permissions.remove(cookiePermissionDescriptor(false)));
    } catch {
      return false;
    }
  }
}

const INTERCEPT_EXTENSIONS = new Set([
  "zip", "tar", "gz", "tgz", "bz2", "xz", "zst", "7z", "rar", "iso", "img",
  "exe", "msi", "dmg", "pkg", "deb", "rpm", "appimage", "apk",
  "mp4", "mkv", "mov", "webm", "avi", "mp3", "flac", "wav", "ogg",
  "pdf", "epub", "gguf", "safetensors", "onnx", "bin", "wasm",
]);

export async function loadSettings() {
  const stored = await ext.storage.local.get(DEFAULT_SETTINGS);
  return {
    ...DEFAULT_SETTINGS,
    ...stored,
    serverUrl: normalizeServerUrl(stored.serverUrl || DEFAULT_SETTINGS.serverUrl),
    confirmBeforeDownload: Boolean(
      stored.confirmBeforeDownload ?? DEFAULT_SETTINGS.confirmBeforeDownload,
    ),
  };
}

export async function saveSettings(next) {
  const clean = {
    ...DEFAULT_SETTINGS,
    ...next,
    serverUrl: normalizeServerUrl(next.serverUrl || DEFAULT_SETTINGS.serverUrl),
    token: (next.token || "").trim(),
    confirmBeforeDownload: Boolean(
      next.confirmBeforeDownload ?? DEFAULT_SETTINGS.confirmBeforeDownload,
    ),
    minSizeMb: Math.max(0, Number(next.minSizeMb) || 0),
    excludedDomains: (next.excludedDomains || "").trim(),
  };
  await ext.storage.local.set(clean);
  return clean;
}

export function normalizeServerUrl(raw) {
  try {
    const u = new URL(raw.trim());
    if (u.protocol !== "http:" && u.protocol !== "https:") {
      return DEFAULT_SETTINGS.serverUrl;
    }
    if (u.hostname !== "127.0.0.1" && u.hostname !== "localhost") {
      return DEFAULT_SETTINGS.serverUrl;
    }
    return `${u.protocol}//${u.host}`;
  } catch {
    return DEFAULT_SETTINGS.serverUrl;
  }
}

export function isSupportedDownloadUrl(raw) {
  try {
    const u = new URL(raw);
    return u.protocol === "http:" || u.protocol === "https:";
  } catch {
    return false;
  }
}

export function shouldInterceptDownload(item, settings) {
  if (!settings.intercept || !settings.token) {
    return false;
  }
  const url = item.finalUrl || item.url || "";
  if (!isSupportedDownloadUrl(url)) {
    return false;
  }

  let parsed;
  try {
    parsed = new URL(url);
  } catch {
    return false;
  }

  const host = parsed.hostname.toLowerCase();
  if (host === "127.0.0.1" || host === "localhost") {
    return false;
  }

  const excluded = settings.excludedDomains
    .split(/[\s,]+/)
    .map((d) => d.trim().toLowerCase())
    .filter(Boolean);
  if (excluded.some((domain) => host === domain || host.endsWith(`.${domain}`))) {
    return false;
  }

  const minBytes = settings.minSizeMb * 1024 * 1024;
  if (typeof item.totalBytes === "number" && item.totalBytes > 0) {
    return item.totalBytes >= minBytes;
  }

  if (minBytes === 0) {
    return true;
  }

  const candidateName = item.filename || parsed.pathname || "";
  const dot = candidateName.lastIndexOf(".");
  if (dot >= 0) {
    const extName = candidateName.slice(dot + 1).toLowerCase();
    if (INTERCEPT_EXTENSIONS.has(extName)) {
      return true;
    }
  }
  return false;
}

async function fetchWithTimeout(url, options, timeoutMs) {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), timeoutMs);
  try {
    return await fetch(url, { ...options, signal: controller.signal });
  } finally {
    clearTimeout(timer);
  }
}

export async function fetchHealth(settings, timeoutMs = 600) {
  const resp = await fetchWithTimeout(
    `${settings.serverUrl}/api/v1/health`,
    { method: "GET" },
    timeoutMs,
  );
  if (!resp.ok) {
    throw new Error(`HTTP ${resp.status}`);
  }
  return resp.json();
}

export async function fetchDownloads(settings) {
  const resp = await fetchWithTimeout(
    `${settings.serverUrl}/api/v1/downloads`,
    {
      method: "GET",
      headers: { Authorization: `Bearer ${settings.token}` },
    },
    2000,
  );
  if (resp.status === 401) {
    throw new Error("Invalid Bearer token");
  }
  if (!resp.ok) {
    throw new Error(`HTTP ${resp.status}`);
  }
  return resp.json();
}

export async function enqueueDownload(settings, payload) {
  const resp = await fetchWithTimeout(
    `${settings.serverUrl}/api/v1/downloads`,
    {
      method: "POST",
      headers: {
        Authorization: `Bearer ${settings.token}`,
        "Content-Type": "application/json",
      },
      body: JSON.stringify(payload),
    },
    2500,
  );
  if (resp.status === 401) {
    throw new Error("Invalid Bearer token");
  }
  if (!resp.ok) {
    throw new Error(`HTTP ${resp.status}`);
  }
  return resp.json();
}

export async function controlDownload(settings, id, action) {
  const resp = await fetchWithTimeout(
    `${settings.serverUrl}/api/v1/downloads/${id}/${action}`,
    {
      method: "POST",
      headers: { Authorization: `Bearer ${settings.token}` },
    },
    2000,
  );
  if (!resp.ok) {
    throw new Error(`HTTP ${resp.status}`);
  }
}

export async function controlAll(settings, action) {
  const resp = await fetchWithTimeout(
    `${settings.serverUrl}/api/v1/downloads/${action}`,
    {
      method: "POST",
      headers: { Authorization: `Bearer ${settings.token}` },
    },
    2000,
  );
  if (!resp.ok) {
    throw new Error(`HTTP ${resp.status}`);
  }
}

export function formatBytes(bytes) {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes;
  let idx = 0;
  while (value >= 1024 && idx < units.length - 1) {
    value /= 1024;
    idx += 1;
  }
  return idx <= 1 ? `${Math.round(value)} ${units[idx]}` : `${value.toFixed(1)} ${units[idx]}`;
}

export function formatSpeed(bps) {
  return `${formatBytes(bps)}/s`;
}
