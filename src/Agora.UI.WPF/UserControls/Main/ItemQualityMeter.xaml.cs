using System;
using System.Diagnostics;
using System.IO;
using System.Windows;
using System.Windows.Controls;

namespace Agora.UI.WPF.UserControls.Main
{
    public partial class ItemQualityMeter : UserControl
    {
        private static readonly string DebugLogPath = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "debug.log");
        
        public static readonly DependencyProperty QualityScoreProperty =
            DependencyProperty.Register("QualityScore", typeof(int), typeof(ItemQualityMeter),
                new PropertyMetadata(0, OnQualityScoreChanged));

        public static readonly DependencyProperty QualityLabelProperty =
            DependencyProperty.Register("QualityLabel", typeof(string), typeof(ItemQualityMeter),
                new PropertyMetadata("Standard"));

        public static readonly DependencyProperty QualityTierProperty =
            DependencyProperty.Register("QualityTier", typeof(string), typeof(ItemQualityMeter),
                new PropertyMetadata("Standard"));

        public static readonly DependencyProperty ProgressWidthProperty =
            DependencyProperty.Register("ProgressWidth", typeof(double), typeof(ItemQualityMeter),
                new PropertyMetadata(0.0));

        public static readonly DependencyProperty ShowGGBadgeProperty =
            DependencyProperty.Register("ShowGGBadge", typeof(bool), typeof(ItemQualityMeter),
                new PropertyMetadata(false));

        public static readonly DependencyProperty ShowBudgetBadgeProperty =
            DependencyProperty.Register("ShowBudgetBadge", typeof(bool), typeof(ItemQualityMeter),
                new PropertyMetadata(false));

        public int QualityScore
        {
            get { return (int)GetValue(QualityScoreProperty); }
            set { SetValue(QualityScoreProperty, value); }
        }

        public string QualityLabel
        {
            get { return (string)GetValue(QualityLabelProperty); }
            set { SetValue(QualityLabelProperty, value); }
        }

        public string QualityTier
        {
            get { return (string)GetValue(QualityTierProperty); }
            set { SetValue(QualityTierProperty, value); }
        }

        public double ProgressWidth
        {
            get { return (double)GetValue(ProgressWidthProperty); }
            set { SetValue(ProgressWidthProperty, value); }
        }

        public bool ShowGGBadge
        {
            get { return (bool)GetValue(ShowGGBadgeProperty); }
            set { SetValue(ShowGGBadgeProperty, value); }
        }

        public bool ShowBudgetBadge
        {
            get { return (bool)GetValue(ShowBudgetBadgeProperty); }
            set { SetValue(ShowBudgetBadgeProperty, value); }
        }

        public ItemQualityMeter()
        {
            try
            {
                InitializeComponent();
                LogToFile("ItemQualityMeter: Initialized successfully");
            }
            catch (Exception ex)
            {
                LogToFile($"ItemQualityMeter: Initialization error: {ex.Message}");
                throw;
            }
        }

        private static void OnQualityScoreChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
        {
            try
            {
                var meter = d as ItemQualityMeter;
                if (meter != null)
                {
                    int score = (int)e.NewValue;
                    LogToFile($"ItemQualityMeter: QualityScore changed to {score}");
                    
                    // Use a safe fixed width to prevent layout instability
                    const double SAFE_WIDTH = 50.0;
                    meter.ProgressWidth = Math.Max(0, Math.Min(SAFE_WIDTH, (score / 100.0) * SAFE_WIDTH));
                    LogToFile($"ItemQualityMeter: ProgressWidth set to {meter.ProgressWidth}");
                
                    // Determine quality tier and label
                    if (score >= 90)
                    {
                        meter.QualityTier = "Legendary";
                        meter.QualityLabel = "Legendary";
                        meter.ShowGGBadge = true;
                        meter.ShowBudgetBadge = false;
                    }
                    else if (score >= 70)
                    {
                        meter.QualityTier = "Excellent";
                        meter.QualityLabel = "Excellent";
                        meter.ShowGGBadge = false;
                        meter.ShowBudgetBadge = false;
                    }
                    else if (score >= 50)
                    {
                        meter.QualityTier = "Good";
                        meter.QualityLabel = "Good";
                        meter.ShowGGBadge = false;
                        meter.ShowBudgetBadge = false;
                    }
                    else
                    {
                        meter.QualityTier = "Standard";
                        meter.QualityLabel = "Standard";
                        meter.ShowGGBadge = false;
                        meter.ShowBudgetBadge = score < 30;
                    }
                    LogToFile($"ItemQualityMeter: Set tier to {meter.QualityTier}");
                }
            }
            catch (Exception ex)
            {
                LogToFile($"ItemQualityMeter: OnQualityScoreChanged error: {ex.Message}");
                LogToFile($"ItemQualityMeter: Stack trace: {ex.StackTrace}");
            }
        }

        protected override void OnRenderSizeChanged(SizeChangedInfo sizeInfo)
        {
            try
            {
                LogToFile($"ItemQualityMeter: OnRenderSizeChanged - Width changed: {sizeInfo.WidthChanged}, ActualWidth: {ActualWidth}");
                base.OnRenderSizeChanged(sizeInfo);
                
                // CRITICAL FIX: Don't update ProgressWidth here as it causes layout loops
                // The width should be controlled by the initial calculation only
                LogToFile($"ItemQualityMeter: Skipping ProgressWidth update to prevent layout instability");
            }
            catch (Exception ex)
            {
                LogToFile($"ItemQualityMeter: OnRenderSizeChanged error: {ex.Message}");
                LogToFile($"ItemQualityMeter: OnRenderSizeChanged stack trace: {ex.StackTrace}");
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