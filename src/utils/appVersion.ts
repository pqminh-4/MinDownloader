import { getVersion } from "@tauri-apps/api/app";
import { isTauriRuntime } from "../services/tauriClient";

export const FALLBACK_APP_VERSION: string =
  typeof __APP_VERSION__ !== "undefined" ? __APP_VERSION__ : "4.1.0";

let cachedRuntimeVersion: string | null = null;

export async function resolveAppVersion(): Promise<string> {
  if (cachedRuntimeVersion) return cachedRuntimeVersion;
  if (isTauriRuntime()) {
    try {
      const ver = await getVersion();
      if (ver) {
        cachedRuntimeVersion = ver;
        return ver;
      }
    } catch {
      // fallback to package.json version injected at build time
    }
  }
  return FALLBACK_APP_VERSION;
}
