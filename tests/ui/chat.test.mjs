import { test } from 'node:test';
import assert from 'node:assert/strict';
import { chatKeyAction, chatStatusText } from '../../app/web/src/chat.js';

test('chatStatusText: what the status bar says while the built-in agent works', () => {
  assert.equal(chatStatusText({ running: true, task: null }), 'Agent: bawaan · obrolan');
  assert.equal(chatStatusText({ running: true, task: 'Posting promo' }), 'Agent: bawaan · tugas Posting promo');
  assert.equal(chatStatusText({ running: false }), '');
  assert.equal(chatStatusText(undefined), '');
});

test('chatKeyAction: Enter sends, Shift+Enter is a new line', () => {
  assert.equal(chatKeyAction({ key: 'Enter' }), 'send');
  assert.equal(chatKeyAction({ key: 'Enter', shiftKey: true }), null);
  assert.equal(chatKeyAction({ key: 'Enter', isComposing: true }), null);
  assert.equal(chatKeyAction({ key: 'a' }), null);
});
