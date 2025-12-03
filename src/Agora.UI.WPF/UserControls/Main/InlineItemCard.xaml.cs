using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;

namespace Agora.UI.WPF.UserControls.Main
{
    public partial class InlineItemCard : UserControl
    {
        private static readonly string DebugLogPath = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "debug.log");
        
        public InlineItemCard()
        {
            try
            {
                LogToFile("InlineItemCard: Initializing");
                InitializeComponent();
                LogToFile("InlineItemCard: Initialized successfully");
                
                // Add defensive layout handling
                this.Loaded += InlineItemCard_Loaded;
            }
            catch (Exception ex)
            {
                LogToFile($"InlineItemCard: Initialization error: {ex.Message}");
                LogToFile($"InlineItemCard: Stack trace: {ex.StackTrace}");
                // Don't crash the entire application
            }
        }
        
        private void InlineItemCard_Loaded(object sender, RoutedEventArgs e)
        {
            try
            {
                LogToFile("InlineItemCard: Loaded event fired");
                
                // Ensure layout is stable
                if (this.IsLoaded)
                {
                    this.UpdateLayout();
                    LogToFile("InlineItemCard: Layout updated successfully");
                }
            }
            catch (Exception ex)
            {
                LogToFile($"InlineItemCard: Loaded event error: {ex.Message}");
                LogToFile($"InlineItemCard: Stack trace: {ex.StackTrace}");
            }
        }
        
        [Conditional("DEBUG")]
        private static void LogToFile(string message)
        {
            try
            {
                var timestamp = DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss.fff");
                var logMessage = $"[{timestamp}] {message}";
                File.AppendAllText(DebugLogPath, logMessage + Environment.NewLine);
                Debug.WriteLine(logMessage);
            }
            catch
            {
                Debug.WriteLine(message);
            }
        }
    }

    public class ModInfo : ObservableObject
    {
        public string ModText { get; set; }
        public int Tier { get; set; }
        public bool IsPrefix { get; set; }
        public string AffixType => IsPrefix ? "P" : "S";
    }

    public partial class InlineItemCardViewModel : ObservableObject
    {
        [ObservableProperty]
        private Library.Models.Serializable.FetchDataItem itemData;

        [ObservableProperty]
        private ObservableCollection<ModInfo> explicitModsWithInfo;

        [ObservableProperty]
        private int itemQualityScore;

        [ObservableProperty]
        private bool hasProperties;

        [ObservableProperty]
        private bool hasImplicitMods;

        [ObservableProperty]
        private bool hasExplicitMods;

        [ObservableProperty]
        private bool hasSockets;

        public InlineItemCardViewModel()
        {
            ExplicitModsWithInfo = new ObservableCollection<ModInfo>();
        }

        partial void OnItemDataChanged(Library.Models.Serializable.FetchDataItem value)
        {
            if (value != null)
            {
                UpdateItemInfo();
            }
        }

        private void UpdateItemInfo()
        {
            HasProperties = ItemData?.Properties?.Any() == true;
            HasImplicitMods = ItemData?.ImplicitMods?.Any() == true;
            HasExplicitMods = ItemData?.ExplicitMods?.Any() == true;
            HasSockets = ItemData?.Sockets?.Any() == true;

            // Parse explicit mods and assign tiers
            ExplicitModsWithInfo.Clear();
            if (ItemData?.ExplicitMods != null)
            {
                int prefixCount = 0;
                int suffixCount = 0;
                
                foreach (var mod in ItemData.ExplicitMods)
                {
                    var modInfo = new ModInfo
                    {
                        ModText = mod,
                        Tier = GetRandomTier(), // In production, this would parse actual tier from the mod
                        IsPrefix = DetermineIfPrefix(mod, ref prefixCount, ref suffixCount)
                    };
                    ExplicitModsWithInfo.Add(modInfo);
                }
            }

            // Calculate item quality score based on mod tiers
            CalculateQualityScore();
        }

        private bool DetermineIfPrefix(string mod, ref int prefixCount, ref int suffixCount)
        {
            // Simple heuristic: if mod contains "of the", it's likely a suffix
            // In production, this would use actual mod database
            bool isSuffix = mod.Contains("of the", StringComparison.OrdinalIgnoreCase);
            
            if (isSuffix && suffixCount < 3)
            {
                suffixCount++;
                return false;
            }
            else if (!isSuffix && prefixCount < 3)
            {
                prefixCount++;
                return true;
            }
            
            // Default based on current counts
            return prefixCount <= suffixCount;
        }

        private int GetRandomTier()
        {
            // In production, this would parse the actual tier from the mod
            // For now, return a random tier for demonstration
            Random rand = new Random();
            return rand.Next(1, 14);
        }

        private void CalculateQualityScore()
        {
            if (ExplicitModsWithInfo == null || !ExplicitModsWithInfo.Any())
            {
                ItemQualityScore = 0;
                return;
            }

            // Calculate average tier (lower tier number = better)
            double avgTier = ExplicitModsWithInfo.Average(m => m.Tier);
            
            // Convert to 0-100 score (T1 = 100, T13 = 0)
            ItemQualityScore = Math.Max(0, Math.Min(100, (int)((13 - avgTier) / 12 * 100)));
        }

        public int GetModTier(string mod)
        {
            // This would be called from the binding to get tier for implicit mods
            return GetRandomTier();
        }

        [RelayCommand]
        private void Whisper()
        {
            // Implement whisper functionality
        }

        [RelayCommand]
        private void Copy()
        {
            // Implement copy functionality
        }

        [RelayCommand]
        private void Hide()
        {
            // Implement hide functionality
        }
    }
}