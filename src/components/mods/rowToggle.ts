/**
 * Click-anywhere-to-toggle for modifier rows (ModRow, PseudoModList): a click on
 * the row toggles it, except on its controls.
 */

/** Controls inside a row: a press on one of these never toggles the row */
export const ROW_CONTROLS = 'input, button, select, label, a, .tier-badge--clickable, .mod-row__slider-zone';

/**
 * Row handlers. A press that starts on a control must not toggle the row even if
 * the mouse is released elsewhere (the click then fires on the row itself, e.g.
 * a slider drag ending on the text). Selecting text to copy it isn't a toggle.
 */
export function rowToggleHandlers(toggle: () => void, canToggle: () => boolean = () => true) {
  let pressStartedOnControl = false;
  return {
    onMouseDown: (e: MouseEvent) => {
      pressStartedOnControl = !!(e.target as HTMLElement | null)?.closest(ROW_CONTROLS);
    },
    onClick: (e: MouseEvent) => {
      if (!canToggle() || pressStartedOnControl) return;
      if ((e.target as HTMLElement | null)?.closest(ROW_CONTROLS)) return;
      if (window.getSelection()?.toString()) return;
      toggle();
    },
  };
}
