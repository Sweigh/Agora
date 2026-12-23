# Fixed issues: items, mods and game data

Item parsing, mod matching and tiers, game-data extraction, the map / waystone pool and stash search.

_Moved from CLAUDE.md on Dec 6 2026; sections unchanged. Index: `CLAUDE.md`._

### Mod Text Normalization: "reduced" <-> "increased" (Fixed)

**Issue:** Mods like "20% reduced Attribute Requirements" don't match the filter database.

**Root Cause:** PoE uses the same stat ID for both "increased" and "reduced" variants. The filter database (`FiltersTwo.json`) only stores the "increased" form. When the value is negative, PoE displays "reduced" instead.

**Solution:** Implemented extensible normalization in `trade_api.rs`:

```rust
// Static arrays define text substitutions
static REDUCED_TO_INCREASED: &[(&str, &str)] = &[
    ("reduced Attribute Requirements", "increased Attribute Requirements"),
    // ADD NEW PATTERNS HERE as they are discovered
];
```

**How it works:**
1. `normalize_mod_text_for_matching()` converts display text to canonical form
2. Matching uses normalized text; original preserved for display
3. Log shows: `Normalized: '20% reduced ...' -> '20% increased ...'`

**Adding New Patterns:**
1. Check `%APPDATA%\Agora\api_trade_log.txt` for "NOT FOUND" entries
2. Search `FiltersTwo.json` for the canonical wording (usually "increased" or "more")
3. Add tuple to appropriate static array in `trade_api.rs`
4. Verify with `cargo test` / `npm run tauri dev`; ship via `scripts/release.ps1`

**Key File:** `src-tauri/src/services/trade_api.rs`

### Magic Item Base Type Extraction (Fixed)

**Issue:** Searching for magic items like "Breach Ring of Archaeology" resulted in "400 Bad Request: Unknown item base type" from the trade API.

**Root Cause:** For Magic rarity items, the parser stored the full magic name (e.g., "Breach Ring of Archaeology") in `type_line` instead of extracting just the base type ("Breach Ring"). The trade API expects only the base type, not magic prefixes/suffixes.

In `item_data.rs`:
```rust
} else if i == 2 && lines.len() == 3 {
    // Normal/Magic: this is the type
    self.type_line = line.to_string();  // Stored "Breach Ring of Archaeology" - WRONG
}
```

**Fix Applied:**
Ported the C# logic that extracts base types from magic item names:

1. **Created `base_service.rs`:** New service to load and cache base type data from `BasesTwo.json`
2. **Base type extraction function:** Finds all base types contained in the magic name, returns the longest match
3. **Updated `item_data.rs`:** After parsing magic items, extracts the base type before building the trade request

```rust
// In item_data.rs parse() function:
if item.flag.magic && !item.flag.map && !item.flag.waystones && item.flag.identified {
    if let Some(base_type) = base_service::extract_base_type_from_magic_name(&item.type_line) {
        item.type_line = base_type;  // "Breach Ring of Archaeology" -> "Breach Ring"
    }
}
```

**Key Files:**
- `src-tauri/src/services/base_service.rs` - Base type data loading and extraction
- `src-tauri/src/services/mod.rs` - Added `base_service` module
- `src-tauri/src/parser/item_data.rs` - Added base type extraction for magic items
- `src-tauri/src/lib.rs` - Loads base data on startup

**Prevention:**
- Magic item names include prefixes and suffixes that must be stripped before sending to trade API
- Use longest match algorithm when multiple base types could match (e.g., "Ring" vs "Breach Ring")
- Load base types from `BasesTwo.json` which contains all valid base types

---

### Implicit Mods Searched as Explicit (Fixed)

**Issue:** When an item has an implicit mod (e.g., `+22% Chance to Block Attack Damage while wielding a Staff (implicit)`), the filters tab correctly labels it as "Implicit", but the trade API search uses the wrong stat ID (`explicit.stat_1778298516` instead of `implicit.stat_1001829678`), showing "unavailable stat" and returning 0 results.

**Root Cause:** The filter database has implicit versions of mods with extra qualifier text that the clipboard doesn't include:
- Clipboard (after `(implicit)` removal): `+22% Chance to Block Attack Damage while wielding a Staff`
- Filter DB implicit entry: `+#% Chance to Block Attack Damage while wielding a Staff (Staves)` → `implicit.stat_1001829678`
- Filter DB explicit entry: `+#% Chance to Block Attack Damage while wielding a Staff` → `explicit.stat_1778298516`

The HashMap lookup only found the explicit entry (matching text) because the implicit entry had the extra `(Staves)` suffix. These are **different stat IDs** — the stat numbers differ between implicit and explicit versions.

The filter service already handled one such qualifier — `(Local)` — with a specific `strip_suffix` check. But `(Staves)`, `(Shields)`, `(Legacy)`, and other qualifiers were not handled.

**Fix Applied:**
Generalized the qualifier stripping in `filter_service.rs` `cache_filter_data()` to handle ALL trailing parenthetical qualifiers containing only letters/spaces. Uses regex `\s+\([a-zA-Z][a-zA-Z ]*\)\s*$` to catch qualifiers like `(Staves)`, `(Shields)`, `(Legacy)`, `(Charm)`, `(Jewel)`, etc. while safely excluding parameter-containing qualifiers like `(#)`, `(Tier 14+)`.

Entries with qualifiers are now indexed under BOTH the full key and the stripped key, so the category preference logic finds the correct implicit entry.

**Key File:** `src-tauri/src/services/filter_service.rs` — `TRAILING_QUALIFIER` regex and its use in `cache_filter_data()`

**Prevention:**
- Filter DB entries may have trailing qualifiers (e.g., `(Staves)`, `(Local)`) that don't appear in clipboard text
- Different categories can have completely different stat IDs for the same mod text — do NOT assume prefix-swapping works
- Always index filter entries under both full text and qualifier-stripped text for reliable matching

### Local Mods Searched as Global on Staves/Warstaves (Fixed)

**Issue:** Mods like "Adds # to # Physical Damage" on Staves, Warstaves, and Quarterstaves weapons were searched using the global stat ID instead of the local (weapon) stat ID. This caused incorrect or zero trade results because the trade API distinguishes between local weapon mods and global mods.

**Root Cause:** The weapon detection in `item_flag.rs` uses substring matching against an array of weapon class names. The array used singular forms ("staff", "warstaff", "quarterstaff") but PoE item classes use irregular plurals ("Staves", "Warstaves", "Quarterstaves"). Since "staves" does NOT contain "staff" (different word forms), these classes were not detected as weapons. This caused `flag.weapon = false`, which made `select_best_candidate()` prefer the global mod variant instead of the `(Local)` variant.

Similarly, "Focii" (PoE2 plural of Focus) was not detected as armour because "focii" does not contain "focus".

**Fix Applied:**
Added `"staves"` to the `weapon_classes` array and `"focii"` to the `armour_classes` array in `src-tauri/src/parser/item_flag.rs`. Since all three failing weapon classes contain "staves" as a substring, this single addition fixes Staves, Warstaves, and Quarterstaves detection.

**Key File:** `src-tauri/src/parser/item_flag.rs` — `detect_equipment_category()`

**Prevention:**
- When adding weapon/armour class detection, always account for irregular plurals (e.g., staff→staves, not staffs)
- The `weapon_classes` array uses substring matching via `.contains()`, so adding a common suffix like "staves" covers all variants
- Test detection against actual PoE item class names (plural forms from the game clipboard)

---

### Transfigured Gems Return "Unknown item base type" (Fixed)

**Issue:** Price-checking transfigured gems (e.g., "Summon Stone Golem of Safeguarding") returned `400 Bad Request: Unknown item base type` from the trade API.

**Root Cause:** The parser stored the full transfigured gem name in `type_line` (e.g., "Summon Stone Golem of Safeguarding") and sent it directly as the `type` field in the trade request. The PoE trade API only recognizes base gem names as valid types. Transfigured variants share their base gem's type and are distinguished by a `disc` (discriminator) field:
```json
{"type": "Summon Stone Golem"}
{"type": "Summon Stone Golem", "text": "Summon Stone Golem of Safeguarding", "disc": "alt_y"}
```

The correct query format for a specific transfigured variant is:
```json
{ "type": { "discriminator": "alt_y", "option": "Summon Stone Golem" } }
```

**Fix Applied:**
1. **New service `gem_data_service.rs`**: Downloads items data from the PoE trade API (`/api/trade/data/items` for PoE1, `/api/trade2/data/items` for PoE2) on startup, extracts gem entries with `disc` fields, and caches them as `GemData.json`/`GemDataTwo.json` in AppData.
2. **`TypeQuery` enum in `trade_api.rs`**: Supports both `Simple(String)` and `WithDisc { discriminator, option }` serialization for the `type` field, using `#[serde(untagged)]`.
3. **Transfigured gem branch in `trade_api.rs`**: When `flag.gem && flag.transfigured`, looks up the discriminator via `gem_data_service::get_gem_disc_info()`. Falls back to stripping " of \<Variant\>" suffix via `rfind(" of ")` if disc data unavailable.

**Key Files:**
- `src-tauri/src/services/gem_data_service.rs` — Download, cache, and serve gem disc data
- `src-tauri/src/services/trade_api.rs` — `TypeQuery` enum and transfigured gem query building
- `src-tauri/src/lib.rs` — Gem data refresh on startup

**Prevention:**
- The PoE trade API's `type` field only accepts values from its items data endpoint — not the display names of variants
- Transfigured gems (and potentially other variant items) require a `{ discriminator, option }` object in the `type` field
- Always check the items data endpoint (`/api/trade/data/items`) to verify valid type values

### Game Data Extraction Silently Failed After Patches (Fixed — Nov 30 2026)

**Issue:** PoE1 base types and mod tiers were stuck on March 2026 data. PoE2's `BasesTwo/ModsTwo/WordsTwo.json` had never been generated, so PoE2 relied on the trade-API base list and had no generated tier data. Every launch re-ran the PoE2 extraction, which failed again.

**Root causes:**
1. Agora.Json's LibDat2 table definitions (`DatDefinitions*.json`) were hand-written. GGG patches change `.datc64` record layouts (PoE1 Nov 2026: BaseItemTypes 310→373 bytes, Mods 653→692, MonsterVarieties 778→794), so LibDat2 refused those tables.
2. Agora.Json logged `[LibDat2 error]`, skipped the tables, wrote only Words/Gems, and **exited 0**. Agora saved the fingerprint as "up to date", so PoE1 never retried. PoE2 had no data files at all, so it retried every launch.
3. The bundled `Agora.Json.exe` was older than its source (see the Agora.Json section).
4. **PoE2 tables never found.** PoE2 keeps its tables under `data/balance/` (`data/balance/<language>/` for translations); PoE1 uses `data/`. The extractor only looked in `data/` and logged "Not found in GGPK" in silent mode. Also, `if (file.Path is null) break;` dropped the rest of a bundle after the first undecodable path. PoE2 has 5 such paths, which hid 18,374 files; PoE1 has none. Fixed: `continue`, plus an exact-path `FindDat()` that tries `data/balance/` then `data/`. A missing required table also exits 2.

**Fix:**
- **Failures are visible.** `update_game_data` requires `Bases`/`Mods` (`…Two` for PoE2) to have been written by this run (`missing_outputs`). Otherwise it is an error with the unreadable tables named (`dat_table_errors`), shown in the startup toast as "Game data failed: PoE1: game files changed format (could not read baseitemtypes, mods) …". A failure is stored in `GameDataFailed[Two].json` and not retried for 6 h (`FAILED_RETRY_SECS`) unless the game files, the extractor or the definitions change (`should_skip_after_failure`); `data_status()` → `FailedForThisVersion` keeps the toast warning. Agora.Json now exits **2** when a required table fails.
- **Self-updating definitions** (`services/dat_schema_service.rs`). Before an extraction runs, `current_dat_definitions()` downloads `schema.min.json` from [poe-tool-dev/dat-schema](https://github.com/poe-tool-dev/dat-schema) "latest" release if the cached copy is over 1 h old (cached copy on failure, bundled defs if none). It converts it per game and passes it as `--definitions`. Conversion rules are in the module header: `validFor` filter, lowercase table names, `Unknown{i}`, `enumrow`→`i32`, `u16`→`i16`, unknown-element arrays→`array|i32`, PoE2 interval `StatNValue`→`StatNMin/Max`, `StatN`→`StatsKeyN`, `SpawnWeight_Tags`→`SpawnWeight_TagsKeys`. Column order is preserved: the JSON is rendered by hand.
- **Fingerprint** now includes `defs_hash` (FNV-1a of the definitions in use), so new definitions regenerate once and retry failures. Old fingerprints lack it, so the first launch after this change regenerates.

**Verified (Nov 30 2026):**
- PoE1 with the schema: record lengths 373/692/794 match exactly. All outputs written: Bases, Mods, ModTiers, StatTiers, EldritchTiers, Monsters, Words, Gems.
- PoE2: BasesTwo, ModsTwo, WordsTwo, ModTiersTwo and StatTiersTwo written for the first time ever; PoE2 bases such as Warlock Leggings and Champion Helm are present. The PoE2 Mods interval conversion parses.
- The Rust converter's output is identical to the Python prototype for both games (999 / 1,312 tables).

**Not used:** LibDat2's built-in `DatContainer.DownloadSchemaMin()` / `SchemaMin: true`. It predates PoE2 and ignores `validFor`, so the same table name defined for both games collides. It also re-downloads on every run.

**Prevention:**
- Never trust an extractor's exit code alone; check that the files the app needs were written.
- Don't hand-maintain dat layouts; use the community schema.
- After a big patch, if the toast says "game files changed format", the schema probably hasn't caught up yet. It retries automatically within 6 h (or immediately once the game updates again).

### Stash Regex Could Miss Dangerous Waystone Mods (Fixed — Nov 30 2026)

The Mods-view "Copy" regex (`utils/stashRegex.ts`) is what players rely on to keep dangerous maps/waystones out of their stash search, so a miss gets people killed. An audit found four ways it could miss a marked mod:
1. **Silent truncation:** over PoE's 250-character limit, Dangerous entries were dropped without telling anyone.
2. **Wrong text source:** snippets came from the list text, which for filter-matched mods was the **trade-site wording**. Two PoE2 lines read "more" on the trade site but "**less**" in game (Cooldown Recovery Rate; Movement and Skill Speed), so a snippet containing "more" never matches.
3. **Snippets spanning a line break:** joined continuation lines ("…Marked for Death for # seconds" / "after killing a Rare or Unique monster" are two tooltip lines), and search doesn't span lines.
4. **Regex specials:** PoE's search is a real regex (`. + * ? ( ) [ ] …`), and snippets weren't restricted.

**Fix:**
- **Backend:** `CachedAreaLine.parts` keeps each joined line's physical tooltip lines (cache v9). `AreaModEntry.game_lines` lists every game wording that maps to the entry (e.g. increased and reduced), each as its physical lines. The list now shows the game's wording.
- **Snippets:** chosen per game wording, inside one physical line, only `[a-z ',%-]`, no leading or trailing space, and unique against every other entry's lines plus PoE1/PoE2 property and flavour text (`ITEM_METADATA_STRINGS`). An excluded mod with no unique snippet falls back to its longest safe run (over-filtering is safe, and it is reported as an overlap). Good mods never fall back: they are reported as `unrequirable`.
- **Nothing silent:** `generateStashRegex` returns `{ regex, droppedExcluded, droppedGood, unmatchable, unrequirable, overlaps, problems }`. The view lists every item, and `verifyRegex` re-checks the finished regex against every known line. Any self-check problem disables Copy.

**Verified Nov 30 2026** with a harness: the compiled `stashRegex.ts` against the 73 real PoE2 waystone lines, evaluated with a real regex engine (`#` replaced by real numbers):
- 1,874 runs (600 random markings × 3 modes, every mod alone, all marked): **0 misses, 0 unreported over-exclusions**, metadata never matched.
- All 73 marked Dangerous fit in 164 characters.
- A forced overflow (70 Dangerous + 20 Good, random words) dropped Good first and reported every dropped Dangerous mod.

**UI (Dec 2 2026):** the stash search has its own row under the "Show" filter chips: a three-way switch with counts ("Hide Dangerous (n)" | "Hide Dangerous & Warning (n)" | "…and require Good (n)", `role="radiogroup"`, remembered in `agora.mods.regexMode`), the search text in a box, and Copy. **It's always shown.** It used to be one cycling button inside the chip row, rendered only when the chosen mode produced a regex: with only Warning or Good marks under the default "Dangerous" mode, the whole control (including the button to change mode) disappeared, and the button looked like a fourth filter chip. When a mode has nothing to search for, a hint says which choice would use the marks (`regexEmptyHint`).

**Per-mod notes (Dec 2 2026):** the warning block above the list was replaced by an `InfoTip` "i" after each mod's text, like the Tablets list. Every mod gets what the search would do with it marked alone (`waystoneModNotes`: as Dangerous, which other mods it also hides or that it can't be hidden; as Good, whether it can be required; 16 ms for the pool, recomputed only when the pool changes). Marked mods also get what the current search misses: **"NOT filtered out"** (past 250 characters or no safe text: the icon turns red) or "Not required" (a Good mod left out for length). Because a missed Dangerous mod can kill, the search row also shows a red **"N not filtered"** (click: shows the Dangerous and Warning mods). Only a self-check failure stays as a block (Copy disabled). Real PoE2 pool: one mod with a standing note ("Rare Monsters have # additional Modifier" also hides the Surpassing-chance line and can't be required).

**Known limit:** rare item names aren't in the uniqueness corpus. A short snippet can occur in a random rare name and exclude a safe map (over-filtering, never a miss).

**Prevention:** build stash-search text only from game text (`game_lines`), never from trade wording. Keep snippets within a line and free of regex specials. Never drop anything without reporting it.

### PoE2 Item States Never Preset Their Filter (Fixed — Dec 22 2026)

**Issue:** sanctified, twice-corrupted and unrevealed PoE2 items were searched without their filter, although the notes said it was preset.
**Cause:** `initialSelections` (`utils/tradeFilters.ts`) returned at its first line for PoE2 (it was PoE1-only at first); the PoE2 states were added below that line and never ran.
**Fix:** shared states first, then the PoE2 block, then PoE1 only. Checked by running the function on sample items of both games; untested in the app.
**Prevention:** adding a case to a function with an early return: run it once with a matching item.

### Sanctified Items (Fixed — Dec 1 2026)

A PoE2 item ending in "Sanctified" has rerolled values that can lie **outside their tier range** ("187(189-208)% increased Spell Damage", "63(49-54)%"), and it can't be modified any more. It wasn't recognised at all.
- `ItemFlag.sanctified`; `initialSelections` pre-sets `misc_filters.sanctified` (PoE2), like Corrupted.
- Tier validation (`lib.rs` `try_augment_with_group`, `is_sanctified`): an out-of-range value is not a "value out of range" error (which dropped the tier data) but `sanctified_beyond_range`, shown as an **S** badge (like mirrored's **K**).
- **Search default never stricter than the item itself** (`smartDefaults.applyTierBoundaryAdjustments`): the default was the tier's weakest roll (189), which excluded the item being priced (187). Now `min(tier floor, own value)` (negative stats: `max`). For normal items the value is inside its tier, so nothing changes.
- **Slider track includes the item's own value** (`ModSlider` `withOwn`), so an out-of-range roll isn't clamped by the browser.
- Test `poe2_sanctified_staff` (also covers crafted suffixes with tiers, a crafted hybrid and a desecrated prefix).

### Revealed Desecrated Mods, Inverted Ranges, Hinekora's Lock (Fixed — Dec 1 2026)

From one PoE2 jacket (advanced copy):
- **`{ Desecrated Prefix Modifier "Queen's" (Tier: 1) }`** wasn't flagged desecrated: "Desecrated" was an unknown header word. The new `[Descriptor] unrecognised` log caught it on its first real item. `DESECRATED_DESCRIPTOR_REGEX` sets `affix_flag.desecrated` (→ Desecrated search category, same as the "(desecrated)" line marker); "desecrated" is now a known word.
- **The Filters tab didn't show it (fixed Dec 3 2026):** a desecrated prefix / suffix with a tier showed only "Tier 2 Suffix" while the search used `desecrated.stat_…` (user: "I don't see that in the search filter"). `TierBadge` (which says Desecrated) is skipped for mods with a kind label, so `ModRow` now shows its own Desecrated badge next to the kind. **A search category must always be visible on the mod row.**
- **Desecrated or Explicit, per mod (Dec 3 2026, user's request; the trade site offers both: PoE2's stat list has a Desecrated category beside Explicit and Fractured):** the badge is a switch like Fractured's. On (default) = `desecrated.stat_…`, only items with that mod desecrated; off (struck through) = `explicit.stat_…`, the stat from any source. **An Explicit filter matches desecrated rolls (verified live, PoE2 Forbidden Rites, rare body armours: desecrated fire res ≥ 36 alone and with explicit fire res ≥ 36 both 7,473)**, so off is the wider search. Same index set and backend parameter as fractured (`fracturedAsExplicit` / `fractured_as_explicit_indices`; `trade_api::has_explicit_alternative` = fractured or revealed desecrated). Test `desecrated_mods_can_be_searched_as_explicit`. Default: Settings → Search → Search Desecrated as Desecrated. Only the Fractured switch resets the item-level Fractured toggle.
- **Crafted / essence mods too (PoE2, Dec 3 2026, user's request):** the **Crafted** badge of a crafted prefix / suffix is the same switch (Crafted = `crafted.stat_…`, only items with it crafted; off = Explicit, any source). **Verified live:** crafted fire res ≥ 1 on rare body armours, alone and with explicit fire res ≥ 1, both 9,335 (a first try on all armour hit the trade API's 10,000 cap both ways: inconclusive; narrow until the total is under 10,000). **PoE1 crafted mods are unverified and stay Crafted** (`has_explicit_alternative(m, is_poe2)`; badge not clickable in PoE1). No setting (crafted mods start off on rares anyway, except essences). Test `poe2_crafted_mods_can_be_searched_as_explicit`.
- **"50(50-5)% reduced Duration of Ailments on You"**: not a broken range. Game data (RePoE `SoulInfluenceReducedAilmentDurationAgainstYou`): stat `base_all_ailment_duration_on_self_+%` **−50..−5** (5% to 50% reduced). On "reduced"/"less" lines the copy prints the **magnitudes in the stat's order**, so min > max. `order_copied_range` swaps them to 5..50 (Agora shows magnitudes). On other lines min > max is unreadable and dropped. A range crossing zero is printed with signs ("25(-30-30)% increased"). (The first fix dropped the range; corrected the same day after the user pointed out the real range.)
- **"Hinekora's Lock"** (footer line): the item foresees its next currency result; the trade site calls this **Foreseeing** (`misc_filters.foreseeing`; a live search returned items with `"foreseeing": true`, none mentioning Hinekora). The line now sets `ItemFlag.foreseeing`, so the Foreseeing toggle is pre-set.

### Fractured Mods Showed Two "Fractured" Badges (Fixed — Dec 1 2026)

`{ Fractured Prefix Modifier ... }` set `mod_kind = Fractured`, so the kind badge said FRACTURED next to the clickable Fractured toggle (search as fractured / explicit), and the side was lost. Fracturing **locks** an existing prefix/suffix, so the kind now stays Prefix/Suffix and `affix_flag.fractured` carries the fractured part (search category, toggle badge, `smartDefaults`). Side effects (intended): fractured mods get tier data (`lib.rs` tier augmentation skipped every non-Prefix/Suffix kind) and count in the T1/T2/T3+ summary (`ModList`). The non-advanced "(fractured)" line marker has no side, so it stays `ModKind::Fractured`.

### Unrevealed Desecrated Mods, Essence Mods, "Runic Ward" (Fixed — Dec 1 2026)

Found with an advanced copy of a PoE2 Runeforged Vile Robe; the trade formats were verified with live fetches.
- **"Runic Ward: 387" was read as a mod.** The property-line list didn't know Runic Ward (a Runeforged base property). Added it, and any line that is only "Label: number[%] [(augmented|unmet)]" is now a property (`PROPERTY_VALUE_LINE`).
- **Essence mods** have the header `{ Crafted Prefix Modifier "Essences" — Life }`. The header regex only knew "Crafted Modifier", so the mod was a plain prefix searched as **explicit**. Trade data files it as `domain: "crafted"`, `crafted.stat_…`, tier **"P0"**. `CRAFTED_DESCRIPTOR_REGEX` sets `affix_flag.crafted` → Crafted category; `tier_number` ignores tier 0, so essence mods aren't counted as T3+. Results tag them "Crafted".
- **Unrevealed desecrated mods:** the clipboard shows `{ Suffix Modifier "of the Veil" }` + `Desecrated Suffix`; trade data has a separate `veiledMods: [{"description": "Suffix05"}]` (only the side). The trade filter is **"Unrevealed" = `misc_filters.veiled`** (PoE1's veiled id; PoE1 veiled mods are stats, PoE2's have none).
  - Clipboard: "Desecrated Prefix/Suffix" → `affix_flag.veiled` + `desecrated`, `ItemFlag.veiled`. Not searched as a stat; `initialSelections` pre-sets Unrevealed: Yes (PoE2). Badge "Unrevealed" (PoE1: "Veiled").
  - Results: `veiledMods` → `ModDetail` section `veiled` ("Unrevealed desecrated suffix", affix side from the id). It fills its slot in the prefix/suffix counts; chip "Unrevealed".

### PoE2 Corruption Enhancements Searched as Explicit (Fixed — Dec 1 2026)

A Vaal Orb can add a **corruption enhancement**. Its advanced-copy header has no "Modifier" and no kind word: `{ Corruption Enhancement — Caster, Speed }` (verified with a copied corrupted staff). `ModKind::from_descriptor` found no kind word, so the mod was Unknown and searched as an **explicit** stat, which only matches items with an explicit roll of that stat. The trade site files it under **Enchant** (`enchantMods`, `enchant.stat_2891184298`, same 10–15 range; verified with a live fetch). "corruption enhancement" now maps to `ModKind::Enchant` → `affix_flag.enchant` → Enchant category. Tests: `corruption_enhancement_is_an_enchant`, `poe2_corruption_enhancement_is_an_enchant` (full clipboard). The game data has 108 such `Corruption*` item mods (generation `corrupted`).

`unknown_descriptor_words` now stops at the first of "Modifier", "—", a quoted name or "(", since not every header says "Modifier".

**Twice Corrupted (fixed the same day):** a PoE2 item corrupted twice ends with "Twice Corrupted" instead of "Corrupted". `ItemFlag.corrupted` only matched a line that was exactly "corrupted", so such items counted as **not corrupted** (Corrupted toggle off in the search). Now `twice_corrupted` is detected and implies `corrupted`; `initialSelections` pre-sets the trade filter `misc_filters.twice_corrupted`. Test `poe2_twice_corrupted_ring` (full clipboard: 2 corruption enhancements, the "-1 Prefix / +1 Suffix Modifier allowed" implicits, 6 explicits).

### Mutated Mods (PoE2 Corruption) Shown as Unique / "Foulborn" (Fixed — Dec 1 2026)

PoE2 corruption can mutate a unique's mod (Snakepit: "25% increased Mana Cost Efficiency", range −30–30). GGG calls it **mutated**, the same word as PoE1's Foulborn mods.
- **Trade data (verified with a live fetch):** the mod stays in `explicitMods`, domain "explicit", with `"flags": {"mutated": true}`; the item has `"mutated": true`. **There is no "Mutated" filter category in PoE2** (FiltersTwo.json), so the mod is searched as its explicit stat (`explicit.stat_4101445926`), which returns mutated listings. The search was already right; only the labels were wrong.
- **Results:** `ModLine` / `ModDetail` / `MatchedMod.mutated` from `flags.mutated`. Expanded view and Compare tab tag the mod; the item chip says **"Mutated" in PoE2 and "Foulborn" in PoE1** (`mutatedLabel`). It said "Foulborn" in PoE2.
- **Clipboard (Filters tab):** PoE1 marks the line "(mutated)" (`AffixFlag`). PoE2's value line has no marker; the descriptor says **`{ Vaal Unique Modifier — Mana }`** (verified with an advanced copy of a corrupted Snakepit; test `poe2_vaal_unique_modifier_is_mutated`). `MUTATED_DESCRIPTOR_REGEX` (`item_modifier.rs`) matches "Vaal Unique Modifier" or the word "Mutated" and sets `affix_flag.mutated`. The first fix guessed "Mutated" in the header and didn't match: get the real clipboard text before writing a parser rule.
- Mod rows / badges get `isPoe2` (ModList → ModRow → TierBadge) for the label.
- **What they are (researched Dec 1 2026):** Vaal **cultivation modifiers**, from the PoE2 0.4 league *Fate of the Vaal*. A Vaal Cultivation Orb (from the Temple of Atziri's Alchemy Lab) or the Temple's Altar of Sacrifice replaces 1–2 mods of a corrupted *Vaal unique* with cultivation mods (poe2wiki: "Vaal cultivation modifier"; trade filter "Cultivated Vaal Unique"). Game data (RePoE `poe2/mods.min.json`): **204 `UniqueMutatedVaal*` mods (generation unique) + 28 `HandWrapsUniqueMutatedVaal*` (generation prefix / suffix)**, so the parser also accepts "Vaal Prefix/Suffix Modifier" (the hand-wrap header is unverified). 207 of their 236 lines match an Explicit trade stat; the rest aren't offered by the trade site (or are worded differently), and Agora shows them as not searchable.
- **Detection doesn't depend on a mod list:** any "{ Vaal Unique/Prefix/Suffix Modifier }" header (clipboard) and every `flags.mutated` (trade data) is marked, so future cultivation mods are covered. PoE1's 365 `MutatedUnique*` mods are Foulborn ("(mutated)" on the line).
- **New header words are logged:** a descriptor word not in `KNOWN_DESCRIPTOR_WORDS` (`parser/item_modifier.rs`) goes into `ItemModifier.descriptor_unknown` and is logged as `[Descriptor] unrecognised: '…'` in `api_trade_log.txt` with each search. "Vaal" went unnoticed because unknown words were silently ignored and the mod read as its base kind. When a new league adds a mechanic, check that log.

### Hybrid Mods Miscounted (Fixed — Dec 1 2026)

Affixes are not display lines: one hybrid affix can feed two lines, one line can come from two affixes (Victory Curtain "+85 max ES" = Dazzling P4 + Archon's P2), and a line can come from a prefix and a suffix (PoE1 accuracy).
- **Prefix / suffix counts** used each line's first source and its side → counted over every source, each on its own side (`affix_names` + `affix_tiers`).
- **PoE1 T1/T2/T3+ counts** (`parse_tier_data`) counted display lines with only their first affix (a hybrid twice, a second affix never) → counts every `extended.mods` entry once (each entry is one affix); line labels list all sources ("P1 + P2").
- PoE2 counts (`inline_tier_data`) and the stash scan score already counted every source, deduped by affix name.
- **Known limit:** a source without a name can't be recognised on its second line, so an unnamed hybrid would count twice. No unnamed source has been seen in real data.

**Prevention:** count affixes over sources (name + own tier letter), never over lines.

### Tablet "Uses Remaining" Not Searchable (Fixed — Dec 2 2026)

A PoE2 tablet's implicit is two lines, "Adds Irradiated to a Map" + "7 uses remaining", and showed as not searchable, so a search couldn't ask for the uses left (a 1-use tablet sold as a full one is a common scam). The trade stat is **`Adds Irradiated to a Map \n# use remaining`** (one per tablet type: Abysses, Breach, Delirium, Expedition, Ritual, Vaal Beacons): a **stray space before the line break** and the **singular "use"**. The joined clipboard key was `adds irradiated to a map\n# uses remaining`.
- `filter_service::cache_filter_data` also indexes multi-line entries with each line trimmed (`trim_lines`), for this and any future entry with stray spaces.
- `swap_plural_singular` has `("# uses", "# use")` (last in the list: "# use" also starts "# used").
- `smartDefaults`: a rare tablet's implicit starts enabled (minimum = its own uses; magic / normal tablets already enabled everything).
- **The uses get a slider, 1–10** (same day; Min / Max boxes were tried first, then the user asked whether a slider would be better): every tablet base starts with **10 uses** (RePoE poe2 `Tower*ToMapsImplicit`, `tower_add_*_to_X_maps` = 10..10, all 8 bases). The parser sets the uses line's `all_tier_min` = 1, `all_tier_max` = max(10, its value) (`TABLET_MAX_USES` in `item_data.rs`), and `ModRow` shows a slider for any line with a known overall range (`hasKnownOverallRange`). The default stays at the tablet's own uses (that range isn't tier data, so `applyTierBoundaryAdjustments` ignores it). Buyers only want "at least N uses"; the boxes allowed impossible values (a max of 11).
- **Min / Max boxes** remain for a line with a number but **no known range** (no tier data, no range in the copy; `isOpenRangeValue` in `ModRow.tsx`) gets typed Min / Max boxes when enabled, instead of nothing (it counted as "fixed" and showed no control). This applies to every such line, not just tablets (e.g. implicits copied without ranges). An empty Min means the item's own value (its placeholder); a Max alone keeps that min (`modAdjustmentsForSend`). Lines with a real fixed value (range min = max) still show no control.
- **Combined multi-line stats read the edit from any of their lines** (`build_stat_filters`): before, only the first line's adjustment counted, and the tablet's number is on the second line.
- Test `poe2_tablet_uses_remaining_is_searchable` (the user's clipboard; fails without the plural pair; also checks Min / Max typed on the second line). There's also `pseudo.pseudo_number_of_uses_remaining` ("# uses remaining (Tablets)"), not used.

### Belt Charm Slots "Not searchable" (Fixed — Dec 1 2026)

The PoE2 belt implicit "Has 2 Charm Slots" was greyed out as "mod not in trade API database". The game writes the plural, but the trade stat is always singular: **"Has # Charm Slot"** (`implicit.stat_1416292992`), so the normalised lookup found nothing.
- Explicit aliases in `TEXT_ALIASES` (`trade_api.rs`): "has # charm slots" / "# charm slots" → singular.
- A general fallback in `try_text_alias_fallback`: after the exact and alias lookups fail, it retries with the last word's plural "s" removed or added (`plural_variants`; words ending in "ss" such as "loss" are left alone). Both the search and the searchability check use it, so the UI and the search agree.
- Test `poe2_charm_slots_plural_finds_the_singular_stat` (the user's Ingenuity belt, advanced copy). It also covers "7(10--10)% reduced Charm Charges used": a range crossing zero on a "reduced" line is printed negated, and `order_copied_range` swaps it to -10..10.

**Prevention:** when a mod reads "Not searchable" but the trade site offers it, compare the wording with the filter DB: singular/plural and "+" are the usual differences.

### Runeforged Items Shown as Normal (Fixed — Dec 1 2026)

PoE2 Runeforged bases arrive with a `frameType` Agora didn't know, so rares showed white with "3" instead of "3 of 3" affixes. `TradeResultItem.rarity` now carries GGG's `rarity` text, and `itemFrame(item)` prefers it over `frame_type` (name colour, `maxAffixes`). Gem / currency checks still use `frame_type` (4 = gem).

### Map/Waystone Mod Pool Frozen on Old Data (Fixed — Nov 30 2026)

**Issue:** The PoE2 waystone mod list showed 54 lines from March 2026. After the waystone rework RePoE has 45, and 17 of the March lines no longer exist (e.g. "additional packs of …", "increased Pack size").

**Root Cause:** `area_mod_service` loaded `MapModTexts.json` whenever it existed and never re-downloaded it. Only a `CACHE_VERSION` bump refreshed it.

**Fix:** The cache stores `poe1_fetched`/`poe2_fetched` (last check) and the HTTP validators (`ETag` / `Last-Modified`). The pool is re-checked when the last check is over 3 h old (`MAX_CACHE_AGE_SECS`): at startup in the background (never holding up the splash), and by a **background loop every 3 h while Agora runs**. Checks are conditional, so an unchanged pool costs a `304 Not Modified` (`touch_cache` only updates the check time), not a 9–20 MB download. The old pool is kept on failure. On success the backend emits `area-mods-updated` and the UI reloads the list. Cache v7 also includes `instilled` (Delirium) area mods. Cache writes are atomic.

**Desecrated waystone mods (cache v8):** PoE2 desecrated waystone mods (applied with Preserved Vertebrae: the Abyss mods, Grasping Vines, Mana Siphoning Ground, Marked for Death, …) are domain **`desecrated`**, not `area`, in RePoE, so they were missing. `RePoEMod::is_map_pool_mod` takes `area` prefix/suffix/instilled, plus `desecrated` prefix/suffix that **spawn on maps** (`spawn_weights` tag `map` / `map_key*` with weight > 0). The spawn check matters because desecrated equipment mods share the domain.

**Verified Nov 30 2026 against poe2db (v0.5):**
- 35 regular waystone mods = 45 distinct stat lines (threat lines + shared reward lines like "#% more Waystones found in Area"), which matches RePoE exactly.
- 19 desecrated waystone mods = 17 with visible text (2 "of Union" mods carry only hidden stats) = 20 lines.
- 8 instilled lines.
- Pool: **73** lines.

**Line kinds (cache v10, Dec 1 2026):** not every pool line is a natural threat roll. `CachedAreaLine.kind`:
- `reward`: PoE2 waystone **reward lines** ("#% more Pack size", "#% more Waystones found in Area", "#% more Rarity of Items found in this Area", "Monsters have #% more Effectiveness", "#% more Magic and Rare Monsters", "Rare Monsters have #% more chance of Monster Modifiers"). Every waystone mod carries one of these `*_final_from_map` stats; the game sums them into the waystone's **properties** and never shows them as mod lines. Detected as lines shared by ≥ `REWARD_MIN_GROUPS` (3) mod groups among mods with `_final_from_map` stats (real data: 5–32 groups; threat lines: 1). **Hidden** from the list and the regex, but kept in the pool so seeing one doesn't make it "New".
- `delirium`: instilled mods (Delirium instilling adds "Players in Area are #% Delirious" plus a reward such as "#% increased Tablets found in Area" or Simulacrum Splinters). Badge "Delirium". They are **not** natural rolls and don't come from tablets.
- `desecrated`: badge "Desecrated".
PoE2 Nov 2026: 39 regular + 21 desecrated + 8 delirium listed, 6 reward hidden.

**Negative roll ranges (fixed Dec 1 2026):** advanced copy shows `-7(-8--6)% maximum Player Resistances`. `INLINE_TIER_RANGE_REGEX`/`INLINE_TIER_SINGLE_REGEX` (`item_modifier.rs`) and the area normalisers (`VALUE_RANGE_RE` in `normalize_for_matching` / `clean_line_for_display`) didn't accept negative bounds, so the line became a bogus "New" entry `#(#-#)% maximum Player Resistances`. Seen lines are re-normalised on load, so old bogus entries merge back into the pool. **Every value/range regex must accept a leading `-` on each bound.**

**Also fixed:** `config_service::get_mod_tier` matched saved tiers with `id.contains(stat_id)`, so `explicit.stat_123` picked up the tier saved for `explicit.stat_1234567`. It is now an exact match.

**Tier text matching (fixed Nov 30 2026):** a tier set on a waystone line ("Monsters have +21% Critical Damage Bonus") didn't highlight the pool entry ("Monsters have #% Critical Damage Bonus"): the pool's display text drops the sign, and the tier comparison kept it. Tier functions in `config_service` now use `normalize_tier_text` (sign before a number dropped, whitespace collapsed). **Don't change `normalize_mod_text` for this:** trade_api uses it for stat matching, where the sign matters.

**New-league mods before RePoE has them:** when a map/waystone is checked, the frontend sends its own mod lines (not augmented, implicit, enchant or rune lines) to `record_area_mod_lines`. `area_mod_service::record_seen_lines` keeps the ones the pool doesn't know (same normalisation and fuzzy variants as the pool; capped at 300 per game) in `Data/SeenAreaMods.json`. `get_area_mods` lists them with `seen: true` (key `seen.<FNV-1a>`), so they show in the list with a "New" badge, can be tiered, and are part of the stash regex. `prune_seen` drops them once a refreshed pool contains them. Tiers carry over because tier matching is by normalised text. Pure helpers `new_seen_lines` / `pool_has` are unit-tested.

**Tablet mods and price notes shown as "New" (fixed Dec 2 2026):** the Mods view listed tablet lines ("#% increased Experience gain in Map", "Map contains # additional Azmeri Spirit", "Ritual Favours in Map …", "#% increased Quantity of Waystones found in Map") and two "Note: ~b/o # …" lines as New waystone mods. Causes:
- **A PoE2 item was a waystone if "waystone" appeared anywhere in its text** (`item_flag.rs`), mods included, so a Precursor Tablet with "… Quantity of Waystones found in Map" was a waystone and its mods were recorded. Now by item class (Tablet wins); the text fallback only looks at the header block, and only when there's no class line.
- **The seller's price note ("Note: ~b/o 46 vaal") was parsed as a mod** (also shown as an Explicit mod in the Filters tab). `note:` is now a property-line prefix (`item_modifier.rs`).
- Defence in depth (`area_mod_service.rs`): the pool cache (v11) also keeps RePoE `domain: "tablet"` lines as `kind: "tablet"` (hidden like reward lines, but known, so never New), and `never_a_pool_line` rejects price notes and PoE2 tablet wording ("in Map", "Map has / contains", "to a Map": 0 of the PoE2 waystone pool lines use it, 99 of 149 tablet lines do; waystones say "in Area"). Bad lines already stored in `SeenAreaMods.json` are dropped when it loads. Tests: `poe2_tablet_with_a_waystone_mod_is_not_a_waystone`, `poe2_price_note_is_not_a_mod`, `tablet_lines_and_price_notes_are_never_new_waystone_mods`.
- **Prevention:** never set an item-type flag from the whole clipboard text; mods can contain any word. Use the item class.

**Desecrated tag colour (Dec 2 2026):** `tier-badge--desecrated` (Mods view, Filters tab) was magenta `#d02090` on dark magenta, 2.3:1 and hard on the eyes. It now uses the trade site's green, like the result cards' DESECRATED tag (`--poe-tier-desecrated` #b6d14a, 7.4:1).

**Note:** highlight tiers are saved by stat id (or text-hash id) **and** text. A tier set on a mod that no longer exists stays in the config, but its line no longer appears in the list.

---

### Identically Worded "more Spell Damage" Stats Searched the Wrong Weapon Type (Fixed — Dec 13 2026)

**What happened (user report, PoE2 1.0):** price checks of staves with "% more Spell Damage" came back with 0 results, though the game had listings. This held even with that stat as the only filter, at ≥ 43% (staff rolls reach 99%). A hand-built search with the stat found nothing either.

**Cause:** 1.0 gave each weapon type its own "more" stat (`staff_` / `wand_` / `foci_mod_all_spell_damage_+%_final`). GGG's trade list words all three identically, "#% more Spell Damage", with no "(Staves)" qualifier for `select_best_candidate` to use, so the text match took whichever GGG listed first. On Dec 12 that was 586295982, the **wand** stat: every staff search on it found 0, while a wand search found 73. On Dec 13 GGG reordered the list, so 2886964002 (staves) came first and wands and foci would have broken instead. The stat picker showed three identical lines. The numbers couldn't be looked up anywhere:
- RePoE's 1.0 export (Dec 12, 20:07 UTC) came out with empty wordings and **0** trade links. `repoe_stats_service::refresh` refused it ("only N linked stats") and kept the pre-1.0 map, which doesn't have these stats.
- No public page lists them.
- GGG's numbers aren't a Murmur2 / Murmur3 hash of the stat id or wording (tried with the usual seeds).

**How the mapping was found (Agora's own `api_trade_log.txt`):**
- Two staff listings carry `stat.explicit.stat_2886964002` / `stat.crafted.stat_2886964002`: a hybrid 19–21% roll ("Wizard's") and a crafted 51–57% one ("Professor's").
- A wand search on 586295982 found 73 listings; staff searches on it found none.
- 3217704906 is therefore the foci one.

**Fix (`trade_api.rs`):**
- `MORE_SPELL_DAMAGE_BY_CLASS` maps Item Class to the stat: Staves → 2886964002, Wands → 586295982, Foci → 3217704906. Quarterstaves are a different class and keep whatever matched.
- `switch_poe2_entry_id` switches a match on any of the three to the item's own stat, in every category (explicit / fractured / crafted / desecrated). It goes through `switch_entry_id_checked`, so a number GGG drops is never sent.
- `poe2_stat_display_text` adds the weapon type in the stat picker (`search_filter_entries`, where "staves" can also be typed) and on saved / live search cards (`get_stat_texts`): "#% more Spell Damage (Staves)".
- Test: `more_spell_damage_searches_the_weapon_types_own_stat`.

**Confirmed in the app (1.0.12, Dec 14 2026, user): a wand search finds listings.** Staves and foci not reported yet. "#% more Spell Fire Damage" also has two identically worded stats (2819922232, 1727490735), and no game stat explained them yet; left as is.

**Prevention:**
- After a content update, check `FiltersTwo.json` for texts that appear more than once in one category. There were 32 in Explicit on Dec 13; most are keystones or unique-specific and were already handled by `switch_poe2_entry_id`.
- A new identically worded group needs a rule like this one. Find which item carries which number from the `hash` fields of fetched listings in `api_trade_log.txt` (`"hash":"stat.explicit.stat_…"` next to the item's `baseType`). Never guess from the list order, which GGG changes.
- Don't trust RePoE right after a patch: its export can be broken for a day or more.
