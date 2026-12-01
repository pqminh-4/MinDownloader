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
): Promise<{ ok: boolean; status?: number; error?: string }> {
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
  timeoutMs = 3500
): Promise<{ ok: boolean; status?: number; error?: string }> {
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

export async function sendControlToBridge(
  port: number,
  token: string,
  action: "pause_all" | "resume_all",
  timeoutMs = 1500
): Promise<{ ok: boolean; error?: string }> {
  try {
    const res = await fetchWithTimeout(
      `${bridgeBaseUrl(port)}/control`,
      {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          "X-Min-Token": token,
        },
        body: JSON.stringify({ action }),
      },
      timeoutMs
    );
    if (!res.ok) {
      return { ok: false, error: `HTTP ${res.status}` };
    }
    return { ok: true };
  } catch (err) {
    return {
      ok: false,
      error: err instanceof Error ? err.message : "Bridge unreachable",
    };
  }
}

export async function collectCookieHeader(
  primaryUrl: string,
  fallbackUrl?: string | null
): Promise<string | null> {
  if (!chrome.cookies?.getAll) return null;

  const tryRead = async (candidate: string): Promise<chrome.cookies.Cookie[]> => {
    try {
      if (!candidate.startsWith("http://") && !candidate.startsWith("https://")) {
        return [];
      }
      return await chrome.cookies.getAll({ url: candidate });
    } catch {
      return [];
    }
  };

  let cookies = await tryRead(primaryUrl);
  if (cookies.length === 0 && fallbackUrl && fallbackUrl !== primaryUrl) {
    cookies = await tryRead(fallbackUrl);
  }
  if (cookies.length === 0) return null;

  const seen = new Set<string>();
  const pairs: string[] = [];
  for (const cookie of cookies) {
    if (!cookie.name || seen.has(cookie.name)) continue;
    seen.add(cookie.name);
    pairs.push(`${cookie.name}=${cookie.value}`);
  }
  return pairs.length > 0 ? pairs.join("; ") : null;
}
