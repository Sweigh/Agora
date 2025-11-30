using System;
using System.Collections.Generic;
using System.Threading;
using System.Threading.Tasks;

namespace Agora.Library.Models;

/// <summary>
/// Class used by Agora to handle and launch task objects.
/// </summary>
internal sealed class TaskManager
{
    private static CancellationTokenSource PriceCts { get; set; } = null;
    private static CancellationTokenSource MainUpdaterCts { get; set; } = null;

    internal Task PriceTask { get; set; } = null;
    internal Task NinjaTask { get; set; } = null;
    internal Task MainUpdaterTask { get; set; } = null;

    /// <summary>
    /// Avoid price check spam, previous threads need to end properly.
    /// </summary>
    [Obsolete("Use CancelPreviousTasksAsync() instead to prevent blocking.")]
    internal void CancelPreviousTasks()
    {
        if (MainUpdaterTask is not null && !MainUpdaterTask.IsCompleted)
        {
            MainUpdaterCts?.Cancel();
        }
        if (PriceTask is not null && !PriceTask.IsCompleted)
        {
            PriceCts?.Cancel();
        }
        MainUpdaterTask?.Wait();
        PriceTask?.Wait();
        MainUpdaterCts?.Dispose();
        PriceCts?.Dispose();
    }

    /// <summary>
    /// Cancel previous tasks with timeout to prevent indefinite blocking.
    /// This prevents sequential hotkey presses from hanging when tasks don't complete promptly.
    /// </summary>
    /// <param name="timeoutMs">Maximum time to wait for tasks to complete (default 2000ms)</param>
    internal async Task CancelPreviousTasksAsync(int timeoutMs = 2000)
    {
        if (MainUpdaterTask is not null && !MainUpdaterTask.IsCompleted)
        {
            MainUpdaterCts?.Cancel();
        }
        if (PriceTask is not null && !PriceTask.IsCompleted)
        {
            PriceCts?.Cancel();
        }

        var tasksToWait = new List<Task>();
        if (MainUpdaterTask is not null) tasksToWait.Add(MainUpdaterTask);
        if (PriceTask is not null) tasksToWait.Add(PriceTask);

        if (tasksToWait.Count > 0)
        {
            // Wait with timeout - don't block indefinitely
            await Task.WhenAny(
                Task.WhenAll(tasksToWait),
                Task.Delay(timeoutMs)
            );
        }

        MainUpdaterCts?.Dispose();
        PriceCts?.Dispose();
    }

    /// <summary>
    /// Cancel previous tasks without waiting. Safe for UI thread - prevents deadlock.
    /// Use this instead of CancelPreviousTasksAsync when called from UI thread context.
    /// </summary>
    internal void CancelPreviousTasksFireAndForget()
    {
        if (MainUpdaterTask is not null && !MainUpdaterTask.IsCompleted)
        {
            MainUpdaterCts?.Cancel();
        }
        if (PriceTask is not null && !PriceTask.IsCompleted)
        {
            PriceCts?.Cancel();
        }
        // Don't wait - let tasks complete on their own
        // Don't dispose CTS here - tasks may still reference them
        // CTS will be disposed when new ones are created via GetMainUpdaterToken/GetPriceToken
    }

    internal CancellationToken GetMainUpdaterToken(bool initCts = false)
    {
        if (initCts)
        {
            MainUpdaterCts = new();
        }
        return MainUpdaterCts.Token;
    }

    internal CancellationToken GetPriceToken(bool initCts = false)
    {
        if (initCts)
        {
            PriceCts = new();
        }
        return PriceCts.Token;
    }
}
