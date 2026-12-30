import React, { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Copy, Minus, Square, X } from "lucide-react";
import { useI18n } from "../../hooks/useI18n";
import { isTauriRuntime } from "../../services/tauriClient";

interface WindowControlsProps {
  compact?: boolean;
  hideMaximize?: boolean;
}

export const WindowControls: React.FC<WindowControlsProps> = ({
  compact = false,
  hideMaximize = false,
}) => {
  const { t } = useI18n();
  const [maximized, setMaximized] = useState(false);
  const tauri = isTauriRuntime();

  useEffect(() => {
    if (!tauri || hideMaximize) return;
    const win = getCurrentWindow();
    let cancelled = false;
    let unlisten: (() => void) | undefined;

    void win
      .isMaximized()
      .then((val) => {
        if (!cancelled) setMaximized(val);
      })
      .catch(() => {});
    void win
      .onResized(() => {
        void win
          .isMaximized()
          .then((val) => {
            if (!cancelled) setMaximized(val);
          })
          .catch(() => {});
      })
      .then((fn) => {
        if (cancelled) {
          fn();
        } else {
          unlisten = fn;
        }
      })
      .catch(() => {});

    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [tauri, hideMaximize]);

  if (!tauri) return null;

  const win = getCurrentWindow();
  const btnSize = compact ? "w-7 h-7" : "w-8 h-7";

  return (
    <div className="flex items-center gap-0.5 pl-1.5 ml-0.5 border-l border-hairline shrink-0">
      <button
        type="button"
        onClick={() => void win.minimize()}
        title={t.windowControls.minimize}
        aria-label={t.windowControls.minimize}
        className={`${btnSize} rounded-md flex items-center justify-center text-fg-muted hover:text-fg hover:bg-subtle/80 transition-colors cursor-pointer`}
      >
        <Minus className="w-3.5 h-3.5" />
      </button>

      {!hideMaximize && (
        <button
          type="button"
          onClick={() => void win.toggleMaximize()}
          title={maximized ? t.windowControls.restore : t.windowControls.maximize}
          aria-label={maximized ? t.windowControls.restore : t.windowControls.maximize}
          className={`${btnSize} rounded-md flex items-center justify-center text-fg-muted hover:text-fg hover:bg-subtle/80 transition-colors cursor-pointer`}
        >
          {maximized ? (
            <Copy className="w-3 h-3" />
          ) : (
            <Square className="w-3 h-3" />
          )}
        </button>
      )}

      <button
        type="button"
        onClick={() =>
          void win.close().catch(() => win.destroy().catch(() => {}))
        }
        title={t.windowControls.close}
        aria-label={t.windowControls.close}
        className={`${btnSize} rounded-md flex items-center justify-center text-fg-muted hover:text-white hover:bg-[var(--btn-crimson-bg)] transition-colors cursor-pointer`}
      >
        <X className="w-3.5 h-3.5" />
      </button>
    </div>
  );
};
