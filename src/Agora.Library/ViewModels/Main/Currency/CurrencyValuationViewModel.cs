using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using Microsoft.Extensions.DependencyInjection;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using System.Timers;
using Agora.Library.Models.Collections;
using Agora.Library.Models.Serializable;
using Agora.Library.Services;
using Agora.Library.Shared;
using Agora.Library.ViewModels.Main.Form;

namespace Agora.Library.ViewModels.Main.Currency;

public sealed partial class CurrencyValuationViewModel : ViewModelBase
{
    private readonly IServiceProvider _serviceProvider;
    private readonly NinjaPricingService _ninjaPricingService;
    private readonly DataManagerService _dataManager;
    private FormViewModel _formViewModel;
    private Timer _refreshTimer;

    [ObservableProperty]
    private AsyncObservableCollection<CurrencyRateViewModel> currencyRates = new();
    
    private AsyncObservableCollection<CurrencyRateViewModel> allCurrencyRates = new();

    [ObservableProperty]
    private string currentLeague;

    [ObservableProperty]
    private bool isLoading;

    [ObservableProperty]
    private bool autoRefresh;

    [ObservableProperty]
    private int refreshInterval = 5; // minutes

    [ObservableProperty]
    private DateTime lastRefresh;

    [ObservableProperty]
    private DateTime? apiDataTimestamp;

    [ObservableProperty]
    private string statusMessage;

    [ObservableProperty]
    private decimal calculatorAmount = 1;

    [ObservableProperty]
    private string calculatorFromCurrency = "Chaos Orb";

    [ObservableProperty]
    private string calculatorToCurrency = "Exalted Orb";

    [ObservableProperty]
    private decimal? calculatorResult;

    [ObservableProperty]
    private string calculatorErrorMessage;

    [ObservableProperty]
    private AsyncObservableCollection<string> availableCurrencies = new();
    
    [ObservableProperty]
    private CurrencyRateViewModel selectedCurrencyRate;
    
    [ObservableProperty]
    private AsyncObservableCollection<string> availableCategories = new();
    
    [ObservableProperty]
    private string selectedCategory = "All";

    public CurrencyValuationViewModel(IServiceProvider serviceProvider)
    {
        try
        {
            _serviceProvider = serviceProvider;
            _ninjaPricingService = serviceProvider.GetRequiredService<NinjaPricingService>();
            _dataManager = serviceProvider.GetRequiredService<DataManagerService>();

            DebugLogger.WriteLine("[CurrencyValuation] Initializing CurrencyValuationViewModel");
            InitializeTimer();
            InitializeCategories();
        }
        catch (Exception ex)
        {
            DebugLogger.WriteException("[CurrencyValuation] Error initializing", ex);
            StatusMessage = "Failed to initialize currency valuation";
        }
    }
    
    private void InitializeCategories()
    {
        AvailableCategories.Clear();
        AvailableCategories.Add("All");
        foreach (var kvp in NinjaPricingService.CategoryDisplayNames)
        {
            AvailableCategories.Add(kvp.Value);
        }
    }

    public void SetFormViewModel(FormViewModel formViewModel)
    {
        _formViewModel = formViewModel;
        if (_formViewModel != null)
        {
            // Subscribe to league changes
            _formViewModel.PropertyChanged += OnFormViewModelPropertyChanged;
            // Don't update league here - wait for InitializeData to be called
            DebugLogger.WriteLine("[CurrencyValuation] FormViewModel set, waiting for league data");
        }
    }
    
    /// <summary>
    /// Initialize data after leagues are loaded
    /// </summary>
    public void InitializeData()
    {
        DebugLogger.WriteLine("[CurrencyValuation] InitializeData called");
        UpdateCurrentLeague(skipRefresh: true); // Skip refresh here, we'll do it manually
        // Perform initial refresh if we have a league
        if (!string.IsNullOrEmpty(CurrentLeague))
        {
            DebugLogger.WriteLine($"[CurrencyValuation] Performing initial refresh for league: {CurrentLeague}");
            Task.Run(async () => await RefreshRatesAsync());
        }
    }

    private void OnFormViewModelPropertyChanged(object sender, System.ComponentModel.PropertyChangedEventArgs e)
    {
        if (e.PropertyName == nameof(FormViewModel.LeagueIndex))
        {
            UpdateCurrentLeague();
        }
    }

    private void UpdateCurrentLeague(bool skipRefresh = false)
    {
        if (_formViewModel?.League != null && _formViewModel.LeagueIndex >= 0 && 
            _formViewModel.LeagueIndex < _formViewModel.League.Count)
        {
            var newLeague = _formViewModel.League[_formViewModel.LeagueIndex];
            if (CurrentLeague != newLeague)
            {
                CurrentLeague = newLeague;
                DebugLogger.WriteLine($"[CurrencyValuation] League changed to: {CurrentLeague}");
                if (!skipRefresh)
                {
                    Task.Run(async () => await RefreshRatesAsync());
                }
            }
        }
    }


    private void InitializeTimer()
    {
        _refreshTimer = new Timer();
        _refreshTimer.Elapsed += async (sender, e) => await RefreshRatesAsync();
    }

    partial void OnAutoRefreshChanged(bool value)
    {
        if (value)
        {
            _refreshTimer.Interval = RefreshInterval * 60 * 1000; // Convert minutes to milliseconds
            _refreshTimer.Start();
        }
        else
        {
            _refreshTimer.Stop();
        }
    }

    partial void OnRefreshIntervalChanged(int value)
    {
        if (_refreshTimer != null && AutoRefresh)
        {
            _refreshTimer.Interval = value * 60 * 1000;
            _refreshTimer.Stop();
            _refreshTimer.Start();
        }
    }
    
    partial void OnSelectedCategoryChanged(string value)
    {
        DebugLogger.WriteLine($"[CurrencyValuation] Category changed to: {value}");
        ApplyCategoryFilter();
    }

    partial void OnCalculatorAmountChanged(decimal value)
    {
        DebugLogger.WriteLine($"[CurrencyValuation] Calculator amount changed to: {value}");
        CalculatorErrorMessage = null; // Clear error on input change
        Task.Run(async () => await CalculateConversionAsync());
    }

    partial void OnCalculatorFromCurrencyChanged(string value)
    {
        DebugLogger.WriteLine($"[CurrencyValuation] Calculator from currency changed to: {value}");
        CalculatorErrorMessage = null; // Clear error on input change
        Task.Run(async () => await CalculateConversionAsync());
    }

    partial void OnCalculatorToCurrencyChanged(string value)
    {
        DebugLogger.WriteLine($"[CurrencyValuation] Calculator to currency changed to: {value}");
        CalculatorErrorMessage = null; // Clear error on input change
        Task.Run(async () => await CalculateConversionAsync());
    }
    
    private void ApplyCategoryFilter()
    {
        CurrencyRates.Clear();
        
        IEnumerable<CurrencyRateViewModel> itemsToShow;
        
        if (SelectedCategory == "All" || string.IsNullOrEmpty(SelectedCategory))
        {
            itemsToShow = allCurrencyRates;
        }
        else
        {
            // Convert display name to API name - use simple comparison
            string apiCategory = null;
            foreach (var kvp in NinjaPricingService.CategoryDisplayNames)
            {
                if (string.Equals(kvp.Value, SelectedCategory, StringComparison.OrdinalIgnoreCase))
                {
                    apiCategory = kvp.Key;
                    break;
                }
            }
            
            if (!string.IsNullOrEmpty(apiCategory))
            {
                itemsToShow = allCurrencyRates.Where(x => string.Equals(x.Category, apiCategory, StringComparison.OrdinalIgnoreCase));
            }
            else
            {
                itemsToShow = allCurrencyRates;
            }
        }
        
        foreach (var item in itemsToShow)
        {
            CurrencyRates.Add(item);
        }
        
        DebugLogger.WriteLine($"[CurrencyValuation] Filtered to {CurrencyRates.Count} items for category: {SelectedCategory}");
    }


    [RelayCommand]
    private async Task RefreshRatesAsync()
    {
        if (IsLoading || string.IsNullOrEmpty(CurrentLeague))
        {
            DebugLogger.WriteLine($"[CurrencyValuation] Skipping refresh - IsLoading: {IsLoading}, League: {CurrentLeague ?? "null"}");
            return;
        }

        try
        {
            IsLoading = true;
            StatusMessage = "Loading...";
            DebugLogger.WriteLine($"[CurrencyValuation] Starting refresh for league: {CurrentLeague}");

            var snapshot = await _ninjaPricingService.GetCurrencySnapshotAsync(CurrentLeague);

            if (snapshot != null)
            {
                // Check for error message first
                if (!string.IsNullOrEmpty(snapshot.ErrorMessage))
                {
                    DebugLogger.WriteLine($"[CurrencyValuation] Snapshot has error: {snapshot.ErrorMessage}");
                    StatusMessage = snapshot.ErrorMessage;
                    return;
                }

                DebugLogger.WriteLine($"[CurrencyValuation] Snapshot received. Currency items: {snapshot.Items?.Length ?? 0}");

                if (snapshot.Items != null && snapshot.Items.Length > 0)
                {
                    allCurrencyRates.Clear();
                    CurrencyRates.Clear();
                    AvailableCurrencies.Clear();

                    // Sort by chaos value descending
                    var sortedItems = snapshot.Items
                        .Where(item => item.ChaosValue > 0)
                        .OrderByDescending(item => item.ChaosValue);

                    var itemCount = 0;
                    foreach (var item in sortedItems)
                    {
                        var rateVm = new CurrencyRateViewModel
                        {
                            Name = item.Name,
                            Icon = item.Icon,
                            Category = item.Category ?? "Unknown",
                            ChaosValue = (decimal)item.ChaosValue,
                            ExaltedValue = item.HighTierValue,
                            Volume24h = 0, // poe.ninja doesn't provide volume
                            Change24h = 0  // poe.ninja doesn't provide change
                        };

                        allCurrencyRates.Add(rateVm);
                        AvailableCurrencies.Add(item.Name);
                        itemCount++;
                    }

                    // Apply filter
                    ApplyCategoryFilter();

                    LastRefresh = DateTime.Now;
                    ApiDataTimestamp = snapshot.DataTimestamp;
                    StatusMessage = $"Last updated: {LastRefresh:HH:mm:ss} ({itemCount} items)";
                    DebugLogger.WriteLine($"[CurrencyValuation] Successfully loaded {itemCount} currency items");
                    if (ApiDataTimestamp.HasValue)
                    {
                        DebugLogger.WriteLine($"[CurrencyValuation] API data timestamp: {ApiDataTimestamp.Value:yyyy-MM-dd HH:mm:ss} UTC");
                    }
                }
                else
                {
                    StatusMessage = "No currency data available";
                    DebugLogger.WriteLine("[CurrencyValuation] Snapshot has no currency items");
                }
            }
            else
            {
                StatusMessage = "Failed to fetch currency data - check league name";
                DebugLogger.WriteLine("[CurrencyValuation] Snapshot is null");
            }
        }
        catch (Exception ex)
        {
            StatusMessage = $"Error: {ex.Message}";
            DebugLogger.WriteException("[CurrencyValuation] Error during refresh", ex);
        }
        finally
        {
            IsLoading = false;
        }
    }

    [RelayCommand]
    private async Task CalculateConversionAsync()
    {
        DebugLogger.WriteLine($"[CurrencyValuation] Starting calculation: {CalculatorAmount} {CalculatorFromCurrency} to {CalculatorToCurrency}");
        
        // Clear previous results
        CalculatorResult = null;
        CalculatorErrorMessage = null;
        
        // Input validation
        if (CalculatorAmount <= 0)
        {
            DebugLogger.WriteLine("[CurrencyValuation] Invalid amount - must be positive");
            CalculatorErrorMessage = "Amount must be positive";
            return;
        }
        
        if (string.IsNullOrEmpty(CalculatorFromCurrency) || 
            string.IsNullOrEmpty(CalculatorToCurrency))
        {
            DebugLogger.WriteLine("[CurrencyValuation] Missing currency selection");
            CalculatorErrorMessage = "Select currencies";
            return;
        }
        
        if (string.IsNullOrEmpty(CurrentLeague))
        {
            DebugLogger.WriteLine("[CurrencyValuation] No league selected");
            CalculatorErrorMessage = "No league selected";
            return;
        }

        // Don't calculate if same currency
        if (string.Equals(CalculatorFromCurrency, CalculatorToCurrency, StringComparison.OrdinalIgnoreCase))
        {
            DebugLogger.WriteLine("[CurrencyValuation] Same currency selected - result is input amount");
            CalculatorResult = CalculatorAmount;
            CalculatorErrorMessage = null;
            return;
        }

        // Check if currency data is available
        if (CurrencyRates.Count == 0)
        {
            DebugLogger.WriteLine("[CurrencyValuation] No currency data available - attempting to refresh");
            CalculatorErrorMessage = "Loading currency data...";
            await RefreshRatesAsync();
            if (CurrencyRates.Count == 0)
            {
                CalculatorErrorMessage = "No currency data available";
                return;
            }
        }

        try
        {
            DebugLogger.WriteLine($"[CurrencyValuation] Calling conversion service for league: {CurrentLeague}");
            CalculatorResult = await _ninjaPricingService.ConvertCurrencyAsync(
                CalculatorFromCurrency,
                CalculatorToCurrency,
                CalculatorAmount,
                CurrentLeague);
                
            if (CalculatorResult.HasValue)
            {
                DebugLogger.WriteLine($"[CurrencyValuation] Conversion successful: {CalculatorResult.Value:F4}");
                CalculatorErrorMessage = null;
            }
            else
            {
                DebugLogger.WriteLine("[CurrencyValuation] Conversion returned null - currency not found or no price data");
                CalculatorErrorMessage = "Currency rates not available";
            }
        }
        catch (Exception ex)
        {
            DebugLogger.WriteException("[CurrencyValuation] Error during currency conversion", ex);
            CalculatorResult = null;
            CalculatorErrorMessage = $"Error: {ex.Message}";
        }
    }

    [RelayCommand]
    private void SwapCurrencies()
    {
        var temp = CalculatorFromCurrency;
        CalculatorFromCurrency = CalculatorToCurrency;
        CalculatorToCurrency = temp;
        Task.Run(async () => await CalculateConversionAsync());
    }

    [RelayCommand]
    private void ClearCache()
    {
        _ninjaPricingService.ClearCache(CurrentLeague);
        StatusMessage = "Cache cleared";
        DebugLogger.WriteLine($"[CurrencyValuation] Cache cleared for league: {CurrentLeague}");
    }
    
    /// <summary>
    /// Highlights a specific currency item in the grid
    /// </summary>
    public async Task HighlightCurrencyItem(string currencyName)
    {
        if (string.IsNullOrEmpty(currencyName))
        {
            DebugLogger.WriteLine("[CurrencyValuation] HighlightCurrencyItem called with empty name");
            return;
        }
        
        DebugLogger.WriteLine($"[CurrencyValuation] Highlighting currency: {currencyName}");
        
        // If we don't have data, refresh first
        if (CurrencyRates.Count == 0 && !string.IsNullOrEmpty(CurrentLeague))
        {
            DebugLogger.WriteLine("[CurrencyValuation] No data available, refreshing first");
            await RefreshRatesAsync();
        }
        
        // Find the currency in all items first
        var matchingRate = allCurrencyRates.FirstOrDefault(r => 
            r.Name?.Equals(currencyName, StringComparison.OrdinalIgnoreCase) == true);
            
        if (matchingRate != null)
        {
            // Switch to the category if needed - convert API name to display name
            var displayCategory = NinjaPricingService.CategoryDisplayNames
                .FirstOrDefault(kvp => kvp.Key == matchingRate.Category).Value;
            
            if (SelectedCategory != "All" && displayCategory != null && displayCategory != SelectedCategory)
            {
                SelectedCategory = displayCategory;
                // Filter will be applied by OnSelectedCategoryChanged
            }
            
            // Now find it in the filtered list
            var rateInFiltered = CurrencyRates.FirstOrDefault(r => 
                r.Name?.Equals(currencyName, StringComparison.OrdinalIgnoreCase) == true);
            
            if (rateInFiltered != null)
            {
                SelectedCurrencyRate = rateInFiltered;
                DebugLogger.WriteLine($"[CurrencyValuation] Found and selected: {matchingRate.Name} in category: {matchingRate.Category}");
            }
        }
        else
        {
            DebugLogger.WriteLine($"[CurrencyValuation] Currency not found: {currencyName}");
        }
    }

    public void Dispose()
    {
        _refreshTimer?.Stop();
        _refreshTimer?.Dispose();
    }
}