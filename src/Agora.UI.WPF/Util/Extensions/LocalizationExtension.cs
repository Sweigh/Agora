using System.Windows.Data;
using Agora.Library.ViewModels;

namespace Agora.UI.WPF.Util.Extensions;

public class LocalizationExtension : Binding
{
    public LocalizationExtension(string name) : base("[" + name + "]")
    {
        Mode = BindingMode.OneWay;
        Source = TranslationViewModel.Instance;
    }
}
