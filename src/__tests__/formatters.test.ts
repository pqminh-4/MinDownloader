import { describe, expect, it } from "vitest";
import {
  computeProgressPercent,
  expandWildcardPatternClient,
  extractDomain,
  formatBytes,
  formatEta,
  formatSpeed,
  inferCategoryFromFileName,
  parseMbpsToBps,
} from "../utils/formatters";

describe("Min Downloader Precision Formatters & Wildcard Helpers", () => {
  it("formats byte sizes with binary IEC precision", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(1024 * 1024)).toBe("1.00 MB");
    expect(formatBytes(5.5 * 1024 * 1024 * 1024)).toBe("5.50 GB");
  });

  it("formats live speeds and ETA cleanly", () => {
    expect(formatSpeed(0)).toBe("0.0 KB/s");
    expect(formatSpeed(92.4 * 1024 * 1024)).toBe("92.4 MB/s");
    expect(formatEta(16)).toBe("00:16s");
    expect(formatEta(125)).toBe("02:05m");
    expect(formatEta(3661)).toBe("01:01:01");
  });

  it("expands numeric zero-padded and alphabetic batch wildcard patterns", () => {
    const padded = expandWildcardPatternClient("https://cdn.example.com/part_[01-04].zip");
    expect(padded).toHaveLength(4);
    expect(padded[0]?.url).toBe("https://cdn.example.com/part_01.zip");
    expect(padded[3]?.url).toBe("https://cdn.example.com/part_04.zip");
    expect(padded[0]?.category).toBe("compressed");

    const alpha = expandWildcardPatternClient("https://cdn.example.com/mirror_[a-c].iso");
    expect(alpha.map((x) => x.suggestedFileName)).toEqual([
      "mirror_a.iso",
      "mirror_b.iso",
      "mirror_c.iso",
    ]);
  });

  it("infers smart categories, domain names, progress, and MB/s limits", () => {
    expect(inferCategoryFromFileName("ubuntu-26.04.iso")).toBe("programs");
    expect(inferCategoryFromFileName("archive.7z")).toBe("compressed");
    expect(inferCategoryFromFileName("concert.flac")).toBe("music");
    expect(extractDomain("https://www.releases.ubuntu.com/26.04/test.iso")).toBe(
      "releases.ubuntu.com"
    );
    expect(computeProgressPercent(50, 200)).toBe(25);
    expect(parseMbpsToBps("10")).toBe(10 * 1024 * 1024);
  });
});
