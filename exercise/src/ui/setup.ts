import type { Added, Entered, Kept, Models, Offered, Recommended, RecommendedServer, Tried } from '../drive/shell.ts';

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
  /** The session asks the person before the model does something. */
  readonly askFirst: boolean;
  /** What the server at `endpoint` has been asked. */
  readonly asked: Asked;
  /** A block of MCP servers as it was typed or pasted, which adds to the kept ones. */
  readonly servers: string;
  /** The names of the servers that are kept, and of those that were removed on this page. */
  readonly keptServers: readonly string[];
  readonly removed: readonly string[];
  /** What the files of that folder recommend, and the servers of it that the person has added on this page. */
  readonly recommended: Recommended;
  readonly added: readonly RecommendedServer[];
  /** What came of a try of all of them, in that folder and beside that window. */
  readonly tried: Trying;
}

export type Asked =
  | { readonly state: 'not-asked' }
  /** `ask` is the one under way: an answer to an earlier one is not heard. */
  | { readonly state: 'asking'; readonly ask: symbol }
  | { readonly state: 'listed'; readonly models: readonly Offered[] }
  | { readonly state: 'failed'; readonly why: string; readonly kind: string };

export type Trying =
  | { readonly state: 'not-tried' }
  /**
   * `ask` is the try under way: what an earlier one says is not heard. It `waits` until the servers of the one before it are
   * gone, and `runs` then, until the person stops it. It `ends` once those that had not answered are gone.
   */
  | { readonly state: 'trying'; readonly ask: symbol; readonly at: 'waits' | 'runs' | 'ends' }
  | { readonly state: 'tried'; readonly said: Tried };

const NOTHING: Recommended = { servers: [], more: 0, unread: [] };

export const EMPTY: Fields = {
  folder: null,
  endpoint: '',
  key: '',
  keyFor: null,
  model: '',
  contextWindow: '',
  typed: false,
  effort: '',
  askFirst: false,
  asked: { state: 'not-asked' },
  servers: '',
  keptServers: [],
  removed: [],
  recommended: NOTHING,
  added: [],
  tried: { state: 'not-tried' },
};

export type Happening =
  | { readonly kind: 'opened'; readonly kept: Kept }
  | { readonly kind: 'folder'; readonly folder: string }
  | { readonly kind: 'endpoint'; readonly endpoint: string }
  | { readonly kind: 'key'; readonly key: string }
  | { readonly kind: 'remove-key' }
  | { readonly kind: 'model'; readonly model: string }
  | { readonly kind: 'context-window'; readonly contextWindow: string }
  | { readonly kind: 'effort'; readonly effort: string }
  | { readonly kind: 'ask-first'; readonly askFirst: boolean }
  | { readonly kind: 'asking'; readonly ask: symbol }
  | { readonly kind: 'answered'; readonly ask: symbol; readonly said: Models }
  | { readonly kind: 'servers'; readonly servers: string }
  | { readonly kind: 'remove-server'; readonly name: string }
  /** `folder` is the one that was looked in. */
  | { readonly kind: 'recommended'; readonly folder: string; readonly said: Recommended }
  | { readonly kind: 'add-server'; readonly server: RecommendedServer }
  /** None of those that are still offered. */
  | { readonly kind: 'decline-servers' }
  | { readonly kind: 'trying'; readonly ask: symbol }
  | { readonly kind: 'try-runs' }
  | { readonly kind: 'stop-trying' }
  /** `beside` is the window that the try was for. */
  | { readonly kind: 'tried'; readonly ask: symbol; readonly said: Tried; readonly beside: string };

/**
 * NOW after HAPPENING. A try of the servers was for a block, a folder and a window, and says nothing of another. One that
 * runs goes on beside another window, since a person may be signing in: its answer says nothing of the room then.
 */
export function fieldsAfter(now: Fields, happening: Happening): Fields {
  const next = changed(now, happening);
  const same = next.servers === now.servers && next.keptServers === now.keptServers && next.added === now.added && next.folder === now.folder && (next.contextWindow === now.contextWindow || next.tried.state === 'trying');
  return same ? next : { ...next, tried: { state: 'not-tried' } };
}

function changed(now: Fields, happening: Happening): Fields {
  switch (happening.kind) {
    case 'opened': {
      const { folder, endpoint, model, contextWindow, effort, askFirst, keyFor, servers } = happening.kept;
      return {
        ...EMPTY,
        folder,
        endpoint: endpoint ?? '',
        model: model ?? '',
        contextWindow: tokens(contextWindow),
        typed: contextWindow !== null,
        effort: effort ?? '',
        askFirst,
        keyFor,
        keptServers: servers,
      };
    }
    // What was added came from the files of the folder before.
    case 'folder':
      return { ...now, folder: happening.folder, recommended: NOTHING, added: EMPTY.added };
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
    case 'ask-first':
      return { ...now, askFirst: happening.askFirst };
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
    case 'servers':
      return { ...now, servers: happening.servers };
    case 'recommended':
      return happening.folder === now.folder ? { ...now, recommended: happening.said } : now;
    case 'add-server':
      return { ...now, added: [...now.added.filter(({ name }) => name !== happening.server.name), happening.server] };
    case 'decline-servers':
      return { ...now, recommended: { ...NOTHING, unread: now.recommended.unread } };
    case 'remove-server':
      // One that was added goes first, and leaves the kept one whose place it took.
      if (now.added.some(({ name }) => name === happening.name)) return { ...now, added: now.added.filter(({ name }) => name !== happening.name) };
      return { ...now, keptServers: now.keptServers.filter((name) => name !== happening.name), removed: [...now.removed, happening.name] };
    case 'trying':
      return { ...now, tried: { state: 'trying', ask: happening.ask, at: 'waits' } };
    case 'try-runs':
    case 'stop-trying':
      return now.tried.state === 'trying' ? { ...now, tried: { ...now.tried, at: happening.kind === 'try-runs' ? 'runs' : 'ends' } } : now;
    case 'tried':
      if (now.tried.state !== 'trying' || now.tried.ask !== happening.ask) return now;
      return { ...now, tried: { state: 'tried', said: happening.beside === now.contextWindow ? happening.said : ofNoWindow(happening.said) } };
  }
}

/** What a try SAID, without what holds for its window alone. A session with too many tools for another one does not start, and says so. */
function ofNoWindow(said: Tried): Tried {
  return said.ok ? { ok: true, servers: said.servers, ...(said.late ? { late: said.late } : {}) } : said;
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

/** Whether the session is to start with any MCP server. */
export function hasServers(fields: Fields): boolean {
  return fields.servers.trim() !== '' || ownServers(fields).length > 0;
}

/** The names of the person's own servers: those that are kept, and those that they have added on this page. */
export function ownServers({ keptServers, added }: Fields): readonly string[] {
  return [...new Set([...keptServers, ...added.map(({ name }) => name)])];
}

/** The servers that the project recommends and that the person has not added yet. */
export function offers({ recommended, added }: Fields): readonly RecommendedServer[] {
  return recommended.servers.filter((server) => !added.includes(server));
}

/** The servers that were added, as the shell takes them. */
export function addedOf({ added }: Fields): Added {
  return Object.fromEntries(added.map(({ name, digest }) => [name, digest]));
}

/** How many names stand in a sentence. */
const NAMED = 3;

/** That the project recommends the MCP servers of these NAMES. Nothing of what the project holds is said but the names. */
export function recommends(names: readonly string[]): string {
  const more = names.length - NAMED;
  const said = more > 1 ? [...names.slice(0, NAMED), `${more} more`] : names;
  return `This project recommends the MCP ${names.length === 1 ? 'server' : 'servers'} ${new Intl.ListFormat('en').format(said)}.`;
}

/** Whether a session can start with the servers as a try left them. One that does not start takes nothing with it. */
export function canStart(tried: Trying): boolean {
  return tried.state === 'tried' && tried.said.ok && tried.said.crowded === undefined;
}

/** Whether a person should see what came of the try before a session takes its place: a server did not start, or has a value that nothing fills in. */
export function worthSeeing(tried: Trying): boolean {
  return tried.state === 'tried' && tried.said.ok && tried.said.servers.some((server) => 'failed' in server || server.unfilled !== undefined);
}

/** That nothing fills in the placeholder in a server's block, as another tool may do, and where in the block it stands: at each of PLACES. */
export function unfilledSays(places: readonly string[]): string {
  const at = new Intl.ListFormat('en').format(places.map((place) => `\`${place}\``));
  const [has, fills] = places.length === 1 ? ['a placeholder', 'it in here, so write the value itself there'] : ['placeholders', 'them in here, so write the values themselves there'];
  return `Its block still has ${has} in ${at}. Nothing fills ${fills}.`;
}

/** Whether the kept key is for the server at the address in the page. The shell sends it to no other. */
export function keyIsHere({ endpoint, keyFor }: Fields): boolean {
  return keyFor !== null && URL.canParse(endpoint) && new URL(endpoint).origin === keyFor;
}

/** Whether there is something in every field that a session needs. */
export function isWhole({ folder, endpoint, model }: Fields): boolean {
  return folder !== null && endpoint.trim() !== '' && model.trim() !== '';
}

/** Whether a start from NOW is the one that was pressed at THEN: on the same server with the same key, for the same model and the same window. */
export function isSameStart(then: Fields, now: Fields): boolean {
  return now.endpoint === then.endpoint && keyOf(now) === keyOf(then) && now.model === then.model && now.contextWindow === then.contextWindow;
}

/**
 * What the fields hold, for the shell to keep and to start from. A window that the page filled in is not the person's
 * word, so it is not passed as one: the session takes its own.
 */
export function entered(fields: Fields): Entered {
  const { endpoint, model, contextWindow, effort, askFirst, servers, removed } = fields;
  const late = fields.tried.state === 'tried' && fields.tried.said.ok ? fields.tried.said.late : undefined;
  return { endpoint, key: keyOf(fields), model, contextWindow: byHand(fields) ? contextWindow : '', effort, askFirst, servers, removed, ...(fields.added.length > 0 ? { added: addedOf(fields) } : {}), ...(late ? { without: late } : {}) };
}

/** The field that a failure is about, from the kind that `diet-drive models` gives it. */
export function fieldOf(asked: Asked): 'endpoint' | 'key' | undefined {
  if (asked.state !== 'failed') return undefined;
  if (asked.kind === 'refused') return 'key';
  return asked.kind === 'unreachable' || asked.kind === 'not-a-model-server' ? 'endpoint' : undefined;
}
