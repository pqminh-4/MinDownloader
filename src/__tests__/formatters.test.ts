import { describe, expect, it } from "vitest";
import type { DownloadTaskSnapshot } from "../types/ipc";
import {
  computeProgressPercent,
  expandWildcardPatternClient,
  extractDomain,
  filterTasks,
  formatBytes,
  formatEta,
  formatIpcError,
  formatSpeed,
  inferCategoryFromFileName,
  parseMbpsToBps,
  resolveTransferStreamMode,
} from "../utils/formatters";

describe("Min Downloader Precision Formatters & Wildcard Helpers", () => {
  it("formats byte sizes with binary IEC precision (including fractional <1 B)", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(0.4)).toBe("0 B");
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(1024 * 1024)).toBe("1.00 MB");
    expect(formatBytes(5.5 * 1024 * 1024 * 1024)).toBe("5.50 GB");
  });

  it("formats live speeds, ETA, and Tauri v2 string/Error IPC rejections cleanly", () => {
    expect(formatSpeed(0)).toBe("0.0 KB/s");
    expect(formatSpeed(92.4 * 1024 * 1024)).toBe("92.4 MB/s");
    expect(formatEta(16)).toBe("00:16s");
    expect(formatEta(125)).toBe("02:05m");
    expect(formatEta(3661)).toBe("01:01:01");

    expect(formatIpcError("Disk full on C:\\Downloads", "Fallback")).toContain(
      "Disk full on C:\\Downloads"
    );
    expect(formatIpcError("Disk full on C:\\Downloads", "Fallback", "en")).toContain(
      "Not enough free disk space"
    );
    expect(formatIpcError(new Error("Socket timeout"), "Fallback")).toContain(
      "Socket timeout"
    );
    expect(formatIpcError({ message: "Custom IPC error" }, "Fallback")).toBe(
      "Custom IPC error"
    );
    expect(formatIpcError("   ", "Fallback")).toBe("Fallback");
  });

  it("expands numeric zero-padded, step, descending, multi-line, and alphabetic batch patterns", () => {
    const padded = expandWildcardPatternClient("https://cdn.example.com/part_[01-04].zip");
    expect(padded).toHaveLength(4);
    expect(padded[0]?.url).toBe("https://cdn.example.com/part_01.zip");
    expect(padded[3]?.url).toBe("https://cdn.example.com/part_04.zip");
    expect(padded[0]?.category).toBe("compressed");

    const maxWidth = expandWildcardPatternClient("https://cdn.example.com/p_[1-010:3].bin");
    expect(maxWidth.map((x) => x.suggestedFileName)).toEqual([
      "p_001.bin",
      "p_004.bin",
      "p_007.bin",
      "p_010.bin",
    ]);

    const descending = expandWildcardPatternClient("https://cdn.example.com/r_[03-01].tar");
    expect(descending.map((x) => x.suggestedFileName)).toEqual([
      "r_03.tar",
      "r_02.tar",
      "r_01.tar",
    ]);

    const multiLine = expandWildcardPatternClient(
      "https://a.example/one.zip\n# comment\nhttps://a.example/two_[a-b].iso"
    );
    expect(multiLine.map((x) => x.suggestedFileName)).toEqual([
      "one.zip",
      "two_a.iso",
      "two_b.iso",
    ]);

    const alpha = expandWildcardPatternClient("https://cdn.example.com/mirror_[a-c].iso");
    expect(alpha.map((x) => x.suggestedFileName)).toEqual([
      "mirror_a.iso",
      "mirror_b.iso",
      "mirror_c.iso",
    ]);
  });

  it("infers smart categories, domain names, progress, MB/s limits, and filters tasks", () => {
    expect(inferCategoryFromFileName("ubuntu-26.04.iso")).toBe("programs");
    expect(inferCategoryFromFileName("archive.7z")).toBe("compressed");
    expect(inferCategoryFromFileName("concert.flac")).toBe("music");
    expect(extractDomain("https://www.releases.ubuntu.com/26.04/test.iso")).toBe(
      "releases.ubuntu.com"
    );
    expect(computeProgressPercent(50, 200)).toBe(25);
    expect(parseMbpsToBps("10")).toBe(10 * 1024 * 1024);

    const mockTask = (
      overrides: Partial<DownloadTaskSnapshot>
    ): DownloadTaskSnapshot => ({
      id: "t1",
      url: "https://example.com/file.zip",
      finalUrl: null,
      fileName: "file.zip",
      saveDir: "C:\\Downloads",
      category: "compressed",
      totalBytes: 1000,
      downloadedBytes: 500,
      speedBps: 100,
      etaSeconds: 5,
      status: "downloading",
      resumable: true,
      maxConnections: 8,
      activeConnections: 4,
      queueId: "q1",
      speedLimitBps: null,
      etag: null,
      lastModified: null,
      referer: null,
      userAgent: null,
      checksumAlgo: null,
      expectedChecksum: null,
      computedChecksum: null,
      checksumVerified: null,
      isMediaStream: false,
      mediaFormatId: null,
      audioOnly: false,
      embedSubtitles: false,
      errorMessage: null,
      createdAtMs: 1,
      completedAtMs: null,
      segments: [],
      ...overrides,
    });

    const list = [
      mockTask({ id: "a", fileName: "alpha.zip", category: "compressed", queueId: "q1" }),
      mockTask({ id: "b", fileName: "beta.bin", category: "other", queueId: "q2", status: "completed" }),
    ];
    expect(
      filterTasks(list, { category: "other", queueId: null, searchQuery: "" }).map((t) => t.id)
    ).toEqual(["b"]);
    expect(
      filterTasks(list, { category: "all", queueId: "q1", searchQuery: "alpha" }).map((t) => t.id)
    ).toEqual(["a"]);
  });

  it("classifies HLS/Media, Single Stream, and Range modes accurately including failed 0% HLS tasks", () => {
    expect(
      resolveTransferStreamMode({
        isMediaStream: true,
        resumable: true,
        maxConnections: 16,
      })
    ).toBe("hls");
    expect(
      resolveTransferStreamMode({
        isMediaStream: false,
        resumable: false,
        maxConnections: 8,
      })
    ).toBe("single");
    expect(
      resolveTransferStreamMode({
        isMediaStream: false,
        resumable: true,
        maxConnections: 1,
      })
    ).toBe("single");
    expect(
      resolveTransferStreamMode({
        isMediaStream: false,
        resumable: true,
        maxConnections: 16,
      })
    ).toBe("range");
  });
});
