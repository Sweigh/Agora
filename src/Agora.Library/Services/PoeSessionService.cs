using System;
using System.Net.Http;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.Extensions.DependencyInjection;
using Agora.Library.Shared;

namespace Agora.Library.Services;

/// <summary>
/// Service to manage the POESESSID cookie for GGG API authentication.
/// This is a session-based authentication approach (not OAuth) that captures
/// the user's session cookie after they log in via the web interface.
/// </summary>
public sealed class PoeSessionService
{
    private readonly IServiceProvider _serviceProvider;
    private readonly DataManagerService _dataManager;
    private readonly object _sessionLock = new object();

    private string _sessionCookie;
    private string _accountName;

    public PoeSessionService(IServiceProvider serviceProvider)
    {
        _serviceProvider = serviceProvider;
        _dataManager = serviceProvider.GetRequiredService<DataManagerService>();
        LoadFromConfig();
    }

    /// <summary>
    /// Gets whether the user has a session cookie stored
    /// </summary>
    public bool IsLoggedIn
    {
        get
        {
            lock (_sessionLock)
            {
                return !string.IsNullOrEmpty(_sessionCookie);
            }
        }
    }

    /// <summary>
    /// Gets the current session cookie value
    /// </summary>
    public string SessionCookie
    {
        get
        {
            lock (_sessionLock)
            {
                return _sessionCookie;
            }
        }
    }

    /// <summary>
    /// Gets the account name associated with the current session
    /// </summary>
    public string AccountName
    {
        get
        {
            lock (_sessionLock)
            {
                return _accountName;
            }
        }
    }

    /// <summary>
    /// Sets the session from a successful login
    /// </summary>
    /// <param name="cookie">The POESESSID cookie value</param>
    /// <param name="accountName">Optional account name</param>
    public void SetSession(string cookie, string accountName = null)
    {
        if (string.IsNullOrWhiteSpace(cookie))
        {
            DebugLogger.WriteLine("[PoeSession] Attempted to set empty session cookie");
            return;
        }

        lock (_sessionLock)
        {
            _sessionCookie = cookie;
            _accountName = accountName;
        }

        SaveToConfig();
        DebugLogger.WriteLine($"[PoeSession] Session set for account: {accountName ?? "Unknown"}");
    }

    /// <summary>
    /// Clears the current session (logout)
    /// </summary>
    public void ClearSession()
    {
        lock (_sessionLock)
        {
            _sessionCookie = null;
            _accountName = null;
        }

        SaveToConfig();
        DebugLogger.WriteLine("[PoeSession] Session cleared");
    }

    /// <summary>
    /// Validates the current session by making a test API call
    /// </summary>
    /// <returns>True if session is valid, false otherwise</returns>
    public async Task<bool> ValidateSessionAsync(CancellationToken cancellationToken = default)
    {
        string cookie;
        lock (_sessionLock)
        {
            cookie = _sessionCookie;
        }

        if (string.IsNullOrEmpty(cookie))
        {
            return false;
        }

        try
        {
            // Make a lightweight request to check if session is valid
            // Using the trade history endpoint with a small request
            using var client = new HttpClient();
            client.DefaultRequestHeaders.Add("Cookie", $"POESESSID={cookie}");
            client.DefaultRequestHeaders.Add("User-Agent", Strings.Net.UserAgent);
            client.DefaultRequestHeaders.Add("Accept", "application/json");
            client.DefaultRequestHeaders.Add("X-Requested-With", "XMLHttpRequest");

            // Try PoE2 history endpoint first (more likely to be used)
            var response = await client.GetAsync(
                "https://www.pathofexile.com/api/trade2/history/Standard",
                cancellationToken);

            if (response.StatusCode == System.Net.HttpStatusCode.Unauthorized ||
                response.StatusCode == System.Net.HttpStatusCode.Forbidden)
            {
                DebugLogger.WriteLine($"[PoeSession] Session validation failed: {response.StatusCode}");
                return false;
            }

            // Any other response (including 200, 429) means session is valid
            DebugLogger.WriteLine("[PoeSession] Session validated successfully");
            return true;
        }
        catch (Exception ex)
        {
            DebugLogger.WriteException("[PoeSession] Session validation error", ex);
            return false;
        }
    }

    /// <summary>
    /// Loads session from config on startup
    /// </summary>
    public void LoadFromConfig()
    {
        try
        {
            var config = _dataManager?.Config?.Options;
            if (config != null)
            {
                lock (_sessionLock)
                {
                    _sessionCookie = config.PoeSessionCookie;
                    _accountName = config.PoeSessionAccountName;
                }

                if (!string.IsNullOrEmpty(_sessionCookie))
                {
                    DebugLogger.WriteLine($"[PoeSession] Loaded session from config for account: {_accountName ?? "Unknown"}");
                }
            }
        }
        catch (Exception ex)
        {
            DebugLogger.WriteException("[PoeSession] Error loading session from config", ex);
        }
    }

    /// <summary>
    /// Saves session to config for persistence
    /// </summary>
    public void SaveToConfig()
    {
        try
        {
            var config = _dataManager?.Config?.Options;
            if (config != null)
            {
                lock (_sessionLock)
                {
                    config.PoeSessionCookie = _sessionCookie ?? "";
                    config.PoeSessionAccountName = _accountName ?? "";
                }
                _dataManager.SaveConfiguration();
            }
        }
        catch (Exception ex)
        {
            DebugLogger.WriteException("[PoeSession] Error saving session to config", ex);
        }
    }

    /// <summary>
    /// Gets the HTTP cookie header value for API requests
    /// </summary>
    /// <returns>Cookie header value or null if not logged in</returns>
    public string GetCookieHeader()
    {
        lock (_sessionLock)
        {
            if (string.IsNullOrEmpty(_sessionCookie))
                return null;

            return $"POESESSID={_sessionCookie}";
        }
    }
}
