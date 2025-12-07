using System;
using System.Globalization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Media.Effects;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using Agora.Library.Models.Enums;
using Agora.Library.Models.Serializable;
using Agora.Library.Services;
using Agora.Library.Services.Interface;
using Microsoft.Extensions.DependencyInjection;

namespace Agora.UI.Blazor.Services;

/// <summary>
/// Navigation service for Blazor Hybrid UI.
/// Handles navigation between views and UI thread delegation.
/// </summary>
public class BlazorNavigationService(IServiceProvider serviceProvider) : INavigationService
{
    private readonly IServiceProvider _serviceProvider = serviceProvider;

    // Current navigation state (which view is shown in Blazor)
    public string CurrentView { get; set; } = "Quick";
    public event Action<string>? OnNavigationChanged;

    /// <summary>
    /// Navigate to a specific view and notify subscribers
    /// </summary>
    public void NavigateToView(string viewName)
    {
        CurrentView = viewName;
        OnNavigationChanged?.Invoke(viewName);
    }

    public void InstantiateMainView()
    {
        // MainWindow is already created by DI, just ensure it's ready
        _serviceProvider.GetRequiredService<MainWindow>();
    }

    public void ShowMainView()
    {
        DelegateActionToUiThread(() =>
        {
            try
            {
                var mainWindow = _serviceProvider.GetRequiredService<MainWindow>();
                // Use ShowWithoutFocus to prevent stealing focus from game client during lookups
                mainWindow.ShowWithoutFocus();
            }
            catch (Exception)
            {
                // Ignore show errors
            }
        });
    }

    public bool IsVisibleMainView()
    {
        return _serviceProvider.GetRequiredService<MainWindow>().IsVisible;
    }

    public void CloseMainView()
    {
        DelegateActionToUiThread(() =>
        {
            var win = _serviceProvider.GetRequiredService<MainWindow>();
            if (win.IsVisible)
            {
                win.HideWindow();
            }
        });
    }

    public void ShowEditorView()
    {
        DelegateActionToUiThread(() =>
        {
            try
            {
                // Check if an EditorWindow is already open
                foreach (System.Windows.Window window in Application.Current.Windows)
                {
                    if (window is EditorWindow existingEditor)
                    {
                        existingEditor.ShowAndActivate();
                        return;
                    }
                }

                // Create and show a new EditorWindow
                var editorWindow = _serviceProvider.GetRequiredService<EditorWindow>();
                editorWindow.ShowAndActivate();
            }
            catch (Exception)
            {
                // Ignore errors opening editor
            }
        });
    }

    public void ShowSettingsView()
    {
        DelegateActionToUiThread(() =>
        {
            try
            {
                // Check if a SettingsWindow is already open
                foreach (System.Windows.Window window in Application.Current.Windows)
                {
                    if (window is SettingsWindow existingSettings)
                    {
                        existingSettings.Activate();
                        return;
                    }
                }

                // Create and show a new SettingsWindow
                var settingsWindow = _serviceProvider.GetRequiredService<SettingsWindow>();
                settingsWindow.Show();
                settingsWindow.Activate();
            }
            catch (Exception ex)
            {
                // Log the error to help diagnose issues
                System.Diagnostics.Debug.WriteLine($"Error opening settings: {ex}");
                MessageBox.Show($"Error opening settings: {ex.Message}\n\n{ex.StackTrace}", "Settings Error", MessageBoxButton.OK, MessageBoxImage.Error);
            }
        });
    }

    public void ShowConfigView()
    {
        NavigateTo("Config");
    }

    public void ShowRegexView()
    {
        DelegateActionToUiThread(() =>
        {
            try
            {
                // Check if a RegexWindow is already open
                foreach (System.Windows.Window window in Application.Current.Windows)
                {
                    if (window is RegexWindow existingRegex)
                    {
                        existingRegex.Activate();
                        return;
                    }
                }

                // Create and show a new RegexWindow
                var regexWindow = _serviceProvider.GetRequiredService<RegexWindow>();
                regexWindow.Show();
                regexWindow.Activate();
            }
            catch (Exception ex)
            {
                System.Diagnostics.Debug.WriteLine($"Error opening regex manager: {ex}");
            }
        });
    }

    public void ShowPopupView(string imgName)
    {
        // TODO: Implement popup view in Blazor
    }

    public void ShowStartView()
    {
        NavigateTo("Start");
    }

    public void ShowPathConfigView()
    {
        ShowPathConfigView(PathConfigMode.FirstRun);
    }

    /// <summary>
    /// Shows the path configuration dialog as a blocking modal.
    /// </summary>
    /// <param name="mode">The mode determining dialog behavior.</param>
    /// <param name="message">Optional message to display.</param>
    /// <returns>True if user configured paths and clicked Continue, false if cancelled.</returns>
    public bool ShowPathConfigView(PathConfigMode mode, string? message = null)
    {
        bool result = false;

        Application.Current.Dispatcher.Invoke(() =>
        {
            try
            {
                var pathConfigWindow = new PathConfigWindow(mode, message);
                result = pathConfigWindow.ShowDialog() ?? false;
            }
            catch (Exception ex)
            {
                System.Diagnostics.Debug.WriteLine($"Error showing path config: {ex}");
            }
        });

        return result;
    }

    private void NavigateTo(string viewName)
    {
        CurrentView = viewName;
        OnNavigationChanged?.Invoke(viewName);
    }

    // Splash screen handling
    private Window? _splashWindow;
    private TextBlock? _splashStatusText;
    private System.Diagnostics.Stopwatch? _splashStatusStopwatch;
    private const int MinSplashMessageMs = 500; // Minimum time each message stays visible

    public void ShowSplashView()
    {
        Application.Current.Dispatcher.Invoke(() =>
        {
            // Create the splash image with glow effect
            var splashImage = new Image
            {
                Width = 425,
                Height = 425,
                Stretch = Stretch.Uniform,
                HorizontalAlignment = HorizontalAlignment.Center,
                VerticalAlignment = VerticalAlignment.Center,
                Effect = new DropShadowEffect
                {
                    BlurRadius = 20,
                    ShadowDepth = 0,
                    Opacity = 0.4,
                    Color = Color.FromRgb(0x40, 0xC4, 0xFF) // Cyan glow
                }
            };

            // Load splash image from resources
            try
            {
                var uri = new Uri("pack://application:,,,/Assets/Splash.png");
                splashImage.Source = new BitmapImage(uri);
            }
            catch
            {
                // Image not found, continue without it
            }

            // Create status text with white foreground
            _splashStatusText = new TextBlock
            {
                Text = "Preparing to launch...",
                Foreground = new SolidColorBrush(Colors.White),
                FontSize = 14,
                FontFamily = new FontFamily("Segoe UI"),
                HorizontalAlignment = HorizontalAlignment.Center,
                Effect = new DropShadowEffect
                {
                    BlurRadius = 5,
                    ShadowDepth = 0,
                    Opacity = 0.8,
                    Color = Colors.Black
                }
            };

            // Wrap text in dark background with smooth gradient fade to transparent
            var statusBorder = new Border
            {
                Background = new RadialGradientBrush
                {
                    GradientOrigin = new Point(0.5, 0.5),
                    Center = new Point(0.5, 0.5),
                    RadiusX = 0.5,  // Smaller radius so gradient reaches transparent before border edge
                    RadiusY = 0.5,
                    GradientStops = new GradientStopCollection
                    {
                        new GradientStop(Color.FromArgb(0xCC, 0x00, 0x00, 0x00), 0.0),   // Dark center
                        new GradientStop(Color.FromArgb(0x99, 0x00, 0x00, 0x00), 0.3),   // Still readable
                        new GradientStop(Color.FromArgb(0x44, 0x00, 0x00, 0x00), 0.6),   // Fading
                        new GradientStop(Color.FromArgb(0x00, 0x00, 0x00, 0x00), 1.0)    // Fully transparent at edge
                    }
                },
                Padding = new Thickness(60, 20, 60, 20),  // Larger padding so text stays in opaque center
                HorizontalAlignment = HorizontalAlignment.Center,
                Margin = new Thickness(0, 10, 0, 0),
                Child = _splashStatusText
            };

            // Create layout grid
            var grid = new Grid { Margin = new Thickness(15) };
            grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });

            Grid.SetRow(splashImage, 0);
            Grid.SetRow(statusBorder, 1);
            grid.Children.Add(splashImage);
            grid.Children.Add(statusBorder);

            _splashWindow = new Window
            {
                WindowStyle = WindowStyle.None,
                AllowsTransparency = true,
                Background = Brushes.Transparent,
                SizeToContent = SizeToContent.WidthAndHeight,
                WindowStartupLocation = WindowStartupLocation.CenterScreen,
                Topmost = true,
                ShowInTaskbar = false,
                Content = grid,
                Opacity = 0.3 // Start slightly transparent for fade-in
            };

            _splashWindow.Show();
            _splashWindow.UpdateLayout();

            // Fade in animation
            var fadeIn = new DoubleAnimation
            {
                From = 0.3,
                To = 1,
                Duration = TimeSpan.FromSeconds(0.4),
                EasingFunction = new QuadraticEase { EasingMode = EasingMode.EaseOut }
            };
            _splashWindow.BeginAnimation(UIElement.OpacityProperty, fadeIn);
        }, DispatcherPriority.Render);
    }

    public void CloseSplashView()
    {
        // Ensure final message is visible for minimum time
        if (_splashStatusStopwatch != null)
        {
            var elapsed = (int)_splashStatusStopwatch.ElapsedMilliseconds;
            var remaining = MinSplashMessageMs - elapsed;
            if (remaining > 0)
            {
                WaitWithPump(remaining);
            }
            _splashStatusStopwatch.Stop();
            _splashStatusStopwatch = null;
        }

        DelegateActionToUiThread(() =>
        {
            _splashWindow?.Close();
            _splashWindow = null;
            _splashStatusText = null;
        });
    }

    public void UpdateSplashStatus(string status)
    {
        // Ensure minimum display time for previous message (with UI pumping so it can repaint)
        if (_splashStatusStopwatch != null)
        {
            var elapsed = (int)_splashStatusStopwatch.ElapsedMilliseconds;
            var remaining = MinSplashMessageMs - elapsed;
            if (remaining > 0)
            {
                WaitWithPump(remaining);
            }
        }

        // Update the status text and force render
        Application.Current.Dispatcher.Invoke(() =>
        {
            if (_splashStatusText != null)
            {
                _splashStatusText.Text = status;
            }
        }, DispatcherPriority.Render);

        // Force UI to process the update
        Application.Current.Dispatcher.Invoke(() => { }, DispatcherPriority.Render);

        // Reset stopwatch for this message
        _splashStatusStopwatch ??= new System.Diagnostics.Stopwatch();
        _splashStatusStopwatch.Restart();
    }

    /// <summary>
    /// Waits for specified milliseconds while keeping UI responsive (pumping messages).
    /// </summary>
    private void WaitWithPump(int milliseconds)
    {
        var frame = new DispatcherFrame();
        var timer = new System.Windows.Threading.DispatcherTimer
        {
            Interval = TimeSpan.FromMilliseconds(milliseconds)
        };
        timer.Tick += (s, e) =>
        {
            timer.Stop();
            frame.Continue = false;
        };
        timer.Start();
        Dispatcher.PushFrame(frame);
    }

    public void WaitForTaskWithPump(System.Threading.Tasks.Task task)
    {
        var frame = new DispatcherFrame();
        task.ContinueWith(_ => frame.Continue = false);
        Dispatcher.PushFrame(frame);
    }

    public void ShowUpdateView(GitHubRelease release)
    {
        DelegateActionToUiThread(() =>
        {
            // TODO: Implement update view in Blazor
            NavigateTo("Update");
        });
    }

    public void ShowWhisperView(Tuple<FetchDataListing, OfferInfo> data)
    {
        // TODO: Implement whisper view in Blazor
        NavigateTo("Whisper");
    }

    public void SetMainHandle(object view)
    {
        if (view is Window win)
        {
            _serviceProvider.GetRequiredService<AgoraService>().MainHwnd
                = new System.Windows.Interop.WindowInteropHelper(win).Handle;
        }
    }

    public void DelegateActionToUiThread(Action action)
    {
        if (Application.Current.Dispatcher.CheckAccess())
        {
            action();
            return;
        }
        Application.Current.Dispatcher.BeginInvoke(DispatcherPriority.Normal, action);
    }

    public TResult DelegateFuncToUiThread<TResult>(Func<TResult> func)
    {
        if (Application.Current.Dispatcher.CheckAccess())
        {
            return func();
        }
        return Application.Current.Dispatcher.InvokeAsync(func, DispatcherPriority.Normal).Result;
    }

    public void ShutDownAgora() => Application.Current.Shutdown();

    public void UpdateControlValue(object obj, double value = 0)
    {
        if (obj is TextBox tb && !string.IsNullOrEmpty(tb.Text)
            && double.TryParse(tb.Text, NumberStyles.Any, CultureInfo.InvariantCulture, out double formValue))
        {
            var newVal = Math.Round(formValue + value, 2);
            tb.Text = newVal.ToString("G", CultureInfo.InvariantCulture);
        }
        if (obj is CheckBox cb)
        {
            cb.IsChecked = !cb.IsChecked;
        }
        if (obj is ToggleButton toggle)
        {
            toggle.IsChecked = !toggle.IsChecked;
        }
    }

    public string GetKeyPressed(EventArgs e)
    {
        string keyPressed = string.Empty;
        if (e is KeyEventArgs keyArg)
        {
            var modKeyList = new System.Collections.Generic.List<Key>
            {
                Key.LeftShift, Key.RightShift, Key.LeftCtrl, Key.RightCtrl,
                Key.LWin, Key.RWin, Key.LeftAlt, Key.RightAlt
            };

            var key = keyArg.Key switch
            {
                Key.System => keyArg.SystemKey,
                Key.ImeProcessed => keyArg.ImeProcessedKey,
                Key.DeadCharProcessed => keyArg.DeadCharProcessedKey,
                _ => keyArg.Key,
            };

            bool isModKey = modKeyList.Contains(key);

            if (keyArg.IsDown && !modKeyList.Contains(key))
            {
                var modifiers = new System.Collections.Generic.List<ModifierKeys>();
                if (Keyboard.Modifiers.HasFlag(ModifierKeys.Control) && !isModKey)
                {
                    modifiers.Add(ModifierKeys.Control);
                }
                if (Keyboard.Modifiers.HasFlag(ModifierKeys.Alt) && !isModKey)
                {
                    modifiers.Add(ModifierKeys.Alt);
                }
                if (Keyboard.Modifiers.HasFlag(ModifierKeys.Shift) && !isModKey)
                {
                    modifiers.Add(ModifierKeys.Shift);
                }

                string modifStr = System.ComponentModel.TypeDescriptor.GetConverter(typeof(ModifierKeys)).ConvertToString(Keyboard.Modifiers);
                string hotKey = modifiers.Count is 0 ? $"{key}" : $"{modifStr}+{key}";

                if (VerifyHotKey(hotKey))
                {
                    if (hotKey.Length is 2 && hotKey.StartsWith('D'))
                    {
                        hotKey = hotKey.Replace("D", string.Empty);
                    }
                    keyPressed = hotKey;
                }
            }
            keyArg.Handled = true;
        }
        return keyPressed;
    }

    private bool VerifyHotKey(string hotKeyText)
    {
        if (hotKeyText.EndsWith('+'))
        {
            return false;
        }
        var kc = _serviceProvider.GetRequiredService<System.ComponentModel.TypeConverter>();
        try
        {
            _ = (int)kc.ConvertFromInvariantString(hotKeyText);
            return true;
        }
        catch
        {
            return false;
        }
    }

    private static readonly int MOD_NONE = 0x0;
    private static readonly int MOD_ALT = 0x1;
    private static readonly int MOD_CONTROL = 0x2;
    private static readonly int MOD_SHIFT = 0x4;

    public int GetModifierCode(string modifier)
    {
        static bool GetMod(string text, ModifierKeys modkey)
        {
            return text.ToLowerInvariant().Contains(
                System.ComponentModel.TypeDescriptor.GetConverter(typeof(ModifierKeys))
                    .ConvertToString(modkey).ToLowerInvariant(), StringComparison.Ordinal);
        }

        int mod = MOD_NONE;
        if (GetMod(modifier, ModifierKeys.Control)) mod |= MOD_CONTROL;
        if (GetMod(modifier, ModifierKeys.Alt)) mod |= MOD_ALT;
        if (GetMod(modifier, ModifierKeys.Shift)) mod |= MOD_SHIFT;
        return mod;
    }

    public string GetModifierText(int modifier)
    {
        string returnVal = string.Empty;
        var modifiers = Enum.Parse<ModifierKeys>(modifier.ToString());

        if (modifiers.HasFlag(ModifierKeys.Control) || modifiers.HasFlag(ModifierKeys.Alt) || modifiers.HasFlag(ModifierKeys.Shift))
        {
            returnVal += System.ComponentModel.TypeDescriptor.GetConverter(typeof(ModifierKeys)).ConvertToString(modifiers) + "+";
        }
        return returnVal;
    }

    public void ClearKeyboardFocus() => Keyboard.ClearFocus();

    public string SelectFolder(string title)
    {
        using var dialog = new System.Windows.Forms.FolderBrowserDialog
        {
            Description = title,
            ShowNewFolderButton = false,
            UseDescriptionForTitle = true
        };

        var result = dialog.ShowDialog();
        return result == System.Windows.Forms.DialogResult.OK ? dialog.SelectedPath : null;
    }
}
