/**
 * What the native shell's own pages ask of it (`src-tauri/src/main.rs`), each a command granted to the `main` window
 * alone. A page names no path: the shell opens the system's folder panel, holds the folder that was picked, and decides
 * where it writes. The model server's key goes to the shell and never comes back.
 */

/** What the setup page opens with. */
export interface Kept {
  readonly folder: string | null;
  readonly endpoint: string | null;
  readonly model: string | null;
  readonly contextWindow: number | null;
  /** The server that a key is kept for, in the key's place; null when none is. */
  readonly keyFor: string | null;
  /** There is a session, or what its start came to, for Cancel to go back to. */
  readonly back: boolean;
  /** What runs now by settings written by hand, which a start from the page takes the place of. */
  readonly instead: string | null;
}

/** A model that a server lists, and its context window in tokens when the server says. */
export interface Model {
  readonly id: string;
  readonly context: number | null;
}

/** What `diet-drive models` printed: a list, or one sentence that says why there is none. */
export type Models = { readonly ok: true; readonly models: readonly Model[] } | { readonly ok: false; readonly error: string; readonly kind: string };

/** What the setup page's fields hold. */
export interface Entered {
  readonly endpoint: string;
  /** null leaves the kept key as it is; '' says that the server asks for none. */
  readonly key: string | null;
  readonly model: string;
  /** In tokens, as it was typed; '' leaves it to the session. */
  readonly contextWindow: string;
}

export interface Shell {
  readonly kept: () => Promise<Kept>;
  /** The folder picked in the system's panel; null when it was closed. */
  readonly chooseFolder: () => Promise<string | null>;
  readonly listModels: (endpoint: string, key: string | null) => Promise<Models>;
  /** Keep what was entered and start from it. False when the person would rather not lose the turn that runs. */
  readonly start: (entered: Entered) => Promise<boolean>;
  readonly openSettings: () => Promise<void>;
  readonly closeSettings: () => Promise<void>;
  readonly tryAgain: () => Promise<void>;
}

/** What the native shell exposes to its page: Tauri's IPC. Absent in a browser. */
interface Scope {
  readonly __TAURI_INTERNALS__?: { readonly invoke: (command: string, args?: unknown) => Promise<unknown> };
}

/** The shell that this page is in. In a browser there is none, and each of its commands fails with a sentence. */
export function nativeShell(scope: Scope = globalThis as Scope): Shell {
  const ask = async <T>(command: string, args?: unknown): Promise<T> => {
    const invoke = scope.__TAURI_INTERNALS__?.invoke;
    if (!invoke) throw new Error('This page works in the desktop app alone.');
    return (await invoke(command, args)) as T;
  };
  return {
    kept: () => ask('kept_setup'),
    chooseFolder: () => ask('choose_folder'),
    listModels: (endpoint, key) => ask('list_models', { endpoint, key }),
    start: (entered) => ask('start_session', entered),
    openSettings: () => ask('open_settings'),
    closeSettings: () => ask('close_settings'),
    tryAgain: () => ask('try_again'),
  };
}

/** A failed command's sentence: the shell's own is a string. */
export function sentenceOf(why: unknown): string {
  return why instanceof Error ? why.message : String(why);
}
