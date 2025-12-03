using System.Text.Json.Serialization;

namespace Agora.Library.Models.Serializable;

public sealed class AccountInput
{
    [JsonPropertyName("input")]
    public string Input { get; set; }
}
