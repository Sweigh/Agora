using Agora.Library.Models;
using Agora.Library.Models.Parser;
using Agora.Library.Models.Serializable;
using Agora.Library.Models.Serializable.SourceGeneration;
using Agora.Library.Services;

namespace Agora.Library.Shared;

/// <summary>Static helper class used for JSON serialization.</summary>
/// <remarks>using System.Text.Json</remarks>
internal static class Json
{
    internal static string Serialize<T>(object obj) where T : class
    {
        return System.Text.Json.JsonSerializer.Serialize(obj, typeof(T), SourceGenerationContext.ContextWithOptions)
            .Replace("\\u00A0", "\u00A0").Replace("\\u3000", "\u3000").Replace("\\u007F", "\u007f")
            .Replace("\\u0022", "\\\"").Replace("\\u0027", "\u0027"); //.Replace("\\u0026", "\u0026")
    }

    internal static T Deserialize<T>(string strData) where T : class
    {
        return System.Text.Json.JsonSerializer.Deserialize(strData, typeof(T), SourceGenerationContext.ContextWithOptions) as T;
    }

    internal static T DeserializeWithoutSourceGen<T>(string strData) where T : class
    {
        var options = new System.Text.Json.JsonSerializerOptions
        {
            PropertyNameCaseInsensitive = true,
            Encoder = System.Text.Encodings.Web.JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
            AllowTrailingCommas = true
        };
        return System.Text.Json.JsonSerializer.Deserialize<T>(strData, options);
    }

    internal static string GetSerialized(DataManagerService dm, AgoraItem AgoraItem, ItemData item, bool useSaleType, string market)
    {
        // Use Strings.GetIsPoe2() for runtime game detection (updated by HotKeyService when game switches)
        // instead of Config.GameVersion which is only the saved preference
        var isPoe2 = Strings.GetIsPoe2();
        if (isPoe2)
        {
            var jsonDataTwo = new JsonDataTwo(dm, AgoraItem, item, useSaleType, market);
            return Serialize<JsonDataTwo>(jsonDataTwo);
        }
        var jsonData = new JsonData(dm, AgoraItem, item, useSaleType, market);
        return Serialize<JsonData>(jsonData);
    }

    /*
    // Old method will be removed.
    internal static string SerializeOld<T>(object obj) where T : class
    {
        return Utf8Json.JsonSerializer.ToJsonString((T)obj, Utf8Json.Resolvers.StandardResolver.AllowPrivateExcludeNullSnakeCase);
    }

    // Old method will be removed.
    internal static T DeserializeOld<T>(string strData) where T : class
    {
        byte[] data = Encoding.UTF8.GetBytes(strData);
        return Utf8Json.JsonSerializer.Deserialize<T>(data, Utf8Json.Resolvers.StandardResolver.AllowPrivateExcludeNullSnakeCase);
    }
    */
}
