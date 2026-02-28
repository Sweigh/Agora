using CommunityToolkit.Mvvm.ComponentModel;
using System.Collections.Generic;
using Agora.Library.Models;
using Agora.Library.Models.Collections;

namespace Agora.Library.ViewModels.Main.Form.Panel;

public sealed partial class RowViewModel : ViewModelBase
{
    [ObservableProperty]
    private bool useBorderThickness;

    [ObservableProperty]
    private AsyncObservableCollection<MinMaxViewModel> firstRow = new();

    [ObservableProperty]
    private AsyncObservableCollection<MinMaxViewModel> secondRow = new();

    [ObservableProperty]
    private AsyncObservableCollection<MinMaxViewModel> thirdRow = new();

    [ObservableProperty]
    private AsyncObservableCollection<MinMaxViewModel> fourthRow = new();

    internal void FillBottomFormLists(IEnumerable<MinMaxModel> minMaxList)
    {
        foreach (var minMax in minMaxList)
        {
            if (minMax.Min == string.Empty && minMax.Max == string.Empty)
            {
                continue;
            }
            if (FirstRow.Count < 3)
            {
                FirstRow.Add(new(minMax));
                continue;
            }
            if (SecondRow.Count < 3)
            {
                SecondRow.Add(new(minMax));
                continue;
            }
            if (ThirdRow.Count < 3)
            {
                ThirdRow.Add(new(minMax));
                continue;
            }
            if (FourthRow.Count < 3)
            {
                FourthRow.Add(new(minMax));
                continue;
            }
        }
    }

    /// <summary>
    /// Clears all row collections to initial state.
    /// </summary>
    internal void Clear()
    {
        UseBorderThickness = false;
        FirstRow.Clear();
        SecondRow.Clear();
        ThirdRow.Clear();
        FourthRow.Clear();
    }
}
