using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using Microsoft.Extensions.DependencyInjection;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;
using Agora.Library.Models.Collections;
using Agora.Library.Models.Enums;
using Agora.Library.Models.Serializable;
using Agora.Library.Services;
using Agora.Library.Shared;

namespace Agora.Library.ViewModels;

public sealed partial class EditorViewModel : ViewModelBase
{
    private static IServiceProvider _serviceProvider;
    private readonly DataManagerService _dm;

    [ObservableProperty]
    private AsyncObservableCollection<EditorWaystoneModViewModel> dangerousMods = new();

    [ObservableProperty]
    private AsyncObservableCollection<EditorWaystoneModViewModel> filteredDangerousMods = new();

    [ObservableProperty]
    private string dangerousModSearchField = string.Empty;

    [ObservableProperty]
    private AsyncObservableCollection<ConfigMods> rareMods = new();

    [ObservableProperty]
    private AsyncObservableCollection<EditorWaystoneModViewModel> poe2WaystoneMods = new();

    [ObservableProperty]
    private AsyncObservableCollection<EditorWaystoneModViewModel> filteredPoe2WaystoneMods = new();

    [ObservableProperty]
    private string waystoneModSearchField = string.Empty;

    [ObservableProperty]
    private AsyncObservableCollection<ModOption> parser = new();

    [ObservableProperty]
    private AsyncObservableCollection<EditorModViewModel> filter = new();

    [ObservableProperty]
    private AsyncObservableCollection<EditorModViewModel> duplicate = new();

    [ObservableProperty]
    private string configLocation;

    [ObservableProperty]
    private string parserLocation;

    [ObservableProperty]
    private string filterLocation;

    [ObservableProperty]
    private string searchField;

    [ObservableProperty]
    private double viewScale;

    public EditorViewModel(IServiceProvider serviceProvider)
    {
        _serviceProvider = serviceProvider;
        _dm = _serviceProvider.GetRequiredService<DataManagerService>();
        ViewScale = _dm.Config.Options.Scale;
        string dataPath = System.IO.Path.GetFullPath("Data\\");
        
        StringBuilder sb = new(dataPath);
        sb.Append("Lang\\")
          .Append(Strings.Culture[_dm.Config.Options.Language])
          .Append("\\");

        // Config is stored in AppData to persist across updates
        var appData = Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData);
        ConfigLocation = System.IO.Path.Combine(appData, "Agora", Strings.File.Config);
        ParserLocation = sb.ToString() + Strings.File.ParsingRules;
        FilterLocation = sb.ToString() + Strings.File.Filters;

        InitVm(null);
    }

    [RelayCommand]
    private async Task SaveChanges(object commandParameter)
    {
        _dm.Parser.Mods = [.. Parser.Where(x => x.Replace is "equals" or "contains" && x.Old.Length > 0 && x.New.Length > 0)];
        string fileToSave = Json.Serialize<ParserData>(_dm.Parser);
        await _dm.SaveFileAsync(fileToSave, ParserLocation);

        _dm.Config.DangerousMapMods = [.. DangerousMods
            .Where(x => !string.IsNullOrEmpty(x.Id) && x.Tier != ModHighlightTier.None)
            .Select(x => new TieredModConfig { Id = x.Id, Text = x.Text, Tier = x.Tier })];
        _dm.Config.RareItemMods = [.. RareMods.Where(x => x.Id.Length > 0 && x.Id.Contain("stat_"))];
        _dm.Config.Poe2WaystoneMods = [.. Poe2WaystoneMods
            .Where(x => !string.IsNullOrEmpty(x.Id) && x.Tier != ModHighlightTier.None)
            .Select(x => new TieredModConfig { Id = x.Id, Text = x.Text, Tier = x.Tier })];
        fileToSave = Json.Serialize<ConfigData>(_dm.Config);
        await _dm.SaveFileAsync(fileToSave, ConfigLocation);
    }

    [RelayCommand]
    private void InitVm(object commandParameter)
    {
        Parser.Clear();
        foreach (var modOption in _dm.Parser.Mods)
        {
            Parser.Add(new()
            {
                Id = modOption.Id,
                New = modOption.New,
                Old = modOption.Old,
                Replace = modOption.Replace,
                Stat = modOption.Stat
            });
        }
        SearchField = string.Empty;
        Filter.Clear();

        // Load ALL map mods from filter data and merge with saved tier preferences
        DangerousMods.Clear();
        DangerousModSearchField = string.Empty;

        // Build lookup of saved mods by stat ID
        var savedMapMods = new Dictionary<string, TieredModConfig>(StringComparer.OrdinalIgnoreCase);
        // Also build a text-based lookup for fallback matching
        var savedMapModsByText = new Dictionary<string, TieredModConfig>(StringComparer.OrdinalIgnoreCase);
        if (_dm.Config.DangerousMapMods is not null)
        {
            foreach (var saved in _dm.Config.DangerousMapMods)
            {
                if (!string.IsNullOrEmpty(saved.Id))
                {
                    var key = saved.Id.StartsWith("stat_", StringComparison.OrdinalIgnoreCase)
                        ? saved.Id.Substring(5)
                        : saved.Id;
                    savedMapMods[key] = saved;
                }
                // Also add to text lookup (normalized)
                if (!string.IsNullOrEmpty(saved.Text))
                {
                    var normalizedText = NormalizeModText(saved.Text);
                    if (!savedMapModsByText.ContainsKey(normalizedText))
                    {
                        savedMapModsByText[normalizedText] = saved;
                    }
                }
            }
        }

        // Load all explicit mods from filter data (same source as waystone mods)
        if (_dm.Filter?.Result is not null)
        {
            var allMapMods = _dm.Filter.Result
                .Where(r => r.Label?.Contains("Explicit", StringComparison.OrdinalIgnoreCase) == true)
                .SelectMany(r => r.Entries ?? Array.Empty<FilterResultEntrie>())
                .Where(e => !string.IsNullOrEmpty(e.ID) && !string.IsNullOrEmpty(e.Text))
                .DistinctBy(e => e.ID)
                .OrderBy(e => e.Text);

            foreach (var mod in allMapMods)
            {
                var statId = mod.ID.Contains('.') ? mod.ID.Split('.')[1] : mod.ID;
                var statIdKey = statId.StartsWith("stat_", StringComparison.OrdinalIgnoreCase)
                    ? statId.Substring(5)
                    : statId;

                // Try stat ID lookup first, then fall back to text-based lookup
                ModHighlightTier tier = ModHighlightTier.None;
                if (savedMapMods.TryGetValue(statIdKey, out var saved))
                {
                    tier = saved.Tier;
                }
                else
                {
                    // Fallback: try text-based lookup
                    var normalizedText = NormalizeModText(mod.Text);
                    if (savedMapModsByText.TryGetValue(normalizedText, out var savedByText))
                    {
                        tier = savedByText.Tier;
                    }
                }

                var vm = new EditorWaystoneModViewModel
                {
                    Id = statId,
                    Text = mod.Text,
                    Tier = tier,
                    TierChangedCallback = AutoSaveDangerousMods
                };
                DangerousMods.Add(vm);
            }
        }

        FilterDangerousMods();

        RareMods.Clear();
        foreach (var modOption in _dm.Config.RareItemMods)
        {
            RareMods.Add(new()
            {
                Id = modOption.Id,
                Text = modOption.Text
            });
        }

        // Load ALL waystone mods from filter data and merge with saved tier preferences
        Poe2WaystoneMods.Clear();
        WaystoneModSearchField = string.Empty;

        // Build lookup of saved mods by stat ID
        var savedMods = new Dictionary<string, TieredModConfig>(StringComparer.OrdinalIgnoreCase);
        // Also build a text-based lookup for fallback matching
        var savedModsByText = new Dictionary<string, TieredModConfig>(StringComparer.OrdinalIgnoreCase);
        if (_dm.Config.Poe2WaystoneMods is not null)
        {
            foreach (var saved in _dm.Config.Poe2WaystoneMods)
            {
                if (!string.IsNullOrEmpty(saved.Id))
                {
                    // Store by stat ID (without "stat_" prefix if present)
                    var key = saved.Id.StartsWith("stat_", StringComparison.OrdinalIgnoreCase)
                        ? saved.Id.Substring(5)
                        : saved.Id;
                    savedMods[key] = saved;
                }
                // Also add to text lookup (normalized)
                if (!string.IsNullOrEmpty(saved.Text))
                {
                    var normalizedText = NormalizeModText(saved.Text);
                    if (!savedModsByText.ContainsKey(normalizedText))
                    {
                        savedModsByText[normalizedText] = saved;
                    }
                }
            }
        }

        // Load all explicit mods from filter data
        if (_dm.Filter?.Result is not null)
        {
            var allMods = _dm.Filter.Result
                .Where(r => r.Label?.Contains("Explicit", StringComparison.OrdinalIgnoreCase) == true)
                .SelectMany(r => r.Entries ?? Array.Empty<FilterResultEntrie>())
                .Where(e => !string.IsNullOrEmpty(e.ID) && !string.IsNullOrEmpty(e.Text))
                .DistinctBy(e => e.ID)
                .OrderBy(e => e.Text);

            foreach (var mod in allMods)
            {
                // Extract stat ID (e.g., "explicit.stat_123456" -> "stat_123456")
                var statId = mod.ID.Contains('.') ? mod.ID.Split('.')[1] : mod.ID;
                var statIdKey = statId.StartsWith("stat_", StringComparison.OrdinalIgnoreCase)
                    ? statId.Substring(5)
                    : statId;

                // Try stat ID lookup first, then fall back to text-based lookup
                ModHighlightTier tier = ModHighlightTier.None;
                if (savedMods.TryGetValue(statIdKey, out var saved))
                {
                    tier = saved.Tier;
                }
                else
                {
                    // Fallback: try text-based lookup
                    var normalizedText = NormalizeModText(mod.Text);
                    if (savedModsByText.TryGetValue(normalizedText, out var savedByText))
                    {
                        tier = savedByText.Tier;
                    }
                }

                var vm = new EditorWaystoneModViewModel
                {
                    Id = statId,
                    Text = mod.Text,
                    Tier = tier,
                    TierChangedCallback = AutoSaveWaystoneMods
                };
                Poe2WaystoneMods.Add(vm);
            }
        }

        FilterWaystoneMods();
    }

    [RelayCommand]
    private void SearchFilter(object commandParameter)
    {
        Filter.Clear();
        var search = SearchField.Length > 0;
        if (!search)
        {
            return;
        }

        var entrieMatches = _dm.Filter.Result.SelectMany(result => result.Entries)
            .Where(e => e.Text.Contain(SearchField));
        if (entrieMatches is not null)
        {
            int nb = 0;
            foreach (var match in entrieMatches)
            {
                Filter.Add(new()
                {
                    Num = nb,
                    Id = match.ID,
                    Type = match.Type,
                    Text = match.Text
                });
                nb++;
            }
        }
    }

    [RelayCommand]
    private void ShowDuplicates(object commandParameter)
    {
        Duplicate.Clear();

        var filter = _dm.Filter.Result.SelectMany(result => result.Entries);
        if (!filter.Any())
        {
            return;
        }
        foreach (var entrie in filter)
        {
            if (Duplicate.Where(x => x.Id == entrie.ID).Any())
            {
                continue;
            }
            var duplicate = filter.Where(result => !result.ID.Equal(entrie.ID)
                  && result.Text.Equal(entrie.Text) && result.Type.Equal(entrie.Type));
            if (!duplicate.Any())
            {
                continue;
            }

            int nb = 0;
            Duplicate.Add(new()
            {
                Num = nb,
                Id = entrie.ID,
                Type = entrie.Type,
                Text = entrie.Text
            });

            foreach (var match in duplicate)
            {
                nb++;
                Duplicate.Add(new()
                {
                    Num = nb,
                    Id = match.ID,
                    Type = match.Type,
                    Text = match.Text
                });
            }
        }
    }

    [RelayCommand]
    private void FilterWaystoneMods()
    {
        FilteredPoe2WaystoneMods.Clear();
        var search = WaystoneModSearchField?.Trim() ?? string.Empty;

        var filtered = string.IsNullOrEmpty(search)
            ? Poe2WaystoneMods
            : Poe2WaystoneMods.Where(m =>
                m.Text?.Contains(search, StringComparison.OrdinalIgnoreCase) == true ||
                m.Id?.Contains(search, StringComparison.OrdinalIgnoreCase) == true);

        foreach (var mod in filtered)
        {
            FilteredPoe2WaystoneMods.Add(mod);
        }
    }

    partial void OnWaystoneModSearchFieldChanged(string value)
    {
        FilterWaystoneMods();
    }

    [RelayCommand]
    private void FilterDangerousMods()
    {
        FilteredDangerousMods.Clear();
        var search = DangerousModSearchField?.Trim() ?? string.Empty;

        var filtered = string.IsNullOrEmpty(search)
            ? DangerousMods
            : DangerousMods.Where(m =>
                m.Text?.Contains(search, StringComparison.OrdinalIgnoreCase) == true ||
                m.Id?.Contains(search, StringComparison.OrdinalIgnoreCase) == true);

        foreach (var mod in filtered)
        {
            FilteredDangerousMods.Add(mod);
        }
    }

    partial void OnDangerousModSearchFieldChanged(string value)
    {
        FilterDangerousMods();
    }

    /// <summary>
    /// Reloads PoE1 Map mods from config to refresh tier values.
    /// Called when the PoE1 Map Mods tab is selected.
    /// </summary>
    public void ReloadDangerousMapMods()
    {
        DangerousMods.Clear();
        DangerousModSearchField = string.Empty;

        // Build lookup of saved mods by stat ID
        var savedMapMods = new Dictionary<string, TieredModConfig>(StringComparer.OrdinalIgnoreCase);
        // Also build a text-based lookup for fallback matching
        var savedMapModsByText = new Dictionary<string, TieredModConfig>(StringComparer.OrdinalIgnoreCase);
        if (_dm.Config.DangerousMapMods is not null)
        {
            foreach (var saved in _dm.Config.DangerousMapMods)
            {
                if (!string.IsNullOrEmpty(saved.Id))
                {
                    var key = saved.Id.StartsWith("stat_", StringComparison.OrdinalIgnoreCase)
                        ? saved.Id.Substring(5)
                        : saved.Id;
                    savedMapMods[key] = saved;
                }
                // Also add to text lookup (normalized)
                if (!string.IsNullOrEmpty(saved.Text))
                {
                    var normalizedText = NormalizeModText(saved.Text);
                    if (!savedMapModsByText.ContainsKey(normalizedText))
                    {
                        savedMapModsByText[normalizedText] = saved;
                    }
                }
            }
        }

        // Load all explicit mods from filter data and merge with saved tier preferences
        if (_dm.Filter?.Result is not null)
        {
            var allMapMods = _dm.Filter.Result
                .Where(r => r.Label?.Contains("Explicit", StringComparison.OrdinalIgnoreCase) == true)
                .SelectMany(r => r.Entries ?? Array.Empty<FilterResultEntrie>())
                .Where(e => !string.IsNullOrEmpty(e.ID) && !string.IsNullOrEmpty(e.Text))
                .DistinctBy(e => e.ID)
                .OrderBy(e => e.Text);

            foreach (var mod in allMapMods)
            {
                var statId = mod.ID.Contains('.') ? mod.ID.Split('.')[1] : mod.ID;
                var statIdKey = statId.StartsWith("stat_", StringComparison.OrdinalIgnoreCase)
                    ? statId.Substring(5)
                    : statId;

                // Try stat ID lookup first, then fall back to text-based lookup
                ModHighlightTier tier = ModHighlightTier.None;
                if (savedMapMods.TryGetValue(statIdKey, out var saved))
                {
                    tier = saved.Tier;
                }
                else
                {
                    // Fallback: try text-based lookup
                    var normalizedText = NormalizeModText(mod.Text);
                    if (savedMapModsByText.TryGetValue(normalizedText, out var savedByText))
                    {
                        tier = savedByText.Tier;
                    }
                }

                var vm = new EditorWaystoneModViewModel
                {
                    Id = statId,
                    Text = mod.Text,
                    Tier = tier,
                    TierChangedCallback = AutoSaveDangerousMods
                };
                DangerousMods.Add(vm);
            }
        }

        FilterDangerousMods();
    }

    /// <summary>
    /// Auto-saves dangerous map mods when a tier is changed.
    /// </summary>
    private async void AutoSaveDangerousMods()
    {
        _dm.Config.DangerousMapMods = [.. DangerousMods
            .Where(x => !string.IsNullOrEmpty(x.Id) && x.Tier != ModHighlightTier.None)
            .Select(x => new TieredModConfig { Id = x.Id, Text = x.Text, Tier = x.Tier })];

        var configJson = Json.Serialize<ConfigData>(_dm.Config);
        await _dm.SaveFileAsync(configJson, ConfigLocation);
    }

    /// <summary>
    /// Auto-saves waystone mods when a tier is changed.
    /// </summary>
    private async void AutoSaveWaystoneMods()
    {
        _dm.Config.Poe2WaystoneMods = [.. Poe2WaystoneMods
            .Where(x => !string.IsNullOrEmpty(x.Id) && x.Tier != ModHighlightTier.None)
            .Select(x => new TieredModConfig { Id = x.Id, Text = x.Text, Tier = x.Tier })];

        var configJson = Json.Serialize<ConfigData>(_dm.Config);
        await _dm.SaveFileAsync(configJson, ConfigLocation);
    }

    /// <summary>
    /// Normalizes mod text for comparison by replacing numbers with #.
    /// </summary>
    private static string NormalizeModText(string modText)
    {
        // Replace numbers (including ranges like 70-79) with #
        return RegexUtil.DecimalPattern().Replace(modText, "#");
    }
}
