import { flushSync } from 'react-dom';
import { createRoot } from 'react-dom/client';
import { expect, test } from 'vitest';

import { Prose } from './Prose.tsx';

/** What TEXT looks like on a page, given in the parts of it that came, and then once it has ended. */
function shown(parts: readonly string[], text: string): string {
  const host = document.createElement('div');
  const root = createRoot(host);
  for (const part of parts) flushSync(() => root.render(<Prose text={part} kind="answer" caret />));
  flushSync(() => root.render(<Prose text={text} kind="answer" />));
  const html = host.innerHTML;
  root.unmount();
  return html;
}

test.each([
  ['a dash that looks for one letter like the second line of a table', 'Steps:\n2. do this\n- and that'],
  ['the address of a link, given after it', 'See [this][1].\n\nIt says more.\n\nThe end.\n\n[1]: https://example.com'],
  ['an address whose brackets stand paragraphs apart', '[one\n\ntwo\n\nthree\n\nfour\n\nfive]: /six'],
])('an answer that has ended looks as it does on a page that is opened anew: %s', (_, text) => {
  expect(shown(Array.from(text, (_, i) => text.slice(0, i + 1)), text)).toBe(shown([], text));
});
