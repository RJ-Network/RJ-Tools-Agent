import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { ABOUT, HELP, helpSection } from '../../app/web/src/help.js';

const src = name => readFileSync(new URL(`../../app/web/src/${name}`, import.meta.url), 'utf8');
const ui = ['App.jsx', 'Manager.jsx', 'Workflow.jsx', 'controller.js'].map(src).join('\n');
const tabs = [...src('App.jsx').match(/const TABS = \[(.*)\];/)[1].matchAll(/\['([a-z]+)', '([^']+)'\]/g)].map(m => [m[1], m[2]]);

test('every dock tool has a help section titled with its exact name', () => {
  assert.equal(tabs.length, 9);
  for (const [id, name] of tabs) assert.equal(HELP.find(s => s.id === id)?.title, name, id);
});

test('the other menus have a section too, named as on screen', () => {
  for (const [id, name] of [['chat', 'Obrolan agent'], ['agent-settings', 'Pengaturan agent'], ['settings', 'Pengaturan'], ['palette', 'Palet perintah']]) {
    assert.equal(HELP.find(s => s.id === id)?.title, name, id);
  }
});

test('every button named in the help exists with that exact text in the UI', () => {
  for (const s of HELP) {
    assert.ok(s.intro && s.steps.length, s.id);
    for (const b of s.buttons) assert.ok([`'${b}'`, `"${b}"`, `>${b}<`].some(x => ui.includes(x)), `${s.id}: "${b}" tidak ada di UI`);
  }
});

test('helpSection opens the open tool, else Akun', () => {
  assert.equal(helpSection('data'), 'data');
  assert.equal(helpSection('chat'), 'chat');
  assert.equal(helpSection('tidak-ada'), 'accounts');
  assert.equal(helpSection(undefined), 'accounts');
});

test('About carries the app version from package.json', () => {
  assert.equal(ABOUT.version, JSON.parse(src('../package.json')).version);
  assert.ok(ABOUT.keys.some(([k]) => k === 'Ctrl+K'));
});
