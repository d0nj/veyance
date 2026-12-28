import {
  enqueueDownload,
  ext,
  fetchHealth,
  hasCookiePermission,
  isSupportedDownloadUrl,
  loadSettings,
  saveSettings,
  shouldInterceptDownload,
} from "./api.js";

const MENU_DOWNLOAD = "veyance-download";
const MENU_DOWNLOAD_NIGHT = "veyance-download-night";

async function registerContextMenus() {
  try {
    await ext.contextMenus.removeAll();
  } catch {
    return;
  }
  const contexts = ["link", "video", "audio", "image"];
  ext.contextMenus.create({
    id: MENU_DOWNLOAD,
    title: "Download with Veyance",
    contexts,
  });
  ext.contextMenus.create({
    id: MENU_DOWNLOAD_NIGHT,
    title: "Send to Veyance Night Queue",
    contexts,
  });
}

async function updateBadge() {
  try {
    const settings = await loadSettings();
    const health = await fetchHealth(settings, 450);
    if (health.active > 0) {
      await ext.action.setBadgeBackgroundColor({ color: "#e85a24" });
      await ext.action.setBadgeText({ text: String(health.active) });
    } else {
      await ext.action.setBadgeText({ text: "" });
    }
  } catch {
    await ext.action.setBadgeText({ text: "" });
  }
}

ext.runtime.onInstalled.addListener(() => {
  registerContextMenus();
  updateBadge();
});

ext.runtime.onStartup.addListener(() => {
  registerContextMenus();
  updateBadge();
});

if (ext.permissions && ext.permissions.onRemoved) {
  ext.permissions.onRemoved.addListener(async () => {
    const granted = await hasCookiePermission();
    if (!granted) {
      const settings = await loadSettings();
      if (settings.forwardCookies) {
        await saveSettings({ ...settings, forwardCookies: false });
      }
    }
  });
}

async function collectAuthHeaders(url, storeId, settings) {
  const headers = [];
  if (!settings.forwardCookies) {
    return headers;
  }
  if (typeof navigator !== "undefined" && navigator.userAgent) {
    headers.push(["User-Agent", navigator.userAgent]);
  }
  if (!ext.cookies || !ext.cookies.getAll || !(await hasCookiePermission())) {
    return headers;
  }
  try {
    const query = storeId ? { url, storeId } : { url };
    const cookies = await ext.cookies.getAll(query);
    if (Array.isArray(cookies) && cookies.length > 0) {
      const cookieHeader = cookies
        .filter((c) => c && c.name)
        .map((c) => `${c.name}=${c.value ?? ""}`)
        .join("; ");
      if (cookieHeader) {
        headers.push(["Cookie", cookieHeader]);
      }
    }
  } catch {
    return headers;
  }
  return headers;
}

ext.contextMenus.onClicked.addListener(async (info, tab) => {
  const url = info.linkUrl || info.srcUrl || "";
  if (!isSupportedDownloadUrl(url)) {
    return;
  }
  const settings = await loadSettings();
  if (!settings.token) {
    return;
  }
  const queueId = info.menuItemId === MENU_DOWNLOAD_NIGHT ? "night" : settings.defaultQueue;
  const referer = tab && isSupportedDownloadUrl(tab.url || "") ? tab.url : undefined;
  const storeId = tab && typeof tab.cookieStoreId === "string" ? tab.cookieStoreId : undefined;
  const headers = await collectAuthHeaders(url, storeId, settings);
  try {
    await enqueueDownload(settings, {
      url,
      queue_id: queueId,
      referer,
      headers,
      confirm: Boolean(settings.confirmBeforeDownload),
    });
    updateBadge();
  } catch {
    return;
  }
});

ext.downloads.onCreated.addListener(async (item) => {
  if (!item || typeof item.id !== "number") {
    return;
  }
  const settings = await loadSettings();
  if (!shouldInterceptDownload(item, settings)) {
    return;
  }

  try {
    await fetchHealth(settings, 450);
  } catch {
    return;
  }

  const url = item.finalUrl || item.url;
  let filename;
  if (item.filename) {
    const parts = item.filename.split(/[\\/]/);
    const leaf = parts[parts.length - 1];
    if (leaf) {
      filename = leaf;
    }
  }
  const referer = item.referrer && isSupportedDownloadUrl(item.referrer) ? item.referrer : undefined;
  let storeId;
  if (typeof item.cookieStoreId === "string") {
    storeId = item.cookieStoreId;
  } else if (
    settings.forwardCookies &&
    item.incognito &&
    ext.cookies &&
    ext.cookies.getAllCookieStores &&
    (await hasCookiePermission())
  ) {
    try {
      const stores = await ext.cookies.getAllCookieStores();
      const priv = stores.find((s) => s.id && s.id !== "0" && s.id !== "firefox-default");
      if (priv) storeId = priv.id;
    } catch {
      storeId = undefined;
    }
  }
  const sizeBytes =
    typeof item.totalBytes === "number" && item.totalBytes > 0
      ? item.totalBytes
      : typeof item.fileSize === "number" && item.fileSize > 0
        ? item.fileSize
        : undefined;
  const mimeType =
    typeof item.mime === "string" && item.mime.trim() ? item.mime.trim() : undefined;
  const headers = await collectAuthHeaders(url, storeId, settings);

  try {
    await enqueueDownload(settings, {
      url,
      filename,
      referer,
      queue_id: settings.defaultQueue,
      headers,
      confirm: Boolean(settings.confirmBeforeDownload),
      size_bytes: sizeBytes,
      mime_type: mimeType,
    });
    await ext.downloads.cancel(item.id);
    await ext.downloads.erase({ id: item.id });
    updateBadge();
  } catch {
    return;
  }
});
