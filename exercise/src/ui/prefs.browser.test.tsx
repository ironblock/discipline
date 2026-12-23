import { act } from 'react';
import { createRoot } from 'react-dom/client';
import type { Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, test } from 'vitest';
import { page, userEvent } from 'vitest/browser';

import { Preferred, Settings } from './Prefs.tsx';

/** What the browser keeps of a person's preferences, under its own clicks. */

let root: Root | undefined;
beforeEach(() => localStorage.clear());
afterEach(() => {
  act(() => root?.unmount());
  root = undefined;
  document.body.replaceChildren();
});

test('what the address sets for one visit is not kept when the person changes something else', async () => {
  localStorage.setItem('exercise.prefs', JSON.stringify({ theme: 'emboss', minimap: 'off' }));
  const host = document.createElement('div');
  document.body.append(host);
  root = createRoot(host);
  await act(async () =>
    root!.render(
      <Preferred overrides={{ theme: 'paper', connectors: 'sweep' }}>
        <Settings />
      </Preferred>,
    ),
  );
  expect(document.querySelector('.ex-root')?.getAttribute('data-theme')).toBe('paper');
  await userEvent.click(page.getByRole('button', { name: 'settings' }));
  await userEvent.click(page.getByText('light', { exact: true }));
  await expect.poll(() => JSON.parse(localStorage.getItem('exercise.prefs')!)).toMatchObject({ mode: 'light', theme: 'emboss', connectors: 'trace', minimap: 'off' });
  // For this visit the address still holds.
  expect(document.querySelector('.ex-root')?.getAttribute('data-theme')).toBe('paper');
});
