import { test } from 'node:test';
import assert from 'node:assert/strict';
import * as A from '../../app/ui/accounts.js';

const tab = (id, account, site, over = {}) => ({ id, account, site, siteName: site, label: account.toUpperCase(), origin: `https://${site}.com`, live: true, asleep: false, agent: {}, ...over });

test('one row per account, tabs in list order, accounts in order of their first tab', () => {
  const tabs = [tab('a', 'a', 'muse'), tab('b', 'b', 'flow'), tab('a2', 'a', 'gmail')];
  assert.deepEqual(A.perAccount(tabs).map(g => g.map(t => t.id)), [['a', 'a2'], ['b']]);
  assert.deepEqual(A.perAccount([]), []);
});

test('at most three icons and a +N chip; a tab on screen is never hidden in +N', () => {
  const tabs = ['m', 'g', 'f', 'y', 'x'].map((s, i) => tab(`t${i}`, 'a', s));
  const { icons, more } = A.iconsOf(tabs, new Set(['t4']));
  assert.deepEqual([icons.map(t => t.id), more], [['t4', 't0', 't1'], 2]);
  assert.deepEqual(A.iconsOf(tabs.slice(0, 3), new Set()).more, 0);
  assert.deepEqual(A.iconsOf(tabs.slice(0, 1), new Set()), { icons: [tabs[0]], more: 0 });
});

test('the row shows the most urgent status of its tabs', () => {
  const key = tabs => A.accountStatus(tabs)[0];
  const saved = tab('1', 'a', 'x', { live: false }), asleep = tab('2', 'a', 'y', { asleep: true }), active = tab('3', 'a', 'z');
  assert.equal(key([asleep]), 'tidur');
  assert.equal(key([asleep, saved]), 'tersimpan');
  assert.equal(key([saved, active]), 'aktif');
  assert.equal(key([active, tab('4', 'a', 'w', { agent: { busy: true } })]), 'agent');
  assert.equal(key([tab('5', 'a', 'v', { agent: { busy: true } }), tab('6', 'a', 'u', { agent: { needsUser: true } })]), 'perlu');
  assert.equal(key([tab('7', 'a', 't', { agent: { stopped: true, needsUser: true } })]), 'dihentikan');
  assert.deepEqual(A.accountStatus([asleep]).slice(1), ['Ditidurkan', 'plain']);
  assert.equal(A.placeText(active, new Set(['3'])), 'tampil');
  assert.deepEqual([A.placeText(active, new Set()), A.placeText(asleep, new Set()), A.placeText(saved, new Set())], ['latar', 'ditidurkan', 'tersimpan']);
});

test('platform filter keeps accounts with a tab there; search matches any tab, the platform name too', () => {
  const muse = [tab('a', 'a', 'muse'), tab('a2', 'a', 'gmail')], flow = [tab('b', 'b', 'flow')];
  const listed = (q, p) => [muse, flow].filter(g => A.matches(g, q, p)).map(g => g[0].id);
  assert.deepEqual(listed('', ''), ['a', 'b']);
  assert.deepEqual(listed('', 'gmail'), ['a']);
  assert.deepEqual(listed('GMAIL', ''), ['a']);
  assert.deepEqual(listed('flow', 'gmail'), []);
  assert.deepEqual(listed(' b ', ''), ['b'], 'the account name');
});

test('a platform without a picture gets stable initials and colour', () => {
  assert.deepEqual(['Google Flow', 'muse.ai', 'Gmail', ' ', 'x'].map(A.initials), ['GF', 'MA', 'GM', '?', 'X']);
  assert.equal(A.hue('site-1'), A.hue('site-1'));
  assert.ok([1, 2, 3, 4, 5].includes(A.hue('anything')));
});
