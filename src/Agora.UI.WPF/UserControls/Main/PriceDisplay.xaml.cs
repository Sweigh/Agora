using System;
using System.Diagnostics;
using System.IO;
using System.Windows;
using System.Windows.Controls;

namespace Agora.UI.WPF.UserControls.Main
{
    public partial class PriceDisplay : UserControl
    {
        private static readonly string DebugLogPath = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "debug.log");
        
        public static readonly DependencyProperty PriceValueProperty =
            DependencyProperty.Register("PriceValue", typeof(decimal), typeof(PriceDisplay),
                new PropertyMetadata(0m, OnPriceChanged));

        public static readonly DependencyProperty CurrencyProperty =
            DependencyProperty.Register("Currency", typeof(string), typeof(PriceDisplay),
                new PropertyMetadata("chaos", OnPriceChanged));

        public static readonly DependencyProperty PriceConfidenceProperty =
            DependencyProperty.Register("PriceConfidence", typeof(string), typeof(PriceDisplay),
                new PropertyMetadata("Average"));

        public static readonly DependencyProperty ConversionTextProperty =
            DependencyProperty.Register("ConversionText", typeof(string), typeof(PriceDisplay),
                new PropertyMetadata(""));

        public static readonly DependencyProperty DetailedConversionProperty =
            DependencyProperty.Register("DetailedConversion", typeof(string), typeof(PriceDisplay),
                new PropertyMetadata(""));

        public static readonly DependencyProperty PriceTooltipProperty =
            DependencyProperty.Register("PriceTooltip", typeof(string), typeof(PriceDisplay),
                new PropertyMetadata(""));

        public static readonly DependencyProperty IsPoe2Property =
            DependencyProperty.Register("IsPoe2", typeof(bool), typeof(PriceDisplay),
                new PropertyMetadata(false, OnPriceChanged));

        public static readonly DependencyProperty CurrencyAbbreviationProperty =
            DependencyProperty.Register("CurrencyAbbreviation", typeof(string), typeof(PriceDisplay),
                new PropertyMetadata("c"));

        public decimal PriceValue
        {
            get { return (decimal)GetValue(PriceValueProperty); }
            set { SetValue(PriceValueProperty, value); }
        }

        public string Currency
        {
            get { return (string)GetValue(CurrencyProperty); }
            set { SetValue(CurrencyProperty, value); }
        }

        public string PriceConfidence
        {
            get { return (string)GetValue(PriceConfidenceProperty); }
            set { SetValue(PriceConfidenceProperty, value); }
        }

        public string ConversionText
        {
            get { return (string)GetValue(ConversionTextProperty); }
            set { SetValue(ConversionTextProperty, value); }
        }

        public string DetailedConversion
        {
            get { return (string)GetValue(DetailedConversionProperty); }
            set { SetValue(DetailedConversionProperty, value); }
        }

        public string PriceTooltip
        {
            get { return (string)GetValue(PriceTooltipProperty); }
            set { SetValue(PriceTooltipProperty, value); }
        }

        public bool IsPoe2
        {
            get { return (bool)GetValue(IsPoe2Property); }
            set { SetValue(IsPoe2Property, value); }
        }

        public string CurrencyAbbreviation
        {
            get { return (string)GetValue(CurrencyAbbreviationProperty); }
            set { SetValue(CurrencyAbbreviationProperty, value); }
        }

        // Conversion rates (these should be fetched from a service in production)
        private const decimal ChaosToExalt = 0.0067m; // 1 chaos = 0.0067 exalt (150 chaos = 1 ex)
        private const decimal ChaosToExaltPoe2 = 0.005m; // 1 chaos = 0.005 exalt (200 chaos = 1 ex)
        private const decimal ExaltToDivine = 0.05m; // 1 exalt = 0.05 divine (20 ex = 1 div)
        private const decimal ExaltToDivinePoe2 = 0.04m; // 1 exalt = 0.04 divine (25 ex = 1 div)

        public PriceDisplay()
        {
            try
            {
                InitializeComponent();
                LogToFile("PriceDisplay: Initialized successfully");
            }
            catch (Exception ex)
            {
                LogToFile($"PriceDisplay: Initialization error: {ex.Message}");
                throw;
            }
        }

        private static void OnPriceChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
        {
            try
            {
                var display = d as PriceDisplay;
                if (display != null)
                {
                    LogToFile($"PriceDisplay: Price changed - Property: {e.Property.Name}, Value: {e.NewValue}");
                    display.UpdateConversion();
                    LogToFile("PriceDisplay: UpdateConversion completed");
                }
            }
            catch (Exception ex)
            {
                LogToFile($"PriceDisplay: OnPriceChanged error: {ex.Message}");
                LogToFile($"PriceDisplay: Stack trace: {ex.StackTrace}");
            }
        }

        private void UpdateConversion()
        {
            try
            {
                LogToFile($"PriceDisplay: UpdateConversion started - Currency: {Currency}, Value: {PriceValue}");
                string baseCurrency = IsPoe2 ? Currency.Replace("_poe2", "") : Currency;
                decimal value = PriceValue;

            // Update currency suffix for PoE2
            if (IsPoe2 && !Currency.EndsWith("_poe2"))
            {
                Currency = Currency + "_poe2";
            }

            // Set currency abbreviation
            SetCurrencyAbbreviation(baseCurrency);

            // Calculate conversions
            switch (baseCurrency.ToLower())
            {
                case "chaos":
                    if (IsPoe2)
                    {
                        decimal exaltValue = value * ChaosToExaltPoe2;
                        ConversionText = $"≈ {exaltValue:F2} ex";
                        DetailedConversion = $"{value} chaos = {exaltValue:F2} exalt\n" +
                                           $"{value} chaos = {exaltValue * ExaltToDivinePoe2:F3} divine";
                    }
                    else
                    {
                        decimal exaltValue = value * ChaosToExalt;
                        ConversionText = $"≈ {exaltValue:F2} ex";
                        DetailedConversion = $"{value} chaos = {exaltValue:F2} exalt\n" +
                                           $"{value} chaos = {exaltValue * ExaltToDivine:F3} divine";
                    }
                    break;

                case "exalt":
                    if (IsPoe2)
                    {
                        decimal chaosValue = value / ChaosToExaltPoe2;
                        decimal divineValue = value * ExaltToDivinePoe2;
                        ConversionText = $"≈ {chaosValue:F0} c";
                        DetailedConversion = $"{value} exalt = {chaosValue:F0} chaos\n" +
                                           $"{value} exalt = {divineValue:F3} divine";
                    }
                    else
                    {
                        decimal chaosValue = value / ChaosToExalt;
                        decimal divineValue = value * ExaltToDivine;
                        ConversionText = $"≈ {chaosValue:F0} c";
                        DetailedConversion = $"{value} exalt = {chaosValue:F0} chaos\n" +
                                           $"{value} exalt = {divineValue:F3} divine";
                    }
                    break;

                case "divine":
                    if (IsPoe2)
                    {
                        decimal exaltValue = value / ExaltToDivinePoe2;
                        decimal chaosValue = exaltValue / ChaosToExaltPoe2;
                        ConversionText = $"≈ {exaltValue:F1} ex";
                        DetailedConversion = $"{value} divine = {exaltValue:F1} exalt\n" +
                                           $"{value} divine = {chaosValue:F0} chaos";
                    }
                    else
                    {
                        decimal exaltValue = value / ExaltToDivine;
                        decimal chaosValue = exaltValue / ChaosToExalt;
                        ConversionText = $"≈ {exaltValue:F1} ex";
                        DetailedConversion = $"{value} divine = {exaltValue:F1} exalt\n" +
                                           $"{value} divine = {chaosValue:F0} chaos";
                    }
                    break;
            }
            LogToFile("PriceDisplay: UpdateConversion completed successfully");
            }
            catch (Exception ex)
            {
                LogToFile($"PriceDisplay: UpdateConversion error: {ex.Message}");
                LogToFile($"PriceDisplay: UpdateConversion stack trace: {ex.StackTrace}");
            }
        }

        public void SetPriceConfidenceFromAverage(decimal averagePrice)
        {
            decimal ratio = PriceValue / averagePrice;
            
            if (ratio < 0.85m)
                PriceConfidence = "Good";
            else if (ratio > 1.15m)
                PriceConfidence = "High";
            else
                PriceConfidence = "Average";
        }

        private void SetCurrencyAbbreviation(string baseCurrency)
        {
            switch (baseCurrency.ToLower())
            {
                case "chaos":
                    CurrencyAbbreviation = "c";
                    break;
                case "exalt":
                case "exalted":
                    CurrencyAbbreviation = "ex";
                    break;
                case "divine":
                    CurrencyAbbreviation = "div";
                    break;
                case "alchemy":
                case "alch":
                    CurrencyAbbreviation = "alc";
                    break;
                case "chromatic":
                case "chroma":
                    CurrencyAbbreviation = "chr";
                    break;
                case "fusing":
                case "fuse":
                    CurrencyAbbreviation = "fus";
                    break;
                case "jeweller":
                case "jewel":
                    CurrencyAbbreviation = "jew";
                    break;
                case "chance":
                    CurrencyAbbreviation = "ch";
                    break;
                case "chisel":
                    CurrencyAbbreviation = "chi";
                    break;
                case "scour":
                    CurrencyAbbreviation = "sco";
                    break;
                case "blessed":
                    CurrencyAbbreviation = "ble";
                    break;
                case "regret":
                    CurrencyAbbreviation = "reg";
                    break;
                case "regal":
                    CurrencyAbbreviation = "rega";
                    break;
                case "vaal":
                    CurrencyAbbreviation = "vaal";
                    break;
                case "alteration":
                case "alt":
                    CurrencyAbbreviation = "alt";
                    break;
                case "transmutation":
                case "transmute":
                    CurrencyAbbreviation = "tra";
                    break;
                case "augmentation":
                case "aug":
                    CurrencyAbbreviation = "aug";
                    break;
                case "mirror":
                    CurrencyAbbreviation = "mir";
                    break;
                case "eternal":
                    CurrencyAbbreviation = "ete";
                    break;
                case "ancient":
                    CurrencyAbbreviation = "anc";
                    break;
                case "annulment":
                case "annul":
                    CurrencyAbbreviation = "ann";
                    break;
                case "harbinger":
                    CurrencyAbbreviation = "har";
                    break;
                case "horizon":
                    CurrencyAbbreviation = "hor";
                    break;
                case "engineering":
                    CurrencyAbbreviation = "eng";
                    break;
                case "binding":
                    CurrencyAbbreviation = "bin";
                    break;
                case "fossil":
                    CurrencyAbbreviation = "fos";
                    break;
                case "catalyst":
                    CurrencyAbbreviation = "cat";
                    break;
                case "essence":
                    CurrencyAbbreviation = "ess";
                    break;
                case "resonator":
                    CurrencyAbbreviation = "res";
                    break;
                case "blessing":
                    CurrencyAbbreviation = "bls";
                    break;
                case "sextant":
                    CurrencyAbbreviation = "sex";
                    break;
                case "stacked":
                    CurrencyAbbreviation = "stk";
                    break;
                case "simulacrum":
                    CurrencyAbbreviation = "sim";
                    break;
                case "fracturing":
                    CurrencyAbbreviation = "frac";
                    break;
                case "veiled":
                    CurrencyAbbreviation = "vei";
                    break;
                case "eldritch":
                    CurrencyAbbreviation = "eld";
                    break;
                case "tainted":
                    CurrencyAbbreviation = "tnt";
                    break;
                case "awakened":
                    CurrencyAbbreviation = "awk";
                    break;
                case "crusader":
                    CurrencyAbbreviation = "cru";
                    break;
                case "hunter":
                    CurrencyAbbreviation = "hun";
                    break;
                case "redeemer":
                    CurrencyAbbreviation = "red";
                    break;
                case "warlord":
                    CurrencyAbbreviation = "war";
                    break;
                default:
                    // Use first 3 characters as fallback
                    CurrencyAbbreviation = baseCurrency.Length > 3 
                        ? baseCurrency.Substring(0, 3).ToLower() 
                        : baseCurrency.ToLower();
                    break;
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
}