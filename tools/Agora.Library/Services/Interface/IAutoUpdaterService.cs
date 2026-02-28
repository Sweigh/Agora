using System.Threading.Tasks;

namespace Agora.Library.Services.Interface;

public interface IAutoUpdaterService
{
    Task CheckUpdate(bool manualCheck = false);
}