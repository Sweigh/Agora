using System;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;

namespace Agora.UI.WPF.UserControls.Main
{
    public partial class TradeResultRow : UserControl
    {
        private static readonly string DebugLogPath = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "debug.log");

        public TradeResultRow()
        {
            InitializeComponent();
            
            // Handle click on main border to toggle expansion
            MainBorder.MouseLeftButtonUp += (s, e) =>
            {
                try
                {
                    if (DataContext is Library.ViewModels.Main.ListItemViewModel vm)
                    {
                        vm.IsExpanded = !vm.IsExpanded;
                        e.Handled = true;
                    }
                }
                catch (Exception ex)
                {
                    // Log but don't crash
                    LogToFile($"TradeResultRow expansion error: {ex.Message}");
                }
            };
            
            // Add defensive layout handling
            this.Loaded += TradeResultRow_Loaded;
            this.DataContextChanged += TradeResultRow_DataContextChanged;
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
                    this.UpdateLayout();
                    LogToFile($"TradeResultRow: Layout update completed in Loaded event");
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
                    this.UpdateLayout();
                    LogToFile($"TradeResultRow: Layout update completed in DataContextChanged event");
                }
            }
            catch (Exception ex)
            {
                // Log but don't crash
                LogToFile($"TradeResultRow: DataContext change error: {ex.Message}");
                LogToFile($"TradeResultRow: Stack trace: {ex.StackTrace}");
            }
        }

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
                    
                    if (mainGrid.ColumnDefinitions.Count != 7)
                    {
                        LogToFile($"TradeResultRow: *** GRID VALIDATION FAILED *** Expected 7 columns, found {mainGrid.ColumnDefinitions.Count}");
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