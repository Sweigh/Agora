using Agora.UI.WPF.Views;

namespace Agora.UI.WPF.Services;

public interface IDialogService
{
    public void CreateDialog<T>(object DataContext) where T : ViewBase, new();
}
