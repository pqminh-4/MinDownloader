import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

export interface SetupDefaults {
  version: string;
  currentUserDir: string;
  allUsersDir: string;
  existingInstallDir: string | null;
  existingInstallMode: "currentUser" | "allUsers" | null;
  existingLaunchAtStartup: boolean;
  existingUninstallerPath: string | null;
  estimatedSizeMb: number;
}

export interface InstallOptions {
  installMode: "currentUser" | "allUsers";
  installDir: string;
  createDesktopShortcut: boolean;
  launchAtStartup: boolean;
  extractExtension: boolean;
}

export interface InstallProgressEvent {
  percent: number;
  stage: string;
}

export interface InstallResult {
  installDir: string;
  exePath: string;
  extensionDir: string | null;
  extensionWarning?: string | null;
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

const mockListeners = new Set<(ev: InstallProgressEvent) => void>();

export const installerClient = {
  async getDefaults(): Promise<SetupDefaults> {
    if (isTauriRuntime()) {
      return invoke<SetupDefaults>("get_setup_defaults");
    }
    return {
      version: "1.1.0",
      currentUserDir: "C:\\Users\\User\\AppData\\Local\\Min Downloader",
      allUsersDir: "C:\\Program Files\\Min Downloader",
      existingInstallDir: null,
      existingInstallMode: null,
      existingLaunchAtStartup: false,
      existingUninstallerPath: null,
      estimatedSizeMb: 32,
    };
  },

  async setTheme(dark: boolean): Promise<void> {
    if (isTauriRuntime()) {
      await invoke("set_setup_theme", { dark });
    }
  },

  async pickFolder(initialDir: string): Promise<string | null> {
    if (isTauriRuntime()) {
      return invoke<string | null>("pick_install_folder", { initialDir });
    }
    return initialDir;
  },

  async subscribeProgress(
    cb: (ev: InstallProgressEvent) => void
  ): Promise<() => void> {
    if (isTauriRuntime()) {
      return listen<InstallProgressEvent>("setup://progress", (event) => {
        if (event.payload) cb(event.payload);
      });
    }
    mockListeners.add(cb);
    return () => {
      mockListeners.delete(cb);
    };
  },

  async runInstallation(opts: InstallOptions): Promise<InstallResult> {
    if (isTauriRuntime()) {
      return invoke<InstallResult>("run_installation", { opts });
    }
    // Realistic browser preview simulation for visual QA
    const stages: [number, string, number][] = [
      [14, "closing_existing", 260],
      [34, "unpacking_payload", 380],
      [62, "installing_core", 520],
      [84, "extracting_extension", 360],
      [96, "finalizing", 280],
      [100, "completed", 180],
    ];
    for (const [percent, stage, delay] of stages) {
      mockListeners.forEach((cb) => cb({ percent, stage }));
      await new Promise((r) => setTimeout(r, delay));
    }
    return {
      installDir: opts.installDir,
      exePath: `${opts.installDir}\\min-downloader.exe`,
      extensionDir: opts.extractExtension
        ? `${opts.installDir}\\browser-extension`
        : null,
    };
  },

  async runUninstall(): Promise<void> {
    if (isTauriRuntime()) {
      await invoke("run_uninstall");
    }
  },

  async launchApp(): Promise<void> {
    if (isTauriRuntime()) {
      await invoke("launch_installed_app");
    }
  },

  async openFolder(path: string): Promise<void> {
    if (isTauriRuntime()) {
      await invoke("open_folder_in_explorer", { path });
    }
  },

  async minimizeWindow(): Promise<void> {
    if (isTauriRuntime()) {
      await getCurrentWindow().minimize();
    }
  },

  async closeWindow(): Promise<void> {
    if (isTauriRuntime()) {
      await getCurrentWindow().close();
    }
  },
};
