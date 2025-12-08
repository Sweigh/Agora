using System;
using System.Linq;
using System.Threading.Tasks;
using System.Windows;
using Microsoft.Web.WebView2.Core;

namespace Agora.UI.Blazor;

/// <summary>
/// Login window for authenticating with Path of Exile website.
/// Captures the POESESSID cookie after successful login.
/// </summary>
public partial class LoginWindow : Window
{
    private TaskCompletionSource<LoginResult>? _loginCompletionSource;
    private bool _isExtracting;

    public LoginWindow()
    {
        InitializeComponent();
        Loaded += LoginWindow_Loaded;
        Closed += LoginWindow_Closed;
    }

    private async void LoginWindow_Loaded(object sender, RoutedEventArgs e)
    {
        try
        {
            // Initialize WebView2
            await LoginWebView.EnsureCoreWebView2Async();

            // Monitor navigation to detect successful login
            LoginWebView.CoreWebView2.NavigationCompleted += CoreWebView2_NavigationCompleted;

            StatusText.Text = "Please sign in with your Path of Exile account...";
        }
        catch (Exception ex)
        {
            StatusText.Text = $"Error initializing browser: {ex.Message}";
        }
    }

    private void LoginWindow_Closed(object? sender, EventArgs e)
    {
        // If window is closed without successful login, complete with failure
        if (_loginCompletionSource != null && !_loginCompletionSource.Task.IsCompleted)
        {
            _loginCompletionSource.TrySetResult(new LoginResult { Success = false });
        }
    }

    private async void CoreWebView2_NavigationCompleted(object? sender, CoreWebView2NavigationCompletedEventArgs e)
    {
        if (_isExtracting) return;

        try
        {
            var uri = new Uri(LoginWebView.Source.ToString());

            // Check if we've navigated away from the login page (indicates successful login)
            // GGG redirects to / or /account after successful login
            if (!uri.AbsolutePath.Contains("/login", StringComparison.OrdinalIgnoreCase) &&
                !uri.AbsolutePath.Contains("/logout", StringComparison.OrdinalIgnoreCase))
            {
                _isExtracting = true;
                StatusText.Text = "Login detected, extracting session...";

                var result = await ExtractSessionCookieAsync();
                if (result.Success)
                {
                    StatusText.Text = $"Logged in as: {result.AccountName ?? "Unknown"}";
                    await Task.Delay(500); // Brief delay so user sees success message

                    _loginCompletionSource?.TrySetResult(result);
                    Dispatcher.Invoke(() => Close());
                }
                else
                {
                    _isExtracting = false;
                    StatusText.Text = "Could not extract session. Please try again.";
                }
            }
        }
        catch (Exception ex)
        {
            StatusText.Text = $"Error: {ex.Message}";
            _isExtracting = false;
        }
    }

    private async Task<LoginResult> ExtractSessionCookieAsync()
    {
        try
        {
            var cookieManager = LoginWebView.CoreWebView2.CookieManager;
            var cookies = await cookieManager.GetCookiesAsync("https://www.pathofexile.com");

            var sessionCookie = cookies.FirstOrDefault(c =>
                c.Name.Equals("POESESSID", StringComparison.OrdinalIgnoreCase));

            if (sessionCookie != null && !string.IsNullOrEmpty(sessionCookie.Value))
            {
                // Try to get account name from the page
                string? accountName = null;
                try
                {
                    // Execute JavaScript to try to find account name on the page
                    var script = @"
                        (function() {
                            // Try to find account name from various page elements
                            var accountLink = document.querySelector('a[href*=""/account/view-profile/""]');
                            if (accountLink) return accountLink.textContent.trim();

                            var profileSpan = document.querySelector('.profile-link');
                            if (profileSpan) return profileSpan.textContent.trim();

                            return null;
                        })();
                    ";
                    var result = await LoginWebView.CoreWebView2.ExecuteScriptAsync(script);
                    if (result != "null" && result != "\"\"")
                    {
                        accountName = result.Trim('"');
                    }
                }
                catch
                {
                    // Account name extraction is optional, continue without it
                }

                return new LoginResult
                {
                    Success = true,
                    SessionCookie = sessionCookie.Value,
                    AccountName = accountName
                };
            }

            return new LoginResult { Success = false };
        }
        catch (Exception ex)
        {
            System.Diagnostics.Debug.WriteLine($"[LoginWindow] Cookie extraction error: {ex.Message}");
            return new LoginResult { Success = false };
        }
    }

    /// <summary>
    /// Shows the login window and waits for the user to complete login.
    /// </summary>
    /// <returns>LoginResult containing session cookie if successful</returns>
    public Task<LoginResult> ShowLoginAsync()
    {
        _loginCompletionSource = new TaskCompletionSource<LoginResult>();

        // Show window on UI thread
        Dispatcher.Invoke(() => Show());

        return _loginCompletionSource.Task;
    }

    /// <summary>
    /// Static helper to create and show login window
    /// </summary>
    public static Task<LoginResult> PromptLoginAsync()
    {
        // Use Invoke (synchronous dispatch) to properly return the Task
        // InvokeAsync(async () => ...) doesn't wait for inner async operations
        return Application.Current.Dispatcher.Invoke(() =>
        {
            var loginWindow = new LoginWindow();
            return loginWindow.ShowLoginAsync();
        });
    }
}

/// <summary>
/// Result of a login attempt
/// </summary>
public class LoginResult
{
    public bool Success { get; set; }
    public string? SessionCookie { get; set; }
    public string? AccountName { get; set; }
}
