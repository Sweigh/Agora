/**
 * RarityChip - Displays item rarity as a styled badge
 */

interface RarityChipProps {
  rarity: string;
}

export function RarityChip(props: RarityChipProps) {
  const rarityLower = () => props.rarity.toLowerCase();

  return (
    <span
      class="rarity-chip"
      classList={{
        'rarity-chip--unique': rarityLower() === 'unique',
        'rarity-chip--rare': rarityLower() === 'rare',
        'rarity-chip--magic': rarityLower() === 'magic',
        'rarity-chip--normal': rarityLower() === 'normal',
        'rarity-chip--currency': rarityLower() === 'currency',
        'rarity-chip--gem': rarityLower() === 'gem',
        'rarity-chip--divination': rarityLower() === 'divination card',
      }}
    >
      {props.rarity}
    </span>
  );
}
