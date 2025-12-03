using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Threading;

namespace Agora.UI.WPF.UserControls.Main
{
    public partial class TradeResultRow : UserControl
    {
        private static readonly string DebugLogPath = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "debug.log");
        private static readonly List<WeakReference> _allInstances = new List<WeakReference>();
        private DispatcherTimer _showTimer;
        private DispatcherTimer _hideTimer;
        private bool _isClickedOpen = false;
        private bool _isDragging = false;
        private Point _dragStartMouseScreenPos;
        private double _dragStartHorizontalOffset;
        private double _dragStartVerticalOffset;
        private double _originalHorizontalOffset;
        private double _originalVerticalOffset;

        public TradeResultRow()
        {
            InitializeComponent();
            
            // Register this instance for tracking
            _allInstances.Add(new WeakReference(this));
            CleanupDeadReferences();
            
            // Initialize timers for smooth hover behavior
            _showTimer = new DispatcherTimer();
            _showTimer.Interval = TimeSpan.FromMilliseconds(0); // Immediate display
            _showTimer.Tick += (s, e) =>
            {
                _showTimer.Stop();
                ShowPopupWithAnimation();
            };

            _hideTimer = new DispatcherTimer();
            _hideTimer.Interval = TimeSpan.FromMilliseconds(100); // Small delay before hiding
            _hideTimer.Tick += (s, e) =>
            {
                _hideTimer.Stop();
                if (!IsMouseOverPopupOrIcon())
                {
                    HidePopupWithAnimation();
                }
            };

            // Add popup mouse event handlers
            ItemDetailsPopup.MouseEnter += Popup_MouseEnter;
            ItemDetailsPopup.MouseLeave += Popup_MouseLeave;
            
            // Add defensive layout handling
            this.Loaded += TradeResultRow_Loaded;
            this.DataContextChanged += TradeResultRow_DataContextChanged;
        }

        private void InfoIcon_Click(object sender, MouseButtonEventArgs e)
        {
            try
            {
                _showTimer.Stop();
                _hideTimer.Stop();

                if (ItemDetailsPopup.IsOpen)
                {
                    if (_isClickedOpen)
                    {
                        // If popup is open from a click, close it
                        _isClickedOpen = false;
                        HidePopupWithAnimation();
                    }
                    else
                    {
                        // Popup is open from hover, transition to click mode
                        _isClickedOpen = true;
                        UpdateTitleBarVisibility();
                    }
                }
                else
                {
                    // Open popup and mark as opened by click
                    _isClickedOpen = true;
                    ShowPopupWithAnimation();
                }

                e.Handled = true;
            }
            catch (Exception ex)
            {
                LogToFile($"TradeResultRow info icon click error: {ex.Message}");
            }
        }

        private async void VisitTrade_Click(object sender, MouseButtonEventArgs e)
        {
            e.Handled = true;

            try
            {
                if (DataContext is not Agora.Library.ViewModels.Main.ListItemViewModel vm)
                    return;

                // Try to create a single-item search for more precise results
                try
                {
                    var mainVm = App.ServiceProvider?.GetService(typeof(Agora.Library.ViewModels.Main.MainViewModel)) as Agora.Library.ViewModels.Main.MainViewModel;
                    var resultVm = mainVm?.Result;

                    if (resultVm != null)
                    {
                        var url = await resultVm.CreateSingleItemSearchUrlAsync(vm);
                        if (!string.IsNullOrEmpty(url))
                        {
                            System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo
                            {
                                FileName = url,
                                UseShellExecute = true
                            });
                            return;
                        }
                    }
                }
                catch (Exception searchEx)
                {
                    LogToFile($"TradeResultRow single-item search failed, falling back: {searchEx.Message}");
                }

                // Fallback: open the original TradeUrl (shows all search results)
                if (!string.IsNullOrEmpty(vm.TradeUrl))
                {
                    System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo
                    {
                        FileName = vm.TradeUrl,
                        UseShellExecute = true
                    });
                }
            }
            catch (Exception ex)
            {
                LogToFile($"TradeResultRow visit trade click error: {ex.Message}");
            }
        }

        private void InfoIcon_MouseEnter(object sender, MouseEventArgs e)
        {
            try
            {
                // Don't interfere if popup was opened by click
                if (_isClickedOpen)
                    return;
                    
                _hideTimer.Stop();
                _showTimer.Stop(); // Stop any pending show timer
                ShowPopupWithAnimation(); // Show immediately
            }
            catch (Exception ex)
            {
                LogToFile($"TradeResultRow info icon enter error: {ex.Message}");
            }
        }

        private void InfoIcon_MouseLeave(object sender, MouseEventArgs e)
        {
            try
            {
                // Don't hide if popup was opened by click
                if (_isClickedOpen)
                    return;
                    
                _showTimer.Stop();
                // Only start hide timer if not moving to popup
                if (!IsMouseOverPopup())
                {
                    _hideTimer.Start();
                }
            }
            catch (Exception ex)
            {
                LogToFile($"TradeResultRow info icon leave error: {ex.Message}");
            }
        }

        private void Popup_MouseEnter(object sender, MouseEventArgs e)
        {
            _hideTimer.Stop();
        }

        private void Popup_MouseLeave(object sender, MouseEventArgs e)
        {
            // Don't hide if popup was opened by click
            if (_isClickedOpen)
                return;
                
            // Check if mouse is still over the icon
            if (!IsMouseOverIcon())
            {
                _hideTimer.Start();
            }
        }

        private bool IsMouseOverPopup()
        {
            if (ItemDetailsPopup?.Child == null || !ItemDetailsPopup.IsOpen)
                return false;

            var mousePos = Mouse.GetPosition(ItemDetailsPopup.Child);
            var popupBounds = new Rect(0, 0, ItemDetailsPopup.Child.RenderSize.Width, ItemDetailsPopup.Child.RenderSize.Height);
            return popupBounds.Contains(mousePos);
        }

        private bool IsMouseOverIcon()
        {
            if (InfoIconBorder == null)
                return false;

            return InfoIconBorder.IsMouseOver;
        }

        private bool IsMouseOverPopupOrIcon()
        {
            return IsMouseOverPopup() || IsMouseOverIcon();
        }

        private void ShowPopupWithAnimation()
        {
            if (!ItemDetailsPopup.IsOpen)
            {
                // Store original offsets
                _originalHorizontalOffset = ItemDetailsPopup.HorizontalOffset;
                _originalVerticalOffset = ItemDetailsPopup.VerticalOffset;
                
                ItemDetailsPopup.IsOpen = true;
                
                // Apply fade-in animation after popup is opened
                Dispatcher.BeginInvoke(new Action(() =>
                {
                    var popupBorder = ItemDetailsPopup.Child as Border;
                    if (popupBorder != null)
                    {
                        // Show/hide title bar based on how popup was opened
                        if (TitleBar != null)
                        {
                            TitleBar.Visibility = _isClickedOpen ? Visibility.Visible : Visibility.Collapsed;
                        }
                        
                        popupBorder.Opacity = 0;
                        var fadeIn = new System.Windows.Media.Animation.DoubleAnimation
                        {
                            From = 0,
                            To = 1,
                            Duration = TimeSpan.FromMilliseconds(200)
                        };
                        popupBorder.BeginAnimation(UIElement.OpacityProperty, fadeIn);
                    }
                }), System.Windows.Threading.DispatcherPriority.Loaded);
            }
        }

        private void UpdateTitleBarVisibility()
        {
            // Update title bar visibility when transitioning from hover to click
            if (TitleBar != null)
            {
                TitleBar.Visibility = _isClickedOpen ? Visibility.Visible : Visibility.Collapsed;
            }
        }

        private void HidePopupWithAnimation()
        {
            if (ItemDetailsPopup.IsOpen)
            {
                var popupBorder = ItemDetailsPopup.Child as Border;
                if (popupBorder != null)
                {
                    var fadeOut = new System.Windows.Media.Animation.DoubleAnimation
                    {
                        From = popupBorder.Opacity,
                        To = 0,
                        Duration = TimeSpan.FromMilliseconds(150)
                    };
                    
                    fadeOut.Completed += (s, e) =>
                    {
                        ItemDetailsPopup.IsOpen = false;
                        _isClickedOpen = false; // Reset click state when popup closes
                        _isDragging = false; // Ensure dragging is reset
                        // Reset position and placement for next opening
                        ItemDetailsPopup.Placement = System.Windows.Controls.Primitives.PlacementMode.Right;
                        ItemDetailsPopup.HorizontalOffset = _originalHorizontalOffset;
                        ItemDetailsPopup.VerticalOffset = _originalVerticalOffset;
                    };
                    
                    popupBorder.BeginAnimation(UIElement.OpacityProperty, fadeOut);
                }
                else
                {
                    // Fallback if popup border is not found
                    ItemDetailsPopup.IsOpen = false;
                    _isClickedOpen = false; // Reset click state when popup closes
                    _isDragging = false; // Ensure dragging is reset
                    // Reset position and placement for next opening
                    ItemDetailsPopup.Placement = System.Windows.Controls.Primitives.PlacementMode.Right;
                    ItemDetailsPopup.HorizontalOffset = _originalHorizontalOffset;
                    ItemDetailsPopup.VerticalOffset = _originalVerticalOffset;
                }
            }
        }

        // Close button click handler
        private void CloseButton_Click(object sender, RoutedEventArgs e)
        {
            _isClickedOpen = false;
            HidePopupWithAnimation();
        }

        // Drag handlers
        private void TitleBar_MouseLeftButtonDown(object sender, MouseButtonEventArgs e)
        {
            if (_isClickedOpen && ItemDetailsPopup.IsOpen)
            {
                try
                {
                    _isDragging = true;

                    // Store current mouse position in DIPs (not screen coords to avoid DPI scaling issues)
                    _dragStartMouseScreenPos = e.GetPosition(this);

                    // Store current offsets - DO NOT change placement mode
                    _dragStartHorizontalOffset = ItemDetailsPopup.HorizontalOffset;
                    _dragStartVerticalOffset = ItemDetailsPopup.VerticalOffset;

                    var titleBar = sender as UIElement;
                    titleBar?.CaptureMouse();
                    e.Handled = true;
                }
                catch (Exception ex)
                {
                    LogToFile($"TradeResultRow drag start error: {ex.Message}");
                    _isDragging = false;
                }
            }
        }

        private void TitleBar_MouseLeftButtonUp(object sender, MouseButtonEventArgs e)
        {
            if (_isDragging)
            {
                _isDragging = false;
                var titleBar = sender as UIElement;
                titleBar?.ReleaseMouseCapture();
                e.Handled = true;
            }
        }

        private void TitleBar_MouseMove(object sender, MouseEventArgs e)
        {
            if (_isDragging && _isClickedOpen && ItemDetailsPopup.IsOpen)
            {
                try
                {
                    // Get current mouse position in DIPs (same coordinate system as offsets)
                    var currentMousePos = e.GetPosition(this);

                    // Calculate delta from drag start
                    var deltaX = currentMousePos.X - _dragStartMouseScreenPos.X;
                    var deltaY = currentMousePos.Y - _dragStartMouseScreenPos.Y;

                    // Apply delta to starting offsets
                    ItemDetailsPopup.HorizontalOffset = _dragStartHorizontalOffset + deltaX;
                    ItemDetailsPopup.VerticalOffset = _dragStartVerticalOffset + deltaY;

                    e.Handled = true;
                }
                catch (Exception ex)
                {
                    LogToFile($"TradeResultRow drag move error: {ex.Message}");
                }
            }
        }

        private void TradeResultRow_Loaded(object sender, RoutedEventArgs e)
        {
            // Ensure layout is properly initialized with grid validation
            try
            {
                var dataContext = this.DataContext?.GetType()?.Name ?? "null";
                LogToFile($"TradeResultRow: Loaded with DataContext type: {dataContext}");
                
                if (this.IsLoaded)
                {
                    // Validate grid structure before updating layout
                    ValidateAndLogGridStructure("Loaded");
                    // Removed UpdateLayout() call to prevent layout cycle crashes
                    // this.UpdateLayout();
                    LogToFile($"TradeResultRow: Layout validation completed in Loaded event");
                }
            }
            catch (Exception ex)
            {
                // Log but don't crash
                LogToFile($"TradeResultRow: Layout error in Loaded: {ex.Message}");
                LogToFile($"TradeResultRow: Stack trace: {ex.StackTrace}");
            }
        }

        private void TradeResultRow_DataContextChanged(object sender, DependencyPropertyChangedEventArgs e)
        {
            // Defensive check for data binding changes
            try
            {
                var oldType = e.OldValue?.GetType()?.Name ?? "null";
                var newType = e.NewValue?.GetType()?.Name ?? "null";
                LogToFile($"TradeResultRow: DataContext changed from {oldType} to {newType}");
                
                if (this.IsLoaded && e.NewValue != null)
                {
                    ValidateAndLogGridStructure("DataContextChanged");
                    // Removed UpdateLayout() call to prevent layout cycle crashes
                    // this.UpdateLayout();
                    LogToFile($"TradeResultRow: Layout validation completed in DataContextChanged event");
                }
            }
            catch (Exception ex)
            {
                // Log but don't crash
                LogToFile($"TradeResultRow: DataContext change error: {ex.Message}");
                LogToFile($"TradeResultRow: Stack trace: {ex.StackTrace}");
            }
        }

        // Static method to close all open popups
        public static void CloseAllPopups()
        {
            try
            {
                CleanupDeadReferences();
                foreach (var weakRef in _allInstances.ToList())
                {
                    if (weakRef.IsAlive && weakRef.Target is TradeResultRow row)
                    {
                        if (row.ItemDetailsPopup?.IsOpen == true)
                        {
                            row._isClickedOpen = false;
                            row._isDragging = false;
                            row.HidePopupWithAnimation();
                        }
                    }
                }
            }
            catch (Exception ex)
            {
                LogToFile($"TradeResultRow CloseAllPopups error: {ex.Message}");
            }
        }

        // Clean up dead references from the static list
        private static void CleanupDeadReferences()
        {
            _allInstances.RemoveAll(wr => !wr.IsAlive);
        }

        [Conditional("DEBUG")]
        private static void LogToFile(string message)
        {
            try
            {
                var timestamp = DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss.fff");
                var logMessage = $"[{timestamp}] {message}";
                File.AppendAllText(DebugLogPath, logMessage + Environment.NewLine);
                System.Diagnostics.Debug.WriteLine(logMessage);
            }
            catch
            {
                // Fallback to debug console only if file logging fails
                System.Diagnostics.Debug.WriteLine(message);
            }
        }

        private void ValidateAndLogGridStructure(string context)
        {
            try
            {
                LogToFile($"TradeResultRow: === Grid Structure Validation [{context}] ===");
                
                // Find the main grid by searching the visual tree
                var mainGrid = FindChildGrid(this);
                if (mainGrid != null)
                {
                    LogToFile($"TradeResultRow: Found grid with {mainGrid.ColumnDefinitions.Count} columns");
                    
                    for (int i = 0; i < mainGrid.ColumnDefinitions.Count; i++)
                    {
                        var colDef = mainGrid.ColumnDefinitions[i];
                        LogToFile($"TradeResultRow: Column {i}: Width={colDef.Width}, MinWidth={colDef.MinWidth}, MaxWidth={colDef.MaxWidth}");
                    }
                    
                    if (mainGrid.ColumnDefinitions.Count != 5)
                    {
                        LogToFile($"TradeResultRow: *** GRID VALIDATION FAILED *** Expected 5 columns, found {mainGrid.ColumnDefinitions.Count}");
                    }
                    
                    // Log the actual children in the grid
                    LogToFile($"TradeResultRow: Grid has {mainGrid.Children.Count} child elements");
                    for (int i = 0; i < mainGrid.Children.Count; i++)
                    {
                        var child = mainGrid.Children[i];
                        var column = Grid.GetColumn(child);
                        var columnSpan = Grid.GetColumnSpan(child);
                        LogToFile($"TradeResultRow: Child {i} ({child.GetType().Name}) at Column={column}, ColumnSpan={columnSpan}");
                    }
                }
                else
                {
                    LogToFile("TradeResultRow: *** CRITICAL *** No grid found in visual tree!");
                }
                
                LogToFile($"TradeResultRow: === End Grid Validation [{context}] ===");
            }
            catch (Exception ex)
            {
                LogToFile($"TradeResultRow: Grid validation error in {context}: {ex.Message}");
                LogToFile($"TradeResultRow: Validation stack trace: {ex.StackTrace}");
            }
        }

        private Grid FindChildGrid(DependencyObject parent)
        {
            for (int i = 0; i < VisualTreeHelper.GetChildrenCount(parent); i++)
            {
                var child = VisualTreeHelper.GetChild(parent, i);
                if (child is Grid grid && grid.ColumnDefinitions.Count > 0)
                {
                    return grid;
                }
                var result = FindChildGrid(child);
                if (result != null)
                    return result;
            }
            return null;
        }
    }
}