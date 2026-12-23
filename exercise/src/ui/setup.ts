import type { Entered, Kept, Models, Offered } from '../drive/shell.ts';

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
  /** The person typed what is in that field. Else the page filled it in from what the server at `endpoint` said. */
  readonly typed: boolean;
  /** The level of effort that the model is asked for; '' leaves it to the server. */
  readonly effort: string;
  /** What the server at `endpoint` has been asked. */
  readonly asked: Asked;
}

export type Asked =
  | { readonly state: 'not-asked' }
  /** `ask` is the one under way: an answer to an earlier one is not heard. */
  | { readonly state: 'asking'; readonly ask: symbol }
  | { readonly state: 'listed'; readonly models: readonly Offered[] }
  | { readonly state: 'failed'; readonly why: string; readonly kind: string };

export const EMPTY: Fields = { folder: null, endpoint: '', key: '', keyFor: null, model: '', contextWindow: '', typed: false, effort: '', asked: { state: 'not-asked' } };

export type Happening =
  | { readonly kind: 'opened'; readonly kept: Kept }
  | { readonly kind: 'folder'; readonly folder: string }
  | { readonly kind: 'endpoint'; readonly endpoint: string }
  | { readonly kind: 'key'; readonly key: string }
  | { readonly kind: 'remove-key' }
  | { readonly kind: 'model'; readonly model: string }
  | { readonly kind: 'context-window'; readonly contextWindow: string }
  | { readonly kind: 'effort'; readonly effort: string }
  | { readonly kind: 'asking'; readonly ask: symbol }
  | { readonly kind: 'answered'; readonly ask: symbol; readonly said: Models };

export function fieldsAfter(now: Fields, happening: Happening): Fields {
  switch (happening.kind) {
    case 'opened': {
      const { folder, endpoint, model, contextWindow, effort, keyFor } = happening.kept;
      return { ...EMPTY, folder, endpoint: endpoint ?? '', model: model ?? '', contextWindow: tokens(contextWindow), typed: contextWindow !== null, effort: effort ?? '', keyFor };
    }
    case 'folder':
      return { ...now, folder: happening.folder };
    // What a server said, it said for that address and that key.
    case 'endpoint':
      return { ...unsaid(now), endpoint: happening.endpoint };
    case 'key':
      return { ...unsaid(now), key: happening.key };
    case 'remove-key':
      return { ...unsaid(now), key: '', keyFor: null };
    case 'model':
      return modelled(now, happening.model);
    case 'context-window':
      return { ...now, contextWindow: happening.contextWindow, typed: true };
    case 'effort':
      return { ...now, effort: happening.effort };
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
      if (there) return byHand(now) ? listed : modelled(listed, there.id);
      return modelled(listed, said.models.length === 1 ? said.models[0]!.id : '');
    }
  }
}

/** NOW with nothing that a server said. */
const unsaid = (now: Fields): Fields => ({ ...now, asked: { state: 'not-asked' }, ...(byHand(now) ? {} : { contextWindow: '' }) });

/** Whether the person gives the window: what they typed is still in the field. */
export const byHand = ({ typed, contextWindow }: Fields) => typed && contextWindow.trim() !== '';

/** A refused key's next step is a field on this page. `diet-drive`'s own sentence names a flag, for a person at a prompt. */
function refusedKey(now: Fields): string {
  const sent = now.key !== '' || keyIsHere(now);
  return `${sent ? 'The server refused the key. Type the key again.' : 'The server asks for a key. Type it in the field for the API key.'} ${GATEWAY}`;
}

/** What else may have refused: a company's gateway answers as a server without a key does. */
const GATEWAY = 'If a gateway stands in front of the server, it may want a header of its own. The app’s README says how to give one.';

/** MODEL chosen: with it the context window that a session takes, for the person to edit. */
function modelled(now: Fields, model: string): Fields {
  const chosen = { ...now, model };
  return now.asked.state === 'listed' ? { ...chosen, contextWindow: tokens(offered(chosen)?.session ?? null), typed: false } : chosen;
}

/** The model in the fields as the server lists it, when it does. */
export function offered({ asked, model }: Fields): Offered | undefined {
  return asked.state === 'listed' ? asked.models.find(({ id }) => id === model) : undefined;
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

/**
 * What the fields hold, for the shell to keep and to start from. A window that the page filled in is not the person's
 * word, so it is not passed as one: the session takes its own.
 */
export function entered(fields: Fields): Entered {
  const { endpoint, model, contextWindow, effort } = fields;
  return { endpoint, key: keyOf(fields), model, contextWindow: byHand(fields) ? contextWindow : '', effort };
}

/** The field that a failure is about, from the kind that `diet-drive models` gives it. */
export function fieldOf(asked: Asked): 'endpoint' | 'key' | undefined {
  if (asked.state !== 'failed') return undefined;
  if (asked.kind === 'refused') return 'key';
  return asked.kind === 'unreachable' || asked.kind === 'not-a-model-server' ? 'endpoint' : undefined;
}
