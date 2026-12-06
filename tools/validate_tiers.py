"""
Validates StatTiers.json tier data against known correct tier assignments.
Simulates the Rust find_best_tier_in_families() with item-class filtering.
"""
import json
import os
import sys
import re

def load_stat_tiers(path):
    with open(path, encoding='utf-8-sig') as f:
        return json.load(f)

def find_best_tier(families, value, item_level, item_tag):
    """Simulate find_best_tier_in_families with item-class filtering."""
    best = None
    best_has_class_data = False

    for family in families:
        stat_pos = family.get('stat_position', 0)
        tiers = family.get('tiers', [])

        has_class_data = any(t.get('available_on') for t in tiers)

        # Filter tiers by item class
        if item_tag and has_class_data:
            filtered = [t for t in tiers if not t.get('available_on') or item_tag in t['available_on']]
        else:
            filtered = tiers

        if not filtered:
            continue

        # Range check
        family_min = min(t['min'] for t in filtered)
        family_max = max(t['max'] for t in filtered)
        check_value = abs(value)

        if check_value < family_min or check_value > family_max:
            continue

        total_tiers = len(filtered)

        for idx, entry in enumerate(filtered):
            if item_level < entry['level']:
                continue
            if check_value < entry['min'] or check_value > entry['max']:
                continue

            renumbered_tier = idx + 1

            is_better = best is None
            if not is_better:
                if item_tag and has_class_data and not best_has_class_data:
                    is_better = True
                elif item_tag and not has_class_data and best_has_class_data:
                    is_better = False
                elif total_tiers > best['total_tiers']:
                    is_better = True
                elif total_tiers == best['total_tiers'] and entry['level'] > best['level']:
                    is_better = True

            if is_better:
                best = {
                    'tier': renumbered_tier,
                    'mod_group': family['mod_group'],
                    'level': entry['level'],
                    'min': entry['min'],
                    'max': entry['max'],
                    'total_tiers': total_tiers,
                }
                best_has_class_data = has_class_data

    return best

def find_families_for_mod(stat_tiers, mod_text, value):
    """Find matching stat tier families for a mod text using simple keyword matching."""
    # Strip numbers and normalize
    clean = re.sub(r'[-+]?\d+\.?\d*', '#', mod_text).lower()

    best_key = None
    best_score = 0

    for key in stat_tiers:
        key_lower = key.lower()
        # Simple token overlap
        key_words = set(re.findall(r'[a-z]+', key_lower))
        mod_words = set(re.findall(r'[a-z]+', clean))
        mod_words -= {'to', 'of', 'the', 'a', 'and', 'per', 'with', 'while', 'for', 'by', 'as', 'or', 'on', 'in', 'is', 'from', 'you', 'your', 'have', 'has', 'are', 'if', 'each', 'every', 'nearby'}
        key_words -= {'base', 'additional', 'local', 'global', 'skill', 'display', 'virtual', 'old', 'new', 'keystone', 'unique'}

        if not key_words or not mod_words:
            continue

        shared = len(key_words & mod_words)
        total = max(len(key_words), len(mod_words))
        score = shared / total

        if score > best_score:
            best_score = score
            best_key = key

    if best_key and best_score >= 0.3:
        return stat_tiers[best_key], best_key
    return None, None


# Test cases from Corpse Turn (Bone Ring, ilvl 70)
test_cases = [
    # (mod_text, value, item_class, expected_tier, description)
    ("+22 to maximum Energy Shield", 22, "ring", 6, "Pulsing"),
    ("+41 to maximum Mana", 41, "ring", 8, "Aqua"),
    # Minion mods - these use different stat patterns
    ("Minions have 13% increased maximum Life", 13, "ring", 4, "of the Administrator"),
    ("Minions have +29% to all Elemental Resistances", 29, "ring", 1, "of Metamorphosis"),
    ("Adds 4 to 6 Physical Damage to Attacks", 4, "ring", 4, "Polished"),
]

def base_type_to_item_tag(base_type):
    """Simulate the Rust base_type_to_item_tag() function for validation."""
    bt = base_type.lower()
    # Body armour MUST be checked before "ring" to avoid Ringmail misclassification
    body_keywords = [
        "ringmail", "brigandine", "doublet", "tunic", "lamellar", "wyrmscale",
        "dragonscale", "silken", "hauberk", "chestplate", "full plate", "body",
        "vest", "robe", "coat", "regalia", "garb", "chainmail",
        "necromancer silks", "sadist garb", "occultist", "widowsilk",
        "vaal regalia", "astral plate", "gladiator plate", "glorious plate", "golden mantle",
    ]
    for kw in body_keywords:
        if kw in bt:
            return "body_armour"
    if "ring" in bt: return "ring"
    if "amulet" in bt or "talisman" in bt: return "amulet"
    if "plate" in bt or "armour" in bt: return "body_armour"
    return None

# Regression tests for base_type_to_item_tag
base_type_tests = [
    ("Bone Ring", "ring"),
    ("Moonstone Ring", "ring"),
    ("Copper Ringmail", "body_armour"),  # CRITICAL: must NOT return "ring"
    ("Loricated Ringmail", "body_armour"),
    ("Vaal Regalia", "body_armour"),
    ("Astral Plate", "body_armour"),
    ("Gold Amulet", "amulet"),
]

def main():
    data = load_stat_tiers(os.path.join(os.environ['APPDATA'], 'Agora', 'Data', 'StatTiers.json'))
    stat_tiers = data.get('stat_tiers', {})

    print(f"Loaded {len(stat_tiers)} stat tier keys")
    print()

    # Base type classification regression tests
    print("=== Base Type Classification Tests ===")
    bt_passed = 0
    bt_failed = 0
    for base_type, expected_tag in base_type_tests:
        actual = base_type_to_item_tag(base_type)
        if actual == expected_tag:
            print(f"  PASS: '{base_type}' -> {actual}")
            bt_passed += 1
        else:
            print(f"  FAIL: '{base_type}' -> {actual} (expected {expected_tag})")
            bt_failed += 1
    print(f"  Results: {bt_passed} PASS, {bt_failed} FAIL")
    print()

    # Coverage stats
    total_tiers = 0
    with_available = 0
    for families in stat_tiers.values():
        for fam in families:
            for t in fam['tiers']:
                total_tiers += 1
                if t.get('available_on'):
                    with_available += 1
    print(f"Coverage: {with_available}/{total_tiers} tiers ({with_available/total_tiers*100:.1f}%) have available_on data")
    print()

    # Run test cases
    passed = 0
    failed = 0

    for mod_text, value, item_class, expected_tier, description in test_cases:
        families, stat_key = find_families_for_mod(stat_tiers, mod_text, value)
        if families is None:
            print(f"SKIP: '{mod_text}' - no matching stat key found")
            continue

        result = find_best_tier(families, value, item_level=70, item_tag=item_class)

        if result is None:
            print(f"FAIL: '{mod_text}' -> no tier match found (expected T{expected_tier} {description})")
            print(f"       stat_key={stat_key}")
            failed += 1
            continue

        actual_tier = result['tier']
        if actual_tier == expected_tier:
            print(f"PASS: '{mod_text}' -> T{actual_tier} (expected T{expected_tier} {description})")
            print(f"       {result['mod_group']}, {result['total_tiers']} tiers on {item_class}")
            passed += 1
        else:
            print(f"FAIL: '{mod_text}' -> T{actual_tier} (expected T{expected_tier} {description})")
            print(f"       {result['mod_group']}, {result['total_tiers']} tiers on {item_class}")
            failed += 1

    print()
    print(f"Results: {passed} PASS, {failed} FAIL out of {len(test_cases)} test cases")

    # Also show ring-specific tier counts for key mods
    print()
    print("=== Ring-specific tier breakdown ===")

    for key_fragment, display_name in [
        ('base_maximum_energy_shield', 'Energy Shield'),
        ('base_maximum_life', 'Life'),
        ('base_maximum_mana', 'Mana'),
        ('attack_minimum_added_physical_damage', 'Added Phys Damage'),
    ]:
        for key, families in stat_tiers.items():
            if key_fragment in key.lower():
                for fam in families:
                    all_count = len(fam['tiers'])
                    ring_count = sum(1 for t in fam['tiers'] if 'ring' in (t.get('available_on') or []))
                    body_count = sum(1 for t in fam['tiers'] if 'body_armour' in (t.get('available_on') or []))
                    if ring_count > 0 or all_count < 15:
                        print(f"  {display_name} ({fam['mod_group']}): {all_count} total, {ring_count} on ring, {body_count} on body_armour")
                break

    return 0 if failed == 0 else 1

if __name__ == '__main__':
    sys.exit(main())
