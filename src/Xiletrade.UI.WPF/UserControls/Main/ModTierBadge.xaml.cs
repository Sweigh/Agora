using System.Windows;
using System.Windows.Controls;

namespace Xiletrade.UI.WPF.UserControls.Main
{
    public partial class ModTierBadge : UserControl
    {
        public static readonly DependencyProperty TierProperty =
            DependencyProperty.Register("Tier", typeof(int), typeof(ModTierBadge),
                new PropertyMetadata(1, OnTierChanged));
                
        public static readonly DependencyProperty TierDisplayProperty =
            DependencyProperty.Register("TierDisplay", typeof(string), typeof(ModTierBadge),
                new PropertyMetadata("T1", OnTierDisplayChanged));

        public static readonly DependencyProperty TierTextProperty =
            DependencyProperty.Register("TierText", typeof(string), typeof(ModTierBadge),
                new PropertyMetadata("T1"));

        public static readonly DependencyProperty TierGroupProperty =
            DependencyProperty.Register("TierGroup", typeof(string), typeof(ModTierBadge),
                new PropertyMetadata("Gold"));

        public int Tier
        {
            get { return (int)GetValue(TierProperty); }
            set { SetValue(TierProperty, value); }
        }
        
        public string TierDisplay
        {
            get { return (string)GetValue(TierDisplayProperty); }
            set { SetValue(TierDisplayProperty, value); }
        }

        public string TierText
        {
            get { return (string)GetValue(TierTextProperty); }
            set { SetValue(TierTextProperty, value); }
        }

        public string TierGroup
        {
            get { return (string)GetValue(TierGroupProperty); }
            set { SetValue(TierGroupProperty, value); }
        }

        public ModTierBadge()
        {
            InitializeComponent();
        }

        private static void OnTierChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
        {
            var badge = d as ModTierBadge;
            if (badge != null)
            {
                int tier = (int)e.NewValue;
                badge.TierText = $"T{tier}";
                
                // Determine color group based on tier
                if (tier <= 3)
                    badge.TierGroup = "Gold";
                else if (tier <= 6)
                    badge.TierGroup = "Purple";
                else if (tier <= 9)
                    badge.TierGroup = "Blue";
                else
                    badge.TierGroup = "Gray";
            }
        }
        
        private static void OnTierDisplayChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
        {
            var badge = d as ModTierBadge;
            if (badge != null)
            {
                string display = (string)e.NewValue;
                
                // Handle all display values, including empty/null
                if (string.IsNullOrWhiteSpace(display))
                {
                    badge.Visibility = Visibility.Collapsed;
                    return;
                }
                
                badge.TierText = display;
                badge.Visibility = Visibility.Visible;
                
                // Determine color group based on display
                if (display == "I") // Implicit
                {
                    badge.TierGroup = "Blue";
                }
                else if (display == "U") // Unique
                {
                    badge.TierGroup = "Unique"; // Use special Unique color group
                }
                else if (display.StartsWith("P") || display.StartsWith("S")) // Prefix or Suffix
                {
                    // Extract tier number from P# or S# format
                    string tierPart = display.Substring(1);
                    if (tierPart == "?")
                    {
                        badge.TierGroup = "Gray"; // Unknown tier
                    }
                    else if (int.TryParse(tierPart, out int tierNum))
                    {
                        if (tierNum <= 3)
                            badge.TierGroup = "Gold";
                        else if (tierNum <= 6)
                            badge.TierGroup = "Purple";
                        else if (tierNum <= 9)
                            badge.TierGroup = "Blue";
                        else
                            badge.TierGroup = "Gray";
                    }
                    else
                    {
                        badge.TierGroup = "Gray"; // Fallback
                    }
                }
                else if (display.StartsWith("T")) // Legacy T# format
                {
                    // Parse tier number for normal tiers
                    if (int.TryParse(display.Substring(1), out int tierNum))
                    {
                        if (tierNum <= 3)
                            badge.TierGroup = "Gold";
                        else if (tierNum <= 6)
                            badge.TierGroup = "Purple";
                        else if (tierNum <= 9)
                            badge.TierGroup = "Blue";
                        else
                            badge.TierGroup = "Gray";
                    }
                }
                else
                {
                    badge.TierGroup = "Gray"; // Fallback for unknown formats
                }
            }
        }
    }
}