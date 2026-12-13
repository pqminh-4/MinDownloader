// Lightweight document_start script so Alt+Click bypass works immediately on fast clicks.
declare global {
  interface Window {
    __MIN_DL_ALT_BYPASS_READY__?: boolean;
  }
}

if (!window.__MIN_DL_ALT_BYPASS_READY__) {
  window.__MIN_DL_ALT_BYPASS_READY__ = true;
  let lastSent = 0;

  const sendBypass = () => {
    const now = Date.now();
    if (now - lastSent < 250) return;
    lastSent = now;
    try {
      if (chrome.runtime?.id) {
        chrome.runtime.sendMessage({ type: "ALT_KEY_BYPASS", timestamp: now }, () => {
          void chrome.runtime.lastError;
        });
      }
    } catch {
      // Ignore context invalidated
    }
  };

  window.addEventListener(
    "mousedown",
    (e: MouseEvent) => {
      if (e.altKey) sendBypass();
    },
    { capture: true, passive: true }
  );

  window.addEventListener(
    "click",
    (e: MouseEvent) => {
      if (e.altKey) sendBypass();
    },
    { capture: true, passive: true }
  );

  window.addEventListener(
    "keydown",
    (e: KeyboardEvent) => {
      if (e.altKey && e.key === "Enter") sendBypass();
    },
    { capture: true, passive: true }
  );
}

export {};
