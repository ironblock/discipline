import { act } from 'react';
import { createRoot } from 'react-dom/client';
import type { Root } from 'react-dom/client';
import { afterEach, expect, test } from 'vitest';

import { Minimap } from './Minimap.tsx';

let root: Root | undefined;
afterEach(() => {
  act(() => root?.unmount());
  root = undefined;
  document.body.replaceChildren();
});

test('a page that scrolls as it changes has its map measured all the same', async () => {
  const [stage, host] = [document.createElement('div'), document.createElement('div')];
  // The stage keeps its size, so that nothing but the change asks for a measurement.
  stage.style.height = '400px';
  stage.innerHTML = '<div class="ex-trunk"><div class="ex-block" style="height: 40px"></div></div>';
  document.body.append(host, stage);
  root = createRoot(host);
  const at = { current: stage };
  const show = (revision: number) => act(() => root!.render(<Minimap stage={at} revision={[revision]} curtain={false} />));
  const marks = () => host.querySelectorAll('.ex-mm__trunk').length;
  show(0);
  await expect.poll(marks).toBe(1);
  // What the stage's first size asked for is measured too.
  await new Promise((resolve) => setTimeout(resolve, 100));

  stage.firstElementChild!.append(stage.querySelector('.ex-block')!.cloneNode());
  show(1);
  window.dispatchEvent(new Event('scroll'));
  await expect.poll(marks).toBe(2);
});
