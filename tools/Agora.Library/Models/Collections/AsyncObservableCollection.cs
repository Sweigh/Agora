using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Collections.Specialized;
using System.Linq;
using System.Threading;

namespace Agora.Library.Models.Collections;

public sealed class AsyncObservableCollection<T> : ObservableCollection<T>
{
    // Store current sync context, with lazy fallback to AgoraService.UiThreadContext
    // Can be null during early startup - ExecuteOnSyncContext handles this case
    private readonly SynchronizationContext? _synchronizationContext = SynchronizationContext.Current;

    // Flag to suppress notifications during batch operations
    private bool _suppressNotification = false;

    public AsyncObservableCollection()
    {
    }

    public AsyncObservableCollection(IEnumerable<T> list) : base(list)
    {
    }

    private void ExecuteOnSyncContext(Action action)
    {
        // Try to get sync context: first the captured one, then the global UI thread context (if available)
        SynchronizationContext? syncContext = _synchronizationContext;
        if (syncContext == null)
        {
            try
            {
                syncContext = Services.AgoraService.UiThreadContext;
            }
            catch
            {
                // AgoraService may not be initialized yet during early startup
                syncContext = null;
            }
        }

        // If we're already on the sync context, or no sync context is available, execute directly
        if (syncContext == null || SynchronizationContext.Current == syncContext)
        {
            action();
            return;
        }
        // Use Send() for collection integrity - operations must be synchronous and ordered
        // Deadlock is prevented by ensuring UI thread never blocks waiting for background tasks
        // (see CancelPreviousTasksFireAndForget in TaskManager)
        syncContext.Send(_ => action(), null);
    }

    /// <summary>
    /// Adds multiple items and fires a single CollectionChanged notification (Reset).
    /// This is much more efficient than adding items one by one.
    /// </summary>
    public void AddRange(IEnumerable<T> items)
    {
        if (items == null) return;

        ExecuteOnSyncContext(() =>
        {
            var itemsList = items.ToList();
            if (itemsList.Count == 0) return;

            _suppressNotification = true;
            try
            {
                foreach (var item in itemsList)
                {
                    base.InsertItem(Count, item);
                }
            }
            finally
            {
                _suppressNotification = false;
            }

            // Fire a single Reset notification for the batch
            OnCollectionChanged(new NotifyCollectionChangedEventArgs(NotifyCollectionChangedAction.Reset));
        });
    }

    /// <summary>
    /// Clears all items and adds new items with a single notification.
    /// Useful when replacing entire collection contents.
    /// </summary>
    public void ReplaceAll(IEnumerable<T> items)
    {
        ExecuteOnSyncContext(() =>
        {
            _suppressNotification = true;
            try
            {
                base.ClearItems();
                if (items != null)
                {
                    foreach (var item in items)
                    {
                        base.InsertItem(Count, item);
                    }
                }
            }
            finally
            {
                _suppressNotification = false;
            }

            // Fire a single Reset notification
            OnCollectionChanged(new NotifyCollectionChangedEventArgs(NotifyCollectionChangedAction.Reset));
        });
    }

    protected override void OnCollectionChanged(NotifyCollectionChangedEventArgs e)
    {
        if (!_suppressNotification)
        {
            base.OnCollectionChanged(e);
        }
    }

    protected override void InsertItem(int index, T item)
    {
        ExecuteOnSyncContext(() => base.InsertItem(index, item));
    }

    protected override void RemoveItem(int index)
    {
        ExecuteOnSyncContext(() => base.RemoveItem(index));
    }

    protected override void SetItem(int index, T item)
    {
        ExecuteOnSyncContext(() => base.SetItem(index, item));
    }

    protected override void MoveItem(int oldIndex, int newIndex)
    {
        ExecuteOnSyncContext(() => base.MoveItem(oldIndex, newIndex));
    }

    protected override void ClearItems()
    {
        ExecuteOnSyncContext(() => base.ClearItems());
    }
}
