using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using Microsoft.Extensions.DependencyInjection;
using System;
using Agora.Library.Models;
using Agora.Library.Models.Collections;
using Agora.Library.Models.Enums;
using Agora.Library.Models.Serializable;
using Agora.Library.Services;
using Agora.Library.Services.Interface;
using Agora.Library.Shared;

namespace Agora.Library.ViewModels;

public sealed partial class StartViewModel : ViewModelBase
{
    private static IServiceProvider _serviceProvider;
    //property
    [ObservableProperty]
    private AsyncObservableCollection<Language> language = new();

    [ObservableProperty]
    private int languageIndex;

    [ObservableProperty]
    private int gameIndex;

    [ObservableProperty]
    private double viewScale;

    //member
    private ConfigData Config { get; set; }
    private string ConfigBackup { get; set; }

    public StartViewModel(IServiceProvider serviceProvider)
    {
        _serviceProvider = serviceProvider;
        var dm = _serviceProvider.GetRequiredService<DataManagerService>();
        ViewScale = dm.Config.Options.Scale;
        ConfigBackup = dm.LoadConfiguration(Strings.File.Config);
        Config = Json.Deserialize<ConfigData>(ConfigBackup);

        // English only - other languages removed
        Language = new()
        {
            new(Lang.English, "English")
        };
        LanguageIndex = 0; // Always English
        GameIndex = Config.Options.GameVersion;

        System.Threading.Thread.CurrentThread.CurrentUICulture = System.Globalization.CultureInfo.InstalledUICulture;
        TranslationViewModel.Instance.CurrentCulture = System.Globalization.CultureInfo.InstalledUICulture;
    }

    [RelayCommand]
    private void CloseStart(object commandParameter)
    {
        if (commandParameter is IViewBase view)
        {
            UpdateLanguage(null);
            view.Close();
        }
    }

    [RelayCommand]
    private void UpdateLanguage(object commandParameter)
    {
        Config.Options.Language = LanguageIndex;

        System.Globalization.CultureInfo cultureRefresh = System.Globalization.CultureInfo.CreateSpecificCulture(Strings.Culture[Config.Options.Language]);
        System.Threading.Thread.CurrentThread.CurrentUICulture = cultureRefresh;
        TranslationViewModel.Instance.CurrentCulture = cultureRefresh;

        UpdateConfig();
    }

    [RelayCommand]
    private void UpdateGameVersion(object commandParameter)
    {
        Config.Options.GameVersion = GameIndex;
        UpdateConfig();
    }

    private void UpdateConfig()
    {
        string configToSave = Json.Serialize<ConfigData>(Config);
        var dm = _serviceProvider.GetRequiredService<DataManagerService>();
        dm.SaveConfiguration(configToSave);
        dm.TryInit();
    }
}
