using System;
using System.Windows;
using System.Windows.Media.Animation;
using Agora.Library.ViewModels;

namespace Agora.UI.WPF.Views;

public partial class SplashView : Window
{
    public SplashView(SplashViewModel viewModel)
    {
        InitializeComponent();
        DataContext = viewModel;

        // Start with slight transparency for fade-in effect
        Opacity = 0.3;

        // Use ContentRendered which fires after the window actually renders
        ContentRendered += OnContentRendered;
    }

    private void OnContentRendered(object sender, EventArgs e)
    {
        // Fade in from current opacity to full
        var fadeIn = new DoubleAnimation
        {
            From = Opacity,
            To = 1,
            Duration = TimeSpan.FromSeconds(0.4),
            EasingFunction = new QuadraticEase { EasingMode = EasingMode.EaseOut }
        };
        BeginAnimation(OpacityProperty, fadeIn);
    }
}
