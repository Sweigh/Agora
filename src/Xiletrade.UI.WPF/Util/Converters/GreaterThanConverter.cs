using System;
using System.Collections;
using System.Globalization;
using System.Windows.Data;

namespace Xiletrade.UI.WPF.Util.Converters;

public sealed class GreaterThanConverter : IValueConverter
{
    public int MaxValue { get; set; }

    public object Convert(object value, Type targetType, object parameter, CultureInfo culture)
    {
        // Support for the original MaxValue property usage
        if (MaxValue != 0 || parameter == null)
        {
            if (value is int integer)
            {
                return integer > MaxValue;
            }
            if (value is ICollection collection)
            {
                return collection.Count > MaxValue;
            }
        }
        
        // Support for parameter-based comparison (for rate limit UI)
        if (parameter != null)
        {
            if (value is double doubleValue)
            {
                if (double.TryParse(parameter.ToString(), out double threshold))
                {
                    return doubleValue > threshold;
                }
            }
            if (value is int intValue)
            {
                if (int.TryParse(parameter.ToString(), out int intThreshold))
                {
                    return intValue > intThreshold;
                }
            }
        }
        
        return value;
    }

    public object ConvertBack(object value, Type targetType, object parameter, CultureInfo culture)
    {
        throw new NotImplementedException();
    }
}
