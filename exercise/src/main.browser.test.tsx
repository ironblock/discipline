import { afterEach, expect, test, vi } from 'vitest';

// The file of the recordings does not come. The page asks for it only when it is to play one.
vi.mock(import('./drive/sessions.ts'), () => ({
  get SESSIONS(): never {
    throw new Error('no such file');
  },
}));

const address = window.location.href;
afterEach(() => {
  window.history.replaceState(null, '', address);
  document.body.replaceChildren();
});

test('a page whose recording does not load says so', async () => {
  window.history.replaceState(null, '', '?session=first-drive');
  const root = document.createElement('div');
  root.id = 'root';
  document.body.append(root);
  await import('./main.tsx');
  expect(root.textContent).toBe('could not load the recording first-drive: no such file');
});
