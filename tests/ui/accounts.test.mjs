import { test } from 'node:test';
import assert from 'node:assert/strict';
import * as A from '../../app/ui/accounts.js';

const tab = (id, account, site, over = {}) => ({ id, account, site, siteName: site, label: account.toUpperCase(), origin: `https://${site}.com`, live: true, asleep: false, agent: {}, ...over });

test('one row per account, tabs in list order, accounts in order of their first tab', () => {
  const tabs = [tab('a', 'a', 'muse'), tab('b', 'b', 'flow'), tab('a2', 'a', 'gmail')];
  assert.deepEqual(A.perAccount(tabs).map(g => g.map(t => t.id)), [['a', 'a2'], ['b']]);
  assert.deepEqual(A.perAccount([]), []);
});

test('the stack has three slots at most: past three, the third is +N; a tab on screen is never in +N', () => {
  const tabs = ['m', 'g', 'f', 'y', 'x'].map((s, i) => tab(`t${i}`, 'a', s));
  const stack = (list, shown) => ((s) => [s.icons.map(t => t.id), s.more])(A.stackOf(list, new Set(shown)));
  assert.deepEqual(stack(tabs, ['t4']), [['t4', 't0'], 3]);
  assert.deepEqual(stack(tabs.slice(0, 3), []), [['t0', 't1', 't2'], 0], 'three fit without +N');
  assert.deepEqual(stack(tabs.slice(0, 4), []), [['t0', 't1'], 2]);
  assert.deepEqual(stack(tabs.slice(0, 1), []), [['t0'], 0]);
});

test('the dot shows the most urgent status of the tabs', () => {
  const key = tabs => A.accountStatus(tabs)[0];
  const saved = tab('1', 'a', 'x', { live: false }), asleep = tab('2', 'a', 'y', { asleep: true }), active = tab('3', 'a', 'z');
  assert.equal(key([asleep]), 'tidur');
  assert.equal(key([asleep, saved]), 'tersimpan');
  assert.equal(key([saved, active]), 'aktif');
  assert.equal(key([active, tab('4', 'a', 'w', { agent: { busy: true } })]), 'agent');
  assert.equal(key([tab('5', 'a', 'v', { agent: { busy: true } }), tab('6', 'a', 'u', { agent: { needsUser: true } })]), 'perlu');
  assert.equal(key([tab('7', 'a', 't', { agent: { stopped: true, needsUser: true } })]), 'dihentikan');
  assert.equal(A.accountStatus([asleep])[1], 'Ditidurkan');
  assert.deepEqual([A.placeText(active, new Set(['3'])), A.placeText(active, new Set()), A.placeText(asleep, new Set()), A.placeText(saved, new Set())], ['Tampil', 'Terbuka', 'Tidur', 'Tersimpan']);
});

test('only one account list is open at a time', () => {
  assert.equal(A.toggleOpen(null, 'a'), 'a');
  assert.equal(A.toggleOpen('a', 'b'), 'b', 'opening another closes the first');
  assert.equal(A.toggleOpen('b', 'b'), null, 'the same one again closes it');
});

test('platform filter keeps accounts with a tab there; search matches any tab, the platform name too', () => {
  const muse = [tab('a', 'a', 'muse'), tab('a2', 'a', 'gmail')], flow = [tab('b', 'b', 'flow')];
  const listed = (q, p) => [muse, flow].filter(g => A.matches(g, q, p)).map(g => g[0].id);
  assert.deepEqual(listed('', ''), ['a', 'b']);
  assert.deepEqual(listed('', 'gmail'), ['a']);
  assert.deepEqual(listed('GMAIL', ''), ['a']);
  assert.deepEqual(listed('flow', 'gmail'), []);
  assert.deepEqual(listed(' b ', ''), ['b'], 'the account name');
  assert.equal(A.filterSummary(2, 42, true), '2 dari 42 akun');
  assert.equal(A.filterSummary(42, 42, false), '');
});

test('a platform icon: one letter, a stable colour from a palette readable with white text', () => {
  assert.deepEqual(['Google Flow', 'muse.ai', ' ', 'x'].map(A.initial), ['G', 'M', '?', 'X']);
  assert.equal(A.colorOf('site-1'), A.colorOf('site-1'));
  assert.ok(A.PALETTE.includes(A.colorOf('anything')));
  // WCAG contrast of each colour with white.
  const lum = hex => {
    const [r, g, b] = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16) / 255).map(c => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  };
  for (const c of A.PALETTE) assert.ok(1.05 / (lum(c) + 0.05) >= 4.5, c);
});
