using System.Collections.Generic;
using System.Threading.Tasks;
using Agora.Library.Models.Serializable;
using Agora.Library.ViewModels;

namespace Agora.Library.Services.Interface;

public interface IUpdateDownloader
{
    public string DownloadPath { get; }
    public string InstallationPath { get; }
    public List<string> ListUpdaterFiles { get; }

    public Task<string> DownloadAndExtractUpdateAsync(GitHubRelease release, DownloadStatusViewModel status);
    public string ExtractUpdate(GitHubRelease release);
}
