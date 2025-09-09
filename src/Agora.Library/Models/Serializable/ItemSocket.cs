using System.Text.Json.Serialization;

namespace Agora.Library.Models.Serializable;

public sealed class ItemSocket
{
    [JsonPropertyName("group")]
    public int Group { get; set; }

    [JsonPropertyName("attr")]
    public string Attr { get; set; } = string.Empty;

    [JsonPropertyName("sColour")]
    public string SocketColor { get; set; } = string.Empty;
}