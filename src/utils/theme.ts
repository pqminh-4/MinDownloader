export type ThemeSetting = "dark" | "light" | "system";
export type ResolvedTheme = "dark" | "light";

/**
 * Safely reads the current OS / browser prefers-color-scheme preference.
 */
export function getSystemPrefersDark(): boolean {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
    return true;
  }
  return window.matchMedia("(prefers-color-scheme: dark)").matches;
}

/**
 * Resolves the effective visual theme ("dark" | "light") from user setting + OS preference.
 */
export function resolveEffectiveTheme(
  setting: ThemeSetting | string | undefined,
  osPrefersDark: boolean
): ResolvedTheme {
  if (setting === "dark") return "dark";
  if (setting === "light") return "light";
  return osPrefersDark ? "dark" : "light";
}

/**
 * Always flips directly to the opposite visible theme in 1 click, preventing dead clicks
 * when "system" resolves to the same theme the user is already viewing.
 */
export function getNextToggledTheme(
  setting: ThemeSetting | string | undefined,
  osPrefersDark: boolean
): ResolvedTheme {
  const effective = resolveEffectiveTheme(setting, osPrefersDark);
  return effective === "dark" ? "light" : "dark";
}
