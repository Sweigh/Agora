using System;

namespace Agora.UI.Blazor.Services;

/// <summary>
/// Dialog service interface for Blazor Hybrid.
/// Dialogs are shown as modal overlays in the Blazor UI.
/// </summary>
public interface IDialogService
{
    void ShowDialog(string dialogName, object dataContext);
    void CloseDialog();
}

/// <summary>
/// Dialog service for managing modal dialogs in Blazor.
/// </summary>
public class BlazorDialogService : IDialogService
{
    public event Action<string, object> OnDialogRequested;
    public event Action OnDialogClosed;

    public string CurrentDialog { get; private set; }
    public object CurrentDataContext { get; private set; }
    public bool IsDialogOpen => !string.IsNullOrEmpty(CurrentDialog);

    public void ShowDialog(string dialogName, object dataContext)
    {
        CurrentDialog = dialogName;
        CurrentDataContext = dataContext;
        OnDialogRequested?.Invoke(dialogName, dataContext);
    }

    public void CloseDialog()
    {
        CurrentDialog = null;
        CurrentDataContext = null;
        OnDialogClosed?.Invoke();
    }
}
