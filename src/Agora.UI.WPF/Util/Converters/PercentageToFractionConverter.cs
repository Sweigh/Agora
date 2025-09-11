using System;
using System.Globalization;
using System.Windows.Data;

namespace Agora.UI.WPF.Util.Converters;

/// <summary>
/// Converts percentage value (0-100) to fraction (0.0-1.0) for gradient stops
/// </summary>
public sealed class PercentageToFractionConverter : IValueConverter
{
    public object Convert(object value, Type targetType, object parameter, CultureInfo culture)
    {
        if (value is double percentage)
        {
            // Convert percentage (0-100) to fraction (0.0-1.0)
            return Math.Max(0.0, Math.Min(1.0, percentage / 100.0));
        }
        return 0.0;
    }

    public object ConvertBack(object value, Type targetType, object parameter, CultureInfo culture)
    {
        throw new NotImplementedException();
    }
}