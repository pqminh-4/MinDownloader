import { useEffect, useMemo } from "react";
import { MotionConfig } from "motion/react";
import { isTauriRuntime, tauriClient } from "./services/tauriClient";
import { useStudioStore } from "./stores/useStudioStore";
import { MainStudioWindow } from "./windows/MainStudioWindow";
import { MiniDropzoneWindow } from "./windows/MiniDropzoneWindow";
import { PopupTransferWindow } from "./windows/PopupTransferWindow";

export default function App() {
  const bootstrap = useStudioStore((s) => s.bootstrap);
  const applyTelemetryFrame = useStudioStore((s) => s.applyTelemetryFrame);
  const openAddModal = useStudioStore((s) => s.openAddModal);
  const openMediaModal = useStudioStore((s) => s.openMediaModal);
  const setClipboardUrlBanner = useStudioStore((s) => s.setClipboardUrlBanner);
  const setPowerCountdown = useStudioStore((s) => s.setPowerCountdown);
  const pushToast = useStudioStore((s) => s.pushToast);
  const theme = useStudioStore((s) => s.settings.theme);
  const language = useStudioStore((s) => s.settings.language);

  const route = useMemo(() => {
    const params = new URLSearchParams(window.location.search);
    return {
      windowKind: params.get("window") ?? "main",
      taskId: params.get("taskId"),
    };
  }, []);

  // Mark runtime environment & window type for native Mica/Acrylic translucency
  useEffect(() => {
    const root = document.documentElement;
    root.classList.toggle("tauri-native", isTauriRuntime());
    root.classList.toggle("mini-widget-window", route.windowKind === "mini-widget");
  }, [route.windowKind]);

  // Sync Dark / Light / System theme & HTML lang attribute
  useEffect(() => {
    const root = document.documentElement;
    root.lang = language || "vi";

    const applyMode = () => {
      const prefersDark = window.matchMedia("(prefers-color-scheme: dark)").matches;
      const isDark = theme === "dark" || (theme === "system" && prefersDark);
      root.classList.toggle("dark", isDark);
    };

    applyMode();
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    media.addEventListener("change", applyMode);
    return () => media.removeEventListener("change", applyMode);
  }, [theme, language]);

  // Bootstrap store and attach real-time Tauri / Mock event subscriptions
  useEffect(() => {
    void bootstrap();

    let unlistenTelemetry: (() => void) | undefined;
    let unlistenIntercept: (() => void) | undefined;
    let unlistenClipboard: (() => void) | undefined;
    let unlistenPower: (() => void) | undefined;
    let unlistenCompleted: (() => void) | undefined;

    void tauriClient
      .subscribeTelemetry((frame) => {
        applyTelemetryFrame(frame);
      })
      .then((fn) => {
        unlistenTelemetry = fn;
      });

    if (route.windowKind === "main") {
      void tauriClient
        .subscribeInterceptDownload((payload) => {
          if (payload.isMediaStream) {
            openMediaModal(payload.url);
          } else {
            openAddModal({ url: payload.url, interceptPayload: payload });
          }
        })
        .then((fn) => {
          unlistenIntercept = fn;
        });

      void tauriClient
        .subscribeClipboardUrl((url) => {
          setClipboardUrlBanner(url);
        })
        .then((fn) => {
          unlistenClipboard = fn;
        });

      void tauriClient
        .subscribePowerCountdown((state) => {
          setPowerCountdown(state.active ? state : null);
        })
        .then((fn) => {
          unlistenPower = fn;
        });

      void tauriClient
        .subscribeTaskCompleted((info) => {
          if (info.fileName) {
            pushToast("success", `✓ ${info.fileName}`);
          }
        })
        .then((fn) => {
          unlistenCompleted = fn;
        });
    }

    return () => {
      unlistenTelemetry?.();
      unlistenIntercept?.();
      unlistenClipboard?.();
      unlistenPower?.();
      unlistenCompleted?.();
    };
  }, [
    bootstrap,
    applyTelemetryFrame,
    openAddModal,
    openMediaModal,
    setClipboardUrlBanner,
    setPowerCountdown,
    pushToast,
    route.windowKind,
  ]);

  return (
    <MotionConfig reducedMotion="user">
      {route.windowKind === "transfer-popup" ? (
        <PopupTransferWindow taskId={route.taskId} />
      ) : route.windowKind === "mini-widget" ? (
        <MiniDropzoneWindow />
      ) : (
        <MainStudioWindow />
      )}
    </MotionConfig>
  );
}
