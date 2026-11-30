/**
 * Item class → trade API category mapping, per game.
 *
 * POE1_CATEGORIES / POE2_CATEGORIES are copied from GGG's live type_filters
 * category options (GET /api/trade/data/filters and /api/trade2/data/filters,
 * Nov 2026). The two games use DIFFERENT ids for some classes (PoE2 daggers are
 * "weapon.dagger", PoE1 "weapon.basedagger"; PoE1 has no "flask.life"), and
 * sending an id the game doesn't know makes the category silently not apply.
 * mapItemClassToCategory() only ever returns an id valid for the given game,
 * falling back to the parent category ("flask.life" -> "flask") or "" (no filter).
 *
 * When a league adds item classes: re-pull both endpoints and update the lists
 * and CLASS_TO_CATEGORY below.
 */

export interface CategoryEntry {
  value: string;  // API value, e.g., "accessory.ring"
  label: string;  // Display label (GGG's text), e.g., "Ring"
}

const POE1_CATEGORIES: CategoryEntry[] = [
  { value: "weapon", label: "Any Weapon" },
  { value: "weapon.one", label: "One-Handed Weapon" },
  { value: "weapon.onemelee", label: "One-Handed Melee Weapon" },
  { value: "weapon.twomelee", label: "Two-Handed Melee Weapon" },
  { value: "weapon.bow", label: "Bow" },
  { value: "weapon.claw", label: "Claw" },
  { value: "weapon.dagger", label: "Any Dagger" },
  { value: "weapon.basedagger", label: "Base Dagger" },
  { value: "weapon.runedagger", label: "Rune Dagger" },
  { value: "weapon.oneaxe", label: "One-Handed Axe" },
  { value: "weapon.onesword", label: "Any One-Handed Sword" },
  { value: "weapon.basesword", label: "Base One-Handed Sword" },
  { value: "weapon.rapier", label: "Rapier" },
  { value: "weapon.onemace", label: "Any One-Handed Mace" },
  { value: "weapon.basemace", label: "Base One-Handed Mace" },
  { value: "weapon.sceptre", label: "Sceptre" },
  { value: "weapon.staff", label: "Any Staff" },
  { value: "weapon.basestaff", label: "Base Staff" },
  { value: "weapon.warstaff", label: "Warstaff" },
  { value: "weapon.twoaxe", label: "Two-Handed Axe" },
  { value: "weapon.twomace", label: "Two-Handed Mace" },
  { value: "weapon.twosword", label: "Two-Handed Sword" },
  { value: "weapon.wand", label: "Wand" },
  { value: "weapon.rod", label: "Fishing Rod" },
  { value: "armour", label: "Any Armour" },
  { value: "armour.chest", label: "Body Armour" },
  { value: "armour.boots", label: "Boots" },
  { value: "armour.gloves", label: "Gloves" },
  { value: "armour.helmet", label: "Helmet" },
  { value: "armour.shield", label: "Shield" },
  { value: "armour.quiver", label: "Quiver" },
  { value: "accessory", label: "Any Accessory" },
  { value: "accessory.amulet", label: "Amulet" },
  { value: "accessory.belt", label: "Belt" },
  { value: "accessory.ring", label: "Ring" },
  { value: "accessory.trinket", label: "Trinket" },
  { value: "gem", label: "Any Gem" },
  { value: "gem.activegem", label: "Skill Gem" },
  { value: "gem.supportgem", label: "Support Gem" },
  { value: "gem.supportgemplus", label: "Awakened Support Gem" },
  { value: "jewel", label: "Any Jewel" },
  { value: "jewel.base", label: "Base Jewel" },
  { value: "jewel.abyss", label: "Abyss Jewel" },
  { value: "jewel.cluster", label: "Cluster Jewel" },
  { value: "flask", label: "Flask" },
  { value: "map", label: "Map" },
  { value: "map.fragment", label: "Map Fragment" },
  { value: "map.breachstone", label: "Breachstone" },
  { value: "map.invitation", label: "Maven's Invitation" },
  { value: "map.scarab", label: "Scarab" },
  { value: "leaguestone", label: "Leaguestone" },
  { value: "memoryline", label: "Memory Line" },
  { value: "card", label: "Divination Card" },
  { value: "monster.beast", label: "Captured Beast" },
  { value: "monster.yellowbeast", label: "Yellow Beast" },
  { value: "monster.redbeast", label: "Red Beast" },
  { value: "heistequipment", label: "Any Heist Equipment" },
  { value: "heistequipment.heistweapon", label: "Heist Gear" },
  { value: "heistequipment.heisttool", label: "Heist Tool" },
  { value: "heistequipment.heistutility", label: "Heist Cloak" },
  { value: "heistequipment.heistreward", label: "Heist Brooch" },
  { value: "heistmission", label: "Any Heist Mission" },
  { value: "heistmission.contract", label: "Heist Contract" },
  { value: "heistmission.blueprint", label: "Heist Blueprint" },
  { value: "logbook", label: "Any Expedition Logbook" },
  { value: "sanctum.research", label: "Sanctum Research" },
  { value: "sanctum.relic", label: "Sanctum Relic" },
  { value: "tincture", label: "Any Tincture" },
  { value: "corpse", label: "Any Corpse" },
  { value: "idol", label: "Any Idol" },
  { value: "graft", label: "Any Graft" },
  { value: "wombgift", label: "Any Wombgift" },
  { value: "enshrouded", label: "Any Enshrouded Item" },
  { value: "chart", label: "Any Chart" },
  { value: "viscera", label: "Any Viscera" },
  { value: "viscera.head", label: "Head Viscera" },
  { value: "viscera.arm", label: "Arm Viscera" },
  { value: "viscera.body", label: "Body Viscera" },
  { value: "viscera.leg", label: "Leg Viscera" },
  { value: "currency", label: "Any Currency" },
  { value: "currency.piece", label: "Unique Fragment" },
  { value: "currency.resonator", label: "Resonator" },
  { value: "currency.fossil", label: "Fossil" },
  { value: "currency.incubator", label: "Incubator" },
  { value: "currency.heistobjective", label: "Heist Target" },
  { value: "currency.omen", label: "Omen" },
  { value: "currency.tattoo", label: "Tattoo" },
];

const POE2_CATEGORIES: CategoryEntry[] = [
  { value: "weapon", label: "Any Weapon" },
  { value: "weapon.onemelee", label: "Any One-Handed Melee Weapon" },
  { value: "weapon.unarmed", label: "Unarmed" },
  { value: "weapon.claw", label: "Claw" },
  { value: "weapon.dagger", label: "Dagger" },
  { value: "weapon.onesword", label: "One-Handed Sword" },
  { value: "weapon.oneaxe", label: "One-Handed Axe" },
  { value: "weapon.onemace", label: "One-Handed Mace" },
  { value: "weapon.spear", label: "Spear" },
  { value: "weapon.flail", label: "Flail" },
  { value: "weapon.twomelee", label: "Any Two-Handed Melee Weapon" },
  { value: "weapon.twosword", label: "Two-Handed Sword" },
  { value: "weapon.twoaxe", label: "Two-Handed Axe" },
  { value: "weapon.twomace", label: "Two-Handed Mace" },
  { value: "weapon.warstaff", label: "Quarterstaff" },
  { value: "weapon.talisman", label: "Talisman" },
  { value: "weapon.ranged", label: "Any Ranged Weapon" },
  { value: "weapon.bow", label: "Bow" },
  { value: "weapon.crossbow", label: "Crossbow" },
  { value: "weapon.caster", label: "Any Caster Weapon" },
  { value: "weapon.wand", label: "Wand" },
  { value: "weapon.sceptre", label: "Sceptre" },
  { value: "weapon.staff", label: "Staff" },
  { value: "weapon.rod", label: "Fishing Rod" },
  { value: "armour", label: "Any Armour" },
  { value: "armour.helmet", label: "Helmet" },
  { value: "armour.chest", label: "Body Armour" },
  { value: "armour.gloves", label: "Gloves" },
  { value: "armour.boots", label: "Boots" },
  { value: "armour.quiver", label: "Quiver" },
  { value: "armour.shield", label: "Shield" },
  { value: "armour.focus", label: "Focus" },
  { value: "armour.buckler", label: "Buckler" },
  { value: "accessory", label: "Any Accessory" },
  { value: "accessory.amulet", label: "Amulet" },
  { value: "accessory.belt", label: "Belt" },
  { value: "accessory.ring", label: "Ring" },
  { value: "gem", label: "Any Gem" },
  { value: "gem.activegem", label: "Skill Gem" },
  { value: "gem.supportgem", label: "Support Gem" },
  { value: "gem.metagem", label: "Meta Gem" },
  { value: "jewel", label: "Any Jewel" },
  { value: "flask", label: "Any Flask" },
  { value: "flask.life", label: "Life Flask" },
  { value: "flask.mana", label: "Mana Flask" },
  { value: "flask.charm", label: "Charm" },
  { value: "map", label: "Any Endgame Item" },
  { value: "map.waystone", label: "Waystone" },
  { value: "map.fragment", label: "Map Fragment" },
  { value: "map.logbook", label: "Logbook" },
  { value: "map.breachstone", label: "Breachstone" },
  { value: "map.barya", label: "Barya" },
  { value: "map.bosskey", label: "Pinnacle Key" },
  { value: "map.ultimatum", label: "Ultimatum Key" },
  { value: "map.tablet", label: "Tablet" },
  { value: "card", label: "Divination Card" },
  { value: "sanctum.relic", label: "Relic" },
  { value: "currency", label: "Any Currency" },
  { value: "currency.omen", label: "Omen" },
  { value: "currency.socketable", label: "Any Augment" },
  { value: "currency.rune", label: "Rune" },
  { value: "currency.soulcore", label: "Soul Core" },
  { value: "currency.idol", label: "Idol" },
];

/** Lowercase clipboard "Item Class:" value → category id (shared by both games). */
const CLASS_TO_CATEGORY: Record<string, string> = {
  "rings": "accessory.ring",
  "amulets": "accessory.amulet",
  "belts": "accessory.belt",
  "trinkets": "accessory.trinket",
  "body armours": "armour.chest",
  "helmets": "armour.helmet",
  "gloves": "armour.gloves",
  "boots": "armour.boots",
  "shields": "armour.shield",
  "bucklers": "armour.buckler",
  "foci": "armour.focus",
  "focii": "armour.focus",
  "focus": "armour.focus",
  "quivers": "armour.quiver",
  "wands": "weapon.wand",
  "claws": "weapon.claw",
  "sceptres": "weapon.sceptre",
  "one hand swords": "weapon.onesword",
  "thrusting one hand swords": "weapon.rapier",
  "one hand axes": "weapon.oneaxe",
  "one hand maces": "weapon.onemace",
  "bows": "weapon.bow",
  "staves": "weapon.staff",
  "warstaves": "weapon.warstaff",
  "quarterstaves": "weapon.warstaff",
  "two hand swords": "weapon.twosword",
  "two hand axes": "weapon.twoaxe",
  "two hand maces": "weapon.twomace",
  "fishing rods": "weapon.rod",
  "crossbows": "weapon.crossbow",
  "flails": "weapon.flail",
  "spears": "weapon.spear",
  "traps": "weapon.trap",
  "talismans": "weapon.talisman",
  "rune daggers": "weapon.runedagger",
  "jewels": "jewel",
  "abyss jewels": "jewel.abyss",
  "cluster jewels": "jewel.cluster",
  "flasks": "flask",
  "life flasks": "flask.life",
  "mana flasks": "flask.mana",
  "hybrid flasks": "flask",
  "utility flasks": "flask.utility",
  "charms": "flask.charm",
  "tinctures": "tincture",
  "waystones": "map.waystone",
  "maps": "map",
  "tablets": "map.tablet",
  "trial coins": "map.barya",
  "map fragments": "map.fragment",
  "misc map items": "map",
  "breachstones": "map.breachstone",
  "pinnacle keys": "map.bosskey",
  "expedition logbooks": "logbook",
  "logbooks": "map.logbook",
  "relics": "sanctum.relic",
  "sanctum research": "sanctum.research",
  "currency": "currency",
  "stackable currency": "currency",
  "omen": "currency.omen",
  "omens": "currency.omen",
  "gems": "gem",
  "skill gems": "gem.activegem",
  "support gems": "gem.supportgem",
  "meta gems": "gem.metagem",
  "divination cards": "card",
  "divination card": "card",
  "heist gear": "heistequipment.heistweapon",
  "heist tools": "heistequipment.heisttool",
  "heist cloaks": "heistequipment.heistutility",
  "heist brooches": "heistequipment.heistreward",
  "contracts": "heistmission.contract",
  "blueprints": "heistmission.blueprint",
};

/** Classes whose category id differs between the games. */
const POE1_OVERRIDES: Record<string, string> = {"daggers": "weapon.basedagger"};
const POE2_OVERRIDES: Record<string, string> = {"daggers": "weapon.dagger", "expedition logbooks": "map.logbook"};

const POE1_IDS = new Set(POE1_CATEGORIES.map(c => c.value));
const POE2_IDS = new Set(POE2_CATEGORIES.map(c => c.value));

const categoriesFor = (isPoe2: boolean) => (isPoe2 ? POE2_CATEGORIES : POE1_CATEGORIES);

/** Map a clipboard item class to a category id valid for the given game ("" = no category). */
export function mapItemClassToCategory(itemClass: string, isPoe2: boolean): string {
  const key = itemClass.trim().toLowerCase();
  const raw = (isPoe2 ? POE2_OVERRIDES : POE1_OVERRIDES)[key] ?? CLASS_TO_CATEGORY[key];
  if (!raw) return "";
  const valid = isPoe2 ? POE2_IDS : POE1_IDS;
  if (valid.has(raw)) return raw;
  const parent = raw.split(".")[0];
  return valid.has(parent) ? parent : "";
}

/** Display label for a category id (falls back to the id itself). */
export function getCategoryLabel(value: string, isPoe2: boolean): string {
  return categoriesFor(isPoe2).find(c => c.value === value)?.label
    ?? categoriesFor(!isPoe2).find(c => c.value === value)?.label
    ?? value;
}

/** Client-side search over the game's categories — all query words must appear in label or value. */
export function searchCategories(query: string, isPoe2: boolean): CategoryEntry[] {
  const list = categoriesFor(isPoe2);
  if (!query.trim()) return list;
  const words = query.toLowerCase().split(/\s+/);
  return list.filter(cat =>
    words.every(w => cat.label.toLowerCase().includes(w) || cat.value.includes(w))
  );
}
