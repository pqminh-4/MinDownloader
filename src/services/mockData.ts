import type {
  AppSettings,
  BinaryToolStatus,
  ConnectionLogEntry,
  DownloadQueue,
  DownloadTaskSnapshot,
  MediaProbeResult,
  SegmentSnapshot,
} from "../types/ipc";

const GB = 1024 * 1024 * 1024;
const MB = 1024 * 1024;

function buildSegments(
  totalBytes: number,
  count: number,
  completedCount: number,
  activeCount: number,
  splitIndices: number[],
  perWorkerSpeedBps: number
): SegmentSnapshot[] {
  const chunk = Math.floor(totalBytes / count);
  const segments: SegmentSnapshot[] = [];

  for (let i = 0; i < count; i++) {
    const startByte = i * chunk;
    const endByte = i === count - 1 ? totalBytes - 1 : (i + 1) * chunk - 1;
    const segLen = endByte - startByte + 1;
    const wasSplit = splitIndices.includes(i);

    if (i < completedCount) {
      segments.push({
        index: i,
        startByte,
        currentByte: endByte + 1,
        endByte,
        speedBps: 0,
        state: "completed",
        wasSplit,
      });
    } else if (i < completedCount + activeCount) {
      const ratio = Math.max(0.14, 0.86 - (i - completedCount) * 0.11);
      const currentByte = Math.min(endByte, startByte + Math.floor(segLen * ratio));
      segments.push({
        index: i,
        startByte,
        currentByte,
        endByte,
        speedBps: Math.round(perWorkerSpeedBps * (0.85 + ((i * 7) % 5) * 0.08)),
        state: "downloading",
        wasSplit,
      });
    } else {
      const partial = i === completedCount + activeCount ? Math.floor(segLen * 0.08) : 0;
      segments.push({
        index: i,
        startByte,
        currentByte: startByte + partial,
        endByte,
        speedBps: 0,
        state: "idle",
        wasSplit,
      });
    }
  }

  return segments;
}

export function createInitialMockTasks(): DownloadTaskSnapshot[] {
  const now = Date.now();

  const ubuntuTotal = Math.round(5.8 * GB);
  const ubuntuSegs = buildSegments(
    ubuntuTotal,
    16,
    9,
    5,
    [10, 11],
    Math.round(18.4 * MB)
  );
  const ubuntuDownloaded = ubuntuSegs.reduce(
    (acc, s) => acc + Math.max(0, s.currentByte - s.startByte),
    0
  );
  const ubuntuSpeed = ubuntuSegs.reduce((acc, s) => acc + s.speedBps, 0);

  const unrealTotal = Math.round(24.2 * GB);
  const unrealSegs = buildSegments(
    unrealTotal,
    32,
    10,
    16,
    [14, 15, 22, 23],
    Math.round(3.5 * MB)
  );
  const unrealDownloaded = unrealSegs.reduce(
    (acc, s) => acc + Math.max(0, s.currentByte - s.startByte),
    0
  );
  const unrealSpeed = unrealSegs.reduce((acc, s) => acc + s.speedBps, 0);

  const dolbyTotal = Math.round(3.1 * GB);
  const dolbySegs = buildSegments(dolbyTotal, 16, 16, 0, [8, 12], 0);

  const nodeTotal = Math.round(38.4 * MB);
  const nodeSegs = buildSegments(nodeTotal, 8, 8, 0, [], 0);

  const adobeTotal = Math.round(2.8 * GB);
  const adobeSegs = buildSegments(adobeTotal, 8, 1, 2, [], 0).map((s) => ({
    ...s,
    speedBps: 0,
    state: s.state === "downloading" ? ("idle" as const) : s.state,
  }));
  const adobeDownloaded = adobeSegs.reduce(
    (acc, s) => acc + Math.max(0, s.currentByte - s.startByte),
    0
  );

  const flacTotal = Math.round(640 * MB);
  const flacSegs = buildSegments(flacTotal, 8, 0, 0, [], 0);

  const pdfTotal = Math.round(18.5 * MB);
  const pdfSegs = buildSegments(pdfTotal, 4, 4, 0, [], 0);

  return [
    {
      id: "task-ubuntu-2604",
      url: "https://releases.ubuntu.com/26.04/ubuntu-26.04-desktop-amd64.iso",
      finalUrl: "https://mirror.hetzner.com/ubuntu-releases/26.04/ubuntu-26.04-desktop-amd64.iso",
      fileName: "ubuntu-26.04-desktop-amd64.iso",
      saveDir: "D:\\Downloads\\Programs",
      category: "programs",
      totalBytes: ubuntuTotal,
      downloadedBytes: ubuntuDownloaded,
      speedBps: ubuntuSpeed,
      etaSeconds: Math.max(1, Math.round((ubuntuTotal - ubuntuDownloaded) / ubuntuSpeed)),
      resumable: true,
      status: "downloading",
      queueId: "main-queue",
      activeConnections: ubuntuSegs.filter((s) => s.state === "downloading").length,
      maxConnections: 16,
      segments: ubuntuSegs,
      speedLimitBps: null,
      checksumAlgo: "sha256",
      expectedChecksum:
        "a8f9b2c3e1d44087948293758bdf01859c238b725b84f19e37d8c61094e2217a",
      computedChecksum: null,
      checksumVerified: null,
      isMediaStream: false,
      mediaFormatId: null,
      etag: '"174a00000-61b8d4029f100"',
      lastModified: "Wed, 29 Nov 2026 14:20:00 GMT",
      referer: "https://ubuntu.com/download/desktop",
      userAgent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/134.0.0.0",
      errorMessage: null,
      createdAtMs: now - 48_000,
      completedAtMs: null,
    },
    {
      id: "task-unreal-56",
      url: "https://cdn.epicgames.com/builds/unreal-engine-5.6-win64.zip",
      finalUrl: "https://cdn.epicgames.com/builds/unreal-engine-5.6-win64.zip",
      fileName: "unreal-engine-5.6-win64.zip",
      saveDir: "D:\\Downloads\\Compressed",
      category: "compressed",
      totalBytes: unrealTotal,
      downloadedBytes: unrealDownloaded,
      speedBps: unrealSpeed,
      etaSeconds: Math.max(1, Math.round((unrealTotal - unrealDownloaded) / unrealSpeed)),
      resumable: true,
      status: "downloading",
      queueId: "main-queue",
      activeConnections: unrealSegs.filter((s) => s.state === "downloading").length,
      maxConnections: 32,
      segments: unrealSegs,
      speedLimitBps: null,
      checksumAlgo: "blake3",
      expectedChecksum: null,
      computedChecksum: null,
      checksumVerified: null,
      isMediaStream: false,
      mediaFormatId: null,
      etag: '"60d48a1c-99f2bc"',
      lastModified: "Tue, 28 Nov 2026 09:00:00 GMT",
      referer: "https://www.unrealengine.com/",
      userAgent: null,
      errorMessage: null,
      createdAtMs: now - 190_000,
      completedAtMs: null,
    },
    {
      id: "task-dolby-4k",
      url: "https://media.dolby.com/demos/4K-Dolby-Demo-Stream.mp4",
      finalUrl: "https://media.dolby.com/demos/4K-Dolby-Demo-Stream.mp4",
      fileName: "4K-Dolby-Demo-Stream.mp4",
      saveDir: "D:\\Downloads\\Video",
      category: "video",
      totalBytes: dolbyTotal,
      downloadedBytes: dolbyTotal,
      speedBps: 0,
      etaSeconds: 0,
      resumable: true,
      status: "completed",
      queueId: null,
      activeConnections: 0,
      maxConnections: 16,
      segments: dolbySegs,
      speedLimitBps: null,
      checksumAlgo: "sha256",
      expectedChecksum:
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
      computedChecksum:
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
      checksumVerified: true,
      isMediaStream: true,
      mediaFormatId: "401+251",
      etag: '"dolby-hdr10-2026"',
      lastModified: "Mon, 20 Nov 2026 18:10:00 GMT",
      referer: null,
      userAgent: null,
      errorMessage: null,
      createdAtMs: now - 950_000,
      completedAtMs: now - 620_000,
    },
    {
      id: "task-nodejs-22",
      url: "https://nodejs.org/dist/v22.12.0/NodeJS-v22.12-x64.msi",
      finalUrl: "https://nodejs.org/dist/v22.12.0/NodeJS-v22.12-x64.msi",
      fileName: "NodeJS-v22.12-x64.msi",
      saveDir: "D:\\Downloads\\Programs",
      category: "programs",
      totalBytes: nodeTotal,
      downloadedBytes: nodeTotal,
      speedBps: 0,
      etaSeconds: 0,
      resumable: true,
      status: "completed",
      queueId: null,
      activeConnections: 0,
      maxConnections: 8,
      segments: nodeSegs,
      speedLimitBps: null,
      checksumAlgo: null,
      expectedChecksum: null,
      computedChecksum: null,
      checksumVerified: null,
      isMediaStream: false,
      mediaFormatId: null,
      etag: '"2660000-node22"',
      lastModified: null,
      referer: null,
      userAgent: null,
      errorMessage: null,
      createdAtMs: now - 1_500_000,
      completedAtMs: now - 1_490_000,
    },
    {
      id: "task-adobe-ps",
      url: "https://ccmdls.adobe.com/AdobeProducts/PHSP/Adobe-Photoshop-Beta-Setup.dmg",
      finalUrl: null,
      fileName: "Adobe-Photoshop-Beta-Setup.dmg",
      saveDir: "D:\\Downloads\\Programs",
      category: "programs",
      totalBytes: adobeTotal,
      downloadedBytes: adobeDownloaded,
      speedBps: 0,
      etaSeconds: null,
      resumable: true,
      status: "paused",
      queueId: null,
      activeConnections: 0,
      maxConnections: 8,
      segments: adobeSegs,
      speedLimitBps: null,
      checksumAlgo: null,
      expectedChecksum: null,
      computedChecksum: null,
      checksumVerified: null,
      isMediaStream: false,
      mediaFormatId: null,
      etag: '"adobe-ps-beta"',
      lastModified: null,
      referer: "https://www.adobe.com/",
      userAgent: null,
      errorMessage: null,
      createdAtMs: now - 2_400_000,
      completedAtMs: null,
    },
    {
      id: "task-flac-symphony",
      url: "https://archive.org/download/symphony-no9/Symphony-No9-Lossless-24bit.flac",
      finalUrl: null,
      fileName: "Symphony-No9-Lossless-24bit.flac",
      saveDir: "D:\\Downloads\\Music",
      category: "music",
      totalBytes: flacTotal,
      downloadedBytes: 0,
      speedBps: 0,
      etaSeconds: null,
      resumable: true,
      status: "queued",
      queueId: "night-queue",
      activeConnections: 0,
      maxConnections: 8,
      segments: flacSegs,
      speedLimitBps: null,
      checksumAlgo: null,
      expectedChecksum: null,
      computedChecksum: null,
      checksumVerified: null,
      isMediaStream: false,
      mediaFormatId: null,
      etag: null,
      lastModified: null,
      referer: null,
      userAgent: null,
      errorMessage: null,
      createdAtMs: now - 3_200_000,
      completedAtMs: null,
    },
    {
      id: "task-rust-spec",
      url: "https://doc.rust-lang.org/prints/Rust-Async-Architecture-Spec.pdf",
      finalUrl: "https://doc.rust-lang.org/prints/Rust-Async-Architecture-Spec.pdf",
      fileName: "Rust-Async-Architecture-Spec.pdf",
      saveDir: "D:\\Downloads\\Documents",
      category: "documents",
      totalBytes: pdfTotal,
      downloadedBytes: pdfTotal,
      speedBps: 0,
      etaSeconds: 0,
      resumable: true,
      status: "completed",
      queueId: null,
      activeConnections: 0,
      maxConnections: 4,
      segments: pdfSegs,
      speedLimitBps: null,
      checksumAlgo: null,
      expectedChecksum: null,
      computedChecksum: null,
      checksumVerified: null,
      isMediaStream: false,
      mediaFormatId: null,
      etag: '"rust-async-pdf"',
      lastModified: null,
      referer: null,
      userAgent: null,
      errorMessage: null,
      createdAtMs: now - 5_400_000,
      completedAtMs: now - 5_395_000,
    },
  ];
}

export function createInitialMockLogs(): Record<string, ConnectionLogEntry[]> {
  const now = Date.now();
  return {
    "task-ubuntu-2604": [
      {
        timestampMs: now - 35_000,
        segmentIndex: 0,
        level: "info",
        message: "HTTP/2 200 HEAD -> Accept-Ranges: bytes, Content-Length: 6227702579",
      },
      {
        timestampMs: now - 34_600,
        segmentIndex: 0,
        level: "info",
        message: "Pre-allocated sparse .minpart container (Zero-Merge Direct I/O)",
      },
      {
        timestampMs: now - 28_100,
        segmentIndex: 8,
        level: "info",
        message: "Socket #09 HTTP 206 Partial Content bytes=3113851288-3503082698",
      },
      {
        timestampMs: now - 14_200,
        segmentIndex: 10,
        level: "warn",
        message: "Work-stealing split triggered: Worker #03 bisected Segment #11 at 50% boundary",
      },
      {
        timestampMs: now - 4_500,
        segmentIndex: 11,
        level: "info",
        message: "Worker #12 streaming at 18.9 MB/s (TLS 1.3 Keep-Alive)",
      },
    ],
    "task-unreal-56": [
      {
        timestampMs: now - 60_000,
        segmentIndex: 0,
        level: "info",
        message: "Opened 32 concurrent HTTP Range workers to cdn.epicgames.com",
      },
      {
        timestampMs: now - 19_000,
        segmentIndex: 15,
        level: "info",
        message: "Dynamic segment split x32 active — saturating link bandwidth",
      },
    ],
  };
}

export function createInitialMockQueues(): DownloadQueue[] {
  return [
    {
      id: "main-queue",
      name: "Hàng đợi Chính",
      maxConcurrent: 4,
      speedLimitBps: null,
      startTime: "08:00",
      stopTime: "23:59",
      activeDays: [0, 1, 2, 3, 4, 5, 6],
      enabledSchedule: false,
      postAction: "notify",
      isRunning: true,
      taskIds: ["task-ubuntu-2604", "task-unreal-56"],
    },
    {
      id: "night-queue",
      name: "Tải đêm 00:00 - 06:00",
      maxConcurrent: 3,
      speedLimitBps: null,
      startTime: "00:00",
      stopTime: "06:00",
      activeDays: [0, 1, 2, 3, 4, 5, 6],
      enabledSchedule: true,
      postAction: "shutdown",
      isRunning: false,
      taskIds: ["task-flac-symphony"],
    },
  ];
}

export function createDefaultSettings(): AppSettings {
  return {
    language: "vi",
    theme: "dark",
    defaultSaveDir: "D:\\Downloads",
    defaultMaxConnections: 16,
    minSplitSizeBytes: 1024 * 1024,
    globalSpeedLimitBps: 50 * MB,
    speedLimiterEnabled: false,
    clipboardMonitorEnabled: true,
    closeToTray: true,
    launchAtStartup: false,
    startMinimizedToTray: true,
    showMiniWidget: false,
    rpcPort: 46890,
    rpcToken: "min_sec_99482103a8f2c",
    ffmpegPath: "C:\\Tools\\ffmpeg\\bin\\ffmpeg.exe",
    ytdlpPath: "C:\\Users\\Admin\\AppData\\Local\\MinDownloader\\bin\\yt-dlp.exe",
    autoCaptureMinSizeBytes: 1024 * 1024,
    autoCheckUpdates: true,
    skippedUpdateVersion: null,
    standaloneCaptureWindow: true,
    skipCaptureDialog: false,
    clipboardPopupEnabled: true,
    autoOpenTransferWindowManual: false,
    autoCloseTransferOnComplete: false,
    proxy: {
      mode: "none",
      protocol: "http",
      host: "",
      port: 8080,
      username: null,
      password: null,
      bypass: ["localhost", "127.0.0.1"],
    },
    maxRetries: 5,
    retryBaseDelayMs: 250,
    connectTimeoutSecs: 20,
    readTimeoutSecs: 30,
    duplicateUrlPolicy: "auto_rename",
    defaultUserAgent: null,
    allowInsecureTls: false,
    customCaCertPath: null,
    notificationsEnabled: true,
    completionSoundEnabled: true,
    bandwidthSchedule: null,
    siteRules: [],
    autoExtractArchives: false,
    antivirusScanEnabled: false,
    categoryRules: [
      {
        category: "compressed",
        extensions: ["zip", "rar", "7z", "tar", "gz", "xz"],
        saveDir: "D:\\Downloads\\Compressed",
      },
      {
        category: "programs",
        extensions: ["exe", "msi", "iso", "dmg", "deb", "apk"],
        saveDir: "D:\\Downloads\\Programs",
      },
      {
        category: "video",
        extensions: ["mp4", "mkv", "webm", "mov", "avi", "ts"],
        saveDir: "D:\\Downloads\\Video",
      },
      {
        category: "music",
        extensions: ["flac", "mp3", "m4a", "wav", "ogg", "opus"],
        saveDir: "D:\\Downloads\\Music",
      },
      {
        category: "documents",
        extensions: ["pdf", "docx", "xlsx", "pptx", "epub", "txt"],
        saveDir: "D:\\Downloads\\Documents",
      },
    ],
  };
}

export function createMockMediaProbe(url: string): MediaProbeResult {
  return {
    url,
    title: "CYBERPUNK 2088: Neon Rain & Hypercar Night Drive in 4K HDR 60FPS Dolby Atmos",
    uploader: "Nexus Ultra Visuals",
    durationSeconds: 1458,
    thumbnailUrl: null,
    isPlaylist: url.includes("list="),
    playlistCount: url.includes("list=") ? 12 : null,
    ytdlpAvailable: true,
    ffmpegAvailable: true,
    engineType: "native_hls",
    audioTracks: [
      {
        id: "14386",
        label: "Nam - Huyền Kiếm",
        language: "vi",
        streamUrl: "https://example.com/audio/huyen_kiem/i.m3u8",
        isDefault: true,
      },
      {
        id: "14177",
        label: "Nữ - Vân Mộng",
        language: "vi",
        streamUrl: "https://example.com/audio/van_mong/i.m3u8",
        isDefault: false,
      },
      {
        id: "orig",
        label: "Tiếng gốc (Original · zh)",
        language: "zh",
        streamUrl: "https://example.com/audio/original/i.m3u8",
        isDefault: false,
      },
    ],
    subtitleTracks: [
      {
        id: "12244",
        label: "Việt Nam",
        language: "vi",
        url: "https://example.com/subs/vi.srt",
        format: "srt",
      },
      {
        id: "12225",
        label: "Trung Quốc",
        language: "zh-Hans",
        url: "https://example.com/subs/zh.srt",
        format: "srt",
      },
      {
        id: "12244+12225",
        label: "Song ngữ Việt – Trung (Tự động ghép .SRT)",
        language: "vi-zh",
        url: "synthetic:bilingual:https://example.com/subs/vi.srt|https://example.com/subs/zh.srt",
        format: "srt",
        isGeneratedBilingual: true,
      },
    ],
    chapters: [
      { number: 1, title: "Tập 1", startSeconds: 0, durationSeconds: 90.7 },
      { number: 2, title: "Tập 2", startSeconds: 90.7, durationSeconds: 92.3 },
    ],
    formats: [
      {
        formatId: "401+251",
        ext: "mkv",
        resolution: "3840x2160",
        fps: 60,
        vcodec: "av01.0.12M.10",
        acodec: "opus (160k)",
        filesizeApprox: Math.round(1.42 * GB),
        isAudioOnly: false,
        hasAudio: true,
        hasVideo: true,
        label: "2160p 4K UHD 60fps HDR10 (AV1 + Opus)",
      },
      {
        formatId: "308+251",
        ext: "mkv",
        resolution: "2560x1440",
        fps: 60,
        vcodec: "vp09.00.50.08",
        acodec: "opus (160k)",
        filesizeApprox: Math.round(680 * MB),
        isAudioOnly: false,
        hasAudio: true,
        hasVideo: true,
        label: "1440p 2K QHD 60fps (VP9 + Opus)",
      },
      {
        formatId: "299+140",
        ext: "mp4",
        resolution: "1920x1080",
        fps: 60,
        vcodec: "avc1.64002a",
        acodec: "mp4a.40.2 (192k)",
        filesizeApprox: Math.round(310 * MB),
        isAudioOnly: false,
        hasAudio: true,
        hasVideo: true,
        label: "1080p Full HD 60fps (H.264 + AAC — High Compatibility)",
      },
      {
        formatId: "136+140",
        ext: "mp4",
        resolution: "1280x720",
        fps: 30,
        vcodec: "avc1.4d401f",
        acodec: "mp4a.40.2 (128k)",
        filesizeApprox: Math.round(145 * MB),
        isAudioOnly: false,
        hasAudio: true,
        hasVideo: true,
        label: "720p HD 30fps (H.264 + AAC)",
      },
      {
        formatId: "251-audio",
        ext: "m4a",
        resolution: "Audio Only",
        fps: null,
        vcodec: null,
        acodec: "opus / flac 24-bit",
        filesizeApprox: Math.round(42 * MB),
        isAudioOnly: true,
        hasAudio: true,
        hasVideo: false,
        label: "Master Audio Stream (Opus 160kbps / M4A)",
      },
    ],
  };
}

export function createMockBinaryStatus(ytdlpInstalled: boolean): BinaryToolStatus {
  return {
    ffmpegAvailable: true,
    ffmpegPath: "C:\\Tools\\ffmpeg\\bin\\ffmpeg.exe",
    ffmpegVersion: "ffmpeg version 7.1-essentials_build",
    ytdlpAvailable: ytdlpInstalled,
    ytdlpPath: ytdlpInstalled
      ? "C:\\Users\\Admin\\AppData\\Local\\MinDownloader\\bin\\yt-dlp.exe"
      : null,
    ytdlpVersion: ytdlpInstalled ? "2026.11.24" : null,
  };
}
