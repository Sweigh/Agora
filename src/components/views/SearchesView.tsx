/**
 * SearchesView - saved trade searches, organised in groups (e.g. per build):
 * import a trade-site link, run, edit, rename, move between groups, duplicate,
 * delete; rename, ungroup or reorder a whole group (drag its name, or ↑ ↓).
 * Searches are stored as GGG queries
 * (utils/savedSearches.ts, backend saved_search_service.rs).
 */

import { For, Show, createMemo, createSignal } from "solid-js";
import type { SavedSearch } from "../../utils/savedSearches";
import { relativeTime } from "../../utils/savedSearches";
import { queryBaseTitle } from "../../utils/querySummary";

interface Props {
  searches: SavedSearch[];
  isPoe2: boolean;
  /** Id of the search currently loaded in the Trade editor (highlighted) */
  editingId: string | null;
  onRun: (s: SavedSearch) => void;
  /** Start a live search for it */
  onLive?: (s: SavedSearch) => void;
  onEdit: (s: SavedSearch) => void;
  onRename: (s: SavedSearch, name: string) => void;
  onMove: (s: SavedSearch, group: string) => void;
  onDuplicate: (s: SavedSearch) => void;
  onDelete: (s: SavedSearch) => void;
  /** Rename a group; to = "" ungroups its searches */
  onRenameGroup: (from: string, to: string) => void;
  /** The user's order of the groups; groups not in it follow, A–Z */
  groupOrder: string[];
  /** Store a new order (every group, any game) */
  onReorderGroups: (order: string[]) => void;
  /** Returns an error message, or null on success */
  onImport: (url: string) => Promise<string | null>;
}

const COLLAPSED_KEY = "agora.savedSearchGroups.collapsed";
const loadCollapsed = (): Set<string> => {
  try { return new Set(JSON.parse(localStorage.getItem(COLLAPSED_KEY) ?? "[]")); } catch { return new Set(); }
};

/** Select values that are not group names (normalized group names never start with "::" in practice) */
const MOVE_PLACEHOLDER = "::move";
const MOVE_NEW = "::new";
const MOVE_NONE = "::none";
/** Drop zone that creates a new group */
const DROP_NEW = "::new-group";

const byName = (a: string, b: string) => a.localeCompare(b, undefined, { sensitivity: "base" });

export function SearchesView(props: Props) {
  const [importUrl, setImportUrl] = createSignal("");
  const [importError, setImportError] = createSignal<string | null>(null);
  const [importing, setImporting] = createSignal(false);
  const [renamingId, setRenamingId] = createSignal<string | null>(null);
  const [confirmDeleteId, setConfirmDeleteId] = createSignal<string | null>(null);
  const [newGroupForId, setNewGroupForId] = createSignal<string | null>(null);
  const [renamingGroup, setRenamingGroup] = createSignal<string | null>(null);
  const [gameFilter, setGameFilter] = createSignal<"current" | "all">("current");
  const [collapsed, setCollapsed] = createSignal<Set<string>>(loadCollapsed());

  // ---- Drag & drop between groups (the Move to… menu is the keyboard alternative) ----
  const [dragging, setDragging] = createSignal<SavedSearch | null>(null);
  /** Group under the pointer while dragging (DROP_NEW = the "New group" zone) */
  const [dropTarget, setDropTarget] = createSignal<string | null>(null);
  const endDrag = () => { setDragging(null); setDropTarget(null); };

  // ---- Reordering groups: drag a group's header (↑ ↓ are the keyboard alternative) ----
  const [draggingGroup, setDraggingGroup] = createSignal<string | null>(null);
  /** Where the dragged group would land: before or after this group */
  const [groupDrop, setGroupDrop] = createSignal<{ group: string; after: boolean } | null>(null);
  const endGroupDrag = () => { setDraggingGroup(null); setGroupDrop(null); };
  /** What the pointer went down on, so a drag can't start from a header's buttons */
  let headerPress: Element | null = null;

  /** Drop-target props for a group section / zone ("" = Ungrouped) */
  const dropZone = (group: string) => ({
    onDragOver: (e: DragEvent) => {
      const moving = draggingGroup();
      if (moving !== null) {
        // A group lands between named groups; Ungrouped stays last
        if (group === "" || group === DROP_NEW || group === moving) {
          if (groupDrop()?.group === group) setGroupDrop(null);
          return;
        }
        e.preventDefault();
        if (e.dataTransfer) e.dataTransfer.dropEffect = "move";
        const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
        const after = e.clientY > r.top + r.height / 2;
        const cur = groupDrop();
        if (!cur || cur.group !== group || cur.after !== after) setGroupDrop({ group, after });
        return;
      }
      const s = dragging();
      if (!s || (group !== DROP_NEW && s.group === group)) return; // already there
      e.preventDefault(); // allow the drop
      if (e.dataTransfer) e.dataTransfer.dropEffect = "move";
      setDropTarget(group);
    },
    onDragLeave: (e: DragEvent) => {
      // Only when the pointer leaves the zone itself, not one of its children
      const to = e.relatedTarget as Node | null;
      if (!to || !(e.currentTarget as HTMLElement).contains(to)) {
        if (dropTarget() === group) setDropTarget(null);
        if (groupDrop()?.group === group) setGroupDrop(null);
      }
    },
    onDrop: (e: DragEvent) => {
      e.preventDefault();
      const moving = draggingGroup();
      if (moving !== null) {
        const at = groupDrop();
        endGroupDrag();
        if (at) moveGroup(moving, at.group, at.after);
        return;
      }
      const s = dragging();
      endDrag();
      if (!s) return;
      if (group === DROP_NEW) setNewGroupForId(s.id); // ask for the name inline
      else if (s.group !== group) props.onMove(s, group);
    },
  });

  const toggleGroup = (g: string) => {
    const next = new Set(collapsed());
    if (next.has(g)) next.delete(g); else next.add(g);
    setCollapsed(next);
    try { localStorage.setItem(COLLAPSED_KEY, JSON.stringify([...next])); } catch { /* not persisted */ }
  };

  const visible = createMemo(() =>
    props.searches.filter((s) => gameFilter() === "all" || s.is_poe2 === props.isPoe2),
  );

  /** Group order: the user's order, then groups not in it A–Z, Ungrouped last */
  const rank = createMemo(() => new Map(props.groupOrder.map((g, i) => [g.toLowerCase(), i] as const)));
  const compareGroups = (a: string, b: string): number => {
    if (a === b) return 0;
    if (a === "") return 1;
    if (b === "") return -1;
    const ra = rank().get(a.toLowerCase());
    const rb = rank().get(b.toLowerCase());
    if (ra !== undefined && rb !== undefined) return ra - rb;
    if (ra !== undefined) return -1;
    if (rb !== undefined) return 1;
    return byName(a, b);
  };

  /** All group names (any game) in order, for "Move to", suggestions and reordering */
  const allGroups = createMemo(() =>
    [...new Set(props.searches.map((s) => s.group).filter((g) => g))].sort(compareGroups),
  );

  /** Put group `g` just before (or after) `target`. The whole order is stored,
   *  the other game's groups included, so they keep their places. */
  const moveGroup = (g: string, target: string, after: boolean) => {
    if (g === target) return;
    const order = allGroups().filter((x) => x !== g);
    const i = order.indexOf(target);
    if (i < 0) return;
    order.splice(after ? i + 1 : i, 0, g);
    slideGroups(() => props.onReorderGroups(order));
  };

  let viewEl: HTMLDivElement | undefined;
  /** Run a reorder, then slide each group from its old place to its new one
   *  (FLIP: measure, move, animate the difference away). The sections are
   *  re-created, so keyboard focus goes back to the ↑ / ↓ that was pressed
   *  (or the group's other arrow, once that one is disabled at the end). */
  const slideGroups = (reorder: () => void) => {
    const sections = () => [...(viewEl?.querySelectorAll<HTMLElement>(".ss-group[data-group]") ?? [])];
    const before = new Map(sections().map((el) => [el.dataset.group!, el.getBoundingClientRect().top]));
    const active = document.activeElement as HTMLElement | null;
    const focusLabel = active?.classList.contains("ss-group__move") ? active.getAttribute("aria-label") : null;
    const focusGroup = active?.closest<HTMLElement>(".ss-group")?.dataset.group;
    reorder();
    requestAnimationFrame(() => {
      if (focusLabel) {
        const same = viewEl?.querySelector<HTMLButtonElement>(`button[aria-label="${CSS.escape(focusLabel)}"]`);
        const other = [...(viewEl?.querySelectorAll<HTMLElement>(".ss-group[data-group]") ?? [])]
          .find((el) => el.dataset.group === focusGroup)
          ?.querySelector<HTMLButtonElement>(".ss-group__move:not(:disabled)");
        (same && !same.disabled ? same : other)?.focus();
      }
      if (window.matchMedia?.("(prefers-reduced-motion: reduce)").matches) return;
      const scale = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--motion-scale")) || 1;
      for (const el of sections()) {
        const old = before.get(el.dataset.group!);
        if (old === undefined) continue;
        const dy = old - el.getBoundingClientRect().top;
        if (Math.abs(dy) < 1) continue;
        el.animate(
          [{ transform: `translateY(${dy}px)` }, { transform: "translateY(0)" }],
          { duration: 260 * scale, easing: "cubic-bezier(0.2, 0, 0, 1)" },
        );
      }
    });
  };

  /** Visible searches by group: named groups in order, then Ungrouped; newest first inside */
  const grouped = createMemo(() => {
    const m = new Map<string, SavedSearch[]>();
    for (const s of visible()) {
      const list = m.get(s.group) ?? [];
      list.push(s);
      m.set(s.group, list);
    }
    for (const list of m.values()) list.sort((a, b) => b.updated_at - a.updated_at);
    return [...m.entries()].sort(([a], [b]) => compareGroups(a, b));
  });
  const hasNamedGroups = () => grouped().some(([g]) => g !== "");
  /** The named groups shown, in order (↑ ↓ move past these, not hidden ones) */
  const shownGroups = createMemo(() => grouped().map(([g]) => g).filter((g) => g !== ""));
  const moveBy = (g: string, step: -1 | 1) => {
    const shown = shownGroups();
    const target = shown[shown.indexOf(g) + step];
    if (target !== undefined) moveGroup(g, target, step === 1);
  };

  const doImport = async () => {
    const url = importUrl().trim();
    if (!url || importing()) return;
    setImporting(true);
    setImportError(null);
    try {
      const err = await props.onImport(url);
      if (err) setImportError(err);
      else setImportUrl("");
    } finally {
      setImporting(false);
    }
  };

  const SearchItem = (ip: { s: SavedSearch }) => {
    const s = ip.s;
    return (
      <li
        class="saved-search"
        data-guide="saved.row"
        classList={{ "saved-search--editing": props.editingId === s.id, "saved-search--dragging": dragging()?.id === s.id }}
        draggable={renamingId() !== s.id && newGroupForId() !== s.id}
        data-tip="Drag onto a group to move it"
        onDragStart={(e) => {
          // Don't start a drag from the buttons / inputs inside the row
          if ((e.target as HTMLElement).closest("button, input, select")) { e.preventDefault(); return; }
          e.dataTransfer?.setData("text/plain", s.id);
          if (e.dataTransfer) e.dataTransfer.effectAllowed = "move";
          setDragging(s);
        }}
        onDragEnd={endDrag}
      >
        <div class="saved-search__main">
          <Show
            when={renamingId() === s.id}
            fallback={
              <button class="saved-search__name" title="Run this search" onClick={() => props.onRun(s)}>
                {s.name}
              </button>
            }
          >
            <input
              type="text"
              class="tf-input tf-input--text saved-search__rename"
              aria-label="New name"
              value={s.name}
              ref={(el) => setTimeout(() => { el.focus(); el.select(); })}
              onKeyDown={(e) => {
                if (e.key === "Enter") { props.onRename(s, e.currentTarget.value); setRenamingId(null); }
                else if (e.key === "Escape") setRenamingId(null);
              }}
              onBlur={(e) => { props.onRename(s, e.currentTarget.value); setRenamingId(null); }}
            />
          </Show>
          <div class="saved-search__meta">
            <span class="saved-search__badge">{s.is_poe2 ? "PoE2" : "PoE1"}</span>
            <span class="saved-search__base">{queryBaseTitle(s.query, s.is_poe2) ?? "Any item"}</span>
            <span>· {relativeTime(s.updated_at)}</span>
            <Show when={props.editingId === s.id}><span class="saved-search__editing">· in the editor</span></Show>
          </div>
        </div>
        <div class="saved-search__actions">
          <Show
            when={confirmDeleteId() === s.id}
            fallback={
              <>
                <button class="searches-view__btn searches-view__btn--primary" data-guide="saved.run" onClick={() => props.onRun(s)}>Run</button>
                <Show when={props.onLive}>
                  <button class="searches-view__btn" onClick={() => props.onLive!(s)} data-tip="Watch for new listings (Live tab)">⚡ Live</button>
                </Show>
                <button class="searches-view__btn" onClick={() => props.onEdit(s)} data-tip="Load into the Trade filters to change it">Edit</button>
                <button class="searches-view__btn" onClick={() => setRenamingId(s.id)}>Rename</button>
                <Show
                  when={newGroupForId() === s.id}
                  fallback={
                    <select
                      class="tf-input tf-input--select saved-search__move"
                      aria-label={`Move ${s.name} to a group`}
                      value={MOVE_PLACEHOLDER}
                      onChange={(e) => {
                        const v = e.currentTarget.value;
                        e.currentTarget.value = MOVE_PLACEHOLDER;
                        if (v === MOVE_NEW) setNewGroupForId(s.id);
                        else if (v === MOVE_NONE) props.onMove(s, "");
                        else if (v !== MOVE_PLACEHOLDER) props.onMove(s, v);
                      }}
                    >
                      {/* Hidden + selected: shows "Move to…", and every listed choice is a change */}
                      <option value={MOVE_PLACEHOLDER} selected hidden>Move to…</option>
                      <For each={allGroups().filter((g) => g !== s.group)}>{(g) => <option value={g}>{g}</option>}</For>
                      <Show when={s.group}><option value={MOVE_NONE}>Ungrouped</option></Show>
                      <option value={MOVE_NEW}>New group…</option>
                    </select>
                  }
                >
                  <input
                    type="text"
                    class="tf-input tf-input--text saved-search__newgroup"
                    placeholder="New group name"
                    aria-label="New group name"
                    maxLength={60}
                    ref={(el) => setTimeout(() => el.focus())}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") {
                        const g = e.currentTarget.value.trim();
                        if (g) props.onMove(s, g);
                        setNewGroupForId(null);
                      } else if (e.key === "Escape") setNewGroupForId(null);
                    }}
                    onBlur={() => setNewGroupForId(null)}
                  />
                </Show>
                <button class="searches-view__btn" onClick={() => props.onDuplicate(s)}>Duplicate</button>
                <button class="searches-view__btn searches-view__btn--danger" aria-label={`Delete ${s.name}`} onClick={() => setConfirmDeleteId(s.id)}>Delete</button>
              </>
            }
          >
            <span class="saved-search__confirm">Delete "{s.name}"?</span>
            <button class="searches-view__btn searches-view__btn--danger" onClick={() => { props.onDelete(s); setConfirmDeleteId(null); }}>Delete</button>
            <button class="searches-view__btn" onClick={() => setConfirmDeleteId(null)}>Cancel</button>
          </Show>
        </div>
      </li>
    );
  };

  return (
    <div class="searches-view" data-guide="saved.view" ref={viewEl}>
      <div class="searches-view__header">
        <h2 class="searches-view__title">Saved Searches</h2>
        <div class="searches-view__filter" role="group" aria-label="Show searches for">
          <button
            class="searches-view__filter-btn"
            classList={{ "searches-view__filter-btn--active": gameFilter() === "current" }}
            aria-pressed={gameFilter() === "current"}
            onClick={() => setGameFilter("current")}
          >
            {props.isPoe2 ? "PoE2" : "PoE1"}
          </button>
          <button
            class="searches-view__filter-btn"
            classList={{ "searches-view__filter-btn--active": gameFilter() === "all" }}
            aria-pressed={gameFilter() === "all"}
            onClick={() => setGameFilter("all")}
          >
            Both games
          </button>
        </div>
      </div>

      <form class="searches-view__import" data-guide="saved.import" onSubmit={(e) => { e.preventDefault(); doImport(); }}>
        <input
          type="text"
          class="tf-input tf-input--text searches-view__import-input"
          placeholder="Paste a pathofexile.com trade search link to save it"
          aria-label="Trade search link to import"
          value={importUrl()}
          onInput={(e) => { setImportUrl(e.currentTarget.value); setImportError(null); }}
        />
        <button type="submit" class="searches-view__btn searches-view__btn--primary" disabled={!importUrl().trim() || importing()}>
          {importing() ? "Importing…" : "Import"}
        </button>
      </form>
      <Show when={importError()}>
        <p class="searches-view__error" role="alert">{importError()}</p>
      </Show>

      <Show
        when={visible().length > 0}
        fallback={
          <div class="searches-view__empty">
            <p>No saved searches{gameFilter() === "current" ? ` for ${props.isPoe2 ? "PoE2" : "PoE1"}` : ""} yet.</p>
            <p>Set up a search on the Trade tab and press <strong>Save</strong>, or paste a trade-site link above.</p>
          </div>
        }
      >
        <For each={grouped()}>
          {([group, list]) => {
            const isOpen = () => !collapsed().has(group);
            return (
              <section
                class="ss-group"
                data-group={group}
                classList={{
                  "ss-group--drop-target": dropTarget() === group,
                  "ss-group--dragging": draggingGroup() === group,
                  "ss-group--drop-before": groupDrop()?.group === group && !groupDrop()!.after,
                  "ss-group--drop-after": groupDrop()?.group === group && groupDrop()!.after,
                }}
                {...dropZone(group)}
              >
                <Show when={hasNamedGroups()}>
                  <div
                    class="ss-group__header"
                    classList={{ "ss-group__header--movable": group !== "" }}
                    draggable={group !== "" && renamingGroup() !== group}
                    onPointerDown={(e) => { headerPress = e.target as Element; }}
                    onDragStart={(e) => {
                      // Not from the Rename / Ungroup / ↑ ↓ buttons or the rename field
                      if (headerPress?.closest(".ss-group__actions, input")) { e.preventDefault(); return; }
                      e.dataTransfer?.setData("text/plain", group);
                      if (e.dataTransfer) e.dataTransfer.effectAllowed = "move";
                      setDraggingGroup(group);
                    }}
                    onDragEnd={endGroupDrag}
                  >
                    <Show
                      when={renamingGroup() === group && group !== ""}
                      fallback={
                        <button class="ss-group__toggle" aria-expanded={isOpen()} onClick={() => toggleGroup(group)}>
                          <span class="ss-group__chevron" classList={{ "ss-group__chevron--open": isOpen() }} aria-hidden="true">›</span>
                          <span class="ss-group__name">{group || "Ungrouped"}</span>
                          <span class="ss-group__count">{list.length}</span>
                        </button>
                      }
                    >
                      <input
                        type="text"
                        class="tf-input tf-input--text ss-group__rename"
                        aria-label={`New name for the group ${group}`}
                        value={group}
                        maxLength={60}
                        ref={(el) => setTimeout(() => { el.focus(); el.select(); })}
                        onKeyDown={(e) => {
                          if (e.key === "Enter") {
                            const to = e.currentTarget.value.trim();
                            if (to && to !== group) props.onRenameGroup(group, to);
                            setRenamingGroup(null);
                          } else if (e.key === "Escape") setRenamingGroup(null);
                        }}
                        onBlur={() => setRenamingGroup(null)}
                      />
                    </Show>
                    <Show when={group !== "" && renamingGroup() !== group}>
                      <div class="ss-group__actions">
                        <Show when={shownGroups().length > 1}>
                          <button
                            class="searches-view__btn ss-group__move"
                            aria-label={`Move the group ${group} up`}
                            data-tip="Move up (or drag the group by its name)"
                            disabled={shownGroups()[0] === group}
                            onClick={() => moveBy(group, -1)}
                          >
                            ↑
                          </button>
                          <button
                            class="searches-view__btn ss-group__move"
                            aria-label={`Move the group ${group} down`}
                            data-tip="Move down (or drag the group by its name)"
                            disabled={shownGroups()[shownGroups().length - 1] === group}
                            onClick={() => moveBy(group, 1)}
                          >
                            ↓
                          </button>
                        </Show>
                        <button class="searches-view__btn" onClick={() => setRenamingGroup(group)}>Rename</button>
                        <button
                          class="searches-view__btn"
                          data-tip="Move this group's searches to Ungrouped (nothing is deleted)"
                          onClick={() => props.onRenameGroup(group, "")}
                        >
                          Ungroup
                        </button>
                      </div>
                    </Show>
                  </div>
                </Show>
                <Show when={isOpen() || !hasNamedGroups()}>
                  <ul class="searches-view__list">
                    <For each={list}>{(s) => <SearchItem s={s} />}</For>
                  </ul>
                </Show>
              </section>
            );
          }}
        </For>

        {/* While dragging: make a new group, or ungroup when there is no Ungrouped section */}
        <Show when={dragging()}>
          <div class="ss-dropzones">
            <div class="ss-dropzone" classList={{ "ss-dropzone--active": dropTarget() === DROP_NEW }} {...dropZone(DROP_NEW)}>
              + New group
            </div>
            <Show when={dragging()!.group !== "" && !grouped().some(([g]) => g === "")}>
              <div class="ss-dropzone" classList={{ "ss-dropzone--active": dropTarget() === "" }} {...dropZone("")}>
                Ungrouped
              </div>
            </Show>
          </div>
        </Show>
      </Show>
    </div>
  );
}
