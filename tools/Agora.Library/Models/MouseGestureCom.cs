using CommunityToolkit.Mvvm.Input;
using Agora.Library.Models.Enums;

namespace Agora.Library.Models;

public sealed class MouseGestureCom(IRelayCommand command, ModifierKey modifier, MouseWheelDirection direction)
{
    public IRelayCommand Command { get; set; } = command;
    public ModifierKey Modifier { get; set; } = modifier;
    public MouseWheelDirection Direction { get; set; } = direction;
}
