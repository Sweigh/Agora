using System;
using System.Globalization;
using System.Windows.Data;

namespace Agora.UI.WPF.Util.Converters;

/// <summary>
/// Converter that determines if the refresh button should be enabled based on freeze state and rate limit restrictions.
/// </summary>
public sealed class RefreshButtonEnabledConverter : IMultiValueConverter
{
    public RefreshButtonEnabledConverter()
    {
        System.Diagnostics.PresentationTraceSources.DataBindingSource.Switch.Level = System.Diagnostics.SourceLevels.Critical;
    }

    public object Convert(object[] values, Type targetType, object parameter, CultureInfo culture)
    {
        if (values == null || values.Length < 2)
            return false;

        // First value should be Form.Freeze (bool)
        bool isFrozen = values[0] is bool freeze && freeze;
        
        // Second value should be Form.IsRateLimitRestricted (bool)
        bool isRateLimitRestricted = values[1] is bool restricted && restricted;

        // Button is enabled when NOT frozen AND NOT rate limit restricted
        return !isFrozen && !isRateLimitRestricted;
    }

    public object[] ConvertBack(object value, Type[] targetTypes, object parameter, CultureInfo culture)
    {
        throw new NotImplementedException();
    }
}