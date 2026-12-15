using MinDownloader.App.Controls;
using MinDownloader.App.Models;
using MinDownloader.App.Utils;
using MinDownloader.App.ViewModels;
using Xunit;

namespace MinDownloader.Tests;

public class CoreLogicTests
{
    [Fact]
    public void FormatBytes_And_Speed_ProduceCleanReadableUnits()
    {
        Assert.Equal("0 B", Formatters.FormatBytes(0UL));
        Assert.Equal("512 B", Formatters.FormatBytes(512UL));
        Assert.Equal("1.00 KB", Formatters.FormatBytes(1024UL));
        Assert.Equal("1.50 MB", Formatters.FormatBytes(1572864UL));
        Assert.Equal("5.80 GB", Formatters.FormatBytes(6_227_702_579UL));

        Assert.Equal("0 KB/s", Formatters.FormatSpeed(0));
        Assert.Equal("82.4 MB/s", Formatters.FormatSpeed(86_402_662UL));
    }

    [Fact]
    public void ResolveOneClickNextTheme_FlipsImmediatelyRegardlessOfSystemMode()
    {
        // OS is Light, setting is "system" -> first click MUST flip to "dark"
        Assert.Equal("dark", Formatters.ResolveOneClickNextTheme("system", osIsDark: false));
        // OS is Dark, setting is "system" -> first click MUST flip to "light"
        Assert.Equal("light", Formatters.ResolveOneClickNextTheme("system", osIsDark: true));
        // Explicit "dark" -> flips to "light"
        Assert.Equal("light", Formatters.ResolveOneClickNextTheme("dark", osIsDark: false));
        // Explicit "light" -> flips to "dark"
        Assert.Equal("dark", Formatters.ResolveOneClickNextTheme("light", osIsDark: true));
    }

    [Fact]
    public void SegmentRibbon_HitTestSegmentIndex_ReturnsExactChunk()
    {
        Assert.Equal(-1, SegmentRibbonControl.HitTestSegmentIndex(-1, 200, 8));
        Assert.Equal(-1, SegmentRibbonControl.HitTestSegmentIndex(201, 200, 8));
        Assert.Equal(0, SegmentRibbonControl.HitTestSegmentIndex(0, 200, 8));
        Assert.Equal(3, SegmentRibbonControl.HitTestSegmentIndex(90, 200, 8));
        Assert.Equal(7, SegmentRibbonControl.HitTestSegmentIndex(199.9, 200, 8));
    }

    [Fact]
    public void DownloadItemViewModel_InPlaceDiff_FiresZeroEventsWhenUnchanged()
    {
        var snap = new DownloadTaskSnapshot
        {
            Id = "t1",
            Url = "https://releases.ubuntu.com/26.04/ubuntu.iso",
            FileName = "ubuntu.iso",
            SaveDir = @"C:\Downloads",
            Category = "programs",
            TotalBytes = 1000,
            DownloadedBytes = 500,
            SpeedBps = 100,
            Status = "downloading",
            ActiveConnections = 4,
            MaxConnections = 16,
            Segments =
            [
                new SegmentSnapshot { Index = 0, StartByte = 0, CurrentByte = 500, EndByte = 999, SpeedBps = 100, State = "downloading" }
            ]
        };

        var vm = new DownloadItemViewModel(snap);
        int notifyCount = 0;
        vm.PropertyChanged += (_, _) => notifyCount++;

        // Identical telemetry frame MUST emit ZERO PropertyChanged events
        bool changed = vm.ApplySnapshot(snap);
        Assert.False(changed);
        Assert.Equal(0, notifyCount);

        // Mutated frame emits updates accurately
        var next = snap with { DownloadedBytes = 750, SpeedBps = 250 };
        bool mutated = vm.ApplySnapshot(next);
        Assert.True(mutated);
        Assert.True(notifyCount > 0);
        Assert.Equal(0.75, vm.ProgressRatio, precision: 3);
    }

    [Fact]
    public void ExtractFirstHttpUrl_ParsesCleanLinks()
    {
        Assert.Equal(
            "https://cdn.example.com/archive.zip",
            Formatters.ExtractFirstHttpUrl("Download here: (https://cdn.example.com/archive.zip)"));
        Assert.Null(Formatters.ExtractFirstHttpUrl("not a url at all"));
    }

    [Fact]
    public void FormatEta_HandlesSecondsMinutesHours()
    {
        Assert.Equal("—", Formatters.FormatEta(null));
        Assert.Equal("< 1s", Formatters.FormatEta(0));
        Assert.Equal("45s", Formatters.FormatEta(45));
        Assert.Equal("4m 05s", Formatters.FormatEta(245));
        Assert.Equal("2h 05m", Formatters.FormatEta(7500));
    }

    [Fact]
    public void TryParseInvariantDouble_AcceptsBothDotAndCommaAcrossLocales()
    {
        var prevCulture = System.Globalization.CultureInfo.CurrentCulture;
        try
        {
            System.Globalization.CultureInfo.CurrentCulture = new System.Globalization.CultureInfo("vi-VN");
            Assert.True(Formatters.TryParseInvariantDouble("2,5", out double v1));
            Assert.Equal(2.5, v1, precision: 3);
            Assert.True(Formatters.TryParseInvariantDouble("2.5", out double v2));
            Assert.Equal(2.5, v2, precision: 3);
            Assert.Equal("2.5", Formatters.FormatInvariantDouble(2.5));
            Assert.False(Formatters.TryParseInvariantDouble("abc", out _));
        }
        finally
        {
            System.Globalization.CultureInfo.CurrentCulture = prevCulture;
        }
    }

    [Fact]
    public void PowerCountdown_And_QueueCompleted_Payloads_MatchRustSchema()
    {
        var pwr = System.Text.Json.JsonSerializer.Deserialize<PowerCountdownPayload>(
            """{"remainingSeconds":45,"action":"shutdown","cancelled":false}""",
            MinJson.Options);
        Assert.NotNull(pwr);
        Assert.Equal(45, pwr!.RemainingSeconds);
        Assert.Equal("shutdown", pwr.Action);
        Assert.False(pwr.Cancelled);

        var qc = System.Text.Json.JsonSerializer.Deserialize<QueueCompletedPayload>(
            """{"queueId":"q1","queueName":"Night","postAction":"notify","completedCount":3}""",
            MinJson.Options);
        Assert.NotNull(qc);
        Assert.Equal("notify", qc!.PostAction);
        Assert.Equal(3, qc.CompletedCount);
    }

    [Fact]
    public void IsLikelyMediaUrl_RecognizesHlsAndVideoPlatforms()
    {
        Assert.True(Formatters.IsLikelyMediaUrl("https://www.youtube.com/watch?v=dQw4w9WgXcQ"));
        Assert.True(Formatters.IsLikelyMediaUrl("https://cdn.example.com/hls/master.m3u8?token=abc"));
        Assert.False(Formatters.IsLikelyMediaUrl("https://releases.ubuntu.com/26.04/ubuntu.iso"));
    }

    [Fact]
    public async Task MinCoreBridge_LiveRustFfi_RoundtripSettingsAndBatchExpansion()
    {
        string tempDb = Path.Combine(Path.GetTempPath(), $"min_core_cs_test_{Guid.NewGuid():N}.db");
        using var bridge = new MinDownloader.App.Services.MinCoreBridge();
        try
        {
            bridge.Initialize(
                dbPath: tempDb,
                appVersion: "1.1.0",
                enableTelemetry: false,
                enableRpc: false,
                enableClipboard: false);
            Assert.True(bridge.IsInitialized);

            var settings = await bridge.GetSettingsAsync();
            Assert.True(settings.RpcPort >= 1024);
            Assert.NotEmpty(settings.RpcToken);
            Assert.Equal("none", settings.Proxy.Mode);

            var batch = await bridge.ExpandBatchPatternAsync(new BatchExpandRequest
            {
                Pattern = "https://cdn.example.com/part_[01-04].zip"
            });
            Assert.Equal(4, batch.Count);
            Assert.Equal("part_01.zip", batch[0].SuggestedFileName);
            Assert.Equal("part_04.zip", batch[3].SuggestedFileName);

            var imported = await bridge.ImportLinksAsync(
                "txt",
                "https://cdn.example.com/a.bin\nhttps://cdn.example.com/b.bin\n",
                startImmediately: false);
            Assert.Equal(2, imported.Count);

            var exported = await bridge.ExportTasksAsync("ef2");
            Assert.Equal(2, exported.Count);
            Assert.Contains("https://cdn.example.com/a.bin", exported.Content);
        }
        finally
        {
            bridge.Shutdown();
            try { File.Delete(tempDb); } catch { }
            try { File.Delete(tempDb + "-wal"); } catch { }
            try { File.Delete(tempDb + "-shm"); } catch { }
        }
    }

    [Fact]
    public void SpeedHistorySampler_TimeAlignsTo60SecondsWithoutPlateauDuplication()
    {
        var sampler = new SpeedHistorySampler(capacity: 60, bucketIntervalMs: 1000);
        Assert.Equal(60, sampler.Snapshot().Length);

        // 7 rapid 140ms telemetry frames within the first second MUST NOT shift historical buckets
        ulong bps50 = 50UL * 1024 * 1024;
        ulong bps60 = 60UL * 1024 * 1024;
        double[] snap = sampler.Record(bps50, 0);
        for (int i = 1; i <= 6; i++)
        {
            snap = sampler.Record(i % 2 == 0 ? bps50 : bps60, i * 140);
        }
        Assert.Equal(0.0, snap[58], precision: 3); // Previous second still untouched (no plateau spam!)
        Assert.InRange(snap[59], 53.0, 56.0);      // Current second smoothly averages 50 & 60 MB/s

        // Crossing the 1000ms boundary commits bucket #59 into #58 and starts a new bucket at #59
        ulong bps80 = 80UL * 1024 * 1024;
        double[] next = sampler.Record(bps80, 1000);
        Assert.InRange(next[58], 53.0, 56.0);
        Assert.Equal(80.0, next[59], precision: 2);
    }

    [Fact]
    public void FormatCompactToolVersion_CompactsVerboseFfmpegAndYtdlpBanners()
    {
        Assert.Equal(
            "N-129927",
            Formatters.FormatCompactToolVersion("ffmpeg version N-129927-g09108af8f4-20261212 Copyright (c) 2000-2026 the FFmpeg developers"));
        Assert.Equal(
            "7.1.1",
            Formatters.FormatCompactToolVersion("ffmpeg version 7.1.1-essentials_build-www.gyan.dev Copyright (c) 2000-2025"));
        Assert.Equal("2026.12.12", Formatters.FormatCompactToolVersion("2026.12.12"));
        Assert.Equal("OK", Formatters.FormatCompactToolVersion("   ", "OK"));
    }

    [Fact]
    public void DownloadItemViewModel_SingleStreamAndHls_ShowUnifiedModeWithoutFakeMatrix()
    {
        var hls = new DownloadTaskSnapshot
        {
            Id = "hls1",
            Url = "https://tutienhoi.com/ep5.m3u8",
            FileName = "ep5.mkv",
            SaveDir = @"C:\Downloads",
            Category = "video",
            TotalBytes = 8_000_000_000UL,
            DownloadedBytes = 4_000_000_000UL,
            SpeedBps = 45_000_000UL,
            EtaSeconds = 88,
            Resumable = true,
            IsMediaStream = true,
            Status = "downloading",
            ActiveConnections = 16,
            MaxConnections = 16,
            Segments = []
        };
        var hlsVm = new DownloadItemViewModel(hls);
        Assert.False(hlsVm.ShowSegmentMatrix);
        Assert.True(hlsVm.ShowSingleStreamCard);
        Assert.Equal("HLS / Media", hlsVm.StreamModeBadge);
        Assert.Contains("MB/s", hlsVm.PrimaryRightMetric);

        var single = new DownloadTaskSnapshot
        {
            Id = "single1",
            Url = "https://cdn.example.com/single.bin",
            FileName = "single.bin",
            SaveDir = @"C:\Downloads",
            Category = "other",
            TotalBytes = 10_000_000UL,
            DownloadedBytes = 5_000_000UL,
            SpeedBps = 5_000_000UL,
            Resumable = false,
            Status = "downloading",
            ActiveConnections = 1,
            MaxConnections = 1,
            Segments =
            [
                new SegmentSnapshot { Index = 0, StartByte = 0, CurrentByte = 5_000_000UL, EndByte = 9_999_999UL, SpeedBps = 5_000_000UL, State = "downloading" }
            ]
        };
        var singleVm = new DownloadItemViewModel(single);
        Assert.True(singleVm.IsSingleStream);
        Assert.False(singleVm.ShowSegmentMatrix);
        Assert.True(singleVm.ShowSingleStreamCard);
        Assert.Equal("1", singleVm.ConnectionsText);
        Assert.DoesNotContain("1/16", singleVm.MetaLineText);
    }
}
