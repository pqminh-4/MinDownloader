import type {
  BridgePingResponse,
  BridgeStatusResponse,
  ExtensionInterceptPayload,
} from "./types";

function bridgeBaseUrl(port: number): string {
  return `http://127.0.0.1:${port}/api/v1`;
}

async function fetchWithTimeout(
  url: string,
  init: RequestInit,
  timeoutMs: number
): Promise<Response> {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), timeoutMs);
  try {
    return await fetch(url, {
      ...init,
      cache: "no-store",
      signal: controller.signal,
    });
  } finally {
    clearTimeout(timer);
  }
}

export async function pingBridge(
  port: number,
  token: string,
  timeoutMs = 320
): Promise<BridgePingResponse | null> {
  try {
    const res = await fetchWithTimeout(
      `${bridgeBaseUrl(port)}/ping`,
      {
        method: "GET",
        headers: {
          "X-Min-Token": token,
        },
      },
      timeoutMs
    );
    if (res.status === 401 || res.status === 403) {
      return { ok: false, authFailed: true, status: res.status };
    }
    if (!res.ok) return null;
    const data = (await res.json()) as BridgePingResponse;
    if (!data || data.ok !== true) return null;
    return data;
  } catch {
    return null;
  }
}

export async function fetchBridgeStatus(
  port: number,
  token: string,
  timeoutMs = 1200
): Promise<BridgeStatusResponse | null> {
  try {
    const res = await fetchWithTimeout(
      `${bridgeBaseUrl(port)}/status`,
      {
        method: "GET",
        headers: {
          "X-Min-Token": token,
        },
      },
      timeoutMs
    );
    if (!res.ok) return null;
    const data = (await res.json()) as BridgeStatusResponse;
    if (!data || data.ok === false) return null;
    return data;
  } catch {
    return null;
  }
}

export async function sendInterceptToBridge(
  port: number,
  token: string,
  payload: ExtensionInterceptPayload,
  timeoutMs = 2000
): Promise<{ ok: boolean; status?: number; authFailed?: boolean; error?: string }> {
  try {
    const res = await fetchWithTimeout(
      `${bridgeBaseUrl(port)}/intercept`,
      {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          "X-Min-Token": token,
        },
        body: JSON.stringify(payload),
      },
      timeoutMs
    );
    if (res.status === 401 || res.status === 403) {
      return {
        ok: false,
        status: res.status,
        authFailed: true,
        error: `HTTP ${res.status}`,
      };
    }
    if (!res.ok) {
      return { ok: false, status: res.status, error: `HTTP ${res.status}` };
    }
    return { ok: true, status: res.status };
  } catch (err) {
    return {
      ok: false,
      error: err instanceof Error ? err.message : "Bridge unreachable",
    };
  }
}

export async function sendBatchToBridge(
  port: number,
  token: string,
  items: ExtensionInterceptPayload[],
  timeoutMs = 15000
): Promise<{
  ok: boolean;
  status?: number;
  authFailed?: boolean;
  addedCount?: number;
  skippedCount?: number;
  error?: string;
}> {
  try {
    const res = await fetchWithTimeout(
      `${bridgeBaseUrl(port)}/batch`,
      {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          "X-Min-Token": token,
        },
        body: JSON.stringify({ items }),
      },
      timeoutMs
    );
    if (res.status === 401 || res.status === 403) {
      return {
        ok: false,
        status: res.status,
        authFailed: true,
        error: `HTTP ${res.status}`,
      };
    }
    if (!res.ok) {
      return { ok: false, status: res.status, error: `HTTP ${res.status}` };
    }
    let addedCount = items.length;
    let skippedCount = 0;
    try {
      const data = (await res.json()) as {
        addedCount?: number;
        skippedCount?: number;
      };
      if (typeof data?.addedCount === "number") addedCount = data.addedCount;
      if (typeof data?.skippedCount === "number") skippedCount = data.skippedCount;
    } catch {
      // Non-JSON 200 fallback
    }
    return { ok: true, status: res.status, addedCount, skippedCount };
  } catch (err) {
    return {
      ok: false,
      error: err instanceof Error ? err.message : "Bridge unreachable",
    };
  }
}

export async function sendControlToBridge(
  port: number,
  token: string,
  action:
    | "pause_all"
    | "resume_all"
    | "pause"
    | "resume"
    | "cancel"
    | "open_folder"
    | "show_window",
  taskId?: string,
  timeoutMs = 1500
): Promise<{ ok: boolean; status?: number; authFailed?: boolean; error?: string }> {
  try {
    const body = taskId ? { action, taskId } : { action };
    const res = await fetchWithTimeout(
      `${bridgeBaseUrl(port)}/control`,
      {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          "X-Min-Token": token,
        },
        body: JSON.stringify(body),
      },
      timeoutMs
    );
    if (res.status === 401 || res.status === 403) {
      return {
        ok: false,
        status: res.status,
        authFailed: true,
        error: `HTTP ${res.status}`,
      };
    }
    if (!res.ok) {
      return { ok: false, status: res.status, error: `HTTP ${res.status}` };
    }
    return { ok: true, status: res.status };
  } catch (err) {
    return {
      ok: false,
      error: err instanceof Error ? err.message : "Bridge unreachable",
    };
  }
}

/**
 * Collects Cookie header strictly scoped to `targetUrl`'s exact origin/domain
 * (never falls back to another origin's cookies, prevents cross-origin leaks).
 * Omits `Secure` cookies when targeting plaintext `http://` URLs.
 */
export async function collectCookieHeader(
  targetUrl: string,
  storeId?: string
): Promise<string | null> {
  if (!chrome.cookies?.getAll) return null;
  if (!targetUrl.startsWith("http://") && !targetUrl.startsWith("https://")) {
    return null;
  }

  let isHttps = false;
  try {
    const parsed = new URL(targetUrl);
    isHttps = parsed.protocol === "https:";
  } catch {
    return null;
  }

  let cookies: chrome.cookies.Cookie[] = [];
  try {
    const query: chrome.cookies.GetAllDetails = storeId
      ? { url: targetUrl, storeId }
      : { url: targetUrl };
    cookies = await chrome.cookies.getAll(query);
  } catch {
    return null;
  }

  if (cookies.length === 0) return null;

  const seen = new Set<string>();
  const pairs: string[] = [];
  for (const cookie of cookies) {
    if (!cookie.name || seen.has(cookie.name)) continue;
    if (cookie.secure && !isHttps) continue;
    seen.add(cookie.name);
    pairs.push(`${cookie.name}=${cookie.value}`);
  }
  return pairs.length > 0 ? pairs.join("; ") : null;
}
