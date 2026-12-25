import "./popup.css";
import {
  fetchBridgeStatus,
  pingBridge,
  sendControlToBridge,
} from "../shared/bridge";
import { formatBytes, formatSpeed, t } from "../shared/i18n";
import {
  getSettings,
  isDomainMuted,
  normalizeHostname,
  updateSettings,
} from "../shared/storage";
import type {
  BridgeStatusTask,
  ExtensionLanguage,
  ExtensionRuntimeMessage,
  ExtensionSettings,
  ExtensionTheme,
  ScannedPageLink,
  SniffedStream,
} from "../shared/types";

function $<T extends HTMLElement>(id: string): T {
  const el = document.getElementById(id);
  if (!el) {
    throw new Error(`Missing element #${id}`);
  }
  return el as T;
}

let currentSettings: ExtensionSettings;
let activeTab: chrome.tabs.Tab | undefined;
let activeHostname = "";
let toastTimer: number | null = null;
let statusPollTimer: number | null = null;
let popupAlive = true;
let statusRefreshing = false;
let statusRefreshQueued = false;
let authDrawerAutoOpenedOnce = false;
let batchLinks: Array<ScannedPageLink & { selected: boolean }> = [];
let batchPageUrl = "";
let batchPageTitle = "";

type PopupTab = "media" | "transfers" | "settings";

// DOM Elements
const brandVerEl = $<HTMLElement>("brand-ver");
const btnOpenDesktop = $<HTMLButtonElement>("btn-open-desktop");
const btnLangVi = $<HTMLButtonElement>("btn-lang-vi");
const btnLangEn = $<HTMLButtonElement>("btn-lang-en");
const btnThemeToggle = $<HTMLButtonElement>("btn-theme-toggle");
const iconMoon = $<HTMLElement>("icon-moon");
const iconSun = $<HTMLElement>("icon-sun");

const tabBtnTransfers = $<HTMLButtonElement>("tab-btn-transfers");
const tabBtnMedia = $<HTMLButtonElement>("tab-btn-media");
const tabBtnSettings = $<HTMLButtonElement>("tab-btn-settings");
const tabBadgeTasks = $<HTMLElement>("tab-badge-tasks");
const tabBadgeMedia = $<HTMLElement>("tab-badge-media");
const tabDotAuth = $<HTMLElement>("tab-dot-auth");
const panelTransfers = $<HTMLElement>("panel-transfers");
const panelMedia = $<HTMLElement>("panel-media");
const panelSettings = $<HTMLElement>("panel-settings");

const iconEye = $<HTMLElement>("icon-eye");
const iconEyeOff = $<HTMLElement>("icon-eye-off");

function setActiveTab(tab: PopupTab): void {
  const map: Record<PopupTab, { btn: HTMLButtonElement; panel: HTMLElement }> = {
    transfers: { btn: tabBtnTransfers, panel: panelTransfers },
    media: { btn: tabBtnMedia, panel: panelMedia },
    settings: { btn: tabBtnSettings, panel: panelSettings },
  };
  (Object.keys(map) as PopupTab[]).forEach((key) => {
    const active = key === tab;
    map[key].btn.classList.toggle("active", active);
    map[key].btn.setAttribute("aria-selected", active ? "true" : "false");
    map[key].panel.hidden = !active;
  });
}

function createLucideSvg(paths: string[], size = 12): SVGSVGElement {
  const NS = "http://www.w3.org/2000/svg";
  const s = document.createElementNS(NS, "svg");
  s.setAttribute("viewBox", "0 0 24 24");
  s.setAttribute("width", String(size));
  s.setAttribute("height", String(size));
  s.setAttribute("fill", "none");
  s.setAttribute("stroke", "currentColor");
  s.setAttribute("stroke-width", "2.1");
  s.setAttribute("stroke-linecap", "round");
  s.setAttribute("stroke-linejoin", "round");
  for (const d of paths) {
    const p = document.createElementNS(NS, "path");
    p.setAttribute("d", d);
    s.appendChild(p);
  }
  return s;
}

const bridgeCard = $<HTMLElement>("bridge-card");
const bridgeStatusText = $<HTMLElement>("bridge-status-text");
const bridgeSubtext = $<HTMLElement>("bridge-subtext");
const liveTotalSpeed = $<HTMLElement>("live-total-speed");
const capturedStat = $<HTMLElement>("captured-stat");

const chkAutoCapture = $<HTMLInputElement>("chk-auto-capture");
const chkMuteDomain = $<HTMLInputElement>("chk-mute-domain");
const muteDomainRow = $<HTMLElement>("mute-domain-row");
const currentDomainLabel = $<HTMLElement>("current-domain-label");

const formQuickUrl = $<HTMLFormElement>("form-quick-url");
const inputQuickUrl = $<HTMLInputElement>("input-quick-url");
const btnQuickSubmit = $<HTMLButtonElement>("btn-quick-submit");
const btnBatchScan = $<HTMLButtonElement>("btn-batch-scan");

const streamsCountBadge = $<HTMLElement>("streams-count-badge");
const streamList = $<HTMLElement>("stream-list");
const btnClearStreams = $<HTMLButtonElement>("btn-clear-streams");

const batchPickerPanel = $<HTMLElement>("batch-picker-panel");
const batchCountBadge = $<HTMLElement>("batch-count-badge");
const inputBatchFilter = $<HTMLInputElement>("input-batch-filter");
const batchListEl = $<HTMLElement>("batch-list");
const btnBatchAll = $<HTMLButtonElement>("btn-batch-all");
const btnBatchNone = $<HTMLButtonElement>("btn-batch-none");
const btnBatchClose = $<HTMLButtonElement>("btn-batch-close");
const btnBatchSend = $<HTMLButtonElement>("btn-batch-send");

const tasksCountBadge = $<HTMLElement>("tasks-count-badge");
const taskList = $<HTMLElement>("task-list");
const btnResumeAll = $<HTMLButtonElement>("btn-resume-all");
const btnPauseAll = $<HTMLButtonElement>("btn-pause-all");

const inputPort = $<HTMLInputElement>("input-port");
const inputMinSizeMb = $<HTMLInputElement>("input-min-size-mb");
const inputToken = $<HTMLInputElement>("input-token");
const btnToggleToken = $<HTMLButtonElement>("btn-toggle-token");
const inputCustomAllow = $<HTMLInputElement>("input-custom-allow");
const inputCustomDeny = $<HTMLInputElement>("input-custom-deny");
const chkVideoPill = $<HTMLInputElement>("chk-video-pill");
const btnSaveSettings = $<HTMLButtonElement>("btn-save-settings");
const rpcFooterStrip = $<HTMLElement>("rpc-footer-strip");
const altBypassPill = $<HTMLElement>("alt-bypass-pill");
const btnFooterRpc = $<HTMLButtonElement>("btn-footer-rpc");
const footerRpcPort = $<HTMLElement>("footer-rpc-port");
const footerRpcState = $<HTMLElement>("footer-rpc-state");
const popupToast = $<HTMLElement>("popup-toast");

function sendMessageToBackground<T = unknown>(
  message: ExtensionRuntimeMessage
): Promise<T | null> {
  return new Promise((resolve) => {
    try {
      chrome.runtime.sendMessage(message, (res: T) => {
        if (chrome.runtime.lastError) {
          resolve(null);
          return;
        }
        resolve(res ?? null);
      });
    } catch {
      resolve(null);
    }
  });
}

function showPopupToast(message: string, isError = false): void {
  popupToast.textContent = message;
  popupToast.classList.toggle("error", isError);
  popupToast.hidden = false;
  if (toastTimer !== null) {
    window.clearTimeout(toastTimer);
  }
  toastTimer = window.setTimeout(() => {
    popupToast.hidden = true;
  }, 2600);
}

function applyTheme(theme: ExtensionTheme): void {
  document.documentElement.setAttribute("data-theme", theme);
  document.documentElement.setAttribute(
    "data-ms-theme",
    theme === "dark" ? "vision-glass" : "luminous-pearl"
  );
  if (theme === "dark") {
    iconMoon.removeAttribute("hidden");
    iconSun.setAttribute("hidden", "");
  } else {
    iconSun.removeAttribute("hidden");
    iconMoon.setAttribute("hidden", "");
  }
}

function applyI18n(lang: ExtensionLanguage): void {
  const strings = t(lang);
  document.documentElement.lang = lang;

  btnLangVi.classList.toggle("active", lang === "vi");
  btnLangEn.classList.toggle("active", lang === "en");
  btnThemeToggle.title = strings.themeToggleTooltip;
  btnOpenDesktop.title = strings.openDesktopTooltip;

  $("i18n-app-name").textContent = strings.appName;
  $("i18n-tab-transfers").textContent = strings.tabTransfers;
  $("i18n-tab-media").textContent = strings.tabMedia;
  $("i18n-tab-settings").textContent = strings.tabSettings;
  $("i18n-auto-capture-title").textContent = strings.autoCaptureTitle;
  $("i18n-auto-capture-hint").textContent = strings.autoCaptureHint;
  $("i18n-alt-bypass-label").textContent = strings.altBypassPillLabel;
  $("alt-bypass-pill").title = strings.altBypassPillTooltip;
  $("i18n-mute-domain-title").textContent = strings.muteDomainTitle;

  inputQuickUrl.placeholder = strings.quickUrlPlaceholder;
  btnQuickSubmit.textContent = strings.quickUrlSubmit;
  btnBatchScan.textContent = strings.batchScanBtn;
  btnBatchScan.title = strings.batchScanTooltip;

  $("i18n-streams-title").textContent = strings.streamsSectionTitle;
  btnClearStreams.textContent = strings.clearStreamsBtn;
  $("i18n-batch-title").textContent = strings.batchPickerTitle;
  inputBatchFilter.placeholder = strings.batchFilterPlaceholder;
  btnBatchAll.textContent = strings.batchSelectAll;
  btnBatchNone.textContent = strings.batchSelectNone;
  btnBatchClose.textContent = strings.batchCloseBtn;
  $("i18n-tasks-title").textContent = strings.tasksSectionTitle;
  btnResumeAll.textContent = strings.resumeAll;
  btnPauseAll.textContent = strings.pauseAll;

  $("i18n-settings-summary").textContent = strings.settingsSummary;
  $("i18n-port-label").textContent = strings.portLabel;
  $("i18n-min-size-label").textContent = strings.minSizeLabel;
  $("i18n-token-label").textContent = strings.tokenLabel;
  inputToken.placeholder = strings.tokenPlaceholder;
  $("i18n-custom-allow-label").textContent = strings.customAllowLabel;
  $("i18n-custom-deny-label").textContent = strings.customDenyLabel;
  $("i18n-video-pill-label").textContent = strings.videoPillToggleLabel;
  $("i18n-video-pill-hint").textContent = strings.videoPillHint;
  btnSaveSettings.textContent = strings.saveSettingsBtn;

  capturedStat.textContent = `${strings.capturedCountLabel}: ${currentSettings.interceptedCount}`;
  updateDomainControlUi();
}

function updateAltBypassPillUi(): void {
  altBypassPill.classList.toggle("disabled", !currentSettings.enabled);
}

function sameOriginReferer(targetUrl: string, tabUrl?: string): string | null {
  if (!tabUrl) return null;
  try {
    const tUrl = new URL(targetUrl);
    const aUrl = new URL(tabUrl);
    return tUrl.origin === aUrl.origin ? tabUrl : null;
  } catch {
    return null;
  }
}

function updateDomainControlUi(): void {
  const strings = t(currentSettings.language);
  if (!activeHostname) {
    currentDomainLabel.textContent = strings.muteDomainUnavailable;
    chkMuteDomain.checked = false;
    chkMuteDomain.disabled = true;
    muteDomainRow.classList.add("disabled");
  } else {
    currentDomainLabel.textContent = activeHostname;
    chkMuteDomain.disabled = false;
    chkMuteDomain.checked = isDomainMuted(
      activeHostname,
      currentSettings.mutedDomains
    );
    muteDomainRow.classList.remove("disabled");
  }
}

function renderStreamsList(streams: SniffedStream[]): void {
  const strings = t(currentSettings.language);
  streamsCountBadge.textContent = String(streams.length);
  tabBadgeMedia.textContent = String(streams.length);
  streamList.textContent = "";

  if (streams.length === 0) {
    const empty = document.createElement("div");
    empty.className = "empty-state";
    empty.textContent = strings.streamsEmpty;
    streamList.appendChild(empty);
    return;
  }

  for (const stream of streams) {
    const row = document.createElement("div");
    row.className = "stream-row";

    const badge = document.createElement("span");
    badge.className = `stream-badge mono ${stream.isMediaStream ? "media" : ""}`;
    badge.textContent = stream.badge;

    const meta = document.createElement("div");
    meta.className = "stream-meta";

    const title = document.createElement("div");
    title.className = "stream-title";
    title.textContent = stream.fileName || stream.url;
    title.title = stream.url;

    const sub = document.createElement("div");
    sub.className = "stream-sub mono";
    const sizePart = stream.sizeBytes ? ` · ${formatBytes(stream.sizeBytes)}` : "";
    sub.textContent = `${stream.qualityLabel}${sizePart}`;

    meta.appendChild(title);
    meta.appendChild(sub);

    const grabBtn = document.createElement("button");
    grabBtn.type = "button";
    grabBtn.className = "btn-grab";
    grabBtn.textContent = strings.streamGrabBtn;

    grabBtn.addEventListener("click", async () => {
      grabBtn.disabled = true;
      const res = await sendMessageToBackground<{ ok: boolean; error?: string }>({
        type: "TRIGGER_STREAM_DOWNLOAD",
        stream,
        tabId: activeTab?.id,
        incognito: activeTab?.incognito,
        pageUrl: activeTab?.url,
        pageTitle: activeTab?.title,
      });

      if (res?.ok) {
        grabBtn.classList.add("sent");
        grabBtn.textContent = strings.streamSentBtn;
        currentSettings = await getSettings();
        capturedStat.textContent = `${strings.capturedCountLabel}: ${currentSettings.interceptedCount}`;
        void refreshDesktopStatus();
        window.setTimeout(() => {
          grabBtn.classList.remove("sent");
          grabBtn.textContent = strings.streamGrabBtn;
          grabBtn.disabled = false;
        }, 2000);
      } else {
        grabBtn.disabled = false;
        showPopupToast(res?.error || strings.toastDesktopOffline, true);
      }
    });

    row.appendChild(badge);
    row.appendChild(meta);
    row.appendChild(grabBtn);
    streamList.appendChild(row);
  }
}

function renderBatchPicker(): void {
  const strings = t(currentSettings.language);
  const q = inputBatchFilter.value.trim().toLowerCase();
  const visible = batchLinks.filter((l) => {
    if (!q) return true;
    return (
      (l.fileName ?? "").toLowerCase().includes(q) ||
      l.url.toLowerCase().includes(q)
    );
  });

  batchListEl.textContent = "";
  for (const item of visible) {
    const label = document.createElement("label");
    label.className = "batch-item";
    const cb = document.createElement("input");
    cb.type = "checkbox";
    cb.checked = item.selected;
    cb.addEventListener("change", () => {
      item.selected = cb.checked;
      updateBatchSendLabel();
    });
    const name = document.createElement("span");
    name.className = "batch-item-name mono";
    name.textContent = item.fileName || item.url;
    name.title = item.url;
    label.appendChild(cb);
    label.appendChild(name);
    batchListEl.appendChild(label);
  }
  batchCountBadge.textContent = String(visible.length);
  updateBatchSendLabel();
  if (visible.length === 0) {
    const empty = document.createElement("div");
    empty.className = "empty-state";
    empty.textContent = strings.toastNoLinksFound;
    batchListEl.appendChild(empty);
  }
}

function updateBatchSendLabel(): void {
  const strings = t(currentSettings.language);
  const selectedCount = batchLinks.filter((l) => l.selected).length;
  btnBatchSend.textContent = strings.batchSendSelected.replace("{count}", String(selectedCount));
  btnBatchSend.disabled = selectedCount === 0;
}

function renderTasksList(tasks: BridgeStatusTask[], online: boolean): void {
  const strings = t(currentSettings.language);
  const prevScrollTop = taskList.scrollTop;
  taskList.textContent = "";

  const visibleTasks = tasks
    .filter((task) => task.status !== "completed")
    .slice(0, 8);
  const displayList = visibleTasks.length > 0 ? visibleTasks : tasks.slice(0, 6);

  const activeTasksCount = tasks.filter(
    (task) =>
      task.status === "downloading" ||
      task.status === "probing" ||
      task.status === "merging_media" ||
      task.status === "verifying_checksum"
  ).length;
  tasksCountBadge.textContent = String(activeTasksCount);
  tabBadgeTasks.textContent = String(activeTasksCount);

  if (!online || displayList.length === 0) {
    const empty = document.createElement("div");
    empty.className = "empty-state";
    empty.textContent = strings.tasksEmpty;
    taskList.appendChild(empty);
    return;
  }

  for (const task of displayList) {
    const row = document.createElement("div");
    row.className = "task-row";

    const top = document.createElement("div");
    top.className = "task-top";

    const name = document.createElement("div");
    name.className = "task-name";
    name.textContent = task.fileName || "download.bin";
    name.title = task.fileName;

    const speed = document.createElement("div");
    speed.className = "task-speed mono";
    speed.textContent =
      task.status === "downloading"
        ? formatSpeed(task.speedBps)
        : task.status.toUpperCase();

    top.appendChild(name);
    top.appendChild(speed);

    const pct =
      task.totalBytes && task.totalBytes > 0
        ? Math.min(100, Math.max(0, (task.downloadedBytes / task.totalBytes) * 100))
        : task.status === "completed"
          ? 100
          : 15;

    const track = document.createElement("div");
    track.className = "task-progress-track";

    const fill = document.createElement("div");
    fill.className = `task-progress-fill ${task.status === "paused" ? "paused" : ""}`;
    fill.style.width = `${pct.toFixed(1)}%`;
    track.appendChild(fill);

    const bottom = document.createElement("div");
    bottom.className = "task-bottom mono";

    const sizeProgress = document.createElement("span");
    sizeProgress.textContent = task.totalBytes
      ? `${formatBytes(task.downloadedBytes)} / ${formatBytes(task.totalBytes)} (${pct.toFixed(0)}%)`
      : formatBytes(task.downloadedBytes);

    const actions = document.createElement("div");
    actions.className = "task-actions";

    const addTaskBtn = (
      iconPaths: string[],
      title: string,
      action: "pause" | "resume" | "cancel" | "open_folder",
      isDanger = false
    ) => {
      const b = document.createElement("button");
      b.type = "button";
      b.className = isDanger ? "btn-task-act danger" : "btn-task-act";
      b.appendChild(createLucideSvg(iconPaths, 11.5));
      b.title = title;
      b.setAttribute("aria-label", title);
      b.addEventListener("click", async () => {
        b.disabled = true;
        const r = await sendControlToBridge(currentSettings.port, currentSettings.token, action, task.id);
        if (!r.ok) showPopupToast(r.authFailed ? strings.toastAuthFailed : strings.toastDesktopOffline, true);
        void refreshDesktopStatus();
      });
      actions.appendChild(b);
    };

    const ICON_PAUSE = ["M10 4H6v16h4V4Z", "M18 4h-4v16h4V4Z"];
    const ICON_PLAY = ["M6 4l14 8-14 8V4Z"];
    const ICON_CANCEL = ["M18 6 6 18", "m6 6 12 12"];
    const ICON_FOLDER = [
      "M6 14l1.5-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.54 6a2 2 0 0 1-1.95 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H18a2 2 0 0 1 2 2v2",
    ];

    if (
      task.status === "downloading" ||
      task.status === "probing" ||
      task.status === "merging_media" ||
      task.status === "verifying_checksum"
    ) {
      addTaskBtn(ICON_PAUSE, strings.actionPause, "pause");
      addTaskBtn(ICON_CANCEL, strings.actionCancel, "cancel", true);
    } else if (task.status === "paused" || task.status === "failed" || task.status === "queued") {
      addTaskBtn(ICON_PLAY, strings.actionResume, "resume");
      addTaskBtn(ICON_CANCEL, strings.actionCancel, "cancel", true);
    } else if (task.status === "completed") {
      addTaskBtn(ICON_FOLDER, strings.actionOpenFolder, "open_folder");
    }

    bottom.appendChild(sizeProgress);
    bottom.appendChild(actions);

    row.appendChild(top);
    row.appendChild(track);
    row.appendChild(bottom);
    taskList.appendChild(row);
  }
  taskList.scrollTop = prevScrollTop;
}

async function refreshDesktopStatus(): Promise<void> {
  if (statusRefreshing) {
    statusRefreshQueued = true;
    return;
  }
  statusRefreshing = true;
  try {
    const strings = t(currentSettings.language);
    const ping = await pingBridge(currentSettings.port, currentSettings.token, 650);

    if (ping?.authFailed) {
      bridgeCard.setAttribute("data-online", "false");
      bridgeCard.setAttribute("data-state", "auth-error");
      rpcFooterStrip.setAttribute("data-state", "auth-error");
      footerRpcPort.textContent = `127.0.0.1:${currentSettings.port}`;
      footerRpcState.textContent = "401 Token";
      bridgeStatusText.textContent = strings.bridgeAuthError;
      bridgeSubtext.textContent = strings.bridgeAuthErrorHint;
      liveTotalSpeed.textContent = "0.0 KB/s";
      tabDotAuth.hidden = false;
      renderTasksList([], false);
      if (!authDrawerAutoOpenedOnce) {
        authDrawerAutoOpenedOnce = true;
        setActiveTab("settings");
      }
      return;
    }

    tabDotAuth.hidden = true;

    if (!ping || ping.ok !== true) {
      bridgeCard.setAttribute("data-online", "false");
      bridgeCard.setAttribute("data-state", "offline");
      rpcFooterStrip.setAttribute("data-state", "offline");
      footerRpcPort.textContent = `127.0.0.1:${currentSettings.port}`;
      footerRpcState.textContent = strings.bridgeOffline;
      bridgeStatusText.textContent = strings.bridgeOffline;
      bridgeSubtext.textContent = strings.bridgeOfflineHint;
      liveTotalSpeed.textContent = "0.0 KB/s";
      renderTasksList([], false);
      return;
    }

    bridgeCard.setAttribute("data-online", "true");
    bridgeCard.setAttribute("data-state", "online");
    rpcFooterStrip.setAttribute("data-state", "online");
    footerRpcPort.textContent = `127.0.0.1:${currentSettings.port}`;
    footerRpcState.textContent = strings.bridgeConnected;
    bridgeStatusText.textContent = `${strings.bridgeConnected} · 127.0.0.1:${currentSettings.port}`;
    bridgeSubtext.textContent = ping.version
      ? `Min Downloader Desktop v${ping.version}`
      : `127.0.0.1:${currentSettings.port}`;

    if (
      currentSettings.syncMinSizeFromDesktop !== false &&
      typeof ping.autoCaptureMinSizeBytes === "number" &&
      ping.autoCaptureMinSizeBytes !== currentSettings.minSizeBytes
    ) {
      currentSettings = await updateSettings({ minSizeBytes: ping.autoCaptureMinSizeBytes });
      inputMinSizeMb.value = String(Math.round((currentSettings.minSizeBytes / (1024 * 1024)) * 100) / 100);
    }

    const status = await fetchBridgeStatus(
      currentSettings.port,
      currentSettings.token,
      1000
    );
    if (status) {
      const speedBps = status.totalSpeedBps ?? 0;
      liveTotalSpeed.textContent = formatSpeed(speedBps);
      renderTasksList(Array.isArray(status.tasks) ? status.tasks : [], true);
    } else {
      liveTotalSpeed.textContent = "0.0 KB/s";
      renderTasksList([], true);
    }
  } finally {
    statusRefreshing = false;
    if (statusRefreshQueued && popupAlive) {
      statusRefreshQueued = false;
      void refreshDesktopStatus();
    }
  }
}

async function refreshTabStreams(): Promise<void> {
  if (!activeTab?.id) {
    renderStreamsList([]);
    return;
  }
  const data = await sendMessageToBackground<{ streams: SniffedStream[] }>({
    type: "GET_TAB_STREAMS",
    tabId: activeTab.id,
    pageUrl: activeTab.url,
    pageTitle: activeTab.title,
  });
  renderStreamsList(data?.streams ?? []);
}

async function initPopup(): Promise<void> {
  currentSettings = await getSettings();
  try {
    const ver = chrome.runtime.getManifest().version;
    brandVerEl.textContent = `MV3 · v${ver}`;
  } catch {
    brandVerEl.textContent = "MV3";
  }

  try {
    const tabs = await chrome.tabs.query({ active: true, currentWindow: true });
    activeTab = tabs[0];
    activeHostname = normalizeHostname(activeTab?.url);
  } catch {
    activeTab = undefined;
    activeHostname = "";
  }

  // Hydrate inputs & switches
  chkAutoCapture.checked = currentSettings.enabled;
  updateAltBypassPillUi();
  inputPort.value = String(currentSettings.port);
  inputToken.value = currentSettings.token;
  inputCustomAllow.value = currentSettings.customAllowExtensions.join(", ");
  inputCustomDeny.value = currentSettings.customDenyExtensions.join(", ");
  inputMinSizeMb.value = String(
    Math.round((currentSettings.minSizeBytes / (1024 * 1024)) * 100) / 100
  );
  chkVideoPill.checked = currentSettings.showVideoPill;

  // 3-Tab Segmented Navigation (Bắt Media | Đang tải | Cài đặt) & Footer RPC shortcut
  tabBtnMedia.addEventListener("click", () => setActiveTab("media"));
  tabBtnTransfers.addEventListener("click", () => setActiveTab("transfers"));
  tabBtnSettings.addEventListener("click", () => setActiveTab("settings"));
  btnFooterRpc.addEventListener("click", () => setActiveTab("settings"));
  footerRpcPort.textContent = `127.0.0.1:${currentSettings.port}`;

  btnOpenDesktop.addEventListener("click", async () => {
    const strings = t(currentSettings.language);
    const res = await sendControlToBridge(
      currentSettings.port,
      currentSettings.token,
      "show_window"
    );
    if (!res.ok) {
      showPopupToast(
        res.authFailed ? strings.toastAuthFailed : strings.toastDesktopOffline,
        true
      );
    }
  });

  btnToggleToken.addEventListener("click", () => {
    const showing = inputToken.type === "password";
    inputToken.type = showing ? "text" : "password";
    iconEye.hidden = showing;
    iconEyeOff.hidden = !showing;
  });

  btnClearStreams.addEventListener("click", async () => {
    if (!activeTab?.id) return;
    await sendMessageToBackground({ type: "CLEAR_TAB_STREAMS", tabId: activeTab.id });
    renderStreamsList([]);
  });

  inputBatchFilter.addEventListener("input", () => renderBatchPicker());
  btnBatchAll.addEventListener("click", () => {
    const q = inputBatchFilter.value.trim().toLowerCase();
    for (const l of batchLinks) {
      if (!q || (l.fileName ?? "").toLowerCase().includes(q) || l.url.toLowerCase().includes(q)) {
        l.selected = true;
      }
    }
    renderBatchPicker();
  });
  btnBatchNone.addEventListener("click", () => {
    for (const l of batchLinks) l.selected = false;
    renderBatchPicker();
  });
  btnBatchClose.addEventListener("click", () => {
    batchPickerPanel.hidden = true;
  });
  btnBatchSend.addEventListener("click", async () => {
    if (!activeTab?.id) return;
    const strings = t(currentSettings.language);
    const chosen = batchLinks.filter((l) => l.selected);
    if (chosen.length === 0) return;
    btnBatchSend.disabled = true;
    const res = await sendMessageToBackground<{ ok: boolean; count: number; error?: string }>({
      type: "SUBMIT_BATCH_LINKS",
      tabId: activeTab.id,
      incognito: activeTab.incognito,
      pageUrl: batchPageUrl || activeTab.url || null,
      pageTitle: batchPageTitle || activeTab.title || null,
      links: chosen,
    });
    btnBatchSend.disabled = false;
    if (res?.ok) {
      batchPickerPanel.hidden = true;
      currentSettings = await getSettings();
      capturedStat.textContent = `${strings.capturedCountLabel}: ${currentSettings.interceptedCount}`;
      showPopupToast(strings.toastSentBatch.replace("{count}", String(res.count)), false);
      void refreshDesktopStatus();
    } else {
      showPopupToast(res?.error || strings.toastDesktopOffline, true);
    }
  });

  applyTheme(currentSettings.theme);
  applyI18n(currentSettings.language);

  // Event Listeners
  btnLangVi.addEventListener("click", async () => {
    currentSettings = await updateSettings({ language: "vi" });
    applyI18n("vi");
    await Promise.all([refreshTabStreams(), refreshDesktopStatus()]);
  });

  btnLangEn.addEventListener("click", async () => {
    currentSettings = await updateSettings({ language: "en" });
    applyI18n("en");
    await Promise.all([refreshTabStreams(), refreshDesktopStatus()]);
  });

  btnThemeToggle.addEventListener("click", async () => {
    const nextTheme: ExtensionTheme =
      currentSettings.theme === "dark" ? "light" : "dark";
    currentSettings = await updateSettings({ theme: nextTheme });
    applyTheme(nextTheme);
  });

  chkAutoCapture.addEventListener("change", async () => {
    currentSettings = await updateSettings({ enabled: chkAutoCapture.checked });
    updateAltBypassPillUi();
  });

  chkMuteDomain.addEventListener("change", async () => {
    if (!activeHostname) return;
    await sendMessageToBackground({
      type: "MUTE_DOMAIN",
      hostname: activeHostname,
      muted: chkMuteDomain.checked,
    });
    currentSettings = await getSettings();
    updateDomainControlUi();
  });

  formQuickUrl.addEventListener("submit", async (e) => {
    e.preventDefault();
    const strings = t(currentSettings.language);
    const rawUrl = inputQuickUrl.value.trim();
    if (!/^https?:\/\//i.test(rawUrl)) {
      showPopupToast(strings.invalidUrlToast, true);
      inputQuickUrl.focus();
      return;
    }

    btnQuickSubmit.disabled = true;
    const res = await sendMessageToBackground<{ ok: boolean; error?: string }>({
      type: "TRIGGER_URL_DOWNLOAD",
      url: rawUrl,
      tabId: activeTab?.id,
      incognito: activeTab?.incognito,
      referer: sameOriginReferer(rawUrl, activeTab?.url),
      tabTitle: activeTab?.title ?? null,
    });
    btnQuickSubmit.disabled = false;

    if (res?.ok) {
      inputQuickUrl.value = "";
      currentSettings = await getSettings();
      capturedStat.textContent = `${strings.capturedCountLabel}: ${currentSettings.interceptedCount}`;
      showPopupToast(strings.toastSentSingle, false);
      void refreshDesktopStatus();
    } else {
      showPopupToast(res?.error || strings.toastDesktopOffline, true);
    }
  });

  btnBatchScan.addEventListener("click", async () => {
    const strings = t(currentSettings.language);
    if (!activeTab?.id) return;
    btnBatchScan.disabled = true;
    const scan = await sendMessageToBackground<{
      links: ScannedPageLink[];
      pageUrl: string;
      pageTitle: string;
    }>({
      type: "SCAN_TAB_LINKS_PREVIEW",
      tabId: activeTab.id,
    });
    btnBatchScan.disabled = false;

    const raw = scan?.links ?? [];
    if (raw.length === 0) {
      showPopupToast(strings.toastNoLinksFound, true);
      return;
    }

    batchPageUrl = scan?.pageUrl ?? activeTab.url ?? "";
    batchPageTitle = scan?.pageTitle ?? activeTab.title ?? "";
    const hasDownloadable = raw.some((l) => l.isLikelyDownload || l.isMediaStream);
    batchLinks = raw.slice(0, 200).map((l) => ({
      ...l,
      selected: hasDownloadable ? Boolean(l.isLikelyDownload || l.isMediaStream) : true,
    }));
    inputBatchFilter.value = "";
    batchPickerPanel.hidden = false;
    setActiveTab("media");
    renderBatchPicker();
  });

  btnResumeAll.addEventListener("click", async () => {
    const strings = t(currentSettings.language);
    const res = await sendControlToBridge(
      currentSettings.port,
      currentSettings.token,
      "resume_all"
    );
    if (!res.ok) {
      showPopupToast(
        res.authFailed ? strings.toastAuthFailed : strings.toastDesktopOffline,
        true
      );
      return;
    }
    void refreshDesktopStatus();
  });

  btnPauseAll.addEventListener("click", async () => {
    const strings = t(currentSettings.language);
    const res = await sendControlToBridge(
      currentSettings.port,
      currentSettings.token,
      "pause_all"
    );
    if (!res.ok) {
      showPopupToast(
        res.authFailed ? strings.toastAuthFailed : strings.toastDesktopOffline,
        true
      );
      return;
    }
    void refreshDesktopStatus();
  });

  btnSaveSettings.addEventListener("click", async () => {
    const strings = t(currentSettings.language);
    const rawPort = inputPort.value.trim();
    const parsedPort = rawPort === "" ? NaN : Number(rawPort);
    const safePort =
      Number.isFinite(parsedPort) && parsedPort >= 1024 && parsedPort <= 65535
        ? Math.floor(parsedPort)
        : 46890;

    const rawMb = inputMinSizeMb.value.trim();
    const parsedMb = rawMb === "" ? NaN : Number(rawMb);
    const safeMinBytes =
      Number.isFinite(parsedMb) && parsedMb >= 0
        ? Math.round(parsedMb * 1024 * 1024)
        : 1048576;

    const safeToken = inputToken.value.trim();
    const parseExts = (raw: string) =>
      raw
        .split(/[,\s;]+/)
        .map((s) => s.trim().replace(/^\./, "").toLowerCase())
        .filter(Boolean);

    const prevMinMb = Math.round((currentSettings.minSizeBytes / (1024 * 1024)) * 100) / 100;
    const minSizeChangedByUser = Number.isFinite(parsedMb) && Math.abs(parsedMb - prevMinMb) > 0.001;

    currentSettings = await updateSettings({
      port: safePort,
      token: safeToken,
      minSizeBytes: safeMinBytes,
      // Only disable Desktop minSizeBytes sync if the user explicitly edited the MB threshold
      syncMinSizeFromDesktop: minSizeChangedByUser
        ? false
        : currentSettings.syncMinSizeFromDesktop,
      customAllowExtensions: parseExts(inputCustomAllow.value),
      customDenyExtensions: parseExts(inputCustomDeny.value),
      showVideoPill: chkVideoPill.checked,
    });

    inputPort.value = String(currentSettings.port);
    inputMinSizeMb.value = String(
      Math.round((currentSettings.minSizeBytes / (1024 * 1024)) * 100) / 100
    );
    inputToken.value = currentSettings.token;

    const ping = await pingBridge(currentSettings.port, currentSettings.token, 800);
    if (ping?.ok) {
      showPopupToast(strings.pingSuccessToast, false);
    } else if (ping?.authFailed) {
      showPopupToast(strings.pingAuthFailToast, true);
    } else {
      showPopupToast(strings.pingFailToast, true);
    }
    await refreshDesktopStatus();
  });

  await Promise.all([refreshTabStreams(), refreshDesktopStatus()]);

  // Sequential guarded telemetry polling every 1.5s while popup is open
  const scheduleNextPoll = () => {
    if (!popupAlive) return;
    statusPollTimer = window.setTimeout(async () => {
      await refreshDesktopStatus();
      scheduleNextPoll();
    }, 1500);
  };
  scheduleNextPoll();

  window.addEventListener("pagehide", () => {
    popupAlive = false;
    if (statusPollTimer !== null) {
      window.clearTimeout(statusPollTimer);
    }
  });
}

void initPopup();
