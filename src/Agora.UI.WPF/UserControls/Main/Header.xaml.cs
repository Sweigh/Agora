using System;
using System.Windows.Controls;
using Agora.Library.ViewModels.Command;

namespace Agora.UI.WPF.UserControls.Main
{
    /// <summary>
    /// Logique d'interaction pour Header.xaml
    /// </summary>
    public partial class Header : UserControl
    {
        public Header()
        {
            InitializeComponent();
            
            // Subscribe to the application closing event
            TrayMenuCommand.ApplicationClosing += OnApplicationClosing;
            
            // Clean up subscription when control is unloaded
            this.Unloaded += (s, e) =>
            {
                TrayMenuCommand.ApplicationClosing -= OnApplicationClosing;
            };
        }
        
        private void OnApplicationClosing(object sender, EventArgs e)
        {
            // Close all open item detail popups
            TradeResultRow.CloseAllPopups();
        }
    }
}
