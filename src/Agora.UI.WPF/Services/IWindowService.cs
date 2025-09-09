using Agora.UI.WPF.Views;

namespace Agora.UI.WPF.Services;

public interface IWindowService
{
    public void CreateWindow<T>(object DataContext, bool show) where T : ViewBase, new();
}
