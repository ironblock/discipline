import { afterEach, expect, test } from 'vitest';

import { settled } from './settled.ts';

const quick = window.requestAnimationFrame;
afterEach(() => {
  window.requestAnimationFrame = quick;
});

test('a layout is settled once the frames leave it as it is, however long each frame takes (#1156)', async () => {
  // Longer for two frames than a wait of the testing library lasts.
  window.requestAnimationFrame = (draw) => window.setTimeout(() => quick(draw), 600);
  let height = 0;
  const grow = () => {
    height += 1;
    if (height < 3) requestAnimationFrame(grow);
  };
  requestAnimationFrame(grow);
  expect(await settled(() => [height])).toEqual([3]);
});
