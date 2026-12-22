/**
 * The native shell's own pages, while the window has no session on it (`ui/ShellPages.tsx`). The shell opens the window
 * on `?shell=setup` when nothing says what to drive, and else at once on `?shell=starting` (the app audit, finding 6),
 * then on the drive's page. A start that fails, or a sidecar that stops by itself, sends it to `?shell=failed&why=…`,
 * with `again=no` when the start may not be made once more. A browser never sees them, and a page with a drive is none
 * of these.
 */

export type ShellPage = { readonly kind: 'setup' } | { readonly kind: 'starting' } | { readonly kind: 'failed'; readonly why: string; readonly again: boolean };

/** Which of the shell's pages this is, from the page's query; none on any other page. */
export function shellPage(search: string): ShellPage | undefined {
  const params = new URLSearchParams(search);
  switch (params.get('shell')) {
    case 'setup':
      return { kind: 'setup' };
    case 'starting':
      return { kind: 'starting' };
    case 'failed':
      return { kind: 'failed', why: params.get('why') ?? 'the shell could not start its drive', again: params.get('again') !== 'no' };
    default:
      return undefined;
  }
}
