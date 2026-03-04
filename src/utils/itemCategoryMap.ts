/**
 * Item category map — mirrors map_item_class_to_category in trade_api.rs
 * and provides client-side fuzzy search over the known trade API categories.
 */

export interface CategoryEntry {
  value: string;  // API value, e.g., "accessory.ring"
  label: string;  // Display label, e.g., "Rings"
}

/** Full ordered list of known trade API categories */
export const ITEM_CATEGORIES: CategoryEntry[] = [
  { value: "accessory.ring",    label: "Rings" },
  { value: "accessory.amulet",  label: "Amulets" },
  { value: "accessory.belt",    label: "Belts" },
  { value: "accessory.trinket", label: "Trinkets" },
  { value: "armour.chest",      label: "Body Armours" },
  { value: "armour.helmet",     label: "Helmets" },
  { value: "armour.gloves",     label: "Gloves" },
  { value: "armour.boots",      label: "Boots" },
  { value: "armour.shield",     label: "Shields" },
  { value: "armour.buckler",    label: "Bucklers" },
  { value: "armour.focus",      label: "Focus" },
  { value: "armour.quiver",     label: "Quivers" },
  { value: "weapon.wand",       label: "Wands" },
  { value: "weapon.basedagger", label: "Daggers" },
  { value: "weapon.runedagger", label: "Rune Daggers" },
  { value: "weapon.claw",       label: "Claws" },
  { value: "weapon.sceptre",    label: "Sceptres" },
  { value: "weapon.onesword",   label: "One Hand Swords" },
  { value: "weapon.rapier",     label: "Thrusting Swords" },
  { value: "weapon.oneaxe",     label: "One Hand Axes" },
  { value: "weapon.onemace",    label: "One Hand Maces" },
  { value: "weapon.bow",        label: "Bows" },
  { value: "weapon.staff",      label: "Staves" },
  { value: "weapon.warstaff",   label: "Warstaves / Quarterstaves" },
  { value: "weapon.twosword",   label: "Two Hand Swords" },
  { value: "weapon.twoaxe",     label: "Two Hand Axes" },
  { value: "weapon.twomace",    label: "Two Hand Maces" },
  { value: "weapon.rod",        label: "Fishing Rods" },
  { value: "weapon.crossbow",   label: "Crossbows" },
  { value: "weapon.flail",      label: "Flails" },
  { value: "weapon.spear",      label: "Spears" },
  { value: "weapon.trap",       label: "Traps" },
  { value: "jewel",             label: "Jewels" },
  { value: "jewel.abyss",       label: "Abyss Jewels" },
  { value: "jewel.cluster",     label: "Cluster Jewels" },
  { value: "flask",             label: "Flasks" },
  { value: "flask.life",        label: "Life Flasks" },
  { value: "flask.mana",        label: "Mana Flasks" },
  { value: "flask.utility",     label: "Utility Flasks" },
  { value: "map.waystone",      label: "Waystones" },
  { value: "map",               label: "Maps" },
  { value: "map.tablet",        label: "Tablets" },
  { value: "map.barya",         label: "Trial Coins" },
  { value: "map.fragment",      label: "Map Fragments" },
  { value: "currency",          label: "Currency" },
  { value: "gem",               label: "Gems" },
  { value: "gem.activegem",     label: "Active Skill Gems" },
  { value: "gem.supportgem",    label: "Support Gems" },
  { value: "card",              label: "Divination Cards" },
  { value: "tincture",          label: "Tinctures" },
];

/** Internal lookup map (lowercase item_class → category value) — mirrors Rust match */
const ITEM_CLASSES_BY_CATEGORY: Record<string, string> = {
  "rings":                    "accessory.ring",
  "amulets":                  "accessory.amulet",
  "belts":                    "accessory.belt",
  "trinkets":                 "accessory.trinket",
  "body armours":             "armour.chest",
  "helmets":                  "armour.helmet",
  "gloves":                   "armour.gloves",
  "boots":                    "armour.boots",
  "shields":                  "armour.shield",
  "bucklers":                 "armour.buckler",
  "focii":                    "armour.focus",
  "focus":                    "armour.focus",
  "quivers":                  "armour.quiver",
  "wands":                    "weapon.wand",
  "daggers":                  "weapon.basedagger",
  "rune daggers":             "weapon.runedagger",
  "claws":                    "weapon.claw",
  "sceptres":                 "weapon.sceptre",
  "one hand swords":          "weapon.onesword",
  "thrusting one hand swords":"weapon.rapier",
  "one hand axes":            "weapon.oneaxe",
  "one hand maces":           "weapon.onemace",
  "bows":                     "weapon.bow",
  "staves":                   "weapon.staff",
  "warstaves":                "weapon.warstaff",
  "quarterstaves":            "weapon.warstaff",
  "two hand swords":          "weapon.twosword",
  "two hand axes":            "weapon.twoaxe",
  "two hand maces":           "weapon.twomace",
  "fishing rods":             "weapon.rod",
  "crossbows":                "weapon.crossbow",
  "flails":                   "weapon.flail",
  "spears":                   "weapon.spear",
  "traps":                    "weapon.trap",
  "jewels":                   "jewel",
  "abyss jewels":             "jewel.abyss",
  "cluster jewels":           "jewel.cluster",
  "flasks":                   "flask",
  "life flasks":              "flask.life",
  "mana flasks":              "flask.mana",
  "utility flasks":           "flask.utility",
  "waystones":                "map.waystone",
  "maps":                     "map",
  "tablets":                  "map.tablet",
  "trial coins":              "map.barya",
  "map fragments":            "map.fragment",
  "misc map items":           "map",
  "currency":                 "currency",
  "stackable currency":       "currency",
  "gems":                     "gem",
  "skill gems":               "gem.activegem",
  "support gems":             "gem.supportgem",
  "divination cards":         "card",
  "divination card":          "card",
  "tinctures":                "tincture",
};

/** Map PoE item_class string (as from clipboard) to API category value */
export function mapItemClassToCategory(itemClass: string): string {
  return ITEM_CLASSES_BY_CATEGORY[itemClass.toLowerCase()] ?? "";
}

/** Get display label for an API category value */
export function getCategoryLabel(value: string): string {
  return ITEM_CATEGORIES.find(c => c.value === value)?.label ?? value;
}

/** Client-side fuzzy search over categories — all query words must appear in label or value */
export function searchCategories(query: string): CategoryEntry[] {
  if (!query.trim()) return ITEM_CATEGORIES;
  const words = query.toLowerCase().split(/\s+/);
  return ITEM_CATEGORIES.filter(cat =>
    words.every(w => cat.label.toLowerCase().includes(w) || cat.value.includes(w))
  );
}
