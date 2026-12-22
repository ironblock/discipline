import type { Entered, Kept, Model, Models } from '../drive/shell.ts';

/**
 * What the setup page's fields hold, and what each thing that happens does to them (`Setup.tsx` draws it). Pure, so
 * that an answer that comes late, or for a server that has been typed over, is a case in a test.
 */
export interface Fields {
  readonly folder: string | null;
  readonly endpoint: string;
  readonly key: string;
  /** The server that a key is kept for, which an empty key field stands for; null when none is, or it was removed. */
  readonly keyFor: string | null;
  readonly model: string;
  readonly contextWindow: string;
  /** What the server at `endpoint` has been asked. */
  readonly asked: Asked;
}

export type Asked =
  | { readonly state: 'not-asked' }
  /** `ask` is the one under way: an answer to an earlier one is not heard. */
  | { readonly state: 'asking'; readonly ask: symbol }
  | { readonly state: 'listed'; readonly models: readonly Model[] }
  | { readonly state: 'failed'; readonly why: string; readonly kind: string };

export const EMPTY: Fields = { folder: null, endpoint: '', key: '', keyFor: null, model: '', contextWindow: '', asked: { state: 'not-asked' } };

export type Happening =
  | { readonly kind: 'opened'; readonly kept: Kept }
  | { readonly kind: 'folder'; readonly folder: string }
  | { readonly kind: 'endpoint'; readonly endpoint: string }
  | { readonly kind: 'key'; readonly key: string }
  | { readonly kind: 'remove-key' }
  | { readonly kind: 'model'; readonly model: string }
  | { readonly kind: 'context-window'; readonly contextWindow: string }
  | { readonly kind: 'asking'; readonly ask: symbol }
  | { readonly kind: 'answered'; readonly ask: symbol; readonly said: Models };

export function fieldsAfter(now: Fields, happening: Happening): Fields {
  switch (happening.kind) {
    case 'opened': {
      const { folder, endpoint, model, contextWindow, keyFor } = happening.kept;
      return { ...EMPTY, folder, endpoint: endpoint ?? '', model: model ?? '', contextWindow: tokens(contextWindow), keyFor };
    }
    case 'folder':
      return { ...now, folder: happening.folder };
    // What a server said, it said for that address and that key.
    case 'endpoint':
      return { ...now, endpoint: happening.endpoint, asked: { state: 'not-asked' } };
    case 'key':
      return { ...now, key: happening.key, asked: { state: 'not-asked' } };
    case 'remove-key':
      return { ...now, key: '', keyFor: null, asked: { state: 'not-asked' } };
    case 'model':
      return modelled(now, happening.model);
    case 'context-window':
      return { ...now, contextWindow: happening.contextWindow };
    case 'asking':
      return { ...now, asked: { state: 'asking', ask: happening.ask } };
    case 'answered': {
      if (now.asked.state !== 'asking' || now.asked.ask !== happening.ask) return now;
      const { said } = happening;
      if (!said.ok) return { ...now, asked: { state: 'failed', why: said.kind === 'refused' ? refusedKey(now) : said.error, kind: said.kind } };
      const listed: Fields = { ...now, asked: { state: 'listed', models: said.models } };
      if (said.models.length === 0) return listed;
      // The model that is there already stays, with the window that was typed for it.
      const there = said.models.find((model) => model.id === now.model);
      if (there) return now.contextWindow === '' ? modelled(listed, there.id) : listed;
      return modelled(listed, said.models.length === 1 ? said.models[0]!.id : '');
    }
  }
}

/** A refused key's next step is a field on this page. `diet-drive`'s own sentence names a flag, for a person at a prompt. */
function refusedKey(now: Fields): string {
  const sent = now.key !== '' || keyIsHere(now);
  return `${sent ? 'The server refused the key. Type the key again.' : 'The server asks for a key. Type it in the field for the API key.'} ${GATEWAY}`;
}

/** What else may have refused: a company's gateway answers as a server without a key does. */
const GATEWAY = 'If a gateway stands in front of the server, it may want a header of its own. The app’s README says how to give one.';

/** MODEL chosen: its context window with it, when the server says one, for the person to edit. */
function modelled(now: Fields, model: string): Fields {
  const listed = now.asked.state === 'listed' ? now.asked.models.find(({ id }) => id === model) : undefined;
  return { ...now, model, ...(now.asked.state === 'listed' ? { contextWindow: tokens(listed?.context ?? null) } : {}) };
}

const tokens = (count: number | null) => (count === null ? '' : String(count));

/** The key as the shell takes it: null for the kept one, which an empty field stands for while one is kept. */
export function keyOf(fields: Fields): string | null {
  return fields.key === '' && fields.keyFor !== null ? null : fields.key;
}

/** Whether the kept key is for the server at the address in the page. The shell sends it to no other. */
export function keyIsHere({ endpoint, keyFor }: Fields): boolean {
  return keyFor !== null && URL.canParse(endpoint) && new URL(endpoint).origin === keyFor;
}

/** Whether there is something in every field that a session needs. */
export function isWhole({ folder, endpoint, model }: Fields): boolean {
  return folder !== null && endpoint.trim() !== '' && model.trim() !== '';
}

/** What the fields hold, for the shell to keep and to start from. */
export function entered(fields: Fields): Entered {
  return { endpoint: fields.endpoint, key: keyOf(fields), model: fields.model, contextWindow: fields.contextWindow };
}

/** The field that a failure is about, from the kind that `diet-drive models` gives it. */
export function fieldOf(asked: Asked): 'endpoint' | 'key' | undefined {
  if (asked.state !== 'failed') return undefined;
  if (asked.kind === 'refused') return 'key';
  return asked.kind === 'unreachable' || asked.kind === 'not-a-model-server' ? 'endpoint' : undefined;
}
