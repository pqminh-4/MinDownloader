import React, { useEffect, useState } from "react";
import { motion } from "motion/react";
import {
  AppWindow,
  ArrowUpCircle,
  Check,
  Copy,
  CornerDownRight,
  Cpu,
  FolderCog,
  FolderOpen,
  Globe,
  Link2,
  Monitor,
  Moon,
  PlugZap,
  RefreshCw,
  Save,
  Sun,
  X,
} from "lucide-react";
import type {
  AppSettings,
  CategoryRule,
  DownloadCategory,
  NativeMessagingStatus,
} from "../../types/ipc";
import { useI18n } from "../../hooks/useI18n";
import { isTauriRuntime, tauriClient } from "../../services/tauriClient";
import { useStudioStore, type SettingsTab } from "../../stores/useStudioStore";
import { FALLBACK_APP_VERSION, resolveAppVersion } from "../../utils/appVersion";
import {
  bpsToMbpsString,
  formatIpcError,
  parseMbpsToBps,
} from "../../utils/formatters";
import { GlassModal } from "../ui/GlassModal";
import { GlassSwitch } from "../ui/GlassSwitch";

export const SettingsModal: React.FC = () => {
  const { t } = useI18n();

  const settingsModal = useStudioStore((s) => s.settingsModal);
  const closeSettingsModal = useStudioStore((s) => s.closeSettingsModal);
  const settings = useStudioStore((s) => s.settings);
  const rpcStatus = useStudioStore((s) => s.rpcStatus);
  const saveSettings = useStudioStore((s) => s.saveSettings);
  const refreshRpcStatus = useStudioStore((s) => s.refreshRpcStatus);
  const toggleMiniWidget = useStudioStore((s) => s.toggleMiniWidget);
  const pushToast = useStudioStore((s) => s.pushToast);
  const updateInfo = useStudioStore((s) => s.updateInfo);
  const checkingUpdate = useStudioStore((s) => s.checkingUpdate);
  const checkForUpdates = useStudioStore((s) => s.checkForUpdates);
  const openUpdateModal = useStudioStore((s) => s.openUpdateModal);

  const [activeTab, setActiveTab] = useState<SettingsTab>("engine");
  const [draft, setDraft] = useState<AppSettings>(settings);
  const [extInputs, setExtInputs] = useState<string[]>([]);
  const [speedMbps, setSpeedMbps] = useState<string>("");
  const [minSplitMbInput, setMinSplitMbInput] = useState<string>("2");
  const [autoCaptureMbInput, setAutoCaptureMbInput] = useState<string>("1");
  const [rpcPortInput, setRpcPortInput] = useState<string>("46890");
  const [extensionDir, setExtensionDir] = useState<string>(
    "%LOCALAPPDATA%\\Min Downloader\\browser-extension"
  );
  const [saving, setSaving] = useState(false);
  const [copiedToken, setCopiedToken] = useState(false);
  const [runtimeVersion, setRuntimeVersion] = useState<string>(FALLBACK_APP_VERSION);
  const [nativeStatus, setNativeStatus] = useState<NativeMessagingStatus | null>(null);
  const [extraExtId, setExtraExtId] = useState<string>("");
  const [registeringNative, setRegisteringNative] = useState(false);

  useEffect(() => {
    if (!settingsModal.open) return;
    const current = useStudioStore.getState().settings;
    setActiveTab(settingsModal.initialTab);
    setDraft({
      ...current,
      categoryRules: current.categoryRules.map((r) => ({
        ...r,
        extensions: [...r.extensions],
      })),
    });
    setExtInputs(current.categoryRules.map((r) => r.extensions.join(", ")));
    setSpeedMbps(bpsToMbpsString(current.globalSpeedLimitBps) || "25");
    setMinSplitMbInput(
      String(Math.max(1, Math.round(current.minSplitSizeBytes / (1024 * 1024))))
    );
    setAutoCaptureMbInput(
      String(
        Math.max(0, Math.round(current.autoCaptureMinSizeBytes / (1024 * 1024)))
      )
    );
    setRpcPortInput(String(current.rpcPort || 46890));
    void refreshRpcStatus();
    void tauriClient
      .getExtensionInstallDir()
      .then((dir) => {
        if (dir) setExtensionDir(dir);
      })
      .catch(() => {});
    void tauriClient
      .getNativeMessagingStatus()
      .then(setNativeStatus)
      .catch(() => {});
    void resolveAppVersion().then(setRuntimeVersion);
  }, [settingsModal.open, settingsModal.initialTab, refreshRpcStatus]);

  const parseExtList = (raw: string): string[] =>
    raw
      .split(",")
      .map((s) => s.trim().replace(/^\./, "").toLowerCase())
      .filter(Boolean);

  const handleRuleChange = (idx: number, patch: Partial<CategoryRule>) => {
    setDraft((prev) => ({
      ...prev,
      categoryRules: prev.categoryRules.map((rule, i) =>
        i === idx ? { ...rule, ...patch } : rule
      ),
    }));
  };

  const categoryLabel = (cat: DownloadCategory): string => {
    switch (cat) {
      case "compressed":
        return t.sidebar.catCompressed;
      case "programs":
        return t.sidebar.catPrograms;
      case "video":
        return t.sidebar.catVideo;
      case "music":
        return t.sidebar.catMusic;
      case "documents":
        return t.sidebar.catDocuments;
      default:
        return t.sidebar.catOther;
    }
  };

  const handleCopyToken = async () => {
    try {
      await navigator.clipboard.writeText(draft.rpcToken);
      setCopiedToken(true);
      setTimeout(() => setCopiedToken(false), 1800);
    } catch {
      // ignore clipboard errors
    }
  };

  const handlePickDefaultSaveDir = async () => {
    try {
      const picked = await tauriClient.pickDirectory(
        draft.defaultSaveDir,
        t.settingsModal.browseTitle
      );
      if (picked) {
        setDraft((p) => ({ ...p, defaultSaveDir: picked }));
      }
    } catch (err) {
      pushToast("error", formatIpcError(err, "Failed to open folder picker"));
    }
  };

  const handlePickCategoryDir = async (idx: number, currentDir: string) => {
    try {
      const picked = await tauriClient.pickDirectory(
        currentDir,
        t.settingsModal.browseTitle
      );
      if (picked) {
        handleRuleChange(idx, { saveDir: picked });
      }
    } catch (err) {
      pushToast("error", formatIpcError(err, "Failed to open folder picker"));
    }
  };

  const handleRegisterNativeHost = async () => {
    setRegisteringNative(true);
    try {
      const status = await tauriClient.registerNativeMessagingHost(extraExtId);
      setNativeStatus(status);
      setExtraExtId("");
      pushToast("success", t.settingsModal.nativeHostRegisteredToast);
    } catch (err) {
      pushToast(
        "error",
        formatIpcError(err, "Failed to register Native Messaging Host")
      );
    } finally {
      setRegisteringNative(false);
    }
  };

  const handleSave = async (e: React.FormEvent) => {
    e.preventDefault();
    const parsedPort = Number.parseInt(rpcPortInput.trim(), 10);
    if (!Number.isFinite(parsedPort) || parsedPort < 1024 || parsedPort > 65535) {
      pushToast("error", "RPC Port must be between 1024 and 65535");
      setActiveTab("extension");
      return;
    }

    const parsedMinSplitMb = Math.min(
      64,
      Math.max(1, Number.parseInt(minSplitMbInput.trim(), 10) || 2)
    );
    const parsedAutoCaptureMb = Math.min(
      500,
      Math.max(0, Number.parseInt(autoCaptureMbInput.trim(), 10) || 0)
    );

    const parsedLimit = draft.speedLimiterEnabled
      ? parseMbpsToBps(speedMbps) ?? 25 * 1024 * 1024
      : draft.globalSpeedLimitBps;

    const nextRules = draft.categoryRules.map((rule, idx) => ({
      ...rule,
      extensions: parseExtList(extInputs[idx] ?? rule.extensions.join(", ")),
    }));

    const nextSettings: AppSettings = {
      ...draft,
      rpcPort: parsedPort,
      rpcToken: draft.rpcToken.trim(),
      minSplitSizeBytes: parsedMinSplitMb * 1024 * 1024,
      autoCaptureMinSizeBytes: parsedAutoCaptureMb * 1024 * 1024,
      globalSpeedLimitBps: parsedLimit,
      categoryRules: nextRules,
    };

    const miniWidgetChanged =
      nextSettings.showMiniWidget !== settings.showMiniWidget;

    setSaving(true);
    try {
      await saveSettings(nextSettings);
      if (miniWidgetChanged) {
        await toggleMiniWidget(nextSettings.showMiniWidget);
      }
      await refreshRpcStatus();
      pushToast("success", t.settingsModal.savedToast);
      closeSettingsModal();
    } catch (err) {
      pushToast("error", formatIpcError(err, "Failed to save settings"));
    } finally {
      setSaving(false);
    }
  };

  const tabs: { id: SettingsTab; label: string; icon: React.ReactNode }[] = [
    {
      id: "engine",
      label: t.settingsModal.tabEngine,
      icon: <Cpu className="w-3.5 h-3.5" />,
    },
    {
      id: "categories",
      label: t.settingsModal.tabCategories,
      icon: <FolderCog className="w-3.5 h-3.5" />,
    },
    {
      id: "extension",
      label: t.settingsModal.tabExtension,
      icon: <PlugZap className="w-3.5 h-3.5" />,
    },
    {
      id: "system",
      label: t.settingsModal.tabSystem,
      icon: <Globe className="w-3.5 h-3.5" />,
    },
  ];

  return (
    <GlassModal
      open={settingsModal.open}
      onClose={closeSettingsModal}
      maxWidthClass="max-w-3xl"
      accent="aurora"
    >
      <form
        onSubmit={(e) => void handleSave(e)}
        className="flex flex-col max-h-[88vh] min-h-0"
      >
        {/* Header */}
        <div className="px-5 py-3.5 bg-elevated/45 border-b border-hairline flex items-center justify-between">
          <div className="flex items-center gap-2.5">
            <div className="w-8 h-8 rounded-lg bg-[var(--accent-soft)] border border-[var(--accent-border)] flex items-center justify-center text-aurora-cyan">
              <Cpu className="w-4 h-4" />
            </div>
            <h2 className="text-sm font-bold tracking-tight text-fg">
              {t.settingsModal.title}
            </h2>
          </div>
          <button
            type="button"
            onClick={closeSettingsModal}
            className="p-1.5 rounded-lg text-fg-muted hover:text-fg hover:bg-subtle/70 transition-colors cursor-pointer"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Animated Segmented Tab Strip */}
        <div className="px-5 py-2.5 border-b border-hairline flex items-center gap-1 overflow-x-auto bg-elevated/20">
          {tabs.map((tab) => {
            const active = activeTab === tab.id;
            return (
              <button
                key={tab.id}
                type="button"
                onClick={() => setActiveTab(tab.id)}
                className={`relative px-3 py-1.5 text-xs font-medium rounded-lg flex items-center gap-1.5 transition-colors cursor-pointer whitespace-nowrap ${
                  active ? "text-fg font-semibold" : "text-fg-muted hover:text-fg"
                }`}
              >
                {active && (
                  <motion.span
                    layoutId="settings-active-tab"
                    transition={{ type: "spring", stiffness: 500, damping: 35 }}
                    className="absolute inset-0 rounded-lg bg-[var(--accent-soft)] border border-[var(--accent-border)]"
                  />
                )}
                <span className={`relative z-10 ${active ? "text-aurora-cyan" : ""}`}>
                  {tab.icon}
                </span>
                <span className="relative z-10">{tab.label}</span>
              </button>
            );
          })}
        </div>

        {/* Body */}
        <div className="p-5 overflow-y-auto space-y-4 text-xs flex-1">
          {activeTab === "engine" && (
            <div className="space-y-4">
              <div>
                <label className="block font-medium text-fg-secondary mb-1.5">
                  {t.settingsModal.defaultSaveDir}
                </label>
                <div className="flex items-center gap-2">
                  <input
                    type="text"
                    value={draft.defaultSaveDir}
                    onChange={(e) =>
                      setDraft((p) => ({ ...p, defaultSaveDir: e.target.value }))
                    }
                    className="flex-1 min-w-0 px-3 py-2 rounded-xl glass-input font-mono text-xs text-fg focus:outline-none"
                  />
                  <button
                    type="button"
                    onClick={() => void handlePickDefaultSaveDir()}
                    title={t.settingsModal.browseTitle}
                    className="px-3 py-2 rounded-xl glass-card-interactive text-xs font-medium text-fg flex items-center gap-1.5 shrink-0 cursor-pointer"
                  >
                    <FolderOpen className="w-3.5 h-3.5 text-aurora-cyan" />
                    <span>{t.settingsModal.browseBtn}</span>
                  </button>
                </div>
              </div>

              <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
                <div>
                  <label className="block font-medium text-fg-secondary mb-1.5">
                    {t.settingsModal.defaultConnections}
                  </label>
                  <select
                    value={draft.defaultMaxConnections}
                    onChange={(e) =>
                      setDraft((p) => ({
                        ...p,
                        defaultMaxConnections: Number(e.target.value),
                      }))
                    }
                    className="w-full px-3 py-2 rounded-xl glass-input font-mono text-xs text-fg focus:outline-none cursor-pointer"
                  >
                    {[1, 2, 4, 8, 16, 24, 32].map((n) => (
                      <option key={n} value={n}>
                        {n} {t.settingsModal.socketsUnit}
                      </option>
                    ))}
                  </select>
                </div>

                <div>
                  <label className="block font-medium text-fg-secondary mb-1.5">
                    {t.settingsModal.minSplitSize}
                  </label>
                  <input
                    type="number"
                    min={1}
                    max={64}
                    value={minSplitMbInput}
                    onChange={(e) => setMinSplitMbInput(e.target.value)}
                    className="w-full px-3 py-2 rounded-xl glass-input font-mono text-xs text-fg focus:outline-none"
                  />
                </div>

                <div>
                  <label className="block font-medium text-fg-secondary mb-1.5">
                    {t.settingsModal.autoCaptureMinSize}
                  </label>
                  <input
                    type="number"
                    min={0}
                    max={500}
                    value={autoCaptureMbInput}
                    onChange={(e) => setAutoCaptureMbInput(e.target.value)}
                    className="w-full px-3 py-2 rounded-xl glass-input font-mono text-xs text-fg focus:outline-none"
                  />
                </div>
              </div>

              <div className="p-4 rounded-xl glass-card flex flex-wrap items-center justify-between gap-3">
                <div className="flex items-center gap-3">
                  <GlassSwitch
                    tone="amber"
                    checked={draft.speedLimiterEnabled}
                    onChange={(val) =>
                      setDraft((p) => ({ ...p, speedLimiterEnabled: val }))
                    }
                  />
                  <span className="font-medium text-fg">
                    {t.settingsModal.globalSpeedLimiter}
                  </span>
                </div>

                <div className="flex items-center gap-2">
                  <span className="text-fg-muted">
                    {t.settingsModal.globalSpeedLimitVal}:
                  </span>
                  <input
                    type="number"
                    min={0.5}
                    step={0.5}
                    disabled={!draft.speedLimiterEnabled}
                    value={speedMbps}
                    onChange={(e) => setSpeedMbps(e.target.value)}
                    className="w-24 px-2.5 py-1.5 rounded-lg glass-input font-mono text-xs text-fg disabled:opacity-45 focus:outline-none"
                  />
                  <span className="font-mono text-fg-muted">MB/s</span>
                </div>
              </div>
            </div>
          )}

          {activeTab === "categories" && (
            <div className="rounded-xl glass-card overflow-hidden">
              <table className="w-full text-left border-collapse">
                <thead className="bg-elevated/60 text-fg-muted uppercase text-[10px] font-mono border-b border-hairline">
                  <tr>
                    <th className="px-3 py-2.5 w-28">
                      {t.settingsModal.catColName}
                    </th>
                    <th className="px-3 py-2.5">{t.settingsModal.catColExt}</th>
                    <th className="px-3 py-2.5">{t.settingsModal.catColDir}</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-hairline/60">
                  {draft.categoryRules.map((rule, idx) => (
                    <tr key={rule.category}>
                      <td className="px-3 py-2 font-semibold text-fg">
                        {categoryLabel(rule.category)}
                      </td>
                      <td className="px-3 py-2">
                        <input
                          type="text"
                          value={extInputs[idx] ?? rule.extensions.join(", ")}
                          onChange={(e) => {
                            const val = e.target.value;
                            setExtInputs((prev) =>
                              prev.map((item, i) => (i === idx ? val : item))
                            );
                          }}
                          onBlur={(e) => {
                            const parsed = parseExtList(e.target.value);
                            handleRuleChange(idx, { extensions: parsed });
                            setExtInputs((prev) =>
                              prev.map((item, i) =>
                                i === idx ? parsed.join(", ") : item
                              )
                            );
                          }}
                          className="w-full px-2.5 py-1.5 rounded-lg glass-input font-mono text-[11px] text-fg focus:outline-none"
                        />
                      </td>
                      <td className="px-3 py-2">
                        <div className="flex items-center gap-1.5">
                          <input
                            type="text"
                            value={rule.saveDir}
                            onChange={(e) =>
                              handleRuleChange(idx, { saveDir: e.target.value })
                            }
                            className="flex-1 min-w-0 px-2.5 py-1.5 rounded-lg glass-input font-mono text-[11px] text-fg focus:outline-none"
                          />
                          <button
                            type="button"
                            onClick={() =>
                              void handlePickCategoryDir(idx, rule.saveDir)
                            }
                            title={t.settingsModal.browseTitle}
                            className="p-1.5 rounded-lg glass-card-interactive text-aurora-cyan shrink-0 cursor-pointer"
                          >
                            <FolderOpen className="w-3.5 h-3.5" />
                          </button>
                        </div>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}

          {activeTab === "extension" && (
            <div className="space-y-4">
              <div
                className={`p-4 rounded-xl glass-card flex flex-wrap items-center justify-between gap-3 ${
                  !isTauriRuntime()
                    ? "border-amber/35"
                    : rpcStatus?.running
                      ? "border-emerald/35"
                      : "border-crimson/35"
                }`}
              >
                <div>
                  <div className="font-semibold text-fg flex items-center gap-2">
                    <span>{t.settingsModal.extStatusTitle}</span>
                    {!isTauriRuntime() ? (
                      <span className="px-2 py-0.5 rounded-full text-[10px] font-mono bg-amber/15 text-amber border border-amber/35">
                        {t.settingsModal.extPreview}
                      </span>
                    ) : rpcStatus?.running ? (
                      <span className="px-2 py-0.5 rounded-full text-[10px] font-mono bg-emerald/15 text-emerald border border-emerald/35">
                        {t.settingsModal.extListening}
                      </span>
                    ) : (
                      <span className="px-2 py-0.5 rounded-full text-[10px] font-mono bg-crimson/15 text-crimson border border-crimson/35">
                        {t.settingsModal.extOffline}
                      </span>
                    )}
                  </div>
                  <p className="font-mono text-[11px] text-fg-muted mt-1">
                    http://127.0.0.1:{rpcStatus?.boundPort ?? (Number(rpcPortInput) || draft.rpcPort)}/api/v1/intercept
                  </p>
                  {rpcStatus?.error && (
                    <p className="font-mono text-[10.5px] text-crimson mt-1">
                      {rpcStatus.error}
                    </p>
                  )}
                </div>

                <div className="flex items-center gap-2">
                  <span className="text-fg-muted">Port:</span>
                  <input
                    type="number"
                    min={1024}
                    max={65535}
                    value={rpcPortInput}
                    onChange={(e) => setRpcPortInput(e.target.value)}
                    className="w-24 px-2.5 py-1.5 rounded-lg glass-input font-mono text-xs text-fg focus:outline-none"
                  />
                </div>
              </div>

              <div>
                <label className="block font-medium text-fg-secondary mb-1.5">
                  {t.settingsModal.rpcTokenLabel}
                </label>
                <div className="flex items-center gap-2">
                  <input
                    type="text"
                    value={draft.rpcToken}
                    onChange={(e) =>
                      setDraft((p) => ({ ...p, rpcToken: e.target.value }))
                    }
                    className="flex-1 px-3 py-2 rounded-xl glass-input font-mono text-xs text-fg focus:outline-none"
                  />
                  <button
                    type="button"
                    onClick={() => void handleCopyToken()}
                    className="px-3.5 py-2 rounded-xl glass-card-interactive text-fg font-medium flex items-center gap-1.5 cursor-pointer"
                  >
                    {copiedToken ? (
                      <Check className="w-3.5 h-3.5 text-emerald" />
                    ) : (
                      <Copy className="w-3.5 h-3.5" />
                    )}
                    <span>{t.settingsModal.copyToken}</span>
                  </button>
                </div>
              </div>

              {/* Native Messaging Host Auto-Pairing Card */}
              <div className="p-4 rounded-xl glass-card space-y-2.5">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="font-semibold text-fg flex items-center gap-2">
                    <Link2 className="w-4 h-4 text-aurora-cyan shrink-0" />
                    <span>{t.settingsModal.nativeHostTitle}</span>
                    <span
                      className={`px-2 py-0.5 rounded-full text-[10px] font-mono border ${
                        nativeStatus?.registered
                          ? "bg-emerald/15 text-emerald border-emerald/35"
                          : "bg-amber/15 text-amber border-amber/35"
                      }`}
                    >
                      {nativeStatus?.registered
                        ? t.settingsModal.nativeHostReady
                        : t.settingsModal.nativeHostNotReady}
                    </span>
                  </div>
                </div>
                <p className="text-[11px] text-fg-secondary leading-relaxed">
                  {t.settingsModal.nativeHostDesc}
                </p>
                <div className="flex items-center gap-2">
                  <input
                    type="text"
                    value={extraExtId}
                    onChange={(e) => setExtraExtId(e.target.value)}
                    placeholder={t.settingsModal.extIdOptionalPlaceholder}
                    className="flex-1 min-w-0 px-3 py-1.5 rounded-lg glass-input font-mono text-[11px] text-fg focus:outline-none"
                  />
                  <button
                    type="button"
                    disabled={registeringNative}
                    onClick={() => void handleRegisterNativeHost()}
                    className="px-3 py-1.5 rounded-lg aurora-cta disabled:opacity-50 text-xs font-semibold flex items-center gap-1.5 shrink-0 cursor-pointer"
                  >
                    <RefreshCw
                      className={`w-3.5 h-3.5 ${
                        registeringNative ? "animate-spin" : ""
                      }`}
                    />
                    <span>{t.settingsModal.nativeHostRegisterBtn}</span>
                  </button>
                </div>
                {nativeStatus?.error && (
                  <p className="font-mono text-[10.5px] text-crimson">
                    {nativeStatus.error}
                  </p>
                )}
              </div>

              <div className="p-4 rounded-xl glass-card space-y-2">
                <h3 className="font-semibold text-fg">
                  {t.settingsModal.guideTitle}
                </h3>
                <ul className="space-y-1.5 text-fg-secondary leading-relaxed">
                  <li>{t.settingsModal.guideStep1}</li>
                  <li>{t.settingsModal.guideStep2}</li>
                  <li>
                    {t.settingsModal.guideStep3}{" "}
                    <code className="px-1.5 py-0.5 rounded-md bg-[var(--bg-input)] border border-hairline text-aurora-cyan break-all">
                      {extensionDir}
                    </code>
                  </li>
                  <li>{t.settingsModal.guideStep4}</li>
                </ul>
              </div>
            </div>
          )}

          {activeTab === "system" && (
            <div className="space-y-4">
              <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                <div className="p-3.5 rounded-xl glass-card space-y-2.5">
                  <label className="block font-medium text-fg-secondary">
                    {t.settingsModal.languageLabel}
                  </label>
                  <div className="flex gap-2">
                    {(
                      [
                        { id: "vi", label: "Tiếng Việt" },
                        { id: "en", label: "English" },
                      ] as const
                    ).map((opt) => (
                      <button
                        key={opt.id}
                        type="button"
                        onClick={() =>
                          setDraft((p) => ({ ...p, language: opt.id }))
                        }
                        className={`flex-1 py-2 rounded-xl font-medium cursor-pointer ${
                          draft.language === opt.id
                            ? "aurora-cta"
                            : "glass-card-interactive text-fg-secondary hover:text-fg"
                        }`}
                      >
                        {opt.label}
                      </button>
                    ))}
                  </div>
                </div>

                <div className="p-3.5 rounded-xl glass-card space-y-2.5">
                  <label className="block font-medium text-fg-secondary">
                    {t.settingsModal.themeLabel}
                  </label>
                  <div className="flex gap-1.5">
                    {(
                      [
                        {
                          id: "dark",
                          label: t.settingsModal.themeDarkShort,
                          icon: <Moon className="w-3.5 h-3.5" />,
                        },
                        {
                          id: "light",
                          label: t.settingsModal.themeLightShort,
                          icon: <Sun className="w-3.5 h-3.5" />,
                        },
                        {
                          id: "system",
                          label: t.settingsModal.themeSystemShort,
                          icon: <Monitor className="w-3.5 h-3.5" />,
                        },
                      ] as const
                    ).map((opt) => (
                      <button
                        key={opt.id}
                        type="button"
                        onClick={() =>
                          setDraft((p) => ({ ...p, theme: opt.id }))
                        }
                        className={`flex-1 py-2 px-2 rounded-xl font-medium flex items-center justify-center gap-1.5 cursor-pointer ${
                          draft.theme === opt.id
                            ? "aurora-cta"
                            : "glass-card-interactive text-fg-secondary hover:text-fg"
                        }`}
                      >
                        {opt.icon}
                        <span>{opt.label}</span>
                      </button>
                    ))}
                  </div>
                </div>
              </div>

              {/* IDM-Style Standalone Per-File Download Windows Configuration */}
              <div className="p-4 rounded-xl glass-card space-y-3">
                <div className="font-semibold text-fg flex items-center gap-2">
                  <AppWindow className="w-4 h-4 text-aurora-cyan shrink-0" />
                  <span>{t.settingsModal.idmWindowSectionTitle}</span>
                </div>

                <div className="space-y-2.5">
                  <div
                    onClick={() =>
                      setDraft((p) => ({
                        ...p,
                        standaloneCaptureWindow: !p.standaloneCaptureWindow,
                      }))
                    }
                    className="flex items-center justify-between gap-3 cursor-pointer"
                  >
                    <div className="min-w-0">
                      <div className="text-fg font-medium leading-snug">
                        {t.settingsModal.standaloneCaptureWindow}
                      </div>
                      <div className="text-[11px] text-fg-muted leading-snug mt-0.5">
                        {t.settingsModal.standaloneCaptureWindowHint}
                      </div>
                    </div>
                    <GlassSwitch
                      tone="cobalt"
                      checked={Boolean(draft.standaloneCaptureWindow)}
                      onChange={(val) =>
                        setDraft((p) => ({ ...p, standaloneCaptureWindow: val }))
                      }
                    />
                  </div>

                  {/* Nested Quick Download (skip confirm dialog) */}
                  <div
                    onClick={() => {
                      if (!draft.standaloneCaptureWindow) return;
                      setDraft((p) => ({
                        ...p,
                        skipCaptureDialog: !p.skipCaptureDialog,
                      }));
                    }}
                    className={`flex items-center justify-between gap-3 pl-3 pr-1.5 py-2 rounded-lg border border-hairline/60 bg-subtle/25 transition-opacity ${
                      draft.standaloneCaptureWindow
                        ? "cursor-pointer hover:border-strong/60"
                        : "opacity-50 cursor-not-allowed"
                    }`}
                  >
                    <div className="flex items-start gap-2 min-w-0">
                      <CornerDownRight className="w-3.5 h-3.5 text-aurora-cyan shrink-0 mt-0.5" />
                      <div className="min-w-0">
                        <div className="text-fg font-medium leading-snug">
                          {t.settingsModal.skipCaptureDialog}
                        </div>
                        <div className="text-[11px] text-fg-muted leading-snug mt-0.5">
                          {t.settingsModal.skipCaptureDialogHint}
                        </div>
                      </div>
                    </div>
                    <GlassSwitch
                      tone="cobalt"
                      size="sm"
                      disabled={!draft.standaloneCaptureWindow}
                      checked={Boolean(draft.skipCaptureDialog)}
                      ariaLabel={t.settingsModal.skipCaptureDialog}
                      onChange={(val) =>
                        setDraft((p) => ({ ...p, skipCaptureDialog: val }))
                      }
                    />
                  </div>

                  {/* Nested Clipboard Standalone Popup */}
                  <div
                    onClick={() => {
                      if (
                        !draft.standaloneCaptureWindow ||
                        !draft.clipboardMonitorEnabled
                      ) {
                        return;
                      }
                      setDraft((p) => ({
                        ...p,
                        clipboardPopupEnabled: !p.clipboardPopupEnabled,
                      }));
                    }}
                    className={`flex items-center justify-between gap-3 pl-3 pr-1.5 py-2 rounded-lg border border-hairline/60 bg-subtle/25 transition-opacity ${
                      draft.standaloneCaptureWindow && draft.clipboardMonitorEnabled
                        ? "cursor-pointer hover:border-strong/60"
                        : "opacity-50 cursor-not-allowed"
                    }`}
                  >
                    <div className="flex items-start gap-2 min-w-0">
                      <CornerDownRight className="w-3.5 h-3.5 text-aurora-cyan shrink-0 mt-0.5" />
                      <div className="min-w-0">
                        <div className="text-fg font-medium leading-snug">
                          {t.settingsModal.clipboardPopupEnabled}
                        </div>
                        <div className="text-[11px] text-fg-muted leading-snug mt-0.5">
                          {t.settingsModal.clipboardPopupEnabledHint}
                        </div>
                      </div>
                    </div>
                    <GlassSwitch
                      tone="cobalt"
                      size="sm"
                      disabled={
                        !draft.standaloneCaptureWindow ||
                        !draft.clipboardMonitorEnabled
                      }
                      checked={Boolean(draft.clipboardPopupEnabled)}
                      ariaLabel={t.settingsModal.clipboardPopupEnabled}
                      onChange={(val) =>
                        setDraft((p) => ({ ...p, clipboardPopupEnabled: val }))
                      }
                    />
                  </div>
                </div>

                <div className="pt-2.5 border-t border-hairline/60 space-y-2.5">
                  <div
                    onClick={() =>
                      setDraft((p) => ({
                        ...p,
                        autoOpenTransferWindowManual:
                          !p.autoOpenTransferWindowManual,
                      }))
                    }
                    className="flex items-center justify-between gap-3 cursor-pointer"
                  >
                    <div className="min-w-0">
                      <div className="text-fg font-medium leading-snug">
                        {t.settingsModal.autoOpenTransferWindowManual}
                      </div>
                      <div className="text-[11px] text-fg-muted leading-snug mt-0.5">
                        {t.settingsModal.autoOpenTransferWindowManualHint}
                      </div>
                    </div>
                    <GlassSwitch
                      tone="cobalt"
                      checked={Boolean(draft.autoOpenTransferWindowManual)}
                      onChange={(val) =>
                        setDraft((p) => ({
                          ...p,
                          autoOpenTransferWindowManual: val,
                        }))
                      }
                    />
                  </div>

                  <div
                    onClick={() =>
                      setDraft((p) => ({
                        ...p,
                        autoCloseTransferOnComplete:
                          !p.autoCloseTransferOnComplete,
                      }))
                    }
                    className="flex items-center justify-between gap-3 cursor-pointer"
                  >
                    <div className="min-w-0">
                      <div className="text-fg font-medium leading-snug">
                        {t.settingsModal.autoCloseTransferOnComplete}
                      </div>
                      <div className="text-[11px] text-fg-muted leading-snug mt-0.5">
                        {t.settingsModal.autoCloseTransferOnCompleteHint}
                      </div>
                    </div>
                    <GlassSwitch
                      tone="cobalt"
                      checked={Boolean(draft.autoCloseTransferOnComplete)}
                      onChange={(val) =>
                        setDraft((p) => ({
                          ...p,
                          autoCloseTransferOnComplete: val,
                        }))
                      }
                    />
                  </div>
                </div>
              </div>

              <div className="divide-y divide-hairline/60 px-4 py-1 rounded-xl glass-card">
                {(
                  [
                    {
                      key: "clipboardMonitorEnabled",
                      label: t.settingsModal.clipboardMonitor,
                    },
                    {
                      key: "closeToTray",
                      label: t.settingsModal.closeToTray,
                    },
                    {
                      key: "showMiniWidget",
                      label: t.settingsModal.showMiniWidget,
                    },
                  ] as const
                ).map((item) => (
                  <div
                    key={item.key}
                    onClick={() =>
                      setDraft((p) => ({ ...p, [item.key]: !p[item.key] }))
                    }
                    className="flex items-center justify-between py-3 cursor-pointer"
                  >
                    <span className="text-fg font-medium">{item.label}</span>
                    <GlassSwitch
                      tone="cobalt"
                      checked={Boolean(draft[item.key])}
                      onChange={(val) =>
                        setDraft((p) => ({ ...p, [item.key]: val }))
                      }
                    />
                  </div>
                ))}

                {/* Launch at Windows Startup + Nested Silent Tray Option */}
                <div className="py-3 space-y-2.5">
                  <div
                    onClick={() =>
                      setDraft((p) => ({
                        ...p,
                        launchAtStartup: !p.launchAtStartup,
                      }))
                    }
                    className="flex items-center justify-between cursor-pointer"
                  >
                    <span className="text-fg font-medium">
                      {t.settingsModal.launchAtStartup}
                    </span>
                    <GlassSwitch
                      tone="cobalt"
                      checked={Boolean(draft.launchAtStartup)}
                      onChange={(val) =>
                        setDraft((p) => ({ ...p, launchAtStartup: val }))
                      }
                    />
                  </div>

                  <div
                    onClick={() => {
                      if (!draft.launchAtStartup) return;
                      setDraft((p) => ({
                        ...p,
                        startMinimizedToTray: !p.startMinimizedToTray,
                      }));
                    }}
                    className={`flex items-center justify-between gap-3 pl-3 pr-1 py-2 rounded-lg border border-hairline/60 bg-subtle/25 transition-opacity ${
                      draft.launchAtStartup
                        ? "cursor-pointer hover:border-strong/60"
                        : "opacity-50 cursor-not-allowed"
                    }`}
                  >
                    <div className="flex items-start gap-2 min-w-0">
                      <CornerDownRight className="w-3.5 h-3.5 text-aurora-cyan shrink-0 mt-0.5" />
                      <div className="min-w-0">
                        <div className="text-fg font-medium leading-snug">
                          {t.settingsModal.startMinimizedToTray}
                        </div>
                        <div className="text-[11px] text-fg-muted leading-snug mt-0.5">
                          {t.settingsModal.startMinimizedToTrayHint}
                        </div>
                      </div>
                    </div>
                    <GlassSwitch
                      tone="cobalt"
                      size="sm"
                      disabled={!draft.launchAtStartup}
                      checked={Boolean(draft.startMinimizedToTray)}
                      ariaLabel={t.settingsModal.startMinimizedToTray}
                      onChange={(val) =>
                        setDraft((p) => ({ ...p, startMinimizedToTray: val }))
                      }
                    />
                  </div>
                </div>

                <div
                  onClick={() =>
                    setDraft((p) => ({
                      ...p,
                      autoCheckUpdates: !p.autoCheckUpdates,
                    }))
                  }
                  className="flex items-center justify-between py-3 cursor-pointer"
                >
                  <span className="text-fg font-medium">
                    {t.settingsModal.autoCheckUpdates}
                  </span>
                  <GlassSwitch
                    tone="cobalt"
                    checked={Boolean(draft.autoCheckUpdates)}
                    onChange={(val) =>
                      setDraft((p) => ({ ...p, autoCheckUpdates: val }))
                    }
                  />
                </div>
              </div>

              {/* Software Update Card */}
              <div className="p-4 rounded-xl glass-card flex flex-wrap items-center justify-between gap-3">
                <div className="space-y-1 min-w-0">
                  <div className="font-semibold text-fg flex items-center gap-2">
                    <ArrowUpCircle className="w-4 h-4 text-aurora-cyan shrink-0" />
                    <span>{t.settingsModal.softwareUpdateTitle}</span>
                  </div>
                  <div className="flex flex-wrap items-center gap-2 text-[11px] font-mono text-fg-muted">
                    <span>
                      {t.settingsModal.currentVersionLabel}:{" "}
                      <strong className="text-fg">
                        v{updateInfo?.currentVersion ?? runtimeVersion}
                      </strong>
                    </span>
                    <span>•</span>
                    {updateInfo?.available && updateInfo.latestVersion ? (
                      <span className="text-emerald font-semibold">
                        {t.settingsModal.updateAvailableLabel}: v
                        {updateInfo.latestVersion}
                      </span>
                    ) : (
                      <span>{t.settingsModal.upToDateLabel}</span>
                    )}
                  </div>
                </div>

                <div className="flex items-center gap-2 shrink-0">
                  {updateInfo?.available && (
                    <button
                      type="button"
                      onClick={() => openUpdateModal()}
                      className="px-3 py-1.5 rounded-lg aurora-cta text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
                    >
                      <ArrowUpCircle className="w-3.5 h-3.5" />
                      <span>{t.settingsModal.openUpdateBtn}</span>
                    </button>
                  )}
                  <button
                    type="button"
                    disabled={checkingUpdate}
                    onClick={async () => {
                      const info = await checkForUpdates(true, true);
                      if (info && !info.available) {
                        pushToast("success", t.updater.upToDateToast);
                      }
                    }}
                    className="px-3 py-1.5 rounded-lg glass-card-interactive disabled:opacity-60 text-xs font-medium text-fg flex items-center gap-1.5 cursor-pointer"
                  >
                    <RefreshCw
                      className={`w-3.5 h-3.5 text-aurora-cyan ${
                        checkingUpdate ? "animate-spin" : ""
                      }`}
                    />
                    <span>
                      {checkingUpdate
                        ? t.settingsModal.checkingNowBtn
                        : t.settingsModal.checkNowBtn}
                    </span>
                  </button>
                </div>
              </div>
            </div>
          )}
        </div>

        {/* Footer */}
        <div className="px-5 py-3.5 bg-elevated/40 border-t border-hairline flex items-center justify-end gap-2.5">
          <button
            type="button"
            onClick={closeSettingsModal}
            className="px-3.5 py-2 rounded-lg glass-card-interactive text-xs font-medium text-fg-secondary hover:text-fg cursor-pointer"
          >
            {t.addModal.cancel}
          </button>
          <button
            type="submit"
            disabled={saving}
            className="px-4 py-2 rounded-lg aurora-cta disabled:opacity-50 text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
          >
            <Save className="w-3.5 h-3.5" />
            <span>{t.settingsModal.saveBtn}</span>
          </button>
        </div>
      </form>
    </GlassModal>
  );
};
