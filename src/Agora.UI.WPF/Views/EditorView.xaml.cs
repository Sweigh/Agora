using System.Windows.Controls;
using Agora.Library.Shared;
using Agora.Library.ViewModels;

namespace Agora.UI.WPF.Views;

/// <summary>
/// Logique d'interaction pour EditorWindow.xaml
/// </summary>
public partial class EditorView : ViewBase
{
    public EditorView(object vm)
    {
        InitializeComponent();
        DataContext = vm;
        Name = Strings.WindowName.Editor;
    }

    private void MainTabControl_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        // Only handle when this TabControl's selection changes (not nested ones)
        if (e.Source != MainTabControl)
            return;

        // Reload mods data when PoE1 Map mods tab is selected to refresh from config
        if (MainTabControl.SelectedItem == Poe1MapModsTab && DataContext is EditorViewModel vm)
        {
            vm.ReloadDangerousMapMods();
        }
    }
}
