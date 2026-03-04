using System.Runtime.Serialization;
using System.Text.Json.Serialization;

namespace Agora.Library.Models.Serializable;

[DataContract]
public sealed class ValidationFinding
{
    [DataMember(Name = "severity")]
    [JsonPropertyName("severity")]
    public string Severity { get; set; } = null;

    [DataMember(Name = "group_key")]
    [JsonPropertyName("group_key")]
    public string GroupKey { get; set; } = null;

    [DataMember(Name = "message")]
    [JsonPropertyName("message")]
    public string Message { get; set; } = null;
}
