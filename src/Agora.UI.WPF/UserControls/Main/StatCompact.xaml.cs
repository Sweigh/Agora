using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;

namespace Agora.UI.WPF.UserControls.Main
{
    /// <summary>
    /// Interaction logic for StatCompact.xaml
    /// </summary>
    public partial class StatCompact : UserControl
    {
        public StatCompact()
        {
            InitializeComponent();
        }

        private void InverseSlider_MouseRightButtonDown(object sender, MouseButtonEventArgs e)
        {
            if (sender is Slider slider && slider.DataContext is Agora.Library.ViewModels.Main.Form.Panel.MinMaxViewModel vm)
            {
                vm.IsReversed = !vm.IsReversed;
            }
        }
    }
}