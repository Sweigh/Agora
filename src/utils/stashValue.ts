/**
 * Stash value score (PoE1 Stash view): how sellable an item's mods look, so the
 * list puts the items worth a price check first.
 *
 * Each explicit mod gets a weight for the item's slot (what buyers pay for on
 * that slot: life, resistances, ES, speed, crit, gem levels, added damage on
 * weapons …; accuracy outside weapons, light radius, stun, thorns, mana regen
 * count little) times a factor for its tier (T1 full, T2 70 % …). The score is
 * the sum. It's Agora's own rule of thumb, not a price: the row's tooltip lists
 * what earned it.
 */

import type { ModTierResult, StashItem } from "../types/stash";

const WEAPONS = new Set(["dagger", "claw", "wand", "sceptre", "bow", "staff", "sword", "axe", "mace"]);
const ARMOUR = new Set(["body_armour", "helmet", "gloves", "boots", "shield"]);

export type SlotGroup = "weapon" | "armour" | "jewellery" | "quiver" | "focus" | "jewel" | "other";

export function slotGroup(slot: string | undefined): SlotGroup {
  const s = slot ?? "";
  if (WEAPONS.has(s)) return "weapon";
  if (ARMOUR.has(s)) return "armour";
  if (s === "ring" || s === "amulet" || s === "belt") return "jewellery";
  if (s === "quiver" || s === "focus" || s === "jewel") return s;
  return "other";
}

/** The slot filter's choices, in the order of a character sheet */
export const SLOT_FILTERS: { id: string; label: string; slots: string[] }[] = [
  { id: "all", label: "All slots", slots: [] },
  { id: "helmet", label: "Helmets", slots: ["helmet"] },
  { id: "body_armour", label: "Body Armours", slots: ["body_armour"] },
  { id: "gloves", label: "Gloves", slots: ["gloves"] },
  { id: "boots", label: "Boots", slots: ["boots"] },
  { id: "belt", label: "Belts", slots: ["belt"] },
  { id: "amulet", label: "Amulets", slots: ["amulet"] },
  { id: "ring", label: "Rings", slots: ["ring"] },
  { id: "offhand", label: "Shields, Quivers", slots: ["shield", "quiver", "focus"] },
  { id: "weapon", label: "Weapons", slots: [...WEAPONS] },
];

/** Short slot names for the rows */
export const SLOT_LABELS: Record<string, string> = {
  helmet: "Helmet", body_armour: "Body", gloves: "Gloves", boots: "Boots", shield: "Shield",
  belt: "Belt", amulet: "Amulet", ring: "Ring", quiver: "Quiver", focus: "Focus", jewel: "Jewel",
  dagger: "Dagger", claw: "Claw", wand: "Wand", sceptre: "Sceptre", bow: "Bow", staff: "Staff",
  sword: "Sword", axe: "Axe", mace: "Mace",
};

type Weight = number | Partial<Record<SlotGroup, number>> & { else: number };

/** First match wins: specific rules before general ones */
const RULES: [RegExp, Weight][] = [
  // Count little anywhere
  [/Light Radius/i, 0.1],
  [/Stun and Block Recovery|Stun Threshold|Stun Duration|Knockback|Attribute Requirements/i, 0.1],
  [/to Melee Attackers|Thorns/i, 0.1],
  [/per Enemy (Killed|Hit)|gained (on|for each)|on Kill/i, 0.15],
  [/Mana Regeneration Rate/i, 0.2],
  [/Accuracy Rating/i, { weapon: 0.3, else: 0.1 }],
  [/while holding a Shield|while Dual Wielding|while wielding/i, 0.3],

  // What buyers pay for
  [/to Level of (all|Socketed)/i, 1],
  [/increased maximum Life/i, 1],
  [/to maximum Life$/i, { weapon: 0.3, else: 1 }],
  [/to all Elemental Resistances/i, { weapon: 0.3, else: 1 }],
  [/(Fire|Cold|Lightning) and (Fire|Cold|Lightning) Resistances/i, { weapon: 0.2, else: 0.9 }],
  [/to (Fire|Cold|Lightning) Resistance$/i, { weapon: 0.2, else: 0.8 }],
  [/to Chaos Resistance/i, { weapon: 0.2, else: 0.8 }],
  [/to maximum Energy Shield/i, { armour: 1, jewellery: 0.8, focus: 0.8, else: 0.3 }],
  [/Recovery rate|Recharge/i, 0.2],
  [/increased Energy Shield$/i, { armour: 0.8, focus: 0.8, else: 0.4 }],
  [/increased Movement Speed/i, { armour: 0.5, else: 0.4 }], // boots: below
  [/Spell Suppression/i, { armour: 0.9, else: 0.5 }],
  [/Critical Strike Multiplier/i, { weapon: 0.9, jewellery: 0.9, quiver: 0.9, else: 0.4 }],
  [/Critical Strike Chance/i, { weapon: 0.8, jewellery: 0.7, quiver: 0.8, else: 0.3 }],
  [/increased Attack Speed/i, { weapon: 0.9, quiver: 0.9, jewellery: 0.6, armour: 0.6, else: 0.4 }],
  [/increased Cast Speed/i, { weapon: 0.9, focus: 0.9, jewellery: 0.8, else: 0.4 }],
  [/Damage over Time Multiplier/i, 0.9],
  [/as Extra .* Damage/i, 0.8],
  [/increased Physical Damage$/i, { weapon: 1, else: 0.4 }],
  [/Adds .* Damage to Spells/i, { weapon: 0.9, focus: 0.7, else: 0.4 }],
  [/Adds .* Damage to Attacks/i, { jewellery: 0.6, quiver: 0.6, armour: 0.6, weapon: 0.6, else: 0.4 }],
  [/Adds .* Damage$/i, { weapon: 0.9, else: 0.4 }],
  [/increased Spell Damage/i, { weapon: 0.9, focus: 0.9, jewellery: 0.7, else: 0.4 }],
  [/increased (Elemental|Fire|Cold|Lightning|Chaos) Damage/i, 0.5],
  [/to all Attributes/i, 0.6],
  [/to (Strength|Dexterity|Intelligence)( and (Strength|Dexterity|Intelligence))?$/i, 0.5],
  [/increased (Strength|Dexterity|Intelligence)$/i, 0.4],
  [/Life Regeneration|Regenerate .* Life/i, 0.5],
  [/Leeched as (Life|Mana)/i, 0.4],
  [/increased Rarity of Items|to Item Rarity/i, 0.5],
  [/increased maximum Mana/i, 0.4],
  [/to maximum Mana$/i, 0.35],
  [/(Armour|Evasion Rating|Evasion)( and (Evasion|Energy Shield))?$/i, { armour: 0.7, else: 0.3 }],
  [/Chance to Block/i, { armour: 0.6, else: 0.4 }],
  [/Flask/i, { jewellery: 0.4, else: 0.2 }],
  [/Global Defences/i, 0.4],
  [/Projectile Speed/i, { quiver: 0.4, else: 0.2 }],
];
const DEFAULT_WEIGHT = 0.3;

/** How much a mod matters on this slot, 0.1 … 1 */
export function modWeight(text: string, slot: string | undefined): number {
  const t = text.trim();
  const group = slotGroup(slot);
  if (slot === "boots" && /increased Movement Speed/i.test(t)) return 1;
  for (const [re, w] of RULES) {
    if (!re.test(t)) continue;
    if (typeof w === "number") return w;
    return w[group] ?? w.else;
  }
  return DEFAULT_WEIGHT;
}

/** T1 full, T2 70 % … (an unknown tier counts a little) */
export function tierFactor(tier: number | null): number {
  if (tier === null) return 0.25;
  if (tier <= 1) return 1;
  if (tier === 2) return 0.7;
  if (tier === 3) return 0.35;
  if (tier === 4) return 0.2;
  return 0.1;
}

export interface ScoredMod {
  mod: ModTierResult;
  weight: number;
  points: number;
  /** A mod that drives the score: matters on this slot and T1/T2 */
  key: boolean;
}

export interface StashValue {
  score: number;
  mods: ScoredMod[];
  /** Key mods, most points first */
  keyMods: ScoredMod[];
}

export function stashValue(item: Pick<StashItem, "mod_tiers" | "slot">): StashValue {
  const mods = item.mod_tiers.map((mod) => {
    const weight = modWeight(mod.mod_text, item.slot);
    const points = weight * tierFactor(mod.tier);
    return { mod, weight, points, key: weight >= 0.5 && mod.tier !== null && mod.tier <= 2 };
  });
  const score = mods.reduce((sum, m) => sum + m.points, 0);
  const keyMods = mods.filter((m) => m.key).sort((a, b) => b.points - a.points);
  return { score, mods, keyMods };
}

/** "P1" / "S2" when GGG gives the side, else "T1" ("T?" unknown) */
export function tierLabel(mod: Pick<ModTierResult, "tier" | "affix">): string {
  if (mod.tier === null) return "T?";
  const side = mod.affix === "prefix" ? "P" : mod.affix === "suffix" ? "S" : "T";
  return `${side}${mod.tier}`;
}

/** Most prefixes / suffixes the item can have (rares 3 each, jewels 2) */
export function maxAffixes(slot: string | undefined): number {
  return slot === "jewel" ? 2 : 3;
}

/** "1 open suffix", "2 open prefixes · 1 open suffix"; "" when full or unknown */
export function openAffixText(item: Pick<StashItem, "affixes" | "slot">): string {
  const a = item.affixes;
  if (!a) return "";
  const max = maxAffixes(item.slot);
  const parts: string[] = [];
  const p = Math.max(0, max - a.prefixes);
  const s = Math.max(0, max - a.suffixes);
  if (p > 0) parts.push(`${p} open ${p === 1 ? "prefix" : "prefixes"}`);
  if (s > 0) parts.push(`${s} open ${s === 1 ? "suffix" : "suffixes"}`);
  return parts.join(" · ");
}

/** The score as shown: one decimal */
export const formatScore = (score: number) => score.toFixed(1);

/** The score's tooltip: the rule, then what earned it */
export function scoreTip(v: StashValue): string {
  const lines = v.mods
    .filter((m) => m.points >= 0.05)
    .sort((a, b) => b.points - a.points)
    .map((m) => `${formatScore(m.points)}  ${tierLabel(m.mod)} ${m.mod.mod_text}`);
  return [
    "Agora's estimate of how sellable the mods are, not a price: each mod's weight on this slot × its tier (tier 1 full, tier 2 70%, tier 3 35%).",
    "",
    ...lines,
  ].join("\n");
}

/**
 * A stash search for the item (Ctrl+F in the game's stash): its name in quotes
 * matches it whole. Rare names are two words, unique enough within a tab.
 */
export function stashSearchFor(item: Pick<StashItem, "name" | "type_line">): string {
  const name = (item.name || item.type_line).replace(/"/g, "").trim();
  return `"${name}"`;
}
