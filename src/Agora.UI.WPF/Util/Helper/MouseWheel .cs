using System;
using System.Windows.Markup;
using Agora.Library.Models.Enums;

namespace Agora.UI.WPF.Util.Helper;

/// <summary>Helper class used by XAML view.</summary>
public class MouseWheel : MarkupExtension
{
    public MouseWheelDirection Direction { get; set; }
    public ModifierKey Key { get; set; }

    public MouseWheel()
    {
        Key = ModifierKey.None;
        Direction = MouseWheelDirection.Down;
    }

    public override object ProvideValue(IServiceProvider serviceProvider)
    {
        return new MouseWheelGesture(Key, Direction);
    }
}


