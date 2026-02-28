using System.Text.Json.Serialization;

namespace Agora.Library.Models.Serializable;

public sealed class NinjaState
{
    [JsonPropertyName("economyLeagues")]
    public NinjaLeagues[] Leagues { get; set; } = null;
}
