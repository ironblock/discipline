/**
 * The native shell's own pages, while the window has no session on it (`ui/ShellPages.tsx`). The shell opens the window
 * on `?shell=setup` when nothing says what to drive, and else at once on `?shell=starting` (the app audit, finding 6),
 * with `servers=yes` when the start waits for MCP servers, and then on the drive's page. A start that fails, or a sidecar that stops by itself, sends it to `?shell=failed&why=…`,
 * with `again=no` when the start may not be made once more, and `earlier=yes` when it was to go on from an old session,
 * which is still there to read. Over any of these a person may open the list of the kept
 * sessions, `?shell=sessions`, and from it an old session to read, `?shell=old&began=…&folder=…`, with `why=…` when no
 * session can go on from it. The way back to the list (`back=list`) names that session (`from=…`). A browser never sees
 * them, and a page with a drive is none of these.
 */

export type ShellPage =
  | { readonly kind: 'setup' }
  /** `servers`: it waits for MCP servers, which can take a while. */
  | { readonly kind: 'starting'; readonly servers: boolean }
  | { readonly kind: 'failed'; readonly why: string; readonly again: boolean; readonly earlier: boolean }
  /** `from` is the session that the person comes back from, when the list is not opened anew. */
  | { readonly kind: 'sessions'; readonly from: string | null }
  /**
   * Whose the old session was, when it began, in milliseconds since the Unix epoch, and why none can go on from it, if
   * none can. The way back is to the list, or to the page that it was opened over. The shell holds which session it is.
   */
  | { readonly kind: 'old'; readonly folder: string | null; readonly began: number; readonly whyNot: string | null; readonly back: 'list' | 'page' };

/** Which of the shell's pages this is, from the page's query; none on any other page. */
export function shellPage(search: string): ShellPage | undefined {
  const params = new URLSearchParams(search);
  switch (params.get('shell')) {
    case 'setup':
      return { kind: 'setup' };
    case 'starting':
      return { kind: 'starting', servers: params.get('servers') === 'yes' };
    case 'sessions':
      return { kind: 'sessions', from: params.get('from') };
    case 'old':
      return { kind: 'old', folder: params.get('folder'), began: Number(params.get('began')), whyNot: params.get('why'), back: params.get('back') === 'list' ? 'list' : 'page' };
    case 'failed':
      return { kind: 'failed', why: params.get('why') ?? 'the shell could not start its drive', again: params.get('again') !== 'no', earlier: params.get('earlier') === 'yes' };
    default:
      return undefined;
  }
}
