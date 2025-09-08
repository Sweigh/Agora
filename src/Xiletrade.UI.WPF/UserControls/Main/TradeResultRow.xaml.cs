using System.Windows.Controls;
using System.Windows.Input;

namespace Xiletrade.UI.WPF.UserControls.Main
{
    public partial class TradeResultRow : UserControl
    {
        public TradeResultRow()
        {
            InitializeComponent();
            
            // Handle click on main border to toggle expansion
            MainBorder.MouseLeftButtonUp += (s, e) =>
            {
                if (DataContext is Library.ViewModels.Main.ListItemViewModel vm)
                {
                    vm.IsExpanded = !vm.IsExpanded;
                    e.Handled = true;
                }
            };
        }
    }
}