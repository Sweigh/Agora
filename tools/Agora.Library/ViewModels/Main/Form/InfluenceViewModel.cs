using CommunityToolkit.Mvvm.ComponentModel;
using System.Collections.Generic;
using Agora.Library.Shared;

namespace Agora.Library.ViewModels.Main.Form;

public sealed partial class InfluenceViewModel : ViewModelBase
{
    // Detection flags - set when influence is detected, never toggled
    [ObservableProperty]
    private bool shaper;

    [ObservableProperty]
    private bool elder;

    [ObservableProperty]
    private bool crusader;

    [ObservableProperty]
    private bool redeemer;

    [ObservableProperty]
    private bool hunter;

    [ObservableProperty]
    private bool warlord;

    [ObservableProperty]
    private bool searingExarch;

    [ObservableProperty]
    private bool eaterOfWorlds;

    // Selection flags - toggled by user to include/exclude from search
    [ObservableProperty]
    private bool shaperSelected;

    [ObservableProperty]
    private bool elderSelected;

    [ObservableProperty]
    private bool crusaderSelected;

    [ObservableProperty]
    private bool redeemerSelected;

    [ObservableProperty]
    private bool hunterSelected;

    [ObservableProperty]
    private bool warlordSelected;

    [ObservableProperty]
    private bool searingExarchSelected;

    [ObservableProperty]
    private bool eaterOfWorldsSelected;

    [ObservableProperty]
    private string shaperText = Resources.Resources.Main037_Shaper;

    [ObservableProperty]
    private string elderText = Resources.Resources.Main038_Elder;

    [ObservableProperty]
    private string crusaderText = Resources.Resources.Main039_Crusader;

    [ObservableProperty]
    private string redeemerText = Resources.Resources.Main040_Redeemer;

    [ObservableProperty]
    private string hunterText = Resources.Resources.Main041_Hunter;

    [ObservableProperty]
    private string warlordText = Resources.Resources.Main042_Warlord;

    [ObservableProperty]
    private string searingExarchText = "Searing Exarch";

    [ObservableProperty]
    private string eaterOfWorldsText = "Eater of Worlds";

    internal string GetSate(string delimiter)
    {
        string influences = string.Empty;
        foreach (var inf in GetDictionary())
        {
            if (inf.Value)
            {
                if (influences.Length > 0) influences += delimiter;
                influences += inf.Key;
            }
        }
        return influences;
    }

    private Dictionary<string, bool> GetDictionary()
    {
        // Use Selected properties for search query building
        return new Dictionary<string, bool>()
        {
            { ShaperText, ShaperSelected },
            { ElderText, ElderSelected },
            { CrusaderText, CrusaderSelected },
            { RedeemerText, RedeemerSelected },
            { WarlordText, WarlordSelected },
            { HunterText, HunterSelected },
            { SearingExarchText, SearingExarchSelected },
            { EaterOfWorldsText, EaterOfWorldsSelected }
        };
    }

    internal void SetInfluences(Dictionary<string,string> listOptions)
    {
        ShaperText = Resources.Resources.Main037_Shaper;
        ElderText = Resources.Resources.Main038_Elder;
        CrusaderText = Resources.Resources.Main039_Crusader;
        RedeemerText = Resources.Resources.Main040_Redeemer;
        HunterText = Resources.Resources.Main041_Hunter;
        WarlordText = Resources.Resources.Main042_Warlord;
        SearingExarchText = "Searing Exarch";
        EaterOfWorldsText = "Eater of Worlds";

        // Set detection flags (these stay constant after parsing)
        Shaper = listOptions.GetValueOrDefault(Resources.Resources.General041_Shaper) is Strings.TrueOption;
        Elder = listOptions.GetValueOrDefault(Resources.Resources.General042_Elder) is Strings.TrueOption;
        Crusader = listOptions.GetValueOrDefault(Resources.Resources.General043_Crusader) is Strings.TrueOption;
        Redeemer = listOptions.GetValueOrDefault(Resources.Resources.General044_Redeemer) is Strings.TrueOption;
        Hunter = listOptions.GetValueOrDefault(Resources.Resources.General045_Hunter) is Strings.TrueOption;
        Warlord = listOptions.GetValueOrDefault(Resources.Resources.General046_Warlord) is Strings.TrueOption;
        SearingExarch = listOptions.GetValueOrDefault("Searing Exarch Item") is Strings.TrueOption;
        EaterOfWorlds = listOptions.GetValueOrDefault("Eater of Worlds Item") is Strings.TrueOption;

        // Initialize selection flags to match detection (user can toggle these)
        ShaperSelected = Shaper;
        ElderSelected = Elder;
        CrusaderSelected = Crusader;
        RedeemerSelected = Redeemer;
        HunterSelected = Hunter;
        WarlordSelected = Warlord;
        SearingExarchSelected = SearingExarch;
        EaterOfWorldsSelected = EaterOfWorlds;
    }

    /// <summary>
    /// Returns true if any influence is active
    /// </summary>
    public bool HasAnyInfluence()
    {
        return Shaper || Elder || Crusader || Redeemer || Hunter || Warlord || SearingExarch || EaterOfWorlds;
    }

    /// <summary>
    /// Clears all influence flags to initial state.
    /// </summary>
    internal void Clear()
    {
        Shaper = false;
        Elder = false;
        Crusader = false;
        Redeemer = false;
        Hunter = false;
        Warlord = false;
        SearingExarch = false;
        EaterOfWorlds = false;

        ShaperSelected = false;
        ElderSelected = false;
        CrusaderSelected = false;
        RedeemerSelected = false;
        HunterSelected = false;
        WarlordSelected = false;
        SearingExarchSelected = false;
        EaterOfWorldsSelected = false;
    }
}
