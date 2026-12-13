using System.Globalization;
using Avalonia.Data.Converters;
using Avalonia.Media;

namespace MinDownloader.App.ViewModels;

public sealed class StringEqualsConverter : IValueConverter
{
    public static StringEqualsConverter Instance { get; } = new();

    public object Convert(object? value, Type targetType, object? parameter, CultureInfo culture)
        => string.Equals(value?.ToString(), parameter?.ToString(), StringComparison.OrdinalIgnoreCase);

    public object ConvertBack(object? value, Type targetType, object? parameter, CultureInfo culture)
        => throw new NotSupportedException();
}

public sealed class BoolToAccentBrushConverter : IValueConverter
{
    public static BoolToAccentBrushConverter Instance { get; } = new();
    private static readonly IBrush ActiveBrush = new SolidColorBrush(Color.Parse("#D97706"));
    private static readonly IBrush MutedBrush = new SolidColorBrush(Color.Parse("#64748B"));

    public object Convert(object? value, Type targetType, object? parameter, CultureInfo culture)
        => value is true ? ActiveBrush : MutedBrush;

    public object ConvertBack(object? value, Type targetType, object? parameter, CultureInfo culture)
        => throw new NotSupportedException();
}

public sealed class BoolToSuccessBrushConverter : IValueConverter
{
    public static BoolToSuccessBrushConverter Instance { get; } = new();
    private static readonly IBrush OnBrush = new SolidColorBrush(Color.Parse("#10B981"));
    private static readonly IBrush OffBrush = new SolidColorBrush(Color.Parse("#EF4444"));

    public object Convert(object? value, Type targetType, object? parameter, CultureInfo culture)
        => value is true ? OnBrush : OffBrush;

    public object ConvertBack(object? value, Type targetType, object? parameter, CultureInfo culture)
        => throw new NotSupportedException();
}

public sealed class BoolToDangerOrAccentConverter : IValueConverter
{
    public static BoolToDangerOrAccentConverter Instance { get; } = new();
    private static readonly IBrush ErrorBrush = new SolidColorBrush(Color.Parse("#DC2626"));
    private static readonly IBrush OkBrush = new SolidColorBrush(Color.Parse("#2563EB"));

    public object Convert(object? value, Type targetType, object? parameter, CultureInfo culture)
        => value is true ? ErrorBrush : OkBrush;

    public object ConvertBack(object? value, Type targetType, object? parameter, CultureInfo culture)
        => throw new NotSupportedException();
}
