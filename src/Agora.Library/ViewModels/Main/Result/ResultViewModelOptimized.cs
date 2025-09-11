using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using CommunityToolkit.Mvvm.ComponentModel;
using Agora.Library.Models.Collections;

namespace Agora.Library.ViewModels.Main.Result
{
    /// <summary>
    /// Performance optimizations for ResultViewModel with lazy loading
    /// </summary>
    public partial class ResultViewModel
    {
        private readonly object _collectionLock = new object();
        private readonly SemaphoreSlim _updateSemaphore = new SemaphoreSlim(1, 1);
        private CancellationTokenSource _searchCancellation;
        private bool _isUpdating = false;
        private const int INITIAL_BATCH_SIZE = 20;
        private const int BACKGROUND_BATCH_SIZE = 50;
        
        /// <summary>
        /// Optimized method to add items with batching and UI thread management
        /// </summary>
        public async Task AddItemsBatchedAsync(IEnumerable<ListItemViewModel> items, CancellationToken cancellationToken = default)
        {
            if (items == null || !items.Any())
                return;

            await _updateSemaphore.WaitAsync(cancellationToken);
            try
            {
                _isUpdating = true;
                
                // Convert to list to avoid multiple enumeration
                var itemList = items.ToList();
                
                // If we're on the UI thread, add directly
                if (SynchronizationContext.Current == Services.AgoraService.UiThreadContext)
                {
                    AddItemsBatch(itemList);
                }
                else
                {
                    // Post to UI thread
                    var tcs = new TaskCompletionSource<bool>();
                    Services.AgoraService.UiThreadContext?.Post(_ =>
                    {
                        try
                        {
                            AddItemsBatch(itemList);
                            tcs.SetResult(true);
                        }
                        catch (Exception ex)
                        {
                            tcs.SetException(ex);
                        }
                    }, null);
                    
                    await tcs.Task;
                }
            }
            finally
            {
                _isUpdating = false;
                _updateSemaphore.Release();
            }
        }
        
        private void AddItemsBatch(List<ListItemViewModel> items)
        {
            // Add items with locking for thread safety
            lock (_collectionLock)
            {
                foreach (var item in items)
                {
                    if (item != null)
                    {
                        QuickList.Add(item);
                    }
                }
            }
            // No more paged list updates needed - direct binding to QuickList
        }
        
        /// <summary>
        /// Progressive loading with immediate display of first results
        /// </summary>
        public async Task LoadResultsProgressivelyAsync(IEnumerable<ListItemViewModel> allItems, CancellationToken cancellationToken = default)
        {
            if (allItems == null || !allItems.Any())
                return;

            var itemsList = allItems.ToList();
            var totalCount = itemsList.Count;
            
            // Load first batch immediately for instant display
            var firstBatch = itemsList.Take(INITIAL_BATCH_SIZE).ToList();
            await AddItemsBatchedAsync(firstBatch, cancellationToken);
            
            // If there are more items, load them in background
            if (totalCount > INITIAL_BATCH_SIZE)
            {
                _ = Task.Run(async () =>
                {
                    try
                    {
                        for (int i = INITIAL_BATCH_SIZE; i < totalCount; i += BACKGROUND_BATCH_SIZE)
                        {
                            if (cancellationToken.IsCancellationRequested)
                                break;
                                
                            var batch = itemsList.Skip(i).Take(BACKGROUND_BATCH_SIZE).ToList();
                            if (batch.Any())
                            {
                                // Small delay to prevent UI overload
                                await Task.Delay(50, cancellationToken);
                                await AddItemsBatchedAsync(batch, cancellationToken);
                            }
                        }
                    }
                    catch (OperationCanceledException)
                    {
                        Debug.WriteLine("[LoadResultsProgressively] Background loading cancelled");
                    }
                    catch (Exception ex)
                    {
                        Debug.WriteLine($"[LoadResultsProgressively] Error in background loading: {ex.Message}");
                    }
                }, cancellationToken);
            }
        }
        
        /// <summary>
        /// Cancel any ongoing search operations
        /// </summary>
        public void CancelSearch()
        {
            _searchCancellation?.Cancel();
            _searchCancellation?.Dispose();
            _searchCancellation = null;
            IsSearching = false;
        }
        
        /// <summary>
        /// Clear results with proper cleanup
        /// </summary>
        public async Task ClearResultsAsync()
        {
            CancelSearch();
            
            await _updateSemaphore.WaitAsync();
            try
            {
                if (SynchronizationContext.Current == Services.AgoraService.UiThreadContext)
                {
                    ClearResultsCore();
                }
                else
                {
                    var tcs = new TaskCompletionSource<bool>();
                    Services.AgoraService.UiThreadContext?.Post(_ =>
                    {
                        try
                        {
                            ClearResultsCore();
                            tcs.SetResult(true);
                        }
                        catch (Exception ex)
                        {
                            tcs.SetException(ex);
                        }
                    }, null);
                    
                    await tcs.Task;
                }
            }
            finally
            {
                _updateSemaphore.Release();
            }
        }
        
        private void ClearResultsCore()
        {
            lock (_collectionLock)
            {
                QuickList.Clear();
                // PagedQuickList removed - no longer needed
            }
            // Pagination properties removed - no longer needed
        }
        
        /// <summary>
        /// Lazy load item details when needed
        /// </summary>
        public async Task<bool> LoadItemDetailsAsync(ListItemViewModel item, CancellationToken cancellationToken = default)
        {
            if (item == null || item.IsFullyLoaded)
                return true;
            
            try
            {
                // Simulate loading additional details
                await Task.Run(() =>
                {
                    cancellationToken.ThrowIfCancellationRequested();
                    
                    // Initialize any lazy-loaded properties
                    item.EnsureFullyInitialized();
                    item.IsFullyLoaded = true;
                }, cancellationToken);
                
                return true;
            }
            catch (Exception ex)
            {
                Debug.WriteLine($"[LoadItemDetailsAsync] Error loading details: {ex.Message}");
                return false;
            }
        }
    }
    
    
    /// <summary>
    /// Performance monitoring helper
    /// </summary>
    public static class PerformanceMonitor
    {
        public static IDisposable MeasureTime(string operation)
        {
            return new TimeMeasurement(operation);
        }
        
        private class TimeMeasurement : IDisposable
        {
            private readonly string _operation;
            private readonly Stopwatch _stopwatch;
            
            public TimeMeasurement(string operation)
            {
                _operation = operation;
                _stopwatch = Stopwatch.StartNew();
                Debug.WriteLine($"[PERF] Starting: {operation}");
            }
            
            public void Dispose()
            {
                _stopwatch.Stop();
                Debug.WriteLine($"[PERF] Completed: {_operation} in {_stopwatch.ElapsedMilliseconds}ms");
            }
        }
    }
}