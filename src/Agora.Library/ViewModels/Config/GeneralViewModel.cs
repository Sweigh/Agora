using CommunityToolkit.Mvvm.ComponentModel;
using Agora.Library.Models;
using Agora.Library.Models.Collections;

namespace Agora.Library.ViewModels.Config;

public sealed partial class GeneralViewModel : ViewModelBase
{
    [ObservableProperty]
    private int leagueIndex;

    [ObservableProperty]
    private AsyncObservableCollection<string> league = new();

    [ObservableProperty]
    private int languageIndex;

    [ObservableProperty]
    private AsyncObservableCollection<string> gateway = new();

    [ObservableProperty]
    private int gatewayIndex;

    [ObservableProperty]
    private AsyncObservableCollection<Language> language = new();

    [ObservableProperty]
    private int gameIndex;

    [ObservableProperty]
    private AsyncObservableCollection<string> market = new();

    [ObservableProperty]
    private int marketIndex;

    [ObservableProperty]
    private int searchDayLimit;

    [ObservableProperty]
    private int maxFetch;

    [ObservableProperty]
    private int timeoutRequest;

    [ObservableProperty]
    private double viewScale;

    [ObservableProperty]
    private double opacityLevel;

    [ObservableProperty]
    private bool autoCloseMain;

    [ObservableProperty]
    private bool devMode;

    [ObservableProperty]
    private bool startupMessage;

    [ObservableProperty]
    private bool autoUpdate;

    [ObservableProperty]
    private bool autoFilter;

    [ObservableProperty]
    private bool autoWhisper;

    [ObservableProperty]
    private bool checkMinTier;

    [ObservableProperty]
    private bool checkMinPercentage;

    [ObservableProperty]
    private bool regroupResults;

    [ObservableProperty]
    private bool byBaseType;

    [ObservableProperty]
    private bool checkPseudoAffix;

    [ObservableProperty]
    private bool checkCorrupted;

    [ObservableProperty]
    private bool checkGlobalEs;

    [ObservableProperty]
    private bool checkTotalDps;

    [ObservableProperty]
    private bool checkTotalArmourStats;

    [ObservableProperty]
    private bool checkTotalLife;

    [ObservableProperty]
    private bool checkTotalResists;

    [ObservableProperty]
    private bool checkExplicitsUniques;

    [ObservableProperty]
    private bool checkExplicitsNonUniques;

    [ObservableProperty]
    private bool checkCrafted;

    [ObservableProperty]
    private bool checkImplicits;

    [ObservableProperty]
    private bool checkCorruptions;

    [ObservableProperty]
    private bool checkEnchants;

    [ObservableProperty]
    private bool btnUpdateEnable;

    [ObservableProperty]
    private bool ctrlWheel;

    // PoE Install Path Configuration
    [ObservableProperty]
    private string poe1InstallPath = "";

    [ObservableProperty]
    private string poe2InstallPath = "";

    // Version Display Properties
    [ObservableProperty]
    private string poe1LocalDataVersion = "Not loaded";

    [ObservableProperty]
    private string poe1InstalledGameVersion = "Not found";

    [ObservableProperty]
    private string poe2LocalDataVersion = "Not loaded";

    [ObservableProperty]
    private string poe2InstalledGameVersion = "Not found";

    [ObservableProperty]
    private bool poe1UpdateEnabled;

    [ObservableProperty]
    private bool poe2UpdateEnabled;

    [ObservableProperty]
    private bool poe1Updating;

    [ObservableProperty]
    private bool poe2Updating;

    [ObservableProperty]
    private string poe1UpdateStatus = "";

    [ObservableProperty]
    private string poe2UpdateStatus = "";

    // Data Generation Timestamps
    [ObservableProperty]
    private string poe1DataGeneratedAt = "Unknown";

    [ObservableProperty]
    private string poe2DataGeneratedAt = "Unknown";

    // Game Detection Diagnostic
    [ObservableProperty]
    private string gameDetectionDiagnostic = "Click to run diagnostic";
}
