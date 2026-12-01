/**
 * StatChip - Interactive stat display with toggle and edit capabilities
 * Click to toggle selection, double-click to edit value
 */

import { createSignal, Show } from "solid-js";
import { pressable } from "../../utils/a11y";

interface StatChipProps {
  label: string;
  value: string | number | null;
  suffix?: string;
  selected?: boolean;
  onSelectedChange?: (selected: boolean) => void;
  onValueChange?: (value: string) => void;
  editable?: boolean;
  colorClass?: string;
}

export function StatChip(props: StatChipProps) {
  const [isEditing, setIsEditing] = createSignal(false);
  const [editValue, setEditValue] = createSignal("");

  const handleClick = () => {
    if (props.onSelectedChange) {
      props.onSelectedChange(!props.selected);
    }
  };

  const handleDoubleClick = () => {
    if (props.editable && props.onValueChange) {
      setEditValue(String(props.value ?? ""));
      setIsEditing(true);
    }
  };

  const handleBlur = () => {
    if (isEditing() && props.onValueChange) {
      props.onValueChange(editValue());
    }
    setIsEditing(false);
  };

  const handleKeyDown = (e: KeyboardEvent) => {
    if (e.key === "Enter") {
      handleBlur();
    } else if (e.key === "Escape") {
      setIsEditing(false);
    }
  };

  // Handle scroll wheel for value adjustment
  const handleWheel = (e: WheelEvent) => {
    if (!props.editable || !props.onValueChange) return;
    e.preventDefault();

    const currentValue = Number(props.value) || 0;
    const delta = e.deltaY < 0 ? 1 : -1;
    props.onValueChange(String(currentValue + delta));
  };

  return (
    <Show when={props.value !== null && props.value !== undefined}>
      <div
        class="stat-chip"
        classList={{
          'stat-chip--selected': props.selected,
          'stat-chip--editable': props.editable,
        }}
        onClick={handleClick}
        {...pressable(handleClick)}
        aria-pressed={!!props.selected}
        onDblClick={handleDoubleClick}
        onWheel={handleWheel}
        title={props.editable ? "Click to toggle, double-click to edit, scroll to adjust" : "Click to toggle"}
      >
        <span class="stat-chip__label">{props.label}</span>
        <Show
          when={!isEditing()}
          fallback={
            <input
              type="text"
              class="stat-chip__input"
              value={editValue()}
              onInput={(e) => setEditValue(e.currentTarget.value)}
              onBlur={handleBlur}
              onKeyDown={handleKeyDown}
              autofocus
            />
          }
        >
          <span class={`stat-chip__value ${props.colorClass || ''}`}>
            {props.value}{props.suffix || ''}
          </span>
        </Show>
        <Show when={props.selected !== undefined}>
          <span class="stat-chip__checkbox" classList={{ 'stat-chip__checkbox--checked': props.selected }}>
            {props.selected ? '✓' : ''}
          </span>
        </Show>
      </div>
    </Show>
  );
}
