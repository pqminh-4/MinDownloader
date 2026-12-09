import { describe, expect, it } from "vitest";
import {
  getNextToggledTheme,
  resolveEffectiveTheme,
} from "../utils/theme";

describe("Smart OS-Aware Theme Resolution & 1-Click Toggle", () => {
  it("resolves 'system' accurately from OS dark/light preference", () => {
    expect(resolveEffectiveTheme("system", true)).toBe("dark");
    expect(resolveEffectiveTheme("system", false)).toBe("light");
    expect(resolveEffectiveTheme("dark", false)).toBe("dark");
    expect(resolveEffectiveTheme("light", true)).toBe("light");
  });

  it("always flips to the opposite visible theme in 1 click without dead clicks", () => {
    // When on 'system' and OS is Dark -> 1 click immediately goes to Light
    expect(getNextToggledTheme("system", true)).toBe("light");
    // When on 'system' and OS is Light -> 1 click immediately goes to Dark
    expect(getNextToggledTheme("system", false)).toBe("dark");
    // Explicit dark -> light, explicit light -> dark regardless of OS state
    expect(getNextToggledTheme("dark", true)).toBe("light");
    expect(getNextToggledTheme("dark", false)).toBe("light");
    expect(getNextToggledTheme("light", true)).toBe("dark");
    expect(getNextToggledTheme("light", false)).toBe("dark");
  });
});
