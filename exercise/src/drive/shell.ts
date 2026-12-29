import { asking } from './ipc.ts';
import type { Scope } from './ipc.ts';

/**
 * What the native shell's own pages ask of it (`src-tauri/src/main.rs`), each a command granted to the `main` window
 * alone. A page names no path: the shell opens the system's folder panel, holds the folder that was picked, and decides
 * where it writes. The model server's key goes to the shell and never comes back, and nor does the block of the MCP
 * servers, which may hold keys too.
 */

/** What the setup page opens with. */
export interface Kept {
  readonly folder: string | null;
  readonly endpoint: string | null;
  readonly model: string | null;
  readonly contextWindow: number | null;
  /** How much the model is asked to think, in the server's own words; null leaves it to the server. */
  readonly effort: string | null;
  /** The session asks the person before the model does something. */
  readonly askFirst: boolean;
  /** The server that a key is kept for, in the key's place; null when none is. */
  readonly keyFor: string | null;
  /** The names of the MCP servers that are kept, in the place of their block. One that is off is not among them. */
  readonly servers: readonly string[];
  /** Why the file of those servers cannot be read, as a sentence that names it. No session starts then, and nothing is kept in it. */
  readonly serversUnread: string | null;
  /** There is a session, or what its start came to, for Cancel to go back to. */
  readonly back: boolean;
  /** What runs now by settings written by hand, which a start from the page takes the place of. */
  readonly instead: string | null;
}

/**
 * An MCP server that a file of the project names. The person can add one that is a `program`. No session starts one that is
 * reached over the `network`, nor one whose block is `unread`, since a part of it is something else than it has to be. Each text of the file is told as far as it
 * can be shown: what cannot be seen has a code in its place, and `cut` says how many characters were too many.
 */
export interface RecommendedServer {
  readonly name: string;
  /** The file, by its path in the project folder, and the digest of its text. What is added is taken from that text alone. */
  readonly file: string;
  readonly digest: string;
  /** The digests of the other files that name the very same server. */
  readonly copies: readonly string[];
  readonly kind: 'program' | 'network' | 'unread';
  /** The program with its arguments. For one over the network, the block to paste that starts a program in its place. */
  readonly runs: string;
  /** The folder that it starts in, when it names one. */
  readonly folder: string | null;
  /** The names of the values in its environment; '' for none. The values may be keys. */
  readonly values: string;
  /** The names of the headers that one over the network is asked with, which the block to paste leaves out; '' for none. */
  readonly headers: string;
  readonly cut: number;
  /**
   * What a person has to write in its block when they paste it, since a pasted block stays as it is: `"cwd": "…"` in full,
   * where the file has a relative one, and the full path of the project, where `${workspaceFolder}` stands elsewhere.
   */
  readonly cwd: string | null;
  readonly project: string | null;
  /** The person has another server of this name, which it would take the place of. */
  readonly replaces: boolean;
}

/** What the files of the project recommend that the person has neither added nor said "Not now" to. */
export interface Recommended {
  readonly servers: readonly RecommendedServer[];
  /** How many more they name that the page is not told of. */
  readonly more: number;
  /** A sentence for each file that may name servers and that the app cannot read. */
  readonly unread: readonly string[];
}

/** The servers of the project that the person has added, each by its name, with the digest of the text that it was shown from. */
export type Added = Readonly<Record<string, string>>;

/** A model that a server lists, and its context window in tokens when the server says. */
export interface Model {
  readonly id: string;
  readonly context: number | null;
}

/** The same, and the window that a session takes when the person names none: the server's up to the default, or an assumed one. */
export interface Offered extends Model {
  readonly session: number;
}

/** What `diet-drive models` printed: a list, or one sentence that says why there is none. */
export type Models = { readonly ok: true; readonly models: readonly Offered[] } | { readonly ok: false; readonly error: string; readonly kind: string };

/**
 * An MCP server as a try of it left it: the tools that it offers, by the names that it gives them for a person, with about
 * how many tokens they add to every request, or why it did not start, with the last lines that it wrote to its standard error.
 */
export type TriedServer = ({ readonly name: string; readonly titles: readonly string[]; readonly tools_tokens: number } | { readonly name: string; readonly failed: string; readonly said?: string }) & {
  /** Where its block still has a placeholder, which nothing fills in: `env.NAME` for a value of its environment, `args`, `command` or `cwd`. */
  readonly unfilled?: readonly string[];
};

/**
 * What `diet-drive mcp-tools` printed: each server of the block, or one sentence that says why there is none, with
 * where the text stops being JSON, in UTF-16 units. `late` names the servers that had not listed their tools when the
 * waiting ended. With a context window it says how many tokens of tools that has room for, and a sentence when these are
 * more, with which no session starts.
 */
export type Tried =
  | { readonly ok: true; readonly servers: readonly TriedServer[]; readonly late?: readonly string[]; readonly room?: number; readonly crowded?: string }
  | { readonly ok: false; readonly error: string; readonly at?: number };

/** What the setup page's fields hold. */
export interface Entered {
  readonly endpoint: string;
  /** null leaves the kept key as it is; '' says that the server asks for none. */
  readonly key: string | null;
  readonly model: string;
  /** In tokens, as it was typed; '' leaves it to the session, which then says itself who gave the number. */
  readonly contextWindow: string;
  /** '' leaves it to the server. */
  readonly effort: string;
  readonly askFirst: boolean;
  /** A block of MCP servers as it was pasted, to be kept beside the others; '' when none was. */
  readonly servers: string;
  /** The kept servers that go, by their names. */
  readonly removed: readonly string[];
  /** The servers of the project that come, to be kept with the others. */
  readonly added?: Added;
  /** The servers of that block which this session is started without: it would wait for each of them again. */
  readonly without?: readonly string[];
}

/** A kept session, as the list shows it. */
export interface KeptSession {
  /** The shell's name for it, which is what the page gives back. */
  readonly id: string;
  /** The project folder that it worked in; null when its log does not say. */
  readonly folder: string | null;
  /** When it began, in milliseconds since the Unix epoch. */
  readonly began: number;
  readonly model: string;
  readonly turns: number;
  /** The first words of its first ask; null when nothing was asked. */
  readonly ask: string | null;
  /** When the session began that this one goes on from; null when it goes on from none. */
  readonly from: number | null;
  /** Why no session can go on from it, as a sentence; null when one can. */
  readonly whyNot: string | null;
  /** It is the session that runs now. */
  readonly running: boolean;
}

export interface Shell {
  readonly kept: () => Promise<Kept>;
  /** The folder picked in the system's panel; null when it was closed. */
  readonly chooseFolder: () => Promise<string | null>;
  /** The MCP servers that the chosen folder recommends. Reading them starts none and keeps none. */
  readonly recommended: () => Promise<Recommended>;
  /** The names alone, for the project of the session on this page. */
  readonly recommendedNames: () => Promise<readonly string[]>;
  /** Do not ask again about the files whose texts have these digests. */
  readonly declineServers: (digests: readonly string[]) => Promise<void>;
  readonly listModels: (endpoint: string, key: string | null) => Promise<Models>;
  /**
   * Start once, for the chosen folder, each server that a start with these would have, and end it: what each offers, beside
   * a window as it was typed. It waits until each has listed its tools or has ended, for ten minutes at most.
   */
  readonly tryServers: (servers: string, removed: readonly string[], added: Added, contextWindow: string) => Promise<Tried>;
  /** Wait no longer for the servers that are tried. Once they are gone, `tryServers` answers with what came of them by then. */
  readonly stopTrying: () => Promise<void>;
  /** Keep what was entered and start from it. False when the person would rather not lose the turn that runs. */
  readonly start: (entered: Entered) => Promise<boolean>;
  readonly openSettings: () => Promise<void>;
  readonly tryAgain: () => Promise<void>;
  /** One page back: from an old session to the list, and else to the session. */
  readonly goBack: () => Promise<void>;
  /** Show the list of the kept sessions, as the menu does. The page that asks is told nothing of them. */
  readonly openSessions: () => Promise<void>;
  /** The kept sessions, newest first. */
  readonly sessions: () => Promise<readonly KeptSession[]>;
  /** Open one of them to read, by its `id`. */
  readonly read: (id: string) => Promise<void>;
  /** Open its folder in the Finder. */
  readonly showFolder: (id: string) => Promise<void>;
  /**
   * Start a session that goes on from one of them, by its `id`, or, with null, from the old session that the window
   * shows. False when the person would rather not lose the turn that runs.
   */
  readonly goOn: (id: string | null) => Promise<boolean>;
  /** Open the session that the one on this page goes on from, to read. The page names none. */
  readonly readEarlier: () => Promise<void>;
  /** The log of the old session that the window shows, and a picture of it by its digest. The page names no session. */
  readonly oldLog: () => Promise<ArrayBuffer>;
  readonly oldFile: (sha256: string) => Promise<ArrayBuffer>;
}

/** The shell that this page is in. In a browser there is none, and each of its commands fails with a sentence. */
export function nativeShell(scope: Scope = globalThis as Scope): Shell {
  const ask = async <T>(command: string, args?: unknown): Promise<T> => {
    const shell = asking(scope);
    if (!shell) throw new Error('This page works in the desktop app alone.');
    return (await shell(command, args)) as T;
  };
  return {
    kept: () => ask('kept_setup'),
    chooseFolder: () => ask('choose_folder'),
    recommended: () => ask('recommended_servers'),
    recommendedNames: () => ask('recommended_names'),
    declineServers: (digests) => ask('decline_servers', { digests }),
    listModels: (endpoint, key) => ask('list_models', { endpoint, key }),
    tryServers: (servers, removed, added, contextWindow) => ask('try_servers', { servers, removed, added, contextWindow }),
    stopTrying: () => ask('stop_trying'),
    start: (entered) => ask('start_session', entered),
    openSettings: () => ask('open_settings'),
    tryAgain: () => ask('try_again'),
    goBack: () => ask('go_back'),
    openSessions: () => ask('open_sessions'),
    sessions: () => ask('list_sessions'),
    read: (id) => ask('read_session', { id }),
    showFolder: (id) => ask('show_session', { id }),
    goOn: (id) => ask('go_on', { id }),
    readEarlier: () => ask('read_earlier'),
    oldLog: () => ask('old_log'),
    oldFile: (sha256) => ask('old_file', { sha256 }),
  };
}

/**
 * What opens the list of the kept sessions, for a session's page: the shell says in the page's query that something is
 * kept (`sessions=yes`). None in a browser, whatever its address says.
 */
export function toSessions(search: string, scope: Scope = globalThis as Scope): (() => Promise<void>) | undefined {
  const kept = new URLSearchParams(search).get('sessions') === 'yes';
  return kept && asking(scope) ? () => nativeShell(scope).openSessions() : undefined;
}

/** A failed command's sentence: the shell's own is a string. */
export function sentenceOf(why: unknown): string {
  return why instanceof Error ? why.message : String(why);
}
