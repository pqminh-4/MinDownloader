import { useEffect, useMemo } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { MotionConfig } from "motion/react";
import { isTauriRuntime, tauriClient } from "./services/tauriClient";
import { useStudioStore } from "./stores/useStudioStore";
import {
  getSystemPrefersDark,
  resolveEffectiveTheme,
} from "./utils/theme";
import { CaptureDialogWindow } from "./windows/CaptureDialogWindow";
import { MainStudioWindow } from "./windows/MainStudioWindow";
import { MiniDropzoneWindow } from "./windows/MiniDropzoneWindow";
import { PopupTransferWindow } from "./windows/PopupTransferWindow";

export default function App() {
  const bootstrap = useStudioStore((s) => s.bootstrap);
  const applyTelemetryFrame = useStudioStore((s) => s.applyTelemetryFrame);
  const applySettingsUpdate = useStudioStore((s) => s.applySettingsUpdate);
  const openAddModal = useStudioStore((s) => s.openAddModal);
  const openMediaModal = useStudioStore((s) => s.openMediaModal);
  const setClipboardUrlBanner = useStudioStore((s) => s.setClipboardUrlBanner);
  const setExtensionPairRequest = useStudioStore((s) => s.setExtensionPairRequest);
  const setPowerCountdown = useStudioStore((s) => s.setPowerCountdown);
  const powerCountdownActive = useStudioStore((s) => Boolean(s.powerCountdown?.active));
  const tickPowerCountdown = useStudioStore((s) => s.tickPowerCountdown);
  const pushToast = useStudioStore((s) => s.pushToast);
  const refreshTasksAndQueues = useStudioStore((s) => s.refreshTasksAndQueues);
  const selectTask = useStudioStore((s) => s.selectTask);
  const setInspectorOpen = useStudioStore((s) => s.setInspectorOpen);
  const applyUpdateAvailable = useStudioStore((s) => s.applyUpdateAvailable);
  const applyUpdateProgress = useStudioStore((s) => s.applyUpdateProgress);
  const checkForUpdates = useStudioStore((s) => s.checkForUpdates);
  const theme = useStudioStore((s) => s.settings.theme);
  const setResolvedTheme = useStudioStore((s) => s.setResolvedTheme);
  const language = useStudioStore((s) => s.settings.language);

  const route = useMemo(() => {
    const params = new URLSearchParams(window.location.search);
    return {
      windowKind: params.get("window") ?? "main",
      taskId: params.get("taskId"),
      captureId: params.get("captureId"),
      mockUpdate: params.get("mockUpdate") === "1",
    };
  }, []);

  // Mark runtime environment & window type for native Mica/Acrylic translucency
  useEffect(() => {
    const root = document.documentElement;
    root.classList.toggle("tauri-native", isTauriRuntime());
    root.classList.toggle("mini-widget-window", route.windowKind === "mini-widget");
  }, [route.windowKind]);

  // Sync Dark / Light / System theme (listening to both CSS media query AND native Tauri OS theme)
  useEffect(() => {
    let cancelled = false;
    let unlistenNativeTheme: (() => void) | undefined;

    const root = document.documentElement;
    root.lang = language || "vi";

    const commitResolved = (osPrefersDark: boolean) => {
      if (cancelled) return;
      const resolved = resolveEffectiveTheme(theme, osPrefersDark);
      root.classList.toggle("dark", resolved === "dark");
      setResolvedTheme(resolved);
    };

    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const onMediaChange = (ev?: MediaQueryListEvent) => {
      commitResolved(ev ? ev.matches : media.matches);
    };

    commitResolved(getSystemPrefersDark());
    media.addEventListener("change", onMediaChange);

    if (isTauriRuntime() && theme === "system") {
      const win = getCurrentWindow();
      void win
        .theme()
        .then((nativeTheme) => {
          if (nativeTheme) {
            commitResolved(nativeTheme === "dark");
          }
        })
        .catch(() => {});

      void win
        .onThemeChanged(({ payload }) => {
          commitResolved(payload === "dark");
        })
        .then((fn) => {
          if (cancelled) fn();
          else unlistenNativeTheme = fn;
        })
        .catch(() => {});
    }

    return () => {
      cancelled = true;
      media.removeEventListener("change", onMediaChange);
      unlistenNativeTheme?.();
    };
  }, [theme, language, setResolvedTheme]);

  // Preview-mode 1s safety power countdown ticker (Rust drives this in Tauri runtime)
  useEffect(() => {
    if (isTauriRuntime() || !powerCountdownActive) return;
    const id = window.setInterval(() => {
      tickPowerCountdown();
    }, 1000);
    return () => window.clearInterval(id);
  }, [powerCountdownActive, tickPowerCountdown]);

  // Bootstrap store and attach leak-free async Tauri / Mock event subscriptions
  useEffect(() => {
    let cancelled = false;
    const unlisteners: (() => void)[] = [];

    const register = (promise: Promise<() => void>) => {
      void promise
        .then((fn) => {
          if (cancelled) {
            fn();
          } else {
            unlisteners.push(fn);
          }
        })
        .catch(() => {});
    };

    void bootstrap();

    register(
      tauriClient.subscribeTelemetry((frame) => {
        applyTelemetryFrame(
          frame,
          route.windowKind === "transfer-popup" && route.taskId
            ? { trackedTaskId: route.taskId }
            : undefined
        );
      })
    );

    // Sync theme, language, and settings across ALL windows (main, mini-widget, transfer-*)
    register(
      tauriClient.subscribeSettingsChanged((nextSettings) => {
        applySettingsUpdate(nextSettings);
      })
    );

    if (route.windowKind === "main") {
      register(
        tauriClient.subscribeInterceptDownload((payload) => {
          if (payload.isMediaStream) {
            openMediaModal({ url: payload.url, interceptPayload: payload });
          } else {
            openAddModal({ url: payload.url, interceptPayload: payload });
          }
        })
      );

      register(
        tauriClient.subscribeClipboardUrl((url) => {
          setClipboardUrlBanner(url);
        })
      );

      register(
        tauriClient.subscribeExtensionPairRequest((req) => {
          setExtensionPairRequest(req);
        })
      );

      register(
        tauriClient.subscribePowerCountdown((state) => {
          setPowerCountdown(state.active ? state : null);
        })
      );

      register(
        tauriClient.subscribeTaskCompleted((info) => {
          if (info.fileName) {
            pushToast("success", `✓ ${info.fileName}`);
          }
        })
      );

      register(
        tauriClient.subscribeQueueCompleted((info) => {
          pushToast(
            "success",
            `✓ ${info.queueName} (${info.completedCount})`
          );
          void refreshTasksAndQueues();
        })
      );

      register(
        tauriClient.subscribeUpdateAvailable((info) => {
          applyUpdateAvailable(info);
        })
      );

      register(
        tauriClient.subscribeUpdateProgress((ev) => {
          applyUpdateProgress(ev);
        })
      );

      register(
        tauriClient.subscribeCheckUpdateRequested(() => {
          void checkForUpdates(true, true).then((info) => {
            if (info && !info.available) {
              const lang = useStudioStore.getState().settings.language;
              pushToast(
                "success",
                lang === "en"
                  ? "Min Downloader is up to date!"
                  : "Bạn đang dùng phiên bản mới nhất!"
              );
            }
          });
        })
      );

      register(
        tauriClient.subscribeFocusTask((taskId) => {
          selectTask(taskId);
          setInspectorOpen(true);
        })
      );

      if (!isTauriRuntime() && route.mockUpdate) {
        void checkForUpdates(true, false);
      }
    }

    return () => {
      cancelled = true;
      for (const fn of unlisteners) {
        try {
          fn();
        } catch {
          // ignore
        }
      }
    };
  }, [
    bootstrap,
    applyTelemetryFrame,
    applySettingsUpdate,
    applyUpdateAvailable,
    applyUpdateProgress,
    checkForUpdates,
    openAddModal,
    openMediaModal,
    setClipboardUrlBanner,
    setPowerCountdown,
    pushToast,
    refreshTasksAndQueues,
    selectTask,
    setInspectorOpen,
    route.windowKind,
    route.mockUpdate,
  ]);

  return (
    <MotionConfig reducedMotion="user">
      {route.windowKind === "capture-dialog" ? (
        <CaptureDialogWindow captureId={route.captureId} />
      ) : route.windowKind === "transfer-popup" ? (
        <PopupTransferWindow taskId={route.taskId} />
      ) : route.windowKind === "mini-widget" ? (
        <MiniDropzoneWindow />
      ) : (
        <MainStudioWindow />
      )}
    </MotionConfig>
  );
}
