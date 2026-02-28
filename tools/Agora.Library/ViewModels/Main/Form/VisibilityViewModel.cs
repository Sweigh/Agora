using CommunityToolkit.Mvvm.ComponentModel;

namespace Agora.Library.ViewModels.Main.Form;

public sealed partial class VisibilityViewModel : ViewModelBase
{
    [ObservableProperty]
    private bool corrupted;

    [ObservableProperty]
    private bool btnPoeDb = true;

    [ObservableProperty]
    private bool btnDust;

    [ObservableProperty]
    private bool influences;

    [ObservableProperty]
    private bool conditions;

    [ObservableProperty]
    private bool panelForm;

    [ObservableProperty]
    private bool panelStat;

    [ObservableProperty]
    private bool totalLife;

    [ObservableProperty]
    private bool totalRes;

    [ObservableProperty]
    private bool totalEs;

    [ObservableProperty]
    private bool damage;

    [ObservableProperty]
    private bool defense;

    [ObservableProperty]
    private bool alternateGem;

    [ObservableProperty]
    private bool quality;

    [ObservableProperty]
    private bool sockets;

    [ObservableProperty]
    private bool runeSockets;

    [ObservableProperty]
    private bool byBase;

    [ObservableProperty]
    private bool rarity;

    [ObservableProperty]
    private bool checkAll;

    [ObservableProperty]
    private bool facetor;

    [ObservableProperty]
    private bool modSet;

    [ObservableProperty]
    private bool modCurrent;

    [ObservableProperty]
    private bool modPercent;

    [ObservableProperty]
    private bool detail;

    [ObservableProperty]
    private bool headerMod;

    [ObservableProperty]
    private bool reward;

    [ObservableProperty]
    private bool synthesisBlight;

    [ObservableProperty]
    private bool blightRavaged;

    [ObservableProperty]
    private bool hiddablePanel;

    [ObservableProperty]
    private bool armour;

    [ObservableProperty]
    private bool energy;

    [ObservableProperty]
    private bool evasion;

    [ObservableProperty]
    private bool ward;

    [ObservableProperty]
    private bool critChance;

    [ObservableProperty]
    private bool blockChance;

    [ObservableProperty]
    private bool wiki = true;

    [ObservableProperty]
    private bool ninja;

    [ObservableProperty]
    private bool sanctumFields;

    [ObservableProperty]
    private bool mapStats;

    /// <summary>
    /// Clears all visibility flags to initial state.
    /// </summary>
    internal void Clear()
    {
        Corrupted = false;
        BtnPoeDb = true;
        BtnDust = false;
        Influences = false;
        Conditions = false;
        PanelForm = false;
        PanelStat = false;
        TotalLife = false;
        TotalRes = false;
        TotalEs = false;
        Damage = false;
        Defense = false;
        AlternateGem = false;
        Quality = false;
        Sockets = false;
        RuneSockets = false;
        ByBase = false;
        Rarity = false;
        CheckAll = false;
        Facetor = false;
        ModSet = false;
        ModCurrent = false;
        ModPercent = false;
        Detail = false;
        HeaderMod = false;
        Reward = false;
        SynthesisBlight = false;
        BlightRavaged = false;
        HiddablePanel = false;
        Armour = false;
        Energy = false;
        Evasion = false;
        Ward = false;
        CritChance = false;
        BlockChance = false;
        Wiki = true;
        Ninja = false;
        SanctumFields = false;
        MapStats = false;
    }
}
