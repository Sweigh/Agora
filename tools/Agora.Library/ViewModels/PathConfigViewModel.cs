using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using Microsoft.Extensions.DependencyInjection;
using System;
using Agora.Library.Models.Serializable;
using Agora.Library.Services;
using Agora.Library.Services.Interface;
using Agora.Library.Shared;

namespace Agora.Library.ViewModels;

/// <summary>
/// ViewModel for the initial path configuration dialog.
/// Shown on first launch when no game paths are configured.
/// </summary>
public sealed partial class PathConfigViewModel : ViewModelBase
{
    private readonly IServiceProvider _serviceProvider;
    private readonly DataManagerService _dm;

    [ObservableProperty]
    private string poe1InstallPath = "";

    [ObservableProperty]
    private string poe2InstallPath = "";

    [ObservableProperty]
    private bool canContinue;

    [ObservableProperty]
    private double viewScale;

    private ConfigData Config { get; set; }

    public PathConfigViewModel(IServiceProvider serviceProvider)
    {
        _serviceProvider = serviceProvider;
        _dm = _serviceProvider.GetRequiredService<DataManagerService>();

        ViewScale = _dm.Config.Options.Scale;
        Config = _dm.Config;

        // Load existing paths if any
        Poe1InstallPath = Config.Options.Poe1InstallPath ?? "";
        Poe2InstallPath = Config.Options.Poe2InstallPath ?? "";

        ValidatePaths();
    }

    partial void OnPoe1InstallPathChanged(string value)
    {
        ValidatePaths();
    }

    partial void OnPoe2InstallPathChanged(string value)
    {
        ValidatePaths();
    }

    private void ValidatePaths()
    {
        CanContinue = !string.IsNullOrWhiteSpace(Poe1InstallPath)
                   || !string.IsNullOrWhiteSpace(Poe2InstallPath);
    }

    [RelayCommand]
    private void BrowsePoe1Path(object commandParameter)
    {
        var path = _serviceProvider.GetRequiredService<INavigationService>()
            .SelectFolder("Select PoE1 Installation Directory");
        if (!string.IsNullOrEmpty(path))
        {
            Poe1InstallPath = path;
        }
    }

    [RelayCommand]
    private void BrowsePoe2Path(object commandParameter)
    {
        var path = _serviceProvider.GetRequiredService<INavigationService>()
            .SelectFolder("Select PoE2 Installation Directory");
        if (!string.IsNullOrEmpty(path))
        {
            Poe2InstallPath = path;
        }
    }

    [RelayCommand]
    private void Continue(object commandParameter)
    {
        if (!CanContinue)
            return;

        // Save paths to config
        Config.Options.Poe1InstallPath = Poe1InstallPath ?? "";
        Config.Options.Poe2InstallPath = Poe2InstallPath ?? "";

        // Determine default game version based on configured paths
        if (!string.IsNullOrEmpty(Poe2InstallPath) && string.IsNullOrEmpty(Poe1InstallPath))
        {
            Config.Options.GameVersion = 1; // Only PoE2 configured
        }
        else
        {
            Config.Options.GameVersion = 0; // PoE1 configured (or both)
        }

        // Save configuration
        string configToSave = Json.Serialize<ConfigData>(Config);
        _dm.SaveConfiguration(configToSave);

        // Close the dialog
        if (commandParameter is IViewBase view)
        {
            view.Close();
        }
    }
}
