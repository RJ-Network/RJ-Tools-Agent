import { test } from 'node:test';
import assert from 'node:assert/strict';
import * as G from '../../app/ui/grid.js';

const view = (over = {}) => ({ preset: '2', panels: ['a', 'b', 'c', 'd', 'e'], widths: [1, 1], maximized: null, ...over });

test('shape and visible panels per preset', () => {
  assert.deepEqual(G.shape(view()), { columns: 2, rows: 3, widths: [1, 1] });
  assert.deepEqual(G.shownIds(view({ preset: '2x2' })), ['a', 'b', 'c', 'd']);
  assert.equal(G.shape(view({ preset: '2x2' })).rows, 2);
  assert.deepEqual(G.shownIds(view({ maximized: 'e' })), ['e']);
  assert.deepEqual(G.shape(view({ maximized: 'e' })), { columns: 1, rows: 1, widths: [1] });
  assert.equal(G.shape(view({ panels: [] })).rows, 1);
  assert.deepEqual(G.withPreset(view({ maximized: 'a', widths: [3, 1] }), '3'), view({ preset: '3', widths: [1, 1, 1] }));
});

test('never more than three rows, and a newly shown panel is always drawn', () => {
  const nine = Array.from({ length: 9 }, (_, i) => 'p' + i);
  for (const [preset, drawn, rows] of [['1', 3, 3], ['2', 6, 3], ['2x2', 4, 2], ['3', 9, 3]]) {
    const v = view({ preset, panels: nine, widths: [1, 1, 1] });
    assert.equal(G.shownIds(v).length, drawn, preset);
    assert.equal(G.shape(v).rows, rows, preset);
  }
  const one = view({ preset: '1', panels: ['a', 'b', 'c'], widths: [1] });
  assert.equal(G.shownIds(G.show(one, 'n', 9))[0], 'n');
  const full = view({ preset: '1', panels: nine, widths: [1] });
  assert.equal(G.shownIds(G.show(full, 'p8', 9))[0], 'p8');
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
  const hidden = view({ preset: '2x2' });
  assert.equal(G.shownIds(G.show(hidden, 'e', 9)).includes('e'), true);
  assert.equal(G.shownIds(G.show(view({ preset: '2x2', panels: ['a', 'b', 'c', 'd'] }), 'n', 9))[0], 'n');
  assert.equal(G.show(view({ maximized: 'a' }), 'b', 9).maximized, null);
  assert.deepEqual(G.hide(view({ maximized: 'a' }), 'a'), view({ panels: ['b', 'c', 'd', 'e'] }));
});

test('custom:N gives N equal columns, N 1..9 only', () => {
  for (let n = 1; n <= 9; n++) {
    const v = G.withPreset(view({ panels: Array.from({ length: 9 }, (_, i) => 'p' + i) }), `custom:${n}`);
    assert.equal(G.shape(v).columns, n);
    assert.deepEqual(v.widths, Array(n).fill(1));
    assert.equal(G.shownIds(v).length, Math.min(9, n * G.MAX_ROWS));
  }
  assert.equal(G.shape(view({ preset: 'custom:5', panels: ['a', 'b', 'c', 'd', 'e', 'f'] })).rows, 2);
  assert.deepEqual(G.shape(view({ preset: 'custom:4', widths: [2] })).widths, [2, 1, 1, 1]);
  for (const bad of ['custom:0', 'custom:10', 'custom:x', 'custom:05', 'custom:']) {
    assert.equal(G.isPreset(bad), false, bad);
    assert.equal(G.shape(view({ preset: bad })).columns, 2, bad);
  }
  assert.equal(G.isPreset('2x2'), true);
});
