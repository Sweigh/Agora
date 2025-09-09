using System;
using Agora.Library.Models.Serializable;

namespace Agora.Library.Models;

internal sealed class NinjaItem
{
    internal DateTime Creation { get; set; } = new();
    internal NinjaItemContract Json { get; set; } = new();
}
