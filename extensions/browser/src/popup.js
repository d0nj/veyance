import {
  controlAll,
  controlDownload,
  enqueueDownload,
  fetchDownloads,
  fetchHealth,
  formatBytes,
  formatSpeed,
  hasCookiePermission,
  isSupportedDownloadUrl,
  loadSettings,
  requestCookiePermission,
  revokeCookiePermission,
  saveSettings,
} from "./api.js";

const statusText = document.getElementById("status-text");
const settingsToggle = document.getElementById("settings-toggle");
const mainView = document.getElementById("main-view");
const settingsView = document.getElementById("settings-view");
const interceptToggle = document.getElementById("intercept-toggle");
const quickAddForm = document.getElementById("quick-add-form");
const quickUrlInput = document.getElementById("quick-url");
const bannerMsg = document.getElementById("banner-msg");
const listSummary = document.getElementById("list-summary");
const downloadsList = document.getElementById("downloads-list");
const pauseAllBtn = document.getElementById("pause-all-btn");
const resumeAllBtn = document.getElementById("resume-all-btn");
const footSpeed = document.getElementById("foot-speed");
const footRam = document.getElementById("foot-ram");

const settingsForm = document.getElementById("settings-form");
const cfgServer = document.getElementById("cfg-server");
const cfgToken = document.getElementById("cfg-token");
const tokenReveal = document.getElementById("token-reveal");
const cfgQueue = document.getElementById("cfg-queue");
const cfgMinSize = document.getElementById("cfg-min-size");
const cfgExcluded = document.getElementById("cfg-excluded");
const confirmToggle = document.getElementById("confirm-toggle");
const cookiesToggle = document.getElementById("cookies-toggle");
const testConnBtn = document.getElementById("test-conn-btn");
const settingsMsg = document.getElementById("settings-msg");

let currentSettings = null;
let showingSettings = false;
let pollTimer = null;

function setNotice(el, message, kind = "") {
  if (!message) {
    el.textContent = "";
    el.className = "notice hidden";
    return;
  }
  el.textContent = message;
  el.className = kind ? `notice ${kind}` : "notice";
}

function toggleSettings(show) {
  showingSettings = show;
  mainView.classList.toggle("hidden", show);
  settingsView.classList.toggle("hidden", !show);
  settingsToggle.classList.toggle("active", show);
  setNotice(settingsMsg, "");
}

function fillSettingsForm(s) {
  cfgServer.value = s.serverUrl;
  cfgToken.value = s.token;
  cfgQueue.value = s.defaultQueue;
  cfgMinSize.value = String(s.minSizeMb);
  cfgExcluded.value = s.excludedDomains;
  interceptToggle.setAttribute("aria-checked", s.intercept ? "true" : "false");
  confirmToggle.setAttribute("aria-checked", s.confirmBeforeDownload ? "true" : "false");
  cookiesToggle.setAttribute("aria-checked", s.forwardCookies ? "true" : "false");
}

function renderDownloads(items) {
  downloadsList.textContent = "";
  if (!items || items.length === 0) {
    const empty = document.createElement("div");
    empty.className = "empty-list";
    empty.textContent = "No transfers in Veyance.";
    downloadsList.appendChild(empty);
    listSummary.textContent = "Downloads";
    return;
  }

  listSummary.textContent = `Downloads (${items.length})`;
  const shown = items.slice(0, 8);
  for (const item of shown) {
    const row = document.createElement("div");
    row.className = "dl-item";

    const top = document.createElement("div");
    top.className = "dl-top";

    const name = document.createElement("span");
    name.className = "dl-name";
    name.textContent = item.filename || item.url;
    name.title = item.url;
    top.appendChild(name);

    const actionBtn = document.createElement("button");
    actionBtn.type = "button";
    actionBtn.className = "btn-quiet";
    if (item.status === "Downloading" || item.status === "Probing" || item.status === "Queued") {
      actionBtn.textContent = "Pause";
      actionBtn.addEventListener("click", async () => {
        await controlDownload(currentSettings, item.id, "pause");
        await refresh();
      });
      top.appendChild(actionBtn);
    } else if (item.status === "Paused") {
      actionBtn.textContent = "Resume";
      actionBtn.addEventListener("click", async () => {
        await controlDownload(currentSettings, item.id, "resume");
        await refresh();
      });
      top.appendChild(actionBtn);
    } else if (item.status === "Failed") {
      actionBtn.textContent = "Retry";
      actionBtn.addEventListener("click", async () => {
        await controlDownload(currentSettings, item.id, "retry");
        await refresh();
      });
      top.appendChild(actionBtn);
    }

    const bar = document.createElement("div");
    bar.className = "dl-bar";
    const fill = document.createElement("div");
    fill.className = "dl-fill";
    if (item.status === "Completed") fill.classList.add("done");
    else if (item.status === "Paused") fill.classList.add("paused");
    else if (item.status === "Failed") fill.classList.add("failed");
    const pct =
      item.total_bytes && item.total_bytes > 0
        ? Math.min(100, Math.round((item.downloaded_bytes / item.total_bytes) * 100))
        : item.status === "Completed"
          ? 100
          : 0;
    fill.style.width = `${pct}%`;
    bar.appendChild(fill);

    const meta = document.createElement("div");
    meta.className = "dl-meta tnum";
    const left = document.createElement("span");
    left.textContent = item.total_bytes
      ? `${formatBytes(item.downloaded_bytes)} / ${formatBytes(item.total_bytes)}`
      : formatBytes(item.downloaded_bytes);
    const right = document.createElement("span");
    right.textContent =
      item.status === "Downloading" ? formatSpeed(item.speed_bps) : item.status;
    meta.append(left, right);

    row.append(top, bar, meta);
    downloadsList.appendChild(row);
  }
}

async function refresh() {
  if (!currentSettings) return;
  try {
    const health = await fetchHealth(currentSettings, 800);
    statusText.textContent = `v${health.version}`;
    statusText.className = "status-text online";
    footSpeed.textContent = formatSpeed(health.total_speed_bps || 0);
    footRam.textContent = `${formatBytes(health.ram_bytes || 0)} RAM`;

    if (!currentSettings.token) {
      setNotice(bannerMsg, "Add your Bearer token in Settings to send downloads.", "error");
      renderDownloads([]);
      return;
    }

    const items = await fetchDownloads(currentSettings);
    setNotice(bannerMsg, "");
    renderDownloads(items);
  } catch (err) {
    statusText.textContent = "Offline";
    statusText.className = "status-text offline";
    footSpeed.textContent = "0 B/s";
    footRam.textContent = "--";
    const msg =
      err instanceof Error && err.message === "Invalid Bearer token"
        ? "Invalid Bearer token. Copy the current token from Veyance Settings > Browser API."
        : "Enable Browser API in Veyance Settings to connect.";
    setNotice(bannerMsg, msg, "error");
    renderDownloads([]);
  }
}

settingsToggle.addEventListener("click", () => {
  toggleSettings(!showingSettings);
});

interceptToggle.addEventListener("click", async () => {
  currentSettings = await saveSettings({
    ...currentSettings,
    intercept: !currentSettings.intercept,
  });
  fillSettingsForm(currentSettings);
});

quickAddForm.addEventListener("submit", async (e) => {
  e.preventDefault();
  const url = quickUrlInput.value.trim();
  if (!isSupportedDownloadUrl(url)) {
    setNotice(bannerMsg, "Enter a valid HTTP or HTTPS URL.", "error");
    return;
  }
  if (!currentSettings.token) {
    toggleSettings(true);
    setNotice(settingsMsg, "Paste your Bearer token from Veyance Settings > Browser API.", "error");
    return;
  }
  try {
    await enqueueDownload(currentSettings, {
      url,
      queue_id: currentSettings.defaultQueue,
    });
    quickUrlInput.value = "";
    setNotice(bannerMsg, "Sent to Veyance.", "ok");
    await refresh();
  } catch (err) {
    setNotice(bannerMsg, err instanceof Error ? err.message : "Failed to send URL.", "error");
  }
});

pauseAllBtn.addEventListener("click", async () => {
  if (!currentSettings.token) return;
  try {
    await controlAll(currentSettings, "pause-all");
    await refresh();
  } catch {
    return;
  }
});

resumeAllBtn.addEventListener("click", async () => {
  if (!currentSettings.token) return;
  try {
    await controlAll(currentSettings, "resume-all");
    await refresh();
  } catch {
    return;
  }
});

tokenReveal.addEventListener("click", () => {
  const hidden = cfgToken.type === "password";
  cfgToken.type = hidden ? "text" : "password";
  tokenReveal.textContent = hidden ? "Hide" : "Show";
});

confirmToggle.addEventListener("click", async () => {
  if (!currentSettings) return;
  currentSettings = await saveSettings({
    ...currentSettings,
    confirmBeforeDownload: !currentSettings.confirmBeforeDownload,
  });
  fillSettingsForm(currentSettings);
});

cookiesToggle.addEventListener("click", async () => {
  if (!currentSettings) return;
  if (!currentSettings.forwardCookies) {
    const granted = await requestCookiePermission();
    if (!granted) {
      setNotice(settingsMsg, "Browser cookie permission was not granted.", "error");
      return;
    }
    currentSettings = await saveSettings({
      ...currentSettings,
      forwardCookies: true,
    });
    fillSettingsForm(currentSettings);
    setNotice(settingsMsg, "Cookie forwarding enabled for authenticated downloads.", "ok");
    return;
  }
  currentSettings = await saveSettings({
    ...currentSettings,
    forwardCookies: false,
  });
  await revokeCookiePermission();
  fillSettingsForm(currentSettings);
  setNotice(settingsMsg, "Cookie forwarding disabled and permission revoked.", "ok");
});

testConnBtn.addEventListener("click", async () => {
  const probe = await saveSettings({
    ...currentSettings,
    serverUrl: cfgServer.value,
    token: cfgToken.value,
    defaultQueue: cfgQueue.value,
    minSizeMb: cfgMinSize.value,
    excludedDomains: cfgExcluded.value,
  });
  currentSettings = probe;
  try {
    const health = await fetchHealth(probe, 1000);
    await fetchDownloads(probe);
    setNotice(
      settingsMsg,
      `Connected to Veyance v${health.version} (${formatBytes(health.ram_bytes)} RAM).`,
      "ok",
    );
  } catch (err) {
    setNotice(
      settingsMsg,
      err instanceof Error ? err.message : "Could not reach Veyance on localhost.",
      "error",
    );
  }
});

settingsForm.addEventListener("submit", async (e) => {
  e.preventDefault();
  currentSettings = await saveSettings({
    ...currentSettings,
    serverUrl: cfgServer.value,
    token: cfgToken.value,
    defaultQueue: cfgQueue.value,
    minSizeMb: cfgMinSize.value,
    excludedDomains: cfgExcluded.value,
  });
  fillSettingsForm(currentSettings);
  toggleSettings(false);
  await refresh();
});

async function init() {
  currentSettings = await loadSettings();
  const hasCookies = await hasCookiePermission();
  if (currentSettings.forwardCookies && !hasCookies) {
    currentSettings = await saveSettings({
      ...currentSettings,
      forwardCookies: false,
    });
  }
  fillSettingsForm(currentSettings);
  await refresh();
  pollTimer = setInterval(refresh, 1200);
}

window.addEventListener("pagehide", () => {
  if (pollTimer) clearInterval(pollTimer);
});

init();
