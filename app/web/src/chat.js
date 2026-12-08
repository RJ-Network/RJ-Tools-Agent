// The Obrolan agent's pure rules, apart from the controller so they can be tested without a page.

/** The status bar's text while the built-in agent works; empty when it rests. */
export function chatStatusText(builtin) {
  if (!builtin?.running) return '';
  return builtin.task ? `Agent: bawaan · tugas ${builtin.task}` : 'Agent: bawaan · obrolan';
}

/** Enter sends, Shift+Enter is a new line, and an IME still composing keeps its Enter. */
export function chatKeyAction(event) {
  return event.key === 'Enter' && !event.shiftKey && !event.isComposing ? 'send' : null;
}
