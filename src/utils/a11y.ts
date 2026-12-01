/**
 * Keyboard access for elements that act as buttons but can't be <button>
 * (table headers, rows, composite toggles). Spread onto the element next to
 * its onClick:
 *
 *   <div onClick={toggle} {...pressable(toggle)}>…</div>
 *
 * Gives it role="button", a tab stop, and Enter/Space activation. Key presses
 * that come from a nested control (an input or button inside the row) are
 * ignored, so typing in a child never triggers the parent.
 */
export function pressable(onActivate: () => void, role: "button" | "switch" = "button") {
  return {
    role,
    tabIndex: 0,
    onKeyDown: (e: KeyboardEvent) => {
      if (e.target !== e.currentTarget) return;
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault(); // Space would otherwise scroll the view
        onActivate();
      }
    },
  };
}
