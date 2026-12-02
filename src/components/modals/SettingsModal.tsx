import React, { useEffect, useState } from "react";
import { motion } from "motion/react";
import {
  Check,
  Copy,
  Cpu,
  FolderCog,
  Globe,
  Monitor,
  Moon,
  PlugZap,
  Save,
  Sun,
  X,
} from "lucide-react";
import type { AppSettings, CategoryRule } from "../../types/ipc";
import { useI18n } from "../../hooks/useI18n";
import { tauriClient } from "../../services/tauriClient";
import { useStudioStore, type SettingsTab } from "../../stores/useStudioStore";
import { bpsToMbpsString, parseMbpsToBps } from "../../utils/formatters";
import { GlassModal } from "../ui/GlassModal";
import { GlassSwitch } from "../ui/GlassSwitch";

export const SettingsModal: React.FC = () => {
  const { t } = useI18n();

  const settingsModal = useStudioStore((s) => s.settingsModal);
  const closeSettingsModal = useStudioStore((s) => s.closeSettingsModal);
  const settings = useStudioStore((s) => s.settings);
  const saveSettings = useStudioStore((s) => s.saveSettings);
  const pushToast = useStudioStore((s) => s.pushToast);

  const [activeTab, setActiveTab] = useState<SettingsTab>("engine");
  const [draft, setDraft] = useState<AppSettings>(settings);
  const [speedMbps, setSpeedMbps] = useState<string>("");
  const [copiedToken, setCopiedToken] = useState(false);

  useEffect(() => {
    if (!settingsModal.open) return;
    setActiveTab(settingsModal.initialTab);
    setDraft({
      ...settings,
      categoryRules: settings.categoryRules.map((r) => ({
        ...r,
        extensions: [...r.extensions],
      })),
    });
    setSpeedMbps(bpsToMbpsString(settings.globalSpeedLimitBps) || "25");
  }, [settingsModal.open, settingsModal.initialTab, settings]);

  const handleRuleChange = (idx: number, patch: Partial<CategoryRule>) => {
    setDraft((prev) => ({
      ...prev,
      categoryRules: prev.categoryRules.map((rule, i) =>
        i === idx ? { ...rule, ...patch } : rule
      ),
    }));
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

  const handleSave = async (e: React.FormEvent) => {
    e.preventDefault();
    const parsedLimit = draft.speedLimiterEnabled
      ? parseMbpsToBps(speedMbps) ?? 25 * 1024 * 1024
      : draft.globalSpeedLimitBps;

    const nextSettings: AppSettings = {
      ...draft,
      globalSpeedLimitBps: parsedLimit,
    };

    await saveSettings(nextSettings);
    if (nextSettings.showMiniWidget !== settings.showMiniWidget) {
      await tauriClient.toggleMiniWidget(nextSettings.showMiniWidget);
    }
    pushToast("success", t.settingsModal.savedToast);
    closeSettingsModal();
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
            <div className="w-8 h-8 rounded-lg bg-indigo-500/18 border border-indigo-400/35 flex items-center justify-center text-aurora-cyan">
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
                    className="absolute inset-0 rounded-lg bg-indigo-500/18 border border-indigo-400/35 shadow-[inset_0_1px_0_rgba(255,255,255,0.14)]"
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
                <input
                  type="text"
                  value={draft.defaultSaveDir}
                  onChange={(e) =>
                    setDraft((p) => ({ ...p, defaultSaveDir: e.target.value }))
                  }
                  className="w-full px-3 py-2 rounded-xl glass-input font-mono text-xs text-fg focus:outline-none"
                />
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
                        {n} Sockets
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
                    value={Math.max(
                      1,
                      Math.round(draft.minSplitSizeBytes / (1024 * 1024))
                    )}
                    onChange={(e) =>
                      setDraft((p) => ({
                        ...p,
                        minSplitSizeBytes:
                          Math.max(1, Number(e.target.value)) * 1024 * 1024,
                      }))
                    }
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
                    value={Math.round(
                      draft.autoCaptureMinSizeBytes / (1024 * 1024)
                    )}
                    onChange={(e) =>
                      setDraft((p) => ({
                        ...p,
                        autoCaptureMinSizeBytes:
                          Math.max(0, Number(e.target.value)) * 1024 * 1024,
                      }))
                    }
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
                      <td className="px-3 py-2 font-semibold capitalize text-fg">
                        {rule.category}
                      </td>
                      <td className="px-3 py-2">
                        <input
                          type="text"
                          value={rule.extensions.join(", ")}
                          onChange={(e) =>
                            handleRuleChange(idx, {
                              extensions: e.target.value
                                .split(",")
                                .map((s) => s.trim().replace(/^\./, ""))
                                .filter(Boolean),
                            })
                          }
                          className="w-full px-2.5 py-1.5 rounded-lg glass-input font-mono text-[11px] text-fg focus:outline-none"
                        />
                      </td>
                      <td className="px-3 py-2">
                        <input
                          type="text"
                          value={rule.saveDir}
                          onChange={(e) =>
                            handleRuleChange(idx, { saveDir: e.target.value })
                          }
                          className="w-full px-2.5 py-1.5 rounded-lg glass-input font-mono text-[11px] text-fg focus:outline-none"
                        />
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}

          {activeTab === "extension" && (
            <div className="space-y-4">
              <div className="p-4 rounded-xl glass-card border-emerald/35 flex flex-wrap items-center justify-between gap-3">
                <div>
                  <div className="font-semibold text-fg flex items-center gap-2">
                    <span>{t.settingsModal.extStatusTitle}</span>
                    <span className="px-2 py-0.5 rounded-full text-[10px] font-mono bg-emerald/15 text-emerald border border-emerald/35">
                      {t.settingsModal.extListening}
                    </span>
                  </div>
                  <p className="font-mono text-[11px] text-fg-muted mt-1">
                    http://127.0.0.1:{draft.rpcPort}/api/v1/intercept
                  </p>
                </div>

                <div className="flex items-center gap-2">
                  <span className="text-fg-muted">Port:</span>
                  <input
                    type="number"
                    value={draft.rpcPort}
                    onChange={(e) =>
                      setDraft((p) => ({
                        ...p,
                        rpcPort: Number(e.target.value) || 46890,
                      }))
                    }
                    className="w-20 px-2.5 py-1.5 rounded-lg glass-input font-mono text-xs text-fg focus:outline-none"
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

              <div className="p-4 rounded-xl glass-card space-y-2">
                <h3 className="font-semibold text-fg">
                  {t.settingsModal.guideTitle}
                </h3>
                <ul className="space-y-1.5 text-fg-secondary leading-relaxed">
                  <li>{t.settingsModal.guideStep1}</li>
                  <li>{t.settingsModal.guideStep2}</li>
                  <li>
                    {t.settingsModal.guideStep3}{" "}
                    <code className="px-1.5 py-0.5 rounded-md bg-[var(--bg-input)] border border-hairline text-aurora-cyan">
                      %LOCALAPPDATA%\Min Downloader\browser-extension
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
                        className={`flex-1 py-2 rounded-xl font-medium cursor-pointer transition-all ${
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
                          label: "Dark",
                          icon: <Moon className="w-3.5 h-3.5" />,
                        },
                        {
                          id: "light",
                          label: "Light",
                          icon: <Sun className="w-3.5 h-3.5" />,
                        },
                        {
                          id: "system",
                          label: "System",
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
                        className={`flex-1 py-2 px-2 rounded-xl font-medium flex items-center justify-center gap-1.5 cursor-pointer transition-all ${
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
                    {
                      key: "launchAtStartup",
                      label: t.settingsModal.launchAtStartup,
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
            className="px-4 py-2 rounded-lg aurora-cta text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
          >
            <Save className="w-3.5 h-3.5" />
            <span>{t.settingsModal.saveBtn}</span>
          </button>
        </div>
      </form>
    </GlassModal>
  );
};
