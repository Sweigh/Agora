/**
 * SortBar - Sort controls for trade results.
 * Toggleable price and listed-time sort buttons with three-state cycling.
 */

import type { ResultsSortMode } from "../../types";

interface SortBarProps {
  sortMode: ResultsSortMode;
  onSortChange: (mode: ResultsSortMode) => void;
}

export function SortBar(props: SortBarProps) {
  const togglePrice = () => {
    if (props.sortMode === 'price_asc') props.onSortChange('price_desc');
    else if (props.sortMode === 'price_desc') props.onSortChange('default');
    else props.onSortChange('price_asc');
  };

  const toggleListed = () => {
    if (props.sortMode === 'listed_newest') props.onSortChange('listed_oldest');
    else if (props.sortMode === 'listed_oldest') props.onSortChange('default');
    else props.onSortChange('listed_newest');
  };

  const priceArrow = () => {
    if (props.sortMode === 'price_asc') return ' \u25B2';
    if (props.sortMode === 'price_desc') return ' \u25BC';
    return '';
  };

  const listedArrow = () => {
    if (props.sortMode === 'listed_newest') return ' \u25BC';
    if (props.sortMode === 'listed_oldest') return ' \u25B2';
    return '';
  };

  return (
    <div class="sort-bar">
      <span class="sort-bar__label">Sort:</span>
      <button
        class="sort-bar__btn"
        classList={{ 'sort-bar__btn--active': props.sortMode.startsWith('price') }}
        onClick={togglePrice}
      >
        Price{priceArrow()}
      </button>
      <button
        class="sort-bar__btn"
        classList={{ 'sort-bar__btn--active': props.sortMode.startsWith('listed') }}
        onClick={toggleListed}
      >
        Listed{listedArrow()}
      </button>
    </div>
  );
}
