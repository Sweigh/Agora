/**
 * SaveSearchButton - "Save" in the Trade tab bar. Opens a small form: name
 * (pre-filled), optional group (e.g. a build; existing groups suggested) and,
 * when a saved search is loaded in the editor, whether to update it or save a
 * copy. Enter saves, Esc cancels.
 */

import { For, Show, createSignal } from "solid-js";

interface Props {
  /** Name suggested for a new search (item name / base type) */
  defaultName: string;
  /** Group suggested for a new search (the last one used) */
  defaultGroup: string;
  /** Existing groups, offered as suggestions */
  groups: string[];
  /** The saved search loaded via Edit, if any */
  editing: { id: string; name: string; group: string } | null;
  /** Returns an error message, or null on success */
  onSave: (name: string, group: string, asNew: boolean) => Promise<string | null>;
}

export function SaveSearchButton(props: Props) {
  const [open, setOpen] = createSignal(false);
  const [name, setName] = createSignal("");
  const [group, setGroup] = createSignal("");
  const [asNew, setAsNew] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const [saving, setSaving] = createSignal(false);

  const openForm = () => {
    setName(props.editing?.name ?? props.defaultName);
    setGroup(props.editing?.group ?? props.defaultGroup);
    setAsNew(false);
    setError(null);
    setOpen(true);
  };

  const save = async () => {
    if (saving()) return;
    const n = name().trim();
    if (!n) { setError("Give the search a name"); return; }
    setSaving(true);
    try {
      const err = await props.onSave(n, group().trim(), asNew() || !props.editing);
      if (err) setError(err);
      else setOpen(false);
    } finally {
      setSaving(false);
    }
  };

  return (
    <div class="save-search" data-guide="trade.save">
      <button
        class="trade-tabs__clear-btn save-search__btn"
        aria-expanded={open()}
        data-tip={props.editing ? `Save changes to "${props.editing.name}"` : "Save this search"}
        onClick={() => (open() ? setOpen(false) : openForm())}
      >
        {/* Same icon as the Saved nav item, as "⚡ Live" matches the Live tab */}
        🔖 Save
      </button>
      <Show when={open()}>
        <form
          class="save-search__form"
          data-guide="trade.save-form"
          onSubmit={(e) => { e.preventDefault(); save(); }}
          onKeyDown={(e) => { if (e.key === "Escape") setOpen(false); }}
        >
          <label class="save-search__label" for="save-search-name">Search name</label>
          <input
            id="save-search-name"
            type="text"
            class="tf-input tf-input--text"
            maxLength={100}
            value={name()}
            ref={(el) => setTimeout(() => { el.focus(); el.select(); })}
            onInput={(e) => { setName(e.currentTarget.value); setError(null); }}
          />
          <label class="save-search__label" for="save-search-group">Group <span class="save-search__optional">(optional, e.g. a build)</span></label>
          <input
            id="save-search-group"
            type="text"
            class="tf-input tf-input--text"
            maxLength={60}
            list="save-search-groups"
            placeholder="No group"
            value={group()}
            onInput={(e) => setGroup(e.currentTarget.value)}
          />
          <datalist id="save-search-groups">
            <For each={props.groups}>{(g) => <option value={g} />}</For>
          </datalist>
          <Show when={props.editing}>
            <label class="save-search__asnew">
              <input type="checkbox" checked={asNew()} onChange={(e) => setAsNew(e.currentTarget.checked)} />
              <span>Save as a new search (keep "{props.editing!.name}")</span>
            </label>
          </Show>
          <Show when={error()}>
            <p class="save-search__error" role="alert">{error()}</p>
          </Show>
          <div class="save-search__actions">
            <button type="button" class="searches-view__btn" onClick={() => setOpen(false)}>Cancel</button>
            <button type="submit" class="searches-view__btn searches-view__btn--primary" disabled={saving()}>
              {saving() ? "Saving…" : props.editing && !asNew() ? "Update" : "Save"}
            </button>
          </div>
        </form>
      </Show>
    </div>
  );
}
