// Pure layout rules for the docked grid. No DOM here, so they can be tested with `node --test`.
export const PRESETS = { '1': 1, '2': 2, '2x2': 2, '3': 3 };
/** Rows that fit one screen. A row keeps this fixed height however many rows there are: the rows below
 *  are reached by scrolling the grid, never by shrinking the panels. Column presets show one row per
 *  screen (the height they had with a single row); 2×2 keeps its two. */
export const rowsPerScreen = preset => (preset === '2x2' ? 2 : 1);
/** "custom:N" (N 1..9, no leading zero) is N equal columns; same rule as Rust's set_view. */
export const MAX_CUSTOM = 9;
export const customCount = preset => {
  const m = /^custom:([1-9])$/.exec(preset ?? '');
  return m ? Number(m[1]) : 0;
};
export const isPreset = preset => preset in PRESETS || customCount(preset) > 0;
/** Column count of a preset; unknown ones fall back to 2 like Rust. */
export const columnsOf = preset => customCount(preset) || (PRESETS[preset] ?? 2);

/** Accounts in the grid: the maximized one, or all of them in grid order. */
export function shownIds(view) {
  if (view.maximized && view.panels.includes(view.maximized)) return [view.maximized];
  return view.panels;
}

/** `height`: every row's height as a multiple of the usual one (a panel's corner drag sets it). */
export const MIN_HEIGHT = 0.4, MAX_HEIGHT = 3;
export function shape(view) {
  if (view.maximized) return { columns: 1, rows: 1, perScreen: 1, widths: [1], height: 1 };
  const columns = columnsOf(view.preset), perScreen = rowsPerScreen(view.preset);
  const rows = Math.max(perScreen, Math.ceil(shownIds(view).length / columns));
  const widths = Array.from({ length: columns }, (_, i) => view.widths[i] ?? 1);
  const height = Number.isFinite(view.height) ? Math.min(MAX_HEIGHT, Math.max(MIN_HEIGHT, view.height)) : 1;
  return { columns, rows, perScreen, widths, height };
}

export const setHeight = (view, height) => ({ ...view, height: Math.min(MAX_HEIGHT, Math.max(MIN_HEIGHT, height)) });

/** Widen column `column` by `widen` units. Its right border moves; the last column has none, so its left one does. */
export function resizeColumn(view, column, widen) {
  return column === shape(view).columns - 1 ? resize(view, column - 1, -widen) : resize(view, column, widen);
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
    return { ...view, maximized: null }; // already in the grid: just leave maximize
  }
  if (view.panels.length >= max) throw new Error(`Grid penuh (paling banyak ${max} panel). Sembunyikan satu dulu.`);
  return { ...view, panels: [...view.panels, id], maximized: null };
}

export function hide(view, id) {
  return { ...view, panels: view.panels.filter(p => p !== id), maximized: view.maximized === id ? null : view.maximized };
}

/** Show tab `to` in the cell of `from` (another tab of the same account). The tab that leaves the cell stays alive,
 *  hidden: its page is not loaded again. A tab that already has a cell of its own keeps it. */
export function switchTab(view, from, to) {
  if (from === to || view.panels.includes(to) || !view.panels.includes(from)) return view;
  return { ...view, panels: view.panels.map(p => (p === from ? to : p)), maximized: view.maximized === from ? to : view.maximized };
}

/** "Keluarkan jadi panel": `tab` gets a cell of its own right after the cell of `next`. "Gabungkan kembali" is `hide`. */
export function popOut(view, next, tab, max) {
  if (view.panels.includes(tab)) return view;
  if (view.panels.length >= max) throw new Error(`Grid penuh (paling banyak ${max} panel). Sembunyikan satu dulu.`);
  const at = view.panels.indexOf(next) + 1 || view.panels.length;
  return { ...view, panels: [...view.panels.slice(0, at), tab, ...view.panels.slice(at)], maximized: null };
}

/** A tab just opened from the cell of `from`: a cell of its own right beside it, so both stay in view. Only when the
 *  grid is full does it take over that cell (the tab it replaces stays alive, hidden). */
export function openBeside(view, from, tab, max) {
  return view.panels.length < max ? popOut(view, from, tab, max) : switchTab(view, from, tab);
}
