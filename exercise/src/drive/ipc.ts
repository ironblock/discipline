/**
 * How a page asks the native shell for something: over Tauri's IPC, with the token in this page's own address
 * (`?token=`). The shell puts a new one there each time it shows a page, and it answers the page that it shows now. A
 * page that it has sent the window on from still runs for a moment, or for longer when it stops the load. Its token
 * counts no more, and the next page's counts only once that page has begun.
 */

/** What the native shell exposes to its page, and this page's address. In a browser there is no shell. */
export interface Scope {
  readonly __TAURI_INTERNALS__?: { readonly invoke: (command: string, args?: unknown, options?: { readonly headers: Readonly<Record<string, string>> }) => Promise<unknown> };
  readonly location?: { readonly search: string };
}

/** The header that the token goes in (`PAGE_HEADER` in `src-tauri/src/main.rs`). */
const HEADER = 'Exercise-Page';

/** What asks the shell of SCOPE for a command. None in a browser. */
export function asking(scope: Scope = globalThis as Scope): ((command: string, args?: unknown) => Promise<unknown>) | undefined {
  const invoke = scope.__TAURI_INTERNALS__?.invoke;
  if (!invoke) return undefined;
  const token = new URLSearchParams(scope.location?.search).get('token') ?? '';
  return (command, args) => invoke(command, args, { headers: { [HEADER]: token } });
}
