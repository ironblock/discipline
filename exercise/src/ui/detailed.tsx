import type { ReactNode } from 'react';

import { DEFAULT_PREFS } from './prefs.ts';
import { Preferred } from './Prefs.tsx';

/** For a test: NODE on the page that shows a session's details, which is not the one that opens. */
export const detailed = (node: ReactNode) => (
  <Preferred remember={false} initial={{ ...DEFAULT_PREFS, details: 'on' }}>
    {node}
  </Preferred>
);
