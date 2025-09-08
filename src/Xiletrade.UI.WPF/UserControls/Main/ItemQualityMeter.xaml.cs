using System;
using System.Windows;
using System.Windows.Controls;

namespace Xiletrade.UI.WPF.UserControls.Main
{
    public partial class ItemQualityMeter : UserControl
    {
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
            InitializeComponent();
        }

        private static void OnQualityScoreChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
        {
            var meter = d as ItemQualityMeter;
            if (meter != null)
            {
                int score = (int)e.NewValue;
                
                // Update progress bar width (assuming parent width of 50 for compact display)
                meter.ProgressWidth = (score / 100.0) * 50;
                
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
            }
        }

        protected override void OnRenderSizeChanged(SizeChangedInfo sizeInfo)
        {
            base.OnRenderSizeChanged(sizeInfo);
            if (sizeInfo.WidthChanged && ActualWidth > 0)
            {
                // Update progress width based on actual control width
                ProgressWidth = (QualityScore / 100.0) * ActualWidth;
            }
        }
    }
}