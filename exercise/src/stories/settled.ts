/** The next frame, and the work that it leads to: a size that changed is told as a frame is drawn, and what React draws for it is a task after that. */
const turn = () => new Promise<void>((resolve) => requestAnimationFrame(() => setTimeout(resolve, 0)));

/**
 * What READ gives, once three frames in a row have left it as it was. It counts frames and has no time limit of its own: on
 * a busy machine one frame can take longer than any wait (#1156). The test's own limit ends one that never settles.
 */
export async function settled(read: () => readonly number[]): Promise<readonly number[]> {
  let last = read();
  for (let still = 0; still < 3; ) {
    await turn();
    const now = read();
    still = now.join() === last.join() ? still + 1 : 0;
    last = now;
  }
  return last;
}
