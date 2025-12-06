using System;
using System.Globalization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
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
        var win = _serviceProvider.GetRequiredService<MainWindow>();
        if (win.IsVisible)
        {
            win.HideWindow();
        }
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
        NavigateTo("Regex");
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
    private Window _splashWindow;

    public void ShowSplashView()
    {
        Application.Current.Dispatcher.Invoke(() =>
        {
            _splashWindow = new Window
            {
                WindowStyle = WindowStyle.None,
                AllowsTransparency = true,
                Background = System.Windows.Media.Brushes.Transparent,
                Width = 400,
                Height = 200,
                WindowStartupLocation = WindowStartupLocation.CenterScreen,
                Topmost = true,
                Content = new TextBlock
                {
                    Text = "Loading Agora...",
                    Foreground = System.Windows.Media.Brushes.White,
                    FontSize = 24,
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center
                }
            };
            _splashWindow.Show();
            _splashWindow.UpdateLayout();
        }, DispatcherPriority.Render);
    }

    public void CloseSplashView()
    {
        DelegateActionToUiThread(() =>
        {
            _splashWindow?.Close();
            _splashWindow = null;
        });
    }

    public void UpdateSplashStatus(string status)
    {
        DelegateActionToUiThread(() =>
        {
            if (_splashWindow?.Content is TextBlock tb)
            {
                tb.Text = status;
            }
        });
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
