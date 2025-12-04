using System;

namespace Agora.UI.Blazor.Services;

/// <summary>
/// Window service interface for Blazor Hybrid.
/// In Blazor, "windows" are represented as overlay panels within the main window.
/// </summary>
public interface IWindowService
{
    void ShowPanel(string panelName, object dataContext);
    void ClosePanel(string panelName);
}

/// <summary>
/// Window service for managing overlay panels in Blazor.
/// </summary>
public class BlazorWindowService : IWindowService
{
    public event Action<string, object> OnPanelRequested;
    public event Action<string> OnPanelClosed;

    public void ShowPanel(string panelName, object dataContext)
    {
        OnPanelRequested?.Invoke(panelName, dataContext);
    }

    public void ClosePanel(string panelName)
    {
        OnPanelClosed?.Invoke(panelName);
    }
}
