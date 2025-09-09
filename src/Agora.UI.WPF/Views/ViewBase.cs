using System.Windows;
using Agora.Library.Services.Interface;
using Agora.UI.WPF.Util.Extensions;

namespace Agora.UI.WPF.Views;

public class ViewBase : Window, IViewBase
{
    public ViewBase() : base()
    {

    }

    public void Center(double scale) => this.CenterView(scale);
}
