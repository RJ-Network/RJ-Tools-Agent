import { test } from 'node:test';
import assert from 'node:assert/strict';
import * as G from '../../app/ui/grid.js';

const view = (over = {}) => ({ preset: '2', panels: ['a', 'b', 'c', 'd', 'e'], widths: [1, 1], maximized: null, ...over });

test('shape: every panel is in the grid, rows keep a fixed share of the screen', () => {
  assert.deepEqual(G.shape(view()), { columns: 2, rows: 3, perScreen: 1, widths: [1, 1], height: 1 });
  assert.deepEqual(G.shownIds(view({ preset: '2x2' })), ['a', 'b', 'c', 'd', 'e']);
  assert.deepEqual(G.shape(view({ preset: '2x2' })), { columns: 2, rows: 3, perScreen: 2, widths: [1, 1], height: 1 });
  assert.equal(G.shape(view({ preset: '2x2', panels: ['a'] })).rows, 2);
  assert.deepEqual(G.shownIds(view({ maximized: 'e' })), ['e']);
  assert.deepEqual(G.shape(view({ maximized: 'e' })), { columns: 1, rows: 1, perScreen: 1, widths: [1], height: 1 });
  assert.equal(G.shape(view({ panels: [] })).rows, 1);
  assert.deepEqual(G.withPreset(view({ maximized: 'a', widths: [3, 1] }), '3'), view({ preset: '3', widths: [1, 1, 1] }));
});

test('corner drag: height is clamped, a column widens by its right border, the last one by its left', () => {
  assert.equal(G.shape(view({ height: 2 })).height, 2);
  assert.equal(G.shape(view({ height: 99 })).height, 3);
  assert.equal(G.shape(view({ height: NaN })).height, 1);
  assert.equal(G.setHeight(view(), 0.01).height, 0.4);
  assert.deepEqual(G.resizeColumn(view(), 0, 0.5).widths, [1.5, 0.5]);
  assert.deepEqual(G.resizeColumn(view(), 1, 0.5).widths, [0.5, 1.5]);
  assert.deepEqual(G.resizeColumn(view({ preset: '1', widths: [1] }), 0, 0.5).widths, [1]);
});

test('row height does not depend on the number of rows; more panels only add rows', () => {
  const many = n => Array.from({ length: n }, (_, i) => 'p' + i);
  for (const [preset, perScreen] of [['1', 1], ['2', 1], ['3', 1], ['custom:4', 1], ['2x2', 2]]) {
    for (const n of [1, 4, 11, 30]) {
      const v = view({ preset, panels: many(n), widths: [1, 1, 1, 1] });
      const { columns, rows, perScreen: p } = G.shape(v);
      assert.equal(p, perScreen, preset);
      assert.equal(G.shownIds(v).length, n, `${preset} ${n}`);
      assert.equal(rows, Math.max(perScreen, Math.ceil(n / columns)), `${preset} ${n}`);
    }
  }
  const one = view({ preset: '1', panels: ['a', 'b', 'c'], widths: [1] });
  assert.deepEqual(G.show(one, 'n', 9).panels, ['a', 'b', 'c', 'n']);
});

test('move and swap stay inside the list and do not mutate', () => {
  const v = view();
  assert.deepEqual(G.move(v, 'a', 1).panels, ['b', 'a', 'c', 'd', 'e']);
  assert.equal(G.move(v, 'a', -1), v);
  assert.equal(G.move(v, 'zz', 1), v);
  assert.deepEqual(G.move(v, 'e', -99).panels, ['e', 'a', 'b', 'c', 'd']);
  assert.deepEqual(G.swap(v, 'a', 'c').panels, ['c', 'b', 'a', 'd', 'e']);
  assert.equal(G.swap(v, 'a', 'a'), v);
  assert.deepEqual(v.panels, ['a', 'b', 'c', 'd', 'e']);
});

test('resize keeps the pair total and a minimum width', () => {
  assert.deepEqual(G.resize(view(), 0, 0.5).widths, [1.5, 0.5]);
  assert.deepEqual(G.resize(view(), 0, 50).widths, [1.75, 0.25]);
  assert.deepEqual(G.resize(view(), 0, -50).widths, [0.25, 1.75]);
  const v = view();
  assert.equal(G.resize(v, 1, 1), v);
});

test('show and hide', () => {
  assert.deepEqual(G.show(view({ panels: ['a'] }), 'b', 9).panels, ['a', 'b']);
  assert.throws(() => G.show(view(), 'f', 5), /Grid penuh/);
  assert.equal(G.shownIds(G.show(view({ preset: '2x2', panels: ['a', 'b', 'c', 'd'] }), 'n', 9)).at(-1), 'n');
  assert.equal(G.show(view({ maximized: 'a' }), 'b', 9).maximized, null);
  assert.deepEqual(G.hide(view({ maximized: 'a' }), 'a'), view({ panels: ['b', 'c', 'd', 'e'] }));
});

test('custom:N gives N equal columns, N 1..9 only', () => {
  for (let n = 1; n <= 9; n++) {
    const v = G.withPreset(view({ panels: Array.from({ length: 9 }, (_, i) => 'p' + i) }), `custom:${n}`);
    assert.equal(G.shape(v).columns, n);
    assert.deepEqual(v.widths, Array(n).fill(1));
    assert.equal(G.shownIds(v).length, 9);
  }
  assert.equal(G.shape(view({ preset: 'custom:5', panels: ['a', 'b', 'c', 'd', 'e', 'f'] })).rows, 2);
  assert.deepEqual(G.shape(view({ preset: 'custom:4', widths: [2] })).widths, [2, 1, 1, 1]);
  for (const bad of ['custom:0', 'custom:10', 'custom:x', 'custom:05', 'custom:']) {
    assert.equal(G.isPreset(bad), false, bad);
    assert.equal(G.shape(view({ preset: bad })).columns, 2, bad);
  }
  assert.equal(G.isPreset('2x2'), true);
});

test('tabs: switching swaps the id in the cell, pop out adds a cell next to it, merge back hides it', () => {
  const v = view({ panels: ['a', 'b'], maximized: 'a' });
  assert.deepEqual(G.switchTab(v, 'a', 'a2'), view({ panels: ['a2', 'b'], maximized: 'a2' }));
  assert.equal(G.switchTab(v, 'a', 'b'), v, 'a tab with its own cell keeps it');
  assert.equal(G.switchTab(v, 'x', 'a2'), v, 'no cell to switch in');
  assert.deepEqual(G.popOut(view({ panels: ['a', 'b'] }), 'a', 'a2', 9).panels, ['a', 'a2', 'b']);
  assert.deepEqual(G.popOut(view({ panels: ['a', 'b'] }), 'x', 'a2', 9).panels, ['a', 'b', 'a2']);
  assert.throws(() => G.popOut(view({ panels: ['a', 'b'] }), 'a', 'a2', 2), /Grid penuh/);
  const out = G.popOut(view({ panels: ['a', 'b'] }), 'a', 'a2', 9);
  assert.deepEqual(G.hide(out, 'a2').panels, ['a', 'b']);
  assert.equal(new Set(out.panels).size, out.panels.length, 'one cell per tab');
});

test('a tab opened from a cell gets its own cell beside it; only a full grid swaps it in', () => {
  const v = view({ panels: ['a', 'b'] });
  assert.deepEqual(G.openBeside(v, 'a', 'a2', 9).panels, ['a', 'a2', 'b'], 'both stay in view');
  assert.deepEqual(G.openBeside(v, 'a', 'a2', 2).panels, ['a2', 'b'], 'full grid: takes the cell');
});
