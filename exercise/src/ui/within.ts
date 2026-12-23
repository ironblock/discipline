/**
 * What ASK answers within MS, or nothing. The time ends the question, and so does STOP, whose signal ASK is given: a drive
 * that does not answer holds nobody up, and leaves the page's few connections to it free.
 */
export async function within<Answer>(ms: number, stop: AbortController, ask: (signal: AbortSignal) => Promise<Answer | undefined>): Promise<Answer | undefined> {
  const late = setTimeout(() => stop.abort(), ms);
  const over = new Promise<undefined>((nothing) => stop.signal.addEventListener('abort', () => nothing(undefined)));
  try {
    return await Promise.race([ask(stop.signal), over]);
  } finally {
    clearTimeout(late);
  }
}
