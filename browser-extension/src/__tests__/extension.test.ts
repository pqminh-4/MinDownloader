import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  buildStreamingPageCandidate,
  extractBaseFileName,
  extractFileNameFromUrl,
  getFileExtension,
  getSettings,
  incrementInterceptedCount,
  isDomainMuted,
  isDownloadableExtension,
  isStreamingVideoPageUrl,
  normalizeHostname,
  updateSettings,
} from "../shared/storage";
import {
  claimOneClickPairing,
  collectCookieHeader,
  generatePairingNonce,
  NATIVE_HOST_NAME,
  pingBridge,
  requestNativePairing,
  requestOneClickPairing,
  sendBatchToBridge,
  sendControlToBridge,
  sendInterceptToBridge,
} from "../shared/bridge";
import { formatBytes, formatSpeed, t } from "../shared/i18n";

function installChromeMock() {
  const localStore: Record<string, unknown> = {};
  const sessionStore: Record<string, unknown> = {};
  const chromeMock = {
    runtime: {
      lastError: undefined as { message: string } | undefined,
      sendNativeMessage: vi.fn(
        (
          _host: string,
          _msg: unknown,
          cb: (response: unknown) => void
        ) => {
          cb(undefined);
        }
      ),
    },
    storage: {
      local: {
        get: vi.fn(async (key: string) => ({ [key]: localStore[key] })),
        set: vi.fn(async (obj: Record<string, unknown>) => {
          Object.assign(localStore, obj);
        }),
      },
      session: {
        get: vi.fn(async (key: string) => ({ [key]: sessionStore[key] })),
        set: vi.fn(async (obj: Record<string, unknown>) => {
          Object.assign(sessionStore, obj);
        }),
      },
      onChanged: {
        addListener: vi.fn(),
        removeListener: vi.fn(),
      },
    },
    cookies: {
      getAll: vi.fn(
        async (): Promise<Array<{ name: string; value: string; secure: boolean }>> => []
      ),
    },
  };
  (globalThis as unknown as { chrome: unknown }).chrome = chromeMock;
  return { localStore, sessionStore, chromeMock };
}

describe("browser-extension shared storage & rules", () => {
  beforeEach(() => {
    installChromeMock();
  });

  it("normalizes hostnames and evaluates muted domains including subdomains", () => {
    expect(normalizeHostname("https://www.Example.COM/path?a=1")).toBe("example.com");
    expect(normalizeHostname("chrome://extensions")).toBe("");
    expect(isDomainMuted("https://cdn.sub.example.com/file.zip", ["example.com"])).toBe(true);
    expect(isDomainMuted("https://notexample.com/file.zip", ["example.com"])).toBe(false);
  });

  it("extracts filenames, extensions, and enforces custom allow/deny precedence", () => {
    expect(extractFileNameFromUrl("https://cdn.test/dl/My%20Archive.tar.gz?sig=1")).toBe(
      "My Archive.tar.gz"
    );
    expect(extractBaseFileName("C:\\Users\\Min\\Downloads\\setup.exe")).toBe("setup.exe");
    expect(getFileExtension("https://cdn.test/path/file.ISO?token=xyz")).toBe("iso");

    expect(isDownloadableExtension("zip")).toBe(true);
    expect(isDownloadableExtension("zip", [], ["zip"])).toBe(false);
    expect(isDownloadableExtension("custombin", ["custombin"], [])).toBe(true);
    expect(isDownloadableExtension("html")).toBe(false);
  });

  it("identifies streaming video pages and builds yt-dlp candidates", () => {
    expect(isStreamingVideoPageUrl("https://www.youtube.com/watch?v=dQw4w9WgXcQ")).toBe(true);
    expect(isStreamingVideoPageUrl("https://www.youtube.com/")).toBe(false);
    expect(isStreamingVideoPageUrl("https://youtu.be/dQw4w9WgXcQ")).toBe(true);
    expect(isStreamingVideoPageUrl("https://www.bilibili.com/video/BV12345")).toBe(true);
    expect(isStreamingVideoPageUrl("https://example.com/article")).toBe(false);

    const cand = buildStreamingPageCandidate(
      7,
      "https://www.youtube.com/watch?v=abc123",
      "Rust Tauri Tutorial - YouTube"
    );
    expect(cand?.isMediaStream).toBe(true);
    expect(cand?.fileName).toBe("Rust Tauri Tutorial.mp4");
  });

  it("serializes concurrent interceptedCount increments without losing counts", async () => {
    await updateSettings({ interceptedCount: 10 });
    await Promise.all([
      incrementInterceptedCount(1),
      incrementInterceptedCount(3),
      incrementInterceptedCount(2),
    ]);
    const finalSettings = await getSettings();
    expect(finalSettings.interceptedCount).toBe(16);
  });

  it("preserves syncMinSizeFromDesktop default true and allows explicit toggling", async () => {
    const initial = await getSettings();
    expect(initial.syncMinSizeFromDesktop).toBe(true);

    await updateSettings({ token: "my-token-123" });
    expect((await getSettings()).syncMinSizeFromDesktop).toBe(true);

    await updateSettings({ syncMinSizeFromDesktop: false });
    expect((await getSettings()).syncMinSizeFromDesktop).toBe(false);

    await updateSettings({ syncMinSizeFromDesktop: true });
    expect((await getSettings()).syncMinSizeFromDesktop).toBe(true);
  });
});

describe("browser-extension RPC bridge & auto-pairing client", () => {
  beforeEach(() => {
    installChromeMock();
    vi.restoreAllMocks();
  });

  it("handles 401 auth failure and successful ping with minSize sync", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValueOnce({ status: 401, ok: false })
    );
    const unauth = await pingBridge(46890, "bad-token");
    expect(unauth).toEqual({ ok: false, authFailed: true, status: 401 });

    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValueOnce({
        status: 200,
        ok: true,
        json: async () => ({
          ok: true,
          version: "1.1.3",
          autoCaptureMinSizeBytes: 5_242_880,
          enabled: true,
        }),
      })
    );
    const ok = await pingBridge(46890, "good-token");
    expect(ok?.ok).toBe(true);
    expect(ok?.autoCaptureMinSizeBytes).toBe(5_242_880);
  });

  it("parses addedCount and skippedCount from /api/v1/batch", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValueOnce({
        status: 200,
        ok: true,
        json: async () => ({ ok: true, addedCount: 2, skippedCount: 1 }),
      })
    );
    const res = await sendBatchToBridge(46890, "tok", [
      { url: "https://cdn.example.com/a.zip" },
      { url: "https://cdn.example.com/b.zip" },
      { url: "https://cdn.example.com/bad" },
    ]);
    expect(res.ok).toBe(true);
    expect(res.addedCount).toBe(2);
    expect(res.skippedCount).toBe(1);
  });

  it("supports show_window and task control actions on /api/v1/control", async () => {
    const fetchSpy = vi.fn().mockResolvedValue({ status: 200, ok: true });
    vi.stubGlobal("fetch", fetchSpy);

    const r1 = await sendControlToBridge(46890, "tok", "show_window");
    expect(r1.ok).toBe(true);
    const r2 = await sendInterceptToBridge(46890, "tok", {
      url: "https://cdn.example.com/file.iso",
      isMediaStream: false,
    });
    expect(r2.ok).toBe(true);
  });

  it("retrieves rpc_port and token via Native Messaging Host and falls back cleanly", async () => {
    const { chromeMock } = installChromeMock();
    chromeMock.runtime.sendNativeMessage.mockImplementationOnce(
      (host: string, msg: unknown, cb: (res: unknown) => void) => {
        expect(host).toBe(NATIVE_HOST_NAME);
        expect(msg).toEqual({ action: "get_pairing" });
        cb({
          ok: true,
          port: 46890,
          token: "native-secret-token-xyz",
          autoCaptureMinSizeBytes: 2_097_152,
        });
      }
    );
    const nativeRes = await requestNativePairing();
    expect(nativeRes?.ok).toBe(true);
    expect(nativeRes?.port).toBe(46890);
    expect(nativeRes?.token).toBe("native-secret-token-xyz");

    // Missing host / lastError -> null cleanly
    chromeMock.runtime.sendNativeMessage.mockImplementationOnce(
      (_host: string, _msg: unknown, cb: (res: unknown) => void) => {
        chromeMock.runtime.lastError = { message: "Specified native messaging host not found." };
        cb(undefined);
        chromeMock.runtime.lastError = undefined;
      }
    );
    expect(await requestNativePairing()).toBeNull();
  });

  it("completes 1-click pairing request and claim flow", async () => {
    const nonce = generatePairingNonce();
    expect(nonce.length).toBe(32);

    vi.stubGlobal(
      "fetch",
      vi
        .fn()
        .mockResolvedValueOnce({
          status: 200,
          ok: true,
          json: async () => ({
            ok: true,
            requestId: "req-1",
            expiresAtMs: Date.now() + 60_000,
          }),
        })
        .mockResolvedValueOnce({
          status: 200,
          ok: true,
          json: async () => ({
            ok: true,
            status: "approved",
            port: 46890,
            token: "paired-secret-token",
          }),
        })
    );

    const req = await requestOneClickPairing(46890, nonce, "Chrome");
    expect(req?.requestId).toBe("req-1");

    const claim = await claimOneClickPairing(46890, "req-1", nonce);
    expect(claim.ok).toBe(true);
    expect(claim.status).toBe("approved");
    expect(claim.token).toBe("paired-secret-token");
  });

  it("strips Secure cookies when collecting cookies for plaintext http:// URLs", async () => {
    const { chromeMock } = installChromeMock();
    chromeMock.cookies.getAll.mockResolvedValueOnce([
      { name: "sid", value: "secret", secure: true },
      { name: "theme", value: "dark", secure: false },
    ]);
    const header = await collectCookieHeader("http://example.com/file.zip");
    expect(header).toBe("theme=dark");
  });

  it("formats bytes, speed, and localized action strings cleanly", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(1024 * 1024 * 5)).toBe("5.0 MB");
    expect(formatSpeed(0)).toBe("0.0 KB/s");
    expect(t("vi").actionPause).toBe("Tạm dừng");
    expect(t("en").actionOpenFolder).toBe("Open folder");
    expect(t("vi").syncMinSizeLabel.length).toBeGreaterThan(5);
    expect(t("en").pairNowBtn.length).toBeGreaterThan(3);
  });
});
