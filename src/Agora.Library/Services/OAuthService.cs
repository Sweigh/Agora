using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Net;
using System.Net.Http;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.Extensions.DependencyInjection;
using Agora.Library.Shared;

namespace Agora.Library.Services;

/// <summary>
/// Service to handle OAuth 2.1 authentication with GGG's Path of Exile API.
/// Uses Authorization Code flow with PKCE for desktop applications.
/// </summary>
public sealed class OAuthService : IDisposable
{
    private readonly IServiceProvider _serviceProvider;
    private readonly DataManagerService _dataManager;
    private HttpListener _callbackListener;
    private string _codeVerifier;
    private CancellationTokenSource _listenerCts;

    // OAuth endpoints (from GGG Developer Docs)
    private const string AuthorizationEndpoint = "https://www.pathofexile.com/oauth/authorize";
    private const string TokenEndpoint = "https://www.pathofexile.com/oauth/token";
    private const string RedirectUri = "http://localhost:8347/callback";

    // Required scope for Currency Exchange API
    private const string RequiredScope = "service:cxapi";

    // Client ID - this should be set in config after registering app at pathofexile.com/developer
    private string ClientId => _dataManager?.Config?.Options?.OAuthClientId ?? "";

    // Token storage
    private OAuthTokens _tokens;
    private readonly object _tokenLock = new object();

    public OAuthService(IServiceProvider serviceProvider)
    {
        _serviceProvider = serviceProvider;
        _dataManager = serviceProvider.GetRequiredService<DataManagerService>();
        LoadTokensFromConfig();
    }

    /// <summary>
    /// Gets whether the user is currently authenticated
    /// </summary>
    public bool IsAuthenticated
    {
        get
        {
            lock (_tokenLock)
            {
                return _tokens != null &&
                       !string.IsNullOrEmpty(_tokens.AccessToken) &&
                       _tokens.ExpiresAt > DateTime.UtcNow;
            }
        }
    }

    /// <summary>
    /// Gets whether we have a refresh token to attempt re-authentication
    /// </summary>
    public bool HasRefreshToken
    {
        get
        {
            lock (_tokenLock)
            {
                return _tokens != null && !string.IsNullOrEmpty(_tokens.RefreshToken);
            }
        }
    }

    /// <summary>
    /// Gets the current access token, refreshing if necessary
    /// </summary>
    public async Task<string> GetAccessTokenAsync()
    {
        lock (_tokenLock)
        {
            // Return valid token
            if (_tokens != null &&
                !string.IsNullOrEmpty(_tokens.AccessToken) &&
                _tokens.ExpiresAt > DateTime.UtcNow.AddMinutes(5)) // 5 min buffer
            {
                return _tokens.AccessToken;
            }
        }

        // Try to refresh if we have a refresh token
        if (HasRefreshToken)
        {
            var refreshed = await RefreshTokensAsync();
            if (refreshed)
            {
                lock (_tokenLock)
                {
                    return _tokens?.AccessToken;
                }
            }
        }

        return null;
    }

    /// <summary>
    /// Starts the OAuth authorization flow by opening the browser
    /// </summary>
    public async Task<bool> StartAuthorizationAsync()
    {
        if (string.IsNullOrEmpty(ClientId))
        {
            DebugLogger.WriteLine("[OAuth] Error: No client ID configured. Register app at pathofexile.com/developer");
            return false;
        }

        try
        {
            // Generate PKCE code verifier and challenge
            _codeVerifier = GenerateCodeVerifier();
            var codeChallenge = GenerateCodeChallenge(_codeVerifier);

            // Build authorization URL
            var state = GenerateRandomString(32);
            var authUrl = $"{AuthorizationEndpoint}?" +
                $"client_id={Uri.EscapeDataString(ClientId)}&" +
                $"response_type=code&" +
                $"scope={Uri.EscapeDataString(RequiredScope)}&" +
                $"state={Uri.EscapeDataString(state)}&" +
                $"redirect_uri={Uri.EscapeDataString(RedirectUri)}&" +
                $"code_challenge={Uri.EscapeDataString(codeChallenge)}&" +
                $"code_challenge_method=S256";

            DebugLogger.WriteLine($"[OAuth] Starting authorization flow");

            // Start callback listener
            _listenerCts = new CancellationTokenSource();
            var authCode = await StartCallbackListenerAsync(state, _listenerCts.Token);

            if (string.IsNullOrEmpty(authCode))
            {
                DebugLogger.WriteLine("[OAuth] Authorization failed - no auth code received");
                return false;
            }

            // Exchange auth code for tokens
            var success = await ExchangeCodeForTokensAsync(authCode);
            if (success)
            {
                SaveTokensToConfig();
                DebugLogger.WriteLine("[OAuth] Authorization successful");
            }

            return success;
        }
        catch (Exception ex)
        {
            DebugLogger.WriteException("[OAuth] Authorization error", ex);
            return false;
        }
    }

    /// <summary>
    /// Gets the authorization URL for manual browser opening
    /// </summary>
    public string GetAuthorizationUrl()
    {
        if (string.IsNullOrEmpty(ClientId))
        {
            return null;
        }

        _codeVerifier = GenerateCodeVerifier();
        var codeChallenge = GenerateCodeChallenge(_codeVerifier);
        var state = GenerateRandomString(32);

        return $"{AuthorizationEndpoint}?" +
            $"client_id={Uri.EscapeDataString(ClientId)}&" +
            $"response_type=code&" +
            $"scope={Uri.EscapeDataString(RequiredScope)}&" +
            $"state={Uri.EscapeDataString(state)}&" +
            $"redirect_uri={Uri.EscapeDataString(RedirectUri)}&" +
            $"code_challenge={Uri.EscapeDataString(codeChallenge)}&" +
            $"code_challenge_method=S256";
    }

    /// <summary>
    /// Starts listening for OAuth callback and opens browser
    /// </summary>
    private async Task<string> StartCallbackListenerAsync(string expectedState, CancellationToken cancellationToken)
    {
        try
        {
            _callbackListener = new HttpListener();
            _callbackListener.Prefixes.Add("http://localhost:8347/");
            _callbackListener.Start();

            // Open browser to authorization URL
            var authUrl = $"{AuthorizationEndpoint}?" +
                $"client_id={Uri.EscapeDataString(ClientId)}&" +
                $"response_type=code&" +
                $"scope={Uri.EscapeDataString(RequiredScope)}&" +
                $"state={Uri.EscapeDataString(expectedState)}&" +
                $"redirect_uri={Uri.EscapeDataString(RedirectUri)}&" +
                $"code_challenge={Uri.EscapeDataString(GenerateCodeChallenge(_codeVerifier))}&" +
                $"code_challenge_method=S256";

            Process.Start(new ProcessStartInfo(authUrl) { UseShellExecute = true });

            // Wait for callback with timeout (5 minutes)
            var timeoutCts = new CancellationTokenSource(TimeSpan.FromMinutes(5));
            var linkedCts = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken, timeoutCts.Token);

            var context = await _callbackListener.GetContextAsync().WaitAsync(linkedCts.Token);
            var request = context.Request;
            var response = context.Response;

            // Parse query parameters
            var query = request.QueryString;
            var code = query["code"];
            var state = query["state"];
            var error = query["error"];

            // Send response to browser
            string responseHtml;
            if (!string.IsNullOrEmpty(error))
            {
                responseHtml = "<html><body><h1>Authorization Failed</h1><p>You can close this window.</p></body></html>";
            }
            else if (state != expectedState)
            {
                responseHtml = "<html><body><h1>Authorization Failed</h1><p>State mismatch. You can close this window.</p></body></html>";
                code = null;
            }
            else
            {
                responseHtml = "<html><body><h1>Authorization Successful</h1><p>You can close this window and return to Agora.</p></body></html>";
            }

            var buffer = Encoding.UTF8.GetBytes(responseHtml);
            response.ContentLength64 = buffer.Length;
            await response.OutputStream.WriteAsync(buffer, 0, buffer.Length, cancellationToken);
            response.OutputStream.Close();

            return code;
        }
        catch (OperationCanceledException)
        {
            DebugLogger.WriteLine("[OAuth] Callback listener cancelled/timed out");
            return null;
        }
        catch (Exception ex)
        {
            DebugLogger.WriteException("[OAuth] Callback listener error", ex);
            return null;
        }
        finally
        {
            _callbackListener?.Stop();
            _callbackListener?.Close();
            _callbackListener = null;
        }
    }

    /// <summary>
    /// Exchanges authorization code for access and refresh tokens
    /// </summary>
    private async Task<bool> ExchangeCodeForTokensAsync(string authCode)
    {
        try
        {
            using var client = new HttpClient();
            var content = new FormUrlEncodedContent(new Dictionary<string, string>
            {
                ["grant_type"] = "authorization_code",
                ["client_id"] = ClientId,
                ["code"] = authCode,
                ["redirect_uri"] = RedirectUri,
                ["code_verifier"] = _codeVerifier
            });

            var response = await client.PostAsync(TokenEndpoint, content);
            var responseBody = await response.Content.ReadAsStringAsync();

            if (!response.IsSuccessStatusCode)
            {
                DebugLogger.WriteLine($"[OAuth] Token exchange failed: {response.StatusCode} - {responseBody}");
                return false;
            }

            var tokenResponse = JsonSerializer.Deserialize<OAuthTokenResponse>(responseBody);
            if (tokenResponse == null || string.IsNullOrEmpty(tokenResponse.AccessToken))
            {
                DebugLogger.WriteLine("[OAuth] Token exchange failed: Invalid response");
                return false;
            }

            lock (_tokenLock)
            {
                _tokens = new OAuthTokens
                {
                    AccessToken = tokenResponse.AccessToken,
                    RefreshToken = tokenResponse.RefreshToken,
                    TokenType = tokenResponse.TokenType,
                    Scope = tokenResponse.Scope,
                    ExpiresAt = DateTime.UtcNow.AddSeconds(tokenResponse.ExpiresIn - 60) // 1 min buffer
                };
            }

            DebugLogger.WriteLine($"[OAuth] Token exchange successful. Expires at: {_tokens.ExpiresAt}");
            return true;
        }
        catch (Exception ex)
        {
            DebugLogger.WriteException("[OAuth] Token exchange error", ex);
            return false;
        }
    }

    /// <summary>
    /// Refreshes the access token using the refresh token
    /// </summary>
    private async Task<bool> RefreshTokensAsync()
    {
        string refreshToken;
        lock (_tokenLock)
        {
            refreshToken = _tokens?.RefreshToken;
        }

        if (string.IsNullOrEmpty(refreshToken))
        {
            return false;
        }

        try
        {
            using var client = new HttpClient();
            var content = new FormUrlEncodedContent(new Dictionary<string, string>
            {
                ["grant_type"] = "refresh_token",
                ["client_id"] = ClientId,
                ["refresh_token"] = refreshToken
            });

            var response = await client.PostAsync(TokenEndpoint, content);
            var responseBody = await response.Content.ReadAsStringAsync();

            if (!response.IsSuccessStatusCode)
            {
                DebugLogger.WriteLine($"[OAuth] Token refresh failed: {response.StatusCode}");

                // Clear tokens if refresh failed (user needs to re-authorize)
                lock (_tokenLock)
                {
                    _tokens = null;
                }
                SaveTokensToConfig();
                return false;
            }

            var tokenResponse = JsonSerializer.Deserialize<OAuthTokenResponse>(responseBody);
            if (tokenResponse == null || string.IsNullOrEmpty(tokenResponse.AccessToken))
            {
                return false;
            }

            lock (_tokenLock)
            {
                _tokens = new OAuthTokens
                {
                    AccessToken = tokenResponse.AccessToken,
                    RefreshToken = tokenResponse.RefreshToken ?? refreshToken, // Keep old if not provided
                    TokenType = tokenResponse.TokenType,
                    Scope = tokenResponse.Scope,
                    ExpiresAt = DateTime.UtcNow.AddSeconds(tokenResponse.ExpiresIn - 60)
                };
            }

            SaveTokensToConfig();
            DebugLogger.WriteLine("[OAuth] Token refresh successful");
            return true;
        }
        catch (Exception ex)
        {
            DebugLogger.WriteException("[OAuth] Token refresh error", ex);
            return false;
        }
    }

    /// <summary>
    /// Logs out and clears stored tokens
    /// </summary>
    public void Logout()
    {
        lock (_tokenLock)
        {
            _tokens = null;
        }
        SaveTokensToConfig();
        DebugLogger.WriteLine("[OAuth] Logged out");
    }

    /// <summary>
    /// Cancels any pending authorization flow
    /// </summary>
    public void CancelAuthorization()
    {
        _listenerCts?.Cancel();
        _callbackListener?.Stop();
    }

    #region Token Persistence

    private void LoadTokensFromConfig()
    {
        try
        {
            var config = _dataManager?.Config?.Options;
            if (config != null && !string.IsNullOrEmpty(config.OAuthAccessToken))
            {
                lock (_tokenLock)
                {
                    _tokens = new OAuthTokens
                    {
                        AccessToken = config.OAuthAccessToken,
                        RefreshToken = config.OAuthRefreshToken,
                        ExpiresAt = config.OAuthTokenExpiry
                    };
                }
                DebugLogger.WriteLine($"[OAuth] Loaded tokens from config. Expires at: {_tokens?.ExpiresAt}");
            }
        }
        catch (Exception ex)
        {
            DebugLogger.WriteException("[OAuth] Error loading tokens from config", ex);
        }
    }

    private void SaveTokensToConfig()
    {
        try
        {
            var config = _dataManager?.Config?.Options;
            if (config != null)
            {
                lock (_tokenLock)
                {
                    config.OAuthAccessToken = _tokens?.AccessToken ?? "";
                    config.OAuthRefreshToken = _tokens?.RefreshToken ?? "";
                    config.OAuthTokenExpiry = _tokens?.ExpiresAt ?? DateTime.MinValue;
                }
                _dataManager.SaveConfiguration();
            }
        }
        catch (Exception ex)
        {
            DebugLogger.WriteException("[OAuth] Error saving tokens to config", ex);
        }
    }

    #endregion

    #region PKCE Helpers

    private static string GenerateCodeVerifier()
    {
        // Generate 32 random bytes (256 bits)
        var bytes = new byte[32];
        using (var rng = RandomNumberGenerator.Create())
        {
            rng.GetBytes(bytes);
        }
        return Base64UrlEncode(bytes);
    }

    private static string GenerateCodeChallenge(string codeVerifier)
    {
        using (var sha256 = SHA256.Create())
        {
            var challengeBytes = sha256.ComputeHash(Encoding.ASCII.GetBytes(codeVerifier));
            return Base64UrlEncode(challengeBytes);
        }
    }

    private static string GenerateRandomString(int length)
    {
        var bytes = new byte[length];
        using (var rng = RandomNumberGenerator.Create())
        {
            rng.GetBytes(bytes);
        }
        return Base64UrlEncode(bytes).Substring(0, length);
    }

    private static string Base64UrlEncode(byte[] bytes)
    {
        return Convert.ToBase64String(bytes)
            .Replace('+', '-')
            .Replace('/', '_')
            .TrimEnd('=');
    }

    #endregion

    public void Dispose()
    {
        _listenerCts?.Cancel();
        _listenerCts?.Dispose();
        _callbackListener?.Close();
    }
}

/// <summary>
/// OAuth tokens stored in memory and config
/// </summary>
public sealed class OAuthTokens
{
    public string AccessToken { get; set; }
    public string RefreshToken { get; set; }
    public string TokenType { get; set; }
    public string Scope { get; set; }
    public DateTime ExpiresAt { get; set; }
}

/// <summary>
/// OAuth token response from GGG API
/// </summary>
internal sealed class OAuthTokenResponse
{
    [JsonPropertyName("access_token")]
    public string AccessToken { get; set; }

    [JsonPropertyName("refresh_token")]
    public string RefreshToken { get; set; }

    [JsonPropertyName("token_type")]
    public string TokenType { get; set; }

    [JsonPropertyName("expires_in")]
    public int ExpiresIn { get; set; }

    [JsonPropertyName("scope")]
    public string Scope { get; set; }
}
