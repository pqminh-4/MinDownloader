using System.Globalization;
using System.Text.RegularExpressions;

namespace MinDownloader.App.Utils;

public static partial class Formatters
{
    private static readonly string[] SizeUnits = ["B", "KB", "MB", "GB", "TB"];

    public static string FormatBytes(ulong? bytes, string unknown = "—")
    {
        if (bytes is null) return unknown;
        return FormatBytes(bytes.Value);
    }

    public static string FormatBytes(ulong bytes)
    {
        if (bytes < 1024) return $"{bytes} B";
        double value = bytes;
        int idx = 0;
        while (value >= 1024.0 && idx < SizeUnits.Length - 1)
        {
            value /= 1024.0;
            idx++;
        }

        string fmt = value >= 100 ? "0.0" : (value >= 10 ? "0.00" : "0.00");
        return $"{value.ToString(fmt, CultureInfo.InvariantCulture)} {SizeUnits[idx]}";
    }

    public static string FormatSpeed(ulong bps)
    {
        if (bps == 0) return "0 KB/s";
        if (bps < 1024) return $"{bps} B/s";
        double value = bps;
        int idx = 0;
        while (value >= 1024.0 && idx < SizeUnits.Length - 1)
        {
            value /= 1024.0;
            idx++;
        }

        string fmt = value >= 100 ? "0.0" : (value >= 10 ? "0.1" : "0.2");
        // Use clean fixed decimals
        string digits = value >= 100 ? "F1" : "F1";
        if (value < 10 && idx >= 2) digits = "F2";
        return $"{value.ToString(digits, CultureInfo.InvariantCulture)} {SizeUnits[idx]}/s";
    }

    public static (string Number, string Unit) FormatSpeedParts(ulong bps, string language = "vi")
    {
        if (bps == 0) return ("0.0", language == "vi" ? "MB / GIÂY" : "MB / SEC");
        double mbps = bps / (1024.0 * 1024.0);
        if (mbps >= 1.0)
        {
            string fmt = mbps >= 100 ? "F1" : "F1";
            return (mbps.ToString(fmt, CultureInfo.InvariantCulture), language == "vi" ? "MB / GIÂY" : "MB / SEC");
        }
        double kbps = bps / 1024.0;
        return (kbps.ToString("F0", CultureInfo.InvariantCulture), language == "vi" ? "KB / GIÂY" : "KB / SEC");
    }

    public static string FormatEta(ulong? etaSeconds)
    {
        if (etaSeconds is null) return "—";
        var s = etaSeconds.Value;
        if (s == 0) return "< 1s";
        if (s < 60) return $"{s}s";
        if (s < 3600)
        {
            var m = s / 60;
            var rem = s % 60;
            return $"{m}m {rem:D2}s";
        }
        var h = s / 3600;
        var mins = (s % 3600) / 60;
        return $"{h}h {mins:D2}m";
    }

    public static double ComputeProgressRatio(ulong downloadedBytes, ulong? totalBytes, string status)
    {
        if (status == "completed") return 1.0;
        if (totalBytes is null or 0) return 0.0;
        double ratio = (double)downloadedBytes / totalBytes.Value;
        return Math.Clamp(ratio, 0.0, 1.0);
    }

    public static double ComputeProgressPercent(ulong downloadedBytes, ulong? totalBytes, string status)
    {
        return Math.Round(ComputeProgressRatio(downloadedBytes, totalBytes, status) * 100.0, 1);
    }

    public static string ExtractDomain(string? rawUrl)
    {
        if (string.IsNullOrWhiteSpace(rawUrl)) return "local";
        if (Uri.TryCreate(rawUrl.Trim(), UriKind.Absolute, out var uri) && !string.IsNullOrEmpty(uri.Host))
        {
            return uri.Host.StartsWith("www.", StringComparison.OrdinalIgnoreCase)
                ? uri.Host[4..]
                : uri.Host;
        }
        return "web";
    }

    public static string GetFileExtension(string? fileName)
    {
        if (string.IsNullOrWhiteSpace(fileName)) return "";
        var idx = fileName.LastIndexOf('.');
        if (idx < 0 || idx == fileName.Length - 1) return "";
        return fileName[(idx + 1)..].ToUpperInvariant();
    }

    public static string FormatDuration(ulong? seconds)
    {
        if (seconds is null) return "—";
        var ts = TimeSpan.FromSeconds(seconds.Value);
        return ts.TotalHours >= 1
            ? $"{(int)ts.TotalHours}:{ts.Minutes:D2}:{ts.Seconds:D2}"
            : $"{ts.Minutes}:{ts.Seconds:D2}";
    }

    public static string FormatTimeShort(long timestampMs)
    {
        if (timestampMs <= 0) return "--:--:--";
        try
        {
            return DateTimeOffset.FromUnixTimeMilliseconds(timestampMs).LocalDateTime.ToString("HH:mm:ss");
        }
        catch
        {
            return "--:--:--";
        }
    }

    /// <summary>
    /// Resolves the immediate 1-click theme flip given current setting ("system" | "light" | "dark")
    /// and the current effective OS dark mode flag. Always produces a visible flip on the very first click!
    /// </summary>
    public static string ResolveOneClickNextTheme(string currentThemeSetting, bool osIsDark)
    {
        bool currentlyDark = currentThemeSetting switch
        {
            "dark" => true,
            "light" => false,
            _ => osIsDark
        };
        return currentlyDark ? "light" : "dark";
    }

    /// <summary>
    /// Extracts the first valid http(s) URL from dropped or pasted text.
    /// </summary>
    public static string? ExtractFirstHttpUrl(string? text)
    {
        if (string.IsNullOrWhiteSpace(text)) return null;
        var match = HttpUrlRegex().Match(text);
        return match.Success ? match.Value.Trim().TrimEnd(')', ']', '>', '"', '\'') : null;
    }

    /// <summary>
    /// Parses a decimal number entered by users in any OS locale (accepting both '.' and ',' decimal separators).
    /// Prevents Vietnamese/European '2,5' from being misparsed as 25 by InvariantCulture (fixes C-18).
    /// </summary>
    public static bool TryParseInvariantDouble(string? raw, out double value)
    {
        value = 0;
        if (string.IsNullOrWhiteSpace(raw)) return false;
        var cleaned = raw.Trim().Replace(" ", "");
        // If input has a single comma and no dot (e.g. "2,5"), treat comma as decimal separator
        if (cleaned.Contains(',') && !cleaned.Contains('.'))
        {
            cleaned = cleaned.Replace(',', '.');
        }
        return double.TryParse(
            cleaned,
            NumberStyles.AllowLeadingSign | NumberStyles.AllowDecimalPoint,
            CultureInfo.InvariantCulture,
            out value) && double.IsFinite(value);
    }

    public static string FormatInvariantDouble(double value, string format = "0.##")
        => value.ToString(format, CultureInfo.InvariantCulture);

    public static bool IsLikelyMediaUrl(string? url)
    {
        if (string.IsNullOrWhiteSpace(url)) return false;
        var lower = url.Trim().ToLowerInvariant();
        if (lower.Contains(".m3u8") || lower.Contains(".mpd")) return true;
        if (!Uri.TryCreate(lower, UriKind.Absolute, out var uri)) return false;
        var host = uri.Host;
        return host == "youtu.be"
               || host.EndsWith(".youtube.com") || host == "youtube.com"
               || host.EndsWith(".tiktok.com") || host == "tiktok.com"
               || host.EndsWith(".vimeo.com") || host == "vimeo.com"
               || host.EndsWith(".twitch.tv") || host == "twitch.tv"
               || host.EndsWith(".bilibili.com") || host == "bilibili.com"
               || host.EndsWith(".facebook.com") || host == "fb.watch"
               || host.EndsWith(".x.com") || host == "x.com"
               || host.EndsWith(".twitter.com") || host == "twitter.com"
               || host.EndsWith(".soundcloud.com") || host == "soundcloud.com";
    }

    public static string FormatCompactToolVersion(string? rawVersion, string fallback = "OK")
    {
        if (string.IsNullOrWhiteSpace(rawVersion)) return fallback;
        var s = rawVersion.Trim();

        // Strip common verbose banners like "ffmpeg version N-129927-g09108af8f4-20261212 Copyright (c) 2000-2026..."
        foreach (var prefix in new[] { "ffmpeg version ", "yt-dlp version ", "yt-dlp " })
        {
            if (s.StartsWith(prefix, StringComparison.OrdinalIgnoreCase))
            {
                s = s[prefix.Length..].TrimStart();
                break;
            }
        }

        // Take only the first whitespace-delimited version token
        int spaceIdx = s.IndexOfAny([' ', '\t', '\r', '\n']);
        if (spaceIdx > 0) s = s[..spaceIdx];

        // Compact FFmpeg nightly git tags ("N-129927-g09108af8f4-20261212" -> "N-129927")
        if (s.StartsWith("N-", StringComparison.OrdinalIgnoreCase))
        {
            int secondDash = s.IndexOf('-', 2);
            if (secondDash > 2) s = s[..secondDash];
        }
        else
        {
            // Compact Gyan/BtbN build suffixes ("7.1.1-essentials_build-www.gyan.dev" -> "7.1.1")
            int dashIdx = s.IndexOf('-');
            if (dashIdx > 0) s = s[..dashIdx];
        }

        if (s.Length > 14) s = s[..14];
        return string.IsNullOrWhiteSpace(s) ? fallback : s;
    }

    [GeneratedRegex(@"https?://[^\s""'<>]+", RegexOptions.IgnoreCase)]
    private static partial Regex HttpUrlRegex();
}
