using CommunityToolkit.Mvvm.ComponentModel;

namespace Agora.Library.ViewModels;

/// <summary>ViewModel for the splash screen with dynamic status updates.</summary>
public sealed partial class SplashViewModel : ViewModelBase
{
    [ObservableProperty]
    private string statusText = "Preparing to launch...";

    public void UpdateStatus(string status)
    {
        StatusText = status;
    }
}
