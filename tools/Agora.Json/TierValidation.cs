using Agora.Library.Models.Serializable;
using System;
using System.Collections.Generic;
using System.Linq;

namespace Agora.Json;

/// <summary>
/// Post-generation validation for mod tier and eldritch tier data.
/// Catches data anomalies (min > max, inconsistent stat lengths, etc.)
/// before they reach the Rust consumer.
/// </summary>
internal static class TierValidation
{
    /// <summary>
    /// Validate both mod tier data and eldritch tier data, returning a combined report.
    /// </summary>
    internal static TierValidationReport Validate(
        ModTierData modData,
        EldritchTierData? eldritchData,
        string gameVersion,
        string generatedAt)
    {
        var report = new TierValidationReport
        {
            GameVersion = gameVersion,
            GeneratedAt = generatedAt,
            Findings = new List<ValidationFinding>()
        };

        if (modData?.ModTiers != null)
        {
            ValidateModTiers(modData, report);
        }

        if (eldritchData?.Groups != null)
        {
            ValidateEldritchTiers(eldritchData, report);
        }

        // Compute severity counts
        report.ErrorCount = report.Findings.Count(f => f.Severity == "error");
        report.WarningCount = report.Findings.Count(f => f.Severity == "warning");
        report.InfoCount = report.Findings.Count(f => f.Severity == "info");

        return report;
    }

    private static void ValidateModTiers(ModTierData data, TierValidationReport report)
    {
        // Deduplicate groups — multiple mod names can map to the same group object
        var uniqueGroups = new HashSet<ModTierGroup>(ReferenceEqualityComparer.Instance);
        foreach (var kvp in data.ModTiers)
        {
            uniqueGroups.Add(kvp.Value);
        }

        report.TotalGroups = uniqueGroups.Count;
        report.TotalTierEntries = uniqueGroups.Sum(g => g.Tiers?.Length ?? 0);

        foreach (var group in uniqueGroups)
        {
            if (group.Tiers == null || group.Tiers.Length == 0)
            {
                // Find a name key for reporting
                string key = data.ModTiers.FirstOrDefault(kvp => ReferenceEquals(kvp.Value, group)).Key ?? "(unknown)";
                AddFinding(report, "error", key, "Tier group has no tier entries");
                continue;
            }

            // Use first tier's name as the group key for reporting
            string groupKey = group.Tiers[0].Name ?? "(unnamed)";

            // Check 1: Single-tier groups (info — valid but notable)
            if (group.Tiers.Length == 1)
            {
                report.SingleTierGroups++;
                AddFinding(report, "info", groupKey,
                    $"Single-tier group (only 1 tier, no progression)");
            }

            // Check 2: Min > Max within any tier
            foreach (var tier in group.Tiers)
            {
                if (tier.StatMin == null || tier.StatMax == null)
                {
                    AddFinding(report, "error", groupKey,
                        $"T{tier.Tier} '{tier.Name}': StatMin or StatMax is null");
                    continue;
                }

                int statCount = Math.Min(tier.StatMin.Length, tier.StatMax.Length);
                for (int i = 0; i < statCount; i++)
                {
                    if (tier.StatMin[i] > tier.StatMax[i])
                    {
                        AddFinding(report, "error", groupKey,
                            $"T{tier.Tier} '{tier.Name}': StatMin[{i}]={tier.StatMin[i]} > StatMax[{i}]={tier.StatMax[i]}");
                    }
                }
            }

            // Check 3: Inconsistent stat array lengths across tiers in same group
            int expectedStatCount = group.Tiers[0].StatMin?.Length ?? 0;
            foreach (var tier in group.Tiers.Skip(1))
            {
                int tierStatCount = tier.StatMin?.Length ?? 0;
                if (tierStatCount != expectedStatCount)
                {
                    AddFinding(report, "warning", groupKey,
                        $"T{tier.Tier} '{tier.Name}': stat count {tierStatCount} differs from T1 count {expectedStatCount}");
                }
            }

            // Check 4: Absolute range vs actual per-tier extremes
            if (group.AbsoluteStatMin != null && group.AbsoluteStatMax != null)
            {
                int absLen = group.AbsoluteStatMin.Length;
                for (int i = 0; i < absLen; i++)
                {
                    var minsAtPos = group.Tiers
                        .Where(t => t.StatMin != null && t.StatMin.Length > i)
                        .Select(t => t.StatMin[i]);
                    var maxsAtPos = group.Tiers
                        .Where(t => t.StatMax != null && t.StatMax.Length > i)
                        .Select(t => t.StatMax[i]);

                    if (minsAtPos.Any())
                    {
                        int actualMin = minsAtPos.Min();
                        if (group.AbsoluteStatMin[i] != actualMin)
                        {
                            AddFinding(report, "error", groupKey,
                                $"AbsoluteStatMin[{i}]={group.AbsoluteStatMin[i]} != actual min {actualMin}");
                        }
                    }
                    if (maxsAtPos.Any())
                    {
                        int actualMax = maxsAtPos.Max();
                        if (group.AbsoluteStatMax[i] != actualMax)
                        {
                            AddFinding(report, "error", groupKey,
                                $"AbsoluteStatMax[{i}]={group.AbsoluteStatMax[i]} != actual max {actualMax}");
                        }
                    }
                }
            }

            // Check 5: Duplicate levels within the same group
            var levelCounts = group.Tiers.GroupBy(t => t.Level).Where(g => g.Count() > 1);
            foreach (var dup in levelCounts)
            {
                var names = string.Join(", ", dup.Select(t => $"T{t.Tier} '{t.Name}'"));
                AddFinding(report, "warning", groupKey,
                    $"Duplicate level {dup.Key} in tiers: {names}");
            }
        }
    }

    private static void ValidateEldritchTiers(EldritchTierData data, TierValidationReport report)
    {
        foreach (var kvp in data.Groups)
        {
            string groupKey = kvp.Key;
            var group = kvp.Value;

            if (group.Tiers == null || group.Tiers.Length == 0)
            {
                AddFinding(report, "error", groupKey, "Eldritch group has no tier entries");
                continue;
            }

            // Check 1: Tier count > 6 (exceeds known names)
            if (group.Tiers.Length > 6)
            {
                AddFinding(report, "warning", groupKey,
                    $"Eldritch group has {group.Tiers.Length} tiers (exceeds 6 known tier names)");
            }

            // Check 2: Min > Max within any tier
            foreach (var tier in group.Tiers)
            {
                if (tier.StatMin == null || tier.StatMax == null)
                {
                    AddFinding(report, "error", groupKey,
                        $"'{tier.Name}': StatMin or StatMax is null");
                    continue;
                }

                int statCount = Math.Min(tier.StatMin.Length, tier.StatMax.Length);
                for (int i = 0; i < statCount; i++)
                {
                    if (tier.StatMin[i] > tier.StatMax[i])
                    {
                        AddFinding(report, "error", groupKey,
                            $"'{tier.Name}': StatMin[{i}]={tier.StatMin[i]} > StatMax[{i}]={tier.StatMax[i]}");
                    }
                }
            }
        }
    }

    private static void AddFinding(TierValidationReport report, string severity, string groupKey, string message)
    {
        report.Findings.Add(new ValidationFinding
        {
            Severity = severity,
            GroupKey = groupKey,
            Message = message
        });
    }

    /// <summary>
    /// Print a summary of the validation report to stdout.
    /// </summary>
    internal static void PrintSummary(TierValidationReport report)
    {
        Console.WriteLine($"[TierValidation] {report.TotalGroups} groups, {report.TotalTierEntries} tier entries, {report.SingleTierGroups} single-tier");
        Console.WriteLine($"[TierValidation] Errors: {report.ErrorCount}, Warnings: {report.WarningCount}, Info: {report.InfoCount}");

        if (report.ErrorCount > 0)
        {
            Console.WriteLine("[TierValidation] === ERRORS ===");
            foreach (var f in report.Findings.Where(f => f.Severity == "error").Take(20))
            {
                Console.WriteLine($"  [{f.GroupKey}] {f.Message}");
            }
            if (report.ErrorCount > 20)
            {
                Console.WriteLine($"  ... and {report.ErrorCount - 20} more errors");
            }
        }

        if (report.WarningCount > 0)
        {
            Console.WriteLine("[TierValidation] === WARNINGS ===");
            foreach (var f in report.Findings.Where(f => f.Severity == "warning").Take(10))
            {
                Console.WriteLine($"  [{f.GroupKey}] {f.Message}");
            }
            if (report.WarningCount > 10)
            {
                Console.WriteLine($"  ... and {report.WarningCount - 10} more warnings");
            }
        }
    }
}
