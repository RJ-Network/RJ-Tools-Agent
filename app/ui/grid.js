// Pure layout rules for the docked grid. No DOM here, so they can be tested with `node --test`.
export const PRESETS = { '1': 1, '2': 2, '2x2': 2, '3': 3 };
/** A native panel cannot be clipped or scrolled by HTML, so rows must stay tall enough for header + panel
 *  even in the smallest window. Further panels stay in the grid list but are not drawn. */
export const MAX_ROWS = 3;
/** "custom:N" (N 1..9, no leading zero) is N equal columns; same rule as Rust's set_view. */
export const MAX_CUSTOM = 9;
export const customCount = preset => {
  const m = /^custom:([1-9])$/.exec(preset ?? '');
  return m ? Number(m[1]) : 0;
};
export const isPreset = preset => preset in PRESETS || customCount(preset) > 0;
/** Column count of a preset; unknown ones fall back to 2 like Rust. */
export const columnsOf = preset => customCount(preset) || (PRESETS[preset] ?? 2);

/** Accounts drawn right now: the maximized one, or the first ones in grid order that fit the preset. */
export function shownIds(view) {
  if (view.maximized && view.panels.includes(view.maximized)) return [view.maximized];
  return view.panels.slice(0, view.preset === '2x2' ? 4 : columnsOf(view.preset) * MAX_ROWS);
}

export function shape(view) {
  if (view.maximized) return { columns: 1, rows: 1, widths: [1] };
  const columns = columnsOf(view.preset);
  const rows = view.preset === '2x2' ? 2 : Math.max(1, Math.ceil(shownIds(view).length / columns));
  const widths = Array.from({ length: columns }, (_, i) => view.widths[i] ?? 1);
  return { columns, rows, widths };
}

export function withPreset(view, preset) {
  return { ...view, preset, widths: Array(columnsOf(preset)).fill(1), maximized: null };
}

/** Move a panel by `delta` places, staying inside the list. */
export function move(view, id, delta) {
  const from = view.panels.indexOf(id);
  const to = Math.min(view.panels.length - 1, Math.max(0, from + delta));
  if (from < 0 || from === to) return view;
  const panels = [...view.panels];
  panels.splice(to, 0, ...panels.splice(from, 1));
  return { ...view, panels };
}

export function swap(view, a, b) {
  const i = view.panels.indexOf(a), j = view.panels.indexOf(b);
  if (i < 0 || j < 0 || i === j) return view;
  const panels = [...view.panels];
  [panels[i], panels[j]] = [panels[j], panels[i]];
  return { ...view, panels };
}

/** Move the border between column `border` and the next one by `shift` (in width units); the pair keeps its total. */
export function resize(view, border, shift) {
  const { widths } = shape(view);
  if (border < 0 || border >= widths.length - 1) return view;
  const total = widths[border] + widths[border + 1];
  const left = Math.min(total - 0.25, Math.max(0.25, widths[border] + shift));
  const next = [...widths];
  next[border] = left;
  next[border + 1] = total - left;
  return { ...view, widths: next };
}

export function show(view, id, max) {
  if (view.panels.includes(id)) {
    const full = { ...view, maximized: null };
    // Already in the grid: leave maximize, and if it is not among the drawn panels bring it to the front.
    return shownIds(full).includes(id) ? full : move(full, id, -view.panels.length);
  }
  if (view.panels.length >= max) throw new Error(`Grid penuh (paling banyak ${max} panel). Sembunyikan satu dulu.`);
  const appended = [...view.panels, id];
  const panels = shownIds({ ...view, panels: appended, maximized: null }).includes(id) ? appended : [id, ...view.panels];
  return { ...view, panels, maximized: null };
}

export function hide(view, id) {
  return { ...view, panels: view.panels.filter(p => p !== id), maximized: view.maximized === id ? null : view.maximized };
}
