using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.Extensions.DependencyInjection;
using Xiletrade.Library.Models.Enums;

namespace Xiletrade.Library.Services;

/// <summary>Service to batch multiple fetch requests into single API calls.</summary>
public sealed class BatchFetchService
{
    private static IServiceProvider _serviceProvider;
    private readonly NetService _netService;
    private readonly RateLimiterService _rateLimiter;
    
    private const int MAX_ITEMS_PER_FETCH = 10; // PoE API limit
    private const int BATCH_DELAY_MS = 100; // Delay to allow batching
    
    private readonly SemaphoreSlim _semaphore = new(1, 1);
    private readonly List<PendingFetch> _pendingFetches = new();
    private Timer _batchTimer;
    
    public BatchFetchService(IServiceProvider serviceProvider)
    {
        _serviceProvider = serviceProvider;
        _netService = _serviceProvider.GetRequiredService<NetService>();
        _rateLimiter = _serviceProvider.GetService<RateLimiterService>();
    }
    
    /// <summary>Add a fetch request to the batch queue.</summary>
    public async Task<string> QueueFetchAsync(string[] itemIds, string queryId, string fetchUrl)
    {
        if (!IsBatchingEnabled())
        {
            // If batching is disabled, fetch immediately
            return await FetchImmediateAsync(itemIds, queryId, fetchUrl);
        }
        
        var tcs = new TaskCompletionSource<string>();
        var pendingFetch = new PendingFetch
        {
            ItemIds = itemIds,
            QueryId = queryId,
            FetchUrl = fetchUrl,
            CompletionSource = tcs
        };
        
        await _semaphore.WaitAsync();
        try
        {
            _pendingFetches.Add(pendingFetch);
            
            // Start or reset the batch timer
            if (_batchTimer == null)
            {
                _batchTimer = new Timer(async _ => await ProcessBatchAsync(), null, BATCH_DELAY_MS, Timeout.Infinite);
            }
            else
            {
                _batchTimer.Change(BATCH_DELAY_MS, Timeout.Infinite);
            }
        }
        finally
        {
            _semaphore.Release();
        }
        
        return await tcs.Task;
    }
    
    /// <summary>Process all pending fetch requests as a batch.</summary>
    private async Task ProcessBatchAsync()
    {
        List<PendingFetch> fetchesToProcess;
        
        await _semaphore.WaitAsync();
        try
        {
            if (_pendingFetches.Count == 0)
                return;
            
            fetchesToProcess = new List<PendingFetch>(_pendingFetches);
            _pendingFetches.Clear();
            
            // Dispose the timer
            _batchTimer?.Dispose();
            _batchTimer = null;
        }
        finally
        {
            _semaphore.Release();
        }
        
        // Group fetches by query ID and fetch URL
        var groupedFetches = fetchesToProcess
            .GroupBy(f => new { f.QueryId, f.FetchUrl })
            .ToList();
        
        foreach (var group in groupedFetches)
        {
            var allItemIds = group.SelectMany(f => f.ItemIds).Distinct().ToList();
            
            // Split into batches of MAX_ITEMS_PER_FETCH
            var batches = SplitIntoBatches(allItemIds, MAX_ITEMS_PER_FETCH);
            
            foreach (var batch in batches)
            {
                try
                {
                    // Build the fetch URL
                    string url = group.Key.FetchUrl + string.Join(",", batch) + "?query=" + group.Key.QueryId;
                    
                    // Perform the fetch
                    var result = await _netService.SendHTTP(null, url, Client.Trade);
                    
                    // Distribute the result to all waiting tasks in this batch
                    foreach (var fetch in group.Where(f => f.ItemIds.Any(id => batch.Contains(id))))
                    {
                        fetch.CompletionSource.TrySetResult(result);
                    }
                }
                catch (Exception ex)
                {
                    // Set exception for all waiting tasks in this batch
                    foreach (var fetch in group.Where(f => f.ItemIds.Any(id => batch.Contains(id))))
                    {
                        fetch.CompletionSource.TrySetException(ex);
                    }
                }
                
                // Add a small delay between batches to avoid rate limiting
                if (batches.Count > 1)
                {
                    await Task.Delay(100);
                }
            }
        }
    }
    
    /// <summary>Fetch items immediately without batching.</summary>
    private async Task<string> FetchImmediateAsync(string[] itemIds, string queryId, string fetchUrl)
    {
        string url = fetchUrl + string.Join(",", itemIds) + "?query=" + queryId;
        return await _netService.SendHTTP(null, url, Client.Trade);
    }
    
    /// <summary>Check if batching is enabled in configuration.</summary>
    private bool IsBatchingEnabled()
    {
        var dm = _serviceProvider?.GetService<DataManagerService>();
        return dm?.Config?.Options?.RateLimitBatchFetch ?? false;
    }
    
    /// <summary>Split a list into batches of specified size.</summary>
    private static List<List<string>> SplitIntoBatches(List<string> source, int batchSize)
    {
        var batches = new List<List<string>>();
        for (int i = 0; i < source.Count; i += batchSize)
        {
            batches.Add(source.Skip(i).Take(Math.Min(batchSize, source.Count - i)).ToList());
        }
        return batches;
    }
    
    private class PendingFetch
    {
        public string[] ItemIds { get; set; }
        public string QueryId { get; set; }
        public string FetchUrl { get; set; }
        public TaskCompletionSource<string> CompletionSource { get; set; }
    }
}