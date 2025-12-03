using System;
using System.Globalization;
using System.Windows.Data;
using System.Windows.Media;

namespace Agora.UI.WPF.Util.Converters;

/// <summary>
/// Converts PoE item FrameType to corresponding color brush.
/// </summary>
public sealed class FrameTypeColorConverter : IValueConverter
{
    // Cached frozen brushes for performance
    private static readonly SolidColorBrush NormalBrush;
    private static readonly SolidColorBrush MagicBrush;
    private static readonly SolidColorBrush RareBrush;
    private static readonly SolidColorBrush UniqueBrush;
    private static readonly SolidColorBrush DefaultBrush;

    static FrameTypeColorConverter()
    {
        NormalBrush = new SolidColorBrush(Color.FromRgb(0xC8, 0xC8, 0xC8));
        NormalBrush.Freeze();

        MagicBrush = new SolidColorBrush(Color.FromRgb(0x88, 0x88, 0xFF));
        MagicBrush.Freeze();

        RareBrush = new SolidColorBrush(Color.FromRgb(0xFF, 0xFF, 0x77));
        RareBrush.Freeze();

        UniqueBrush = new SolidColorBrush(Color.FromRgb(0xAF, 0x60, 0x25));
        UniqueBrush.Freeze();

        DefaultBrush = NormalBrush;
    }

    public object Convert(object value, Type targetType, object parameter, CultureInfo culture)
    {
        if (value is int frameType)
        {
            return frameType switch
            {
                0 => NormalBrush,  // Normal
                1 => MagicBrush,   // Magic
                2 => RareBrush,    // Rare
                3 => UniqueBrush,  // Unique
                _ => DefaultBrush
            };
        }
        return DefaultBrush;
    }

    public object ConvertBack(object value, Type targetType, object parameter, CultureInfo culture)
    {
        throw new NotImplementedException();
    }
}
