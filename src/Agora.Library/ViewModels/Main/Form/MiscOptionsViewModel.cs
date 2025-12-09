using CommunityToolkit.Mvvm.ComponentModel;
using Agora.Library.Models;
using Agora.Library.Models.Parser;
using Agora.Library.Shared;

namespace Agora.Library.ViewModels.Main.Form;

/// <summary>
/// ViewModel for misc trade filter options (fractured, veiled, crafted, etc.)
/// Separates detection (what item has) from selection (what to include in search).
/// </summary>
public sealed partial class MiscOptionsViewModel : ViewModelBase
{
    // === Detection flags - set when property is detected, never toggled ===

    [ObservableProperty]
    private bool fractured;

    [ObservableProperty]
    private bool veiled;

    [ObservableProperty]
    private bool crafted;

    [ObservableProperty]
    private bool identified;

    [ObservableProperty]
    private bool crucible;

    [ObservableProperty]
    private bool foulborn;

    [ObservableProperty]
    private bool foreseeing;

    [ObservableProperty]
    private bool scourged;

    [ObservableProperty]
    private bool foilVariant;

    [ObservableProperty]
    private bool alternateArt;

    [ObservableProperty]
    private bool transfigured;

    [ObservableProperty]
    private bool vaalGem;

    // === Selection flags - toggled by user to include/exclude from search ===

    [ObservableProperty]
    private bool fracturedSelected;

    [ObservableProperty]
    private bool veiledSelected;

    [ObservableProperty]
    private bool craftedSelected;

    [ObservableProperty]
    private bool identifiedSelected;

    [ObservableProperty]
    private bool crucibleSelected;

    [ObservableProperty]
    private bool foulbornSelected;

    [ObservableProperty]
    private bool foreseeingSelected;

    [ObservableProperty]
    private bool scourgedSelected;

    [ObservableProperty]
    private bool foilVariantSelected;

    [ObservableProperty]
    private bool alternateArtSelected;

    [ObservableProperty]
    private bool transfiguredSelected;

    [ObservableProperty]
    private bool vaalGemSelected;

    // === MinMax values ===

    [ObservableProperty]
    private double scourgeTierMin = ModFilter.EMPTYFIELD;

    [ObservableProperty]
    private double scourgeTierMax = ModFilter.EMPTYFIELD;

    [ObservableProperty]
    private double talismanTierMin = ModFilter.EMPTYFIELD;

    [ObservableProperty]
    private double talismanTierMax = ModFilter.EMPTYFIELD;

    [ObservableProperty]
    private double gemExperienceMin = ModFilter.EMPTYFIELD;

    [ObservableProperty]
    private double gemExperienceMax = ModFilter.EMPTYFIELD;

    // === MinMax enable checkboxes ===

    [ObservableProperty]
    private bool chkScourgeTier;

    [ObservableProperty]
    private bool chkTalismanTier;

    [ObservableProperty]
    private bool chkGemExperience;

    /// <summary>
    /// Sets misc options from item flags.
    /// </summary>
    internal void SetFromItemFlag(ItemFlag flag)
    {
        // Set detection flags
        Fractured = flag.Fractured;
        Veiled = flag.Veiled;
        Crafted = flag.CraftedMod;
        Identified = !flag.Unidentified; // Inverted - identified is the opposite
        Crucible = flag.Crucible;
        Foulborn = flag.Foulborn;
        Foreseeing = flag.Foreseeing;
        Scourged = flag.ScourgedItem;
        FoilVariant = flag.FoilVariant;
        AlternateArt = flag.FoilVariant; // Same as foil variant for detection
        Transfigured = flag.Transfigured;
        // VaalGem is set separately based on item parsing

        // Initialize selection flags to match detection
        FracturedSelected = Fractured;
        VeiledSelected = Veiled;
        CraftedSelected = Crafted;
        IdentifiedSelected = Identified;
        CrucibleSelected = Crucible;
        FoulbornSelected = Foulborn;
        ForeseeingSelected = Foreseeing;
        ScourgedSelected = Scourged;
        FoilVariantSelected = FoilVariant;
        AlternateArtSelected = AlternateArt;
        TransfiguredSelected = Transfigured;
        VaalGemSelected = VaalGem;
    }

    /// <summary>
    /// Sets the Vaal gem flag (called separately from gem parsing).
    /// </summary>
    internal void SetVaalGem(bool isVaal)
    {
        VaalGem = isVaal;
        VaalGemSelected = isVaal;
    }

    /// <summary>
    /// Returns true if any misc option is detected.
    /// </summary>
    public bool HasAnyMiscOptions()
    {
        return Fractured || Veiled || Crafted || Crucible || Foulborn || Foreseeing
            || Scourged || FoilVariant || AlternateArt || Transfigured || VaalGem;
    }

    /// <summary>
    /// Returns true if any gem-specific option is detected.
    /// </summary>
    public bool HasGemOptions()
    {
        return Transfigured || VaalGem;
    }

    /// <summary>
    /// Clears all misc options to initial state.
    /// </summary>
    internal void Clear()
    {
        // Detection flags
        Fractured = false;
        Veiled = false;
        Crafted = false;
        Identified = false;
        Crucible = false;
        Foulborn = false;
        Foreseeing = false;
        Scourged = false;
        FoilVariant = false;
        AlternateArt = false;
        Transfigured = false;
        VaalGem = false;

        // Selection flags
        FracturedSelected = false;
        VeiledSelected = false;
        CraftedSelected = false;
        IdentifiedSelected = false;
        CrucibleSelected = false;
        FoulbornSelected = false;
        ForeseeingSelected = false;
        ScourgedSelected = false;
        FoilVariantSelected = false;
        AlternateArtSelected = false;
        TransfiguredSelected = false;
        VaalGemSelected = false;

        // MinMax values
        ScourgeTierMin = ModFilter.EMPTYFIELD;
        ScourgeTierMax = ModFilter.EMPTYFIELD;
        TalismanTierMin = ModFilter.EMPTYFIELD;
        TalismanTierMax = ModFilter.EMPTYFIELD;
        GemExperienceMin = ModFilter.EMPTYFIELD;
        GemExperienceMax = ModFilter.EMPTYFIELD;

        // Checkboxes
        ChkScourgeTier = false;
        ChkTalismanTier = false;
        ChkGemExperience = false;
    }
}
