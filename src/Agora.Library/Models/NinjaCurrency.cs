using System;
using Agora.Library.Models.Serializable;

namespace Agora.Library.Models;

internal sealed class NinjaCurrency
{
    internal DateTime Creation { get; set; } = new();
    internal NinjaCurrencyContract Json { get; set; } = new();
}
