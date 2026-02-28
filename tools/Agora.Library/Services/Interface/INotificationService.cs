using Agora.Library.Models.Enums;

namespace Agora.Library.Services.Interface;

public interface INotificationService
{
    void Send(string title, string message, Notify type);
}