using Agora.UI.WPF.Views;

namespace Agora.UI.WPF.Services;

internal class DialogService : IDialogService
{
    public void CreateDialog<T>(object DataContext) where T : ViewBase, new()
    {
        T window = new()
        {
            DataContext = DataContext
        };
        window.ShowDialog();
    }
}
