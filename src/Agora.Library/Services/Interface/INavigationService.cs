using System;
using Agora.Library.Models;
using Agora.Library.Models.Enums;
using Agora.Library.Models.Serializable;
using Agora.Library.ViewModels;

namespace Agora.Library.Services.Interface;

public interface INavigationService
{
    void InstantiateMainView();
    void ShowMainView();
    bool IsVisibleMainView();
    void CloseMainView();
    void ShowConfigView();
    void ShowSettingsView();
    void ShowEditorView();
    void ShowRegexView();
    void ShowPopupView(string imgName);
    void ShowStartView();
    void ShowPathConfigView();
    bool ShowPathConfigView(PathConfigMode mode, string? message = null);
    void ShowSplashView();
    void CloseSplashView();
    void UpdateSplashStatus(string status);
    void WaitForTaskWithPump(System.Threading.Tasks.Task task);
    void ShowUpdateView(GitHubRelease release);
    void ShowWhisperView(Tuple<FetchDataListing, OfferInfo> data);
    void SetMainHandle(object view);
    void DelegateActionToUiThread(Action action);
    TResult DelegateFuncToUiThread<TResult>(Func<TResult> func);
    void ShutDownAgora();

    //move next to other service
    void UpdateControlValue(object obj, double value = 0);
    string GetKeyPressed(EventArgs e);
    int GetModifierCode(string textMod);
    string GetModifierText(int modifier);
    void ClearKeyboardFocus();
    string SelectFolder(string title);
}