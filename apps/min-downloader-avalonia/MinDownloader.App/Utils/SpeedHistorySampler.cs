namespace MinDownloader.App.Utils;

/// <summary>
/// Time-aligned real-time throughput sampler (default: 60 buckets × 1000ms = exact 60 seconds).
/// Eliminates telemetry-vs-tick aliasing flat plateaus while keeping the leading live point
/// responsive on every incoming telemetry frame.
/// </summary>
public sealed class SpeedHistorySampler
{
    private readonly double[] _buckets;
    private readonly long _bucketIntervalMs;
    private long _bucketStartMs;
    private double _bucketSumMbps;
    private int _bucketCount;
    private bool _initialized;

    public int Capacity => _buckets.Length;

    public SpeedHistorySampler(int capacity = 60, long bucketIntervalMs = 1000)
    {
        _buckets = new double[Math.Max(2, capacity)];
        _bucketIntervalMs = Math.Max(100, bucketIntervalMs);
    }

    public double[] Record(ulong speedBps, long nowMs)
    {
        double mbps = speedBps / (1024.0 * 1024.0);
        if (!_initialized)
        {
            _initialized = true;
            _bucketStartMs = nowMs;
            _bucketSumMbps = mbps;
            _bucketCount = 1;
            _buckets[^1] = mbps;
            return Snapshot();
        }

        long elapsed = nowMs - _bucketStartMs;
        if (elapsed >= _bucketIntervalMs)
        {
            double finalizedAvg = _bucketCount > 0 ? _bucketSumMbps / _bucketCount : _buckets[^1];
            long steps = Math.Clamp(elapsed / _bucketIntervalMs, 1, _buckets.Length);

            _buckets[^1] = finalizedAvg;
            for (long s = 0; s < steps; s++)
            {
                Array.Copy(_buckets, 1, _buckets, 0, _buckets.Length - 1);
                _buckets[^1] = s == steps - 1 ? mbps : finalizedAvg;
            }

            _bucketStartMs += steps * _bucketIntervalMs;
            _bucketSumMbps = mbps;
            _bucketCount = 1;
        }
        else
        {
            _bucketSumMbps += mbps;
            _bucketCount++;
            _buckets[^1] = _bucketSumMbps / _bucketCount;
        }

        return Snapshot();
    }

    public double[] Seed(IReadOnlyList<double> values, long nowMs)
    {
        Array.Clear(_buckets);
        int count = Math.Min(values.Count, _buckets.Length);
        int dstStart = _buckets.Length - count;
        int srcStart = values.Count - count;
        for (int i = 0; i < count; i++)
        {
            _buckets[dstStart + i] = values[srcStart + i];
        }
        _initialized = true;
        _bucketStartMs = nowMs;
        _bucketSumMbps = _buckets[^1];
        _bucketCount = 1;
        return Snapshot();
    }

    public double[] Snapshot() => (double[])_buckets.Clone();
}
