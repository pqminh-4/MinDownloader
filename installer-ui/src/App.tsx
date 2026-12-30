import React, { useEffect, useState } from "react";
import { AnimatePresence, MotionConfig, motion } from "motion/react";
import {
  AlertTriangle,
  ArrowRight,
  Check,
  CheckCircle2,
  Copy,
  Cpu,
  Film,
  FolderOpen,
  HardDrive,
  Loader2,
  Minus,
  Moon,
  PlugZap,
  Rocket,
  Shield,
  Sparkles,
  Sun,
  User,
  Users,
  X,
} from "lucide-react";
import { BrandLogo } from "./components/BrandLogo";
import { SETUP_I18N, type SetupLang } from "./i18n";
import {
  installerClient,
  isTauriRuntime,
  type InstallResult,
  type SetupDefaults,
} from "./installerClient";

type WizardStep = "configure" | "installing" | "complete";

function ToggleSwitch({
  checked,
  onChange,
}: {
  checked: boolean;
  onChange: (next: boolean) => void;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      onClick={(e) => {
        e.stopPropagation();
        onChange(!checked);
      }}
      className={`relative inline-flex items-center w-8 h-4.5 rounded-full border p-0.5 cursor-pointer shrink-0 ${
        checked
          ? "bg-cobalt border-[var(--accent-border)]"
          : "bg-subtle/80 border-hairline"
      }`}
    >
      <motion.span
        layout
        transition={{ type: "spring", stiffness: 560, damping: 32 }}
        className={`w-3.5 h-3.5 rounded-full bg-white shadow-sm ${
          checked ? "ml-auto" : "mr-auto"
        }`}
      />
    </button>
  );
}

export default function App() {
  const [lang, setLang] = useState<SetupLang>("vi");
  const [dark, setDark] = useState<boolean>(true);
  const [step, setStep] = useState<WizardStep>("configure");

  const [defaults, setDefaults] = useState<SetupDefaults>({
    version: "4.2.0",
    currentUserDir: "C:\\Users\\User\\AppData\\Local\\Min Downloader",
    allUsersDir: "C:\\Program Files\\Min Downloader",
    existingInstallDir: null,
    existingInstallMode: null,
    existingLaunchAtStartup: false,
    existingUninstallerPath: null,
    estimatedSizeMb: 32,
  });
  const [uninstalling, setUninstalling] = useState<boolean>(false);

  const [installMode, setInstallMode] = useState<"currentUser" | "allUsers">(
    "currentUser"
  );
  const [installDir, setInstallDir] = useState<string>(
    "C:\\Users\\User\\AppData\\Local\\Min Downloader"
  );
  const [createDesktop, setCreateDesktop] = useState<boolean>(true);
  const [launchAtStartup, setLaunchAtStartup] = useState<boolean>(false);
  const [extractExtension, setExtractExtension] = useState<boolean>(true);

  const [progress, setProgress] = useState<number>(0);
  const [stageKey, setStageKey] = useState<string>("closing_existing");
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [uninstalledNotice, setUninstalledNotice] = useState<boolean>(false);
  const [result, setResult] = useState<InstallResult | null>(null);
  const [copiedExt, setCopiedExt] = useState<boolean>(false);

  const t = SETUP_I18N[lang];

  useEffect(() => {
    const root = document.documentElement;
    root.classList.toggle("tauri-native", isTauriRuntime());
    root.classList.toggle("dark", dark);
    root.lang = lang;
    void installerClient.setTheme(dark);
  }, [dark, lang]);

  useEffect(() => {
    void installerClient.getDefaults().then((d) => {
      setDefaults(d);
      if (d.existingInstallMode === "allUsers" || d.existingInstallMode === "currentUser") {
        setInstallMode(d.existingInstallMode);
      }
      setInstallDir(d.existingInstallDir ?? d.currentUserDir);
      setLaunchAtStartup(Boolean(d.existingLaunchAtStartup));
    });
  }, []);

  const handleUninstallExisting = async () => {
    setErrorMsg(null);
    setUninstalledNotice(false);
    setUninstalling(true);
    try {
      await installerClient.runUninstall();
      const fresh = await installerClient.getDefaults();
      setDefaults(fresh);
      setInstallDir(fresh.currentUserDir);
      setLaunchAtStartup(false);
      setUninstalledNotice(true);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setUninstalling(false);
    }
  };

  const handleModeChange = (mode: "currentUser" | "allUsers") => {
    setInstallMode(mode);
    setInstallDir(
      mode === "allUsers" ? defaults.allUsersDir : defaults.currentUserDir
    );
  };

  const handleBrowse = async () => {
    const picked = await installerClient.pickFolder(installDir);
    if (picked) setInstallDir(picked);
  };

  const handleStartInstall = async () => {
    setErrorMsg(null);
    setUninstalledNotice(false);
    setProgress(8);
    setStageKey("closing_existing");
    setStep("installing");

    const unlisten = await installerClient.subscribeProgress((ev) => {
      setProgress(ev.percent);
      setStageKey(ev.stage);
    });

    try {
      const res = await installerClient.runInstallation({
        installMode,
        installDir,
        createDesktopShortcut: createDesktop,
        launchAtStartup,
        extractExtension,
      });
      setResult(res);
      setProgress(100);
      setStageKey("completed");
      setStep("complete");
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      unlisten();
    }
  };

  const handleCopyExtPath = async () => {
    if (!result?.extensionDir) return;
    try {
      await navigator.clipboard.writeText(result.extensionDir);
      setCopiedExt(true);
      setTimeout(() => setCopiedExt(false), 1800);
    } catch {
      // ignore clipboard errors
    }
  };

  const stageList = [
    { key: "closing_existing", label: t.stageClosing, minPct: 12 },
    { key: "unpacking_payload", label: t.stageUnpacking, minPct: 28 },
    { key: "installing_core", label: t.stageCore, minPct: 52 },
    { key: "extracting_extension", label: t.stageExtension, minPct: 78 },
    { key: "finalizing", label: t.stageFinalizing, minPct: 92 },
  ];

  const stepIndex = step === "configure" ? 0 : step === "installing" ? 1 : 2;
  const activeSegments = Math.round((progress / 100) * 16);

  return (
    <MotionConfig reducedMotion="user">
      <div className="h-screen w-screen aurora-shell text-fg flex flex-col overflow-hidden relative border border-hairline/80 aurora-top-beam">
        <div className="noise-overlay absolute inset-0 z-0" aria-hidden="true" />

        {/* Frameless Glass Header */}
        <header
          data-tauri-drag-region
          className="relative z-20 h-12 px-4 glass-panel border-x-0 border-t-0 flex items-center justify-between gap-3 shrink-0"
        >
          <div data-tauri-drag-region className="flex items-center gap-2.5">
            <BrandLogo size={26} active={step === "installing"} dragRegion />
            <span
              data-tauri-drag-region
              className="font-bold text-sm tracking-tight text-fg"
            >
              {t.appName}
            </span>
            <span className="px-2 py-0.5 rounded-full text-[9.5px] font-mono font-semibold bg-[var(--accent-soft)] text-aurora-cyan border border-[var(--accent-border)]">
              SETUP · v{defaults.version}
            </span>
          </div>

          {/* 3-Step Indicator */}
          <div className="flex items-center gap-1.5 text-[11px] font-medium">
            {[t.step1, t.step2, t.step3].map((label, idx) => {
              const active = idx === stepIndex;
              const done = idx < stepIndex;
              return (
                <React.Fragment key={label}>
                  <span
                    className={`flex items-center gap-1.5 px-2 py-0.5 rounded-full ${
                      active
                        ? "bg-[var(--accent-soft)] text-fg border border-[var(--accent-border)] font-semibold"
                        : done
                          ? "text-emerald"
                          : "text-fg-muted"
                    }`}
                  >
                    <span
                      className={`w-1.5 h-1.5 rounded-full ${
                        active
                          ? "bg-cobalt"
                          : done
                            ? "bg-emerald"
                            : "bg-fg-muted/40"
                      }`}
                    />
                    <span>{label}</span>
                  </span>
                  {idx < 2 && (
                    <span className="w-3 h-px bg-hairline inline-block" />
                  )}
                </React.Fragment>
              );
            })}
          </div>

          {/* Right Switches + Window Controls */}
          <div className="flex items-center gap-1.5">
            <div className="relative flex items-center glass-card rounded-lg p-0.5 font-mono text-[10px]">
              {(["vi", "en"] as const).map((code) => {
                const active = lang === code;
                return (
                  <button
                    key={code}
                    type="button"
                    onClick={() => setLang(code)}
                    className={`relative px-1.5 py-0.5 rounded-md transition-colors cursor-pointer ${
                      active ? "text-white font-bold" : "text-fg-muted hover:text-fg"
                    }`}
                  >
                    {active && (
                      <motion.span
                        layoutId="setup-lang-pill"
                        transition={{ type: "spring", stiffness: 520, damping: 35 }}
                        className="absolute inset-0 rounded-md aurora-cta"
                      />
                    )}
                    <span className="relative z-10">{code.toUpperCase()}</span>
                  </button>
                );
              })}
            </div>

            <button
              type="button"
              onClick={() => setDark((d) => !d)}
              className="p-1.5 rounded-lg glass-card glass-card-hover text-fg-secondary hover:text-amber cursor-pointer"
              title="Dark / Light"
            >
              {dark ? <Moon className="w-3.5 h-3.5" /> : <Sun className="w-3.5 h-3.5" />}
            </button>

            <div className="flex items-center gap-0.5 pl-1.5 ml-0.5 border-l border-hairline">
              <button
                type="button"
                onClick={() => void installerClient.minimizeWindow()}
                className="w-7 h-7 rounded-md flex items-center justify-center text-fg-muted hover:text-fg hover:bg-subtle/80 transition-colors cursor-pointer"
                aria-label="Minimize"
              >
                <Minus className="w-3.5 h-3.5" />
              </button>
              <button
                type="button"
                disabled={step === "installing" && !errorMsg}
                onClick={() => void installerClient.closeWindow()}
                className="w-7 h-7 rounded-md flex items-center justify-center text-fg-muted hover:text-white hover:bg-crimson/90 disabled:opacity-30 transition-colors cursor-pointer disabled:cursor-not-allowed"
                aria-label="Close"
              >
                <X className="w-3.5 h-3.5" />
              </button>
            </div>
          </div>
        </header>

        {/* Main 2-Column Body */}
        <div className="relative z-10 flex-1 flex min-h-0 overflow-hidden">
          {/* Left Hero Brand Showcase Rail */}
          <aside className="w-[244px] shrink-0 glass-panel border-y-0 border-l-0 p-5 flex flex-col justify-between">
            <div className="flex flex-col items-center text-center gap-2.5 pt-2">
              <div className="relative">
                <BrandLogo size={68} active={step !== "configure"} />
              </div>
              <div className="mt-1">
                <h1 className="text-base font-bold tracking-tight text-fg">
                  {t.appName}
                </h1>
                <p className="text-[11px] text-fg-muted leading-relaxed mt-1">
                  {t.tagline}
                </p>
              </div>
            </div>

            <div className="flex flex-col gap-2">
              <div className="p-2.5 rounded-xl glass-card flex items-center gap-2.5">
                <div className="w-7 h-7 rounded-lg bg-[var(--accent-soft)] border border-[var(--accent-border)] text-aurora-cyan flex items-center justify-center shrink-0">
                  <Cpu className="w-3.5 h-3.5" />
                </div>
                <div className="min-w-0">
                  <div className="text-[11px] font-semibold text-fg truncate">
                    {t.feat1Title}
                  </div>
                  <div className="text-[10px] text-fg-muted truncate">
                    {t.feat1Desc}
                  </div>
                </div>
              </div>

              <div className="p-2.5 rounded-xl glass-card flex items-center gap-2.5">
                <div className="w-7 h-7 rounded-lg bg-emerald/15 border border-emerald/30 text-emerald flex items-center justify-center shrink-0">
                  <HardDrive className="w-3.5 h-3.5" />
                </div>
                <div className="min-w-0">
                  <div className="text-[11px] font-semibold text-fg truncate">
                    {t.feat2Title}
                  </div>
                  <div className="text-[10px] text-fg-muted truncate">
                    {t.feat2Desc}
                  </div>
                </div>
              </div>

              <div className="p-2.5 rounded-xl glass-card flex items-center gap-2.5">
                <div className="w-7 h-7 rounded-lg bg-violet/15 border border-violet/30 text-violet flex items-center justify-center shrink-0">
                  <Film className="w-3.5 h-3.5" />
                </div>
                <div className="min-w-0">
                  <div className="text-[11px] font-semibold text-fg truncate">
                    {t.feat3Title}
                  </div>
                  <div className="text-[10px] text-fg-muted truncate">
                    {t.feat3Desc}
                  </div>
                </div>
              </div>
            </div>

            <div className="text-center font-mono text-[10px] text-fg-muted pt-2 border-t border-hairline">
              {t.footerMetaPrefix} · ~{defaults.estimatedSizeMb} MB
            </div>
          </aside>

          {/* Right Interactive Wizard Stage */}
          <main className="flex-1 p-5 flex flex-col min-w-0">
            <AnimatePresence mode="wait">
              {step === "configure" && (
                <motion.div
                  key="step-configure"
                  initial={{ opacity: 0, x: 14 }}
                  animate={{ opacity: 1, x: 0 }}
                  exit={{ opacity: 0, x: -14 }}
                  transition={{ duration: 0.2 }}
                  className="flex-1 flex flex-col justify-between gap-3"
                >
                  <div className="flex flex-col gap-3.5">
                    <div>
                      <div className="flex items-center justify-between gap-2">
                        <h2 className="text-base font-bold tracking-tight text-fg">
                          {t.configTitle}
                        </h2>
                        {defaults.existingInstallDir && (
                          <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-mono bg-emerald/14 text-emerald border border-emerald/30">
                            <Sparkles className="w-3 h-3" />
                            {t.upgradeBadge}
                          </span>
                        )}
                      </div>
                      <p className="text-xs text-fg-muted mt-0.5">
                        {t.configSubtitle}
                      </p>
                    </div>

                    {/* Install Scope Cards (Just for me vs All users) */}
                    <div className="flex flex-col gap-1.5">
                      <span className="text-[11px] font-semibold text-fg-secondary">
                        {t.modeLabel}
                      </span>
                      <div className="grid grid-cols-2 gap-2.5">
                        <button
                          type="button"
                          onClick={() => handleModeChange("currentUser")}
                          className={`p-3 rounded-xl border text-left cursor-pointer ${
                            installMode === "currentUser"
                              ? "bg-[var(--accent-soft)] border-[var(--accent-border)]"
                              : "glass-card glass-card-hover"
                          }`}
                        >
                          <div className="flex items-center justify-between gap-1.5">
                            <span className="flex items-center gap-1.5 text-xs font-bold text-fg">
                              <User className="w-3.5 h-3.5 text-aurora-cyan" />
                              {t.modeCurrentTitle}
                            </span>
                            <span className="px-1.5 py-0.5 rounded-full text-[9px] font-mono font-bold bg-emerald/15 text-emerald border border-emerald/30">
                              {t.modeCurrentTag}
                            </span>
                          </div>
                          <p className="text-[10.5px] text-fg-muted mt-1 leading-snug">
                            {t.modeCurrentDesc}
                          </p>
                        </button>

                        <button
                          type="button"
                          onClick={() => handleModeChange("allUsers")}
                          className={`p-3 rounded-xl border text-left cursor-pointer ${
                            installMode === "allUsers"
                              ? "bg-[var(--accent-soft)] border-[var(--accent-border)]"
                              : "glass-card glass-card-hover"
                          }`}
                        >
                          <div className="flex items-center justify-between gap-1.5">
                            <span className="flex items-center gap-1.5 text-xs font-bold text-fg">
                              <Users className="w-3.5 h-3.5 text-amber" />
                              {t.modeAllTitle}
                            </span>
                            <span className="inline-flex items-center gap-0.5 px-1.5 py-0.5 rounded-full text-[9px] font-mono font-bold bg-amber/15 text-amber border border-amber/30">
                              <Shield className="w-2.5 h-2.5" />
                              {t.modeAllTag}
                            </span>
                          </div>
                          <p className="text-[10.5px] text-fg-muted mt-1 leading-snug">
                            {t.modeAllDesc}
                          </p>
                        </button>
                      </div>
                    </div>

                    {/* Destination Folder */}
                    <div className="flex flex-col gap-1.5">
                      <label className="text-[11px] font-semibold text-fg-secondary">
                        {t.dirLabel}
                      </label>
                      <div className="flex items-center gap-2">
                        <input
                          type="text"
                          value={installDir}
                          onChange={(e) => setInstallDir(e.target.value)}
                          className="flex-1 glass-input rounded-xl px-3 py-2 font-mono text-xs text-fg focus:outline-none"
                        />
                        <button
                          type="button"
                          onClick={() => void handleBrowse()}
                          className="px-3 py-2 rounded-xl glass-card glass-card-hover text-xs font-medium text-fg flex items-center gap-1.5 shrink-0 cursor-pointer"
                        >
                          <FolderOpen className="w-3.5 h-3.5 text-aurora-cyan" />
                          <span>{t.browseBtn}</span>
                        </button>
                      </div>
                    </div>

                    {/* Quick Toggles */}
                    <div className="rounded-xl glass-card divide-y divide-hairline/60 px-3.5 py-0.5 text-xs">
                      <div
                        onClick={() => setCreateDesktop(!createDesktop)}
                        className="flex items-center justify-between py-2.5 cursor-pointer"
                      >
                        <span className="text-fg font-medium">{t.optDesktop}</span>
                        <ToggleSwitch
                          checked={createDesktop}
                          onChange={setCreateDesktop}
                        />
                      </div>
                      <div
                        onClick={() => setLaunchAtStartup(!launchAtStartup)}
                        className="flex items-center justify-between py-2.5 cursor-pointer"
                      >
                        <span className="text-fg font-medium">{t.optStartup}</span>
                        <ToggleSwitch
                          checked={launchAtStartup}
                          onChange={setLaunchAtStartup}
                        />
                      </div>
                      <div
                        onClick={() => setExtractExtension(!extractExtension)}
                        className="flex items-center justify-between py-2.5 cursor-pointer"
                      >
                        <span className="text-fg font-medium flex items-center gap-1.5">
                          <PlugZap className="w-3.5 h-3.5 text-violet" />
                          {t.optExtension}
                        </span>
                        <ToggleSwitch
                          checked={extractExtension}
                          onChange={setExtractExtension}
                        />
                      </div>
                    </div>

                    {uninstalledNotice && (
                      <div className="p-2.5 rounded-xl bg-emerald/12 border border-emerald/35 text-xs text-emerald flex items-center gap-2">
                        <CheckCircle2 className="w-4 h-4 shrink-0" />
                        <span>{t.uninstalledNotice}</span>
                      </div>
                    )}

                    {errorMsg && (
                      <div className="p-2.5 rounded-xl bg-crimson/14 border border-crimson/40 text-xs text-crimson flex items-start gap-2">
                        <AlertTriangle className="w-4 h-4 shrink-0 mt-0.5" />
                        <span className="leading-relaxed">{errorMsg}</span>
                      </div>
                    )}
                  </div>

                  {/* Footer CTA */}
                  <div className="pt-3 border-t border-hairline flex items-center justify-between gap-2">
                    <div className="flex items-center gap-2">
                      <button
                        type="button"
                        onClick={() => void installerClient.closeWindow()}
                        className="px-4 py-2 rounded-xl glass-card glass-card-hover text-xs font-medium text-fg-secondary hover:text-fg cursor-pointer"
                      >
                        {t.cancelBtn}
                      </button>
                      {defaults.existingUninstallerPath && (
                        <button
                          type="button"
                          disabled={uninstalling}
                          onClick={() => void handleUninstallExisting()}
                          className="px-3.5 py-2 rounded-xl bg-crimson/14 hover:bg-crimson/24 border border-crimson/35 text-crimson text-xs font-semibold cursor-pointer disabled:opacity-45"
                        >
                          {uninstalling ? t.uninstallingLabel : t.uninstallBtn}
                        </button>
                      )}
                    </div>
                    <button
                      type="button"
                      disabled={!installDir.trim() || uninstalling}
                      onClick={() => void handleStartInstall()}
                      className="px-5 py-2 rounded-xl aurora-cta disabled:opacity-45 text-xs font-semibold flex items-center gap-2 cursor-pointer"
                    >
                      <span>{t.installNowBtn}</span>
                      <ArrowRight className="w-3.5 h-3.5" />
                    </button>
                  </div>
                </motion.div>
              )}

              {step === "installing" && (
                <motion.div
                  key="step-installing"
                  initial={{ opacity: 0, x: 14 }}
                  animate={{ opacity: 1, x: 0 }}
                  exit={{ opacity: 0, x: -14 }}
                  transition={{ duration: 0.2 }}
                  className="flex-1 flex flex-col justify-between gap-4"
                >
                  <div className="flex flex-col gap-4 pt-1">
                    <div className="flex items-baseline justify-between">
                      <div>
                        <h2 className="text-base font-bold tracking-tight text-fg">
                          {errorMsg ? t.errorTitle : t.installingTitle}
                        </h2>
                        <p className="text-xs text-fg-muted mt-0.5">
                          {t.installingSubtitle}
                        </p>
                      </div>
                      <span className="font-mono text-2xl font-bold text-aurora-cyan tabular-nums">
                        {progress}%
                      </span>
                    </div>

                    {/* Signature 16-Block Multi-Segment Optical Progress Bar */}
                    <div className="p-2 rounded-xl glass-card flex flex-col gap-2">
                      <div className="h-3 rounded-lg bg-[var(--bg-input)] border border-hairline p-0.5 flex gap-1 overflow-hidden">
                        {Array.from({ length: 16 }, (_, idx) => {
                          const filled = idx < activeSegments;
                          const isHead = idx === activeSegments - 1 && progress < 100;
                          return (
                            <div
                              key={idx}
                              className={`flex-1 h-full rounded-[3px] ${
                                errorMsg && isHead
                                  ? "bg-crimson"
                                  : isHead
                                    ? "aurora-progress-shimmer"
                                    : filled
                                      ? "bg-emerald"
                                      : "bg-subtle/45"
                              }`}
                            />
                          );
                        })}
                      </div>
                      <div className="font-mono text-[10px] text-fg-muted truncate px-0.5">
                        {installDir}
                      </div>
                    </div>

                    {/* Live Stage Checklist */}
                    <div className="rounded-xl glass-card p-3.5 space-y-2.5 text-xs">
                      {stageList.map((item) => {
                        const completed = progress >= item.minPct + 12 || progress === 100;
                        const active = !completed && (stageKey === item.key || progress >= item.minPct);
                        return (
                          <div
                            key={item.key}
                            className={`flex items-center gap-2.5 transition-opacity ${
                              completed || active ? "opacity-100" : "opacity-45"
                            }`}
                          >
                            {completed ? (
                              <CheckCircle2 className="w-4 h-4 text-emerald shrink-0" />
                            ) : active && !errorMsg ? (
                              <Loader2 className="w-4 h-4 text-aurora-cyan animate-spin shrink-0" />
                            ) : (
                              <span className="w-4 h-4 rounded-full border border-hairline inline-block shrink-0" />
                            )}
                            <span
                              className={
                                completed
                                  ? "text-fg font-medium"
                                  : active
                                    ? "text-aurora-cyan font-semibold"
                                    : "text-fg-muted"
                              }
                            >
                              {item.label}
                            </span>
                          </div>
                        );
                      })}
                    </div>

                    {errorMsg && (
                      <div className="p-3 rounded-xl bg-crimson/14 border border-crimson/40 text-xs text-crimson flex items-start gap-2">
                        <AlertTriangle className="w-4 h-4 shrink-0 mt-0.5" />
                        <span className="leading-relaxed">{errorMsg}</span>
                      </div>
                    )}
                  </div>

                  {errorMsg && (
                    <div className="pt-3 border-t border-hairline flex items-center justify-between">
                      <button
                        type="button"
                        onClick={() => {
                          setErrorMsg(null);
                          setStep("configure");
                        }}
                        className="px-4 py-2 rounded-xl glass-card glass-card-hover text-xs font-medium text-fg cursor-pointer"
                      >
                        {t.backBtn}
                      </button>
                      <button
                        type="button"
                        onClick={() => void handleStartInstall()}
                        className="px-4 py-2 rounded-xl aurora-cta text-xs font-semibold cursor-pointer"
                      >
                        {t.retryBtn}
                      </button>
                    </div>
                  )}
                </motion.div>
              )}

              {step === "complete" && (
                <motion.div
                  key="step-complete"
                  initial={{ opacity: 0, scale: 0.97 }}
                  animate={{ opacity: 1, scale: 1 }}
                  exit={{ opacity: 0 }}
                  transition={{ type: "spring", stiffness: 420, damping: 32 }}
                  className="flex-1 flex flex-col justify-between gap-3.5"
                >
                  <div className="flex flex-col gap-3.5">
                    <div className="flex items-center gap-3.5 p-3.5 rounded-2xl bg-emerald/12 border border-emerald/35">
                      <div className="w-11 h-11 rounded-xl bg-emerald/15 border border-emerald/35 text-emerald flex items-center justify-center shrink-0">
                        <CheckCircle2 className="w-6 h-6" />
                      </div>
                      <div className="min-w-0">
                        <h2 className="text-base font-bold text-fg tracking-tight">
                          {t.doneTitle}
                        </h2>
                        <p className="text-xs text-fg-secondary mt-0.5">
                          {t.doneSubtitle}
                        </p>
                      </div>
                    </div>

                    <div className="px-3.5 py-2.5 rounded-xl glass-card flex items-center justify-between gap-2 text-xs">
                      <span className="text-fg-muted shrink-0">{t.installedAt}</span>
                      <code className="font-mono text-[11px] text-aurora-cyan truncate">
                        {result?.installDir ?? installDir}
                      </code>
                    </div>

                    {/* 1-Click Browser Extension Setup Card */}
                    {result?.extensionDir && (
                      <div className="p-3.5 rounded-2xl glass-card border-violet/35 flex flex-col gap-2.5">
                        <div className="flex items-center gap-2 text-xs font-bold text-fg">
                          <PlugZap className="w-4 h-4 text-violet" />
                          <span>{t.extCardTitle}</span>
                        </div>
                        <p className="text-[11px] text-fg-secondary leading-relaxed">
                          {t.extCardDesc}
                        </p>
                        <div className="px-2.5 py-1.5 rounded-lg bg-[var(--bg-input)] border border-hairline font-mono text-[10.5px] text-emerald truncate select-all">
                          {result.extensionDir}
                        </div>
                        <div className="flex items-center gap-2 pt-0.5">
                          <button
                            type="button"
                            onClick={() => void handleCopyExtPath()}
                            className="px-3 py-1.5 rounded-lg glass-card glass-card-hover text-[11px] font-semibold text-fg flex items-center gap-1.5 cursor-pointer"
                          >
                            {copiedExt ? (
                              <>
                                <Check className="w-3.5 h-3.5 text-emerald" />
                                <span className="text-emerald">{t.copiedPath}</span>
                              </>
                            ) : (
                              <>
                                <Copy className="w-3.5 h-3.5 text-aurora-cyan" />
                                <span>{t.copyPath}</span>
                              </>
                            )}
                          </button>
                          <button
                            type="button"
                            onClick={() =>
                              result.extensionDir &&
                              void installerClient.openFolder(result.extensionDir)
                            }
                            className="px-3 py-1.5 rounded-lg bg-violet/15 hover:bg-violet/25 border border-violet/35 text-violet text-[11px] font-semibold flex items-center gap-1.5 transition-colors cursor-pointer"
                          >
                            <FolderOpen className="w-3.5 h-3.5" />
                            <span>{t.openExtFolder}</span>
                          </button>
                        </div>
                      </div>
                    )}
                    {result?.extensionWarning && (
                      <div className="p-3 rounded-xl bg-amber/12 border border-amber/35 text-[11px] text-amber flex items-start gap-2">
                        <AlertTriangle className="w-4 h-4 shrink-0 mt-0.5" />
                        <span>{result.extensionWarning}</span>
                      </div>
                    )}
                    {errorMsg && (
                      <div className="p-3 rounded-xl bg-crimson/14 border border-crimson/40 text-xs text-crimson flex items-start gap-2">
                        <AlertTriangle className="w-4 h-4 shrink-0 mt-0.5" />
                        <span className="leading-relaxed">{errorMsg}</span>
                      </div>
                    )}
                  </div>

                  {/* Footer Finish CTAs */}
                  <div className="pt-3 border-t border-hairline flex items-center justify-between">
                    <button
                      type="button"
                      onClick={() => void installerClient.closeWindow()}
                      className="px-4 py-2 rounded-xl glass-card glass-card-hover text-xs font-medium text-fg-secondary hover:text-fg cursor-pointer"
                    >
                      {t.closeBtn}
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        void installerClient.launchApp().catch((err) => {
                          setErrorMsg(
                            err instanceof Error ? err.message : String(err)
                          );
                        });
                      }}
                      className="px-5 py-2 rounded-xl aurora-cta text-xs font-semibold flex items-center gap-2 cursor-pointer"
                    >
                      <Rocket className="w-3.5 h-3.5" />
                      <span>{t.launchNowBtn}</span>
                    </button>
                  </div>
                </motion.div>
              )}
            </AnimatePresence>
          </main>
        </div>
      </div>
    </MotionConfig>
  );
}
