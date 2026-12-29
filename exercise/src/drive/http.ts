/**
 * The drive, served: a `DriveTransport` against `diet`'s session over HTTP
 * (`diet/src/drive/serve.rs`, #128; the binary is I5, `diet-drive serve`).
 *
 *   GET  /events?from=<seq>   the log from `seq`, then its tail, as server-sent
 *                             events: `id: <opened>-<seq>`, one v0 line per
 *                             `data:`. A resume (`Last-Event-ID`) naming
 *                             another process's log is refused 410.
 *   POST /commands            one command, JSON: `{"kind": "ask", "text"}`,
 *                             `{"kind": "cancel", "turn"}`, `{"kind":
 *                             "declare-meditation"}`, `{"kind": "end"}`. A refusal is
 *                             409 `{"refused": <tag>}`, and logged.
 *   GET  /files/<sha256>      a file the log names, its bytes; 404 naming the
 *                             digest when it has none (#372, 5976915436). The
 *                             page checks the bytes (`files.ts`).
 *   GET  /paths?like=<text>   the project's files and folders like the text, the
 *                             best first: `{"paths": [<path>, ...]}`, with
 *                             `missing` when files may be missing: `reading` or
 *                             `cut`; 404 in a session with no project folder,
 *                             500 with the `reason` when they could not be
 *                             listed.
 *   GET  /slash-commands      a person's own commands, as their files say now:
 *                             `{"commands": [{name, description?, text, from}],
 *                             "left_out": [{file, reason}]}`.
 *   GET  /wrap-preview/<seq>  what a wrap of that line's result has the server
 *                             read again (#1035), `{"tokens"}`; 404 when no
 *                             wrap of it would be taken.
 *   POST /files               the operator's PNG, raw, `Content-Type: image/png`:
 *                             200 `{"sha256", "bytes"}`, 400 when it is not a
 *                             PNG, 413 over the cap, 415 for another type. An
 *                             ask names it after by digest, `"files": [<sha>]`;
 *                             one it cannot attach is 400 `{"unattachable":
 *                             {path, check, reason}}`, nothing logged. A word
 *                             of the ask that ends in `.png` and names no file
 *                             is in its answer, `"no_such_file": [<word>]`.
 *   GET  /models              the models the session's server lists (#1182), what `diet-drive models` prints:
 *                             `{"ok": true, "models": [{"id", "context", "session"}]}`, or `{"ok": false, "error"}`. 404 where
 *                             the session keeps the model it started with.
 *   POST /approve             the operator's answer to the call waiting on them,
 *                             `{"call": <id>, "scope": "once" | "session" |
 *                             "decline"}`: 204, or 409
 *                             `{"refused": "nothing-waiting" | "stale"}`.
 *
 * Beside the log's lines `/events` carries two named events, never logged and
 * with no `id:` (ruled on #389, 5982826097): `waiting`, the call that waits on
 * the operator (`Prompt`), sent again after the history on every connect while
 * it waits; and `answered` `{request, id}`, when it is decided, sent again on
 * every connect for the last one. The prompt is also over on this page's own
 * `/approve` ack, and on the call's `tool_call` line.
 *
 * The page reaches it same-origin: in development Vite proxies every route here
 * (`vite.config.ts`, `DIET_DRIVE`), and `diet` is started with
 * `--allow-origin` naming the page's origin, whose host it then accepts as
 * the `Host` a proxy forwards.
 *
 * FINDING 17 (#117): an `EventSource` never exposes a status, so a closed
 * one cannot tell a restarted drive (410) from a refused page (403), a
 * missing credential (401) or a drive that is down. On close, one fetch of
 * the same resume learns the status: 410 rebuilds -- the log starts over
 * from 0, a new session -- and anything else is shown to the author, why
 * and all, never retried blind.
 */

import type { IdleGapBody } from '../session/gap.ts';
import type { LogLine } from './log.ts';
import type { Ack, AsksFirst, Command, DriveTransport, Link, Paths, Prompt, SlashCommands, Uploaded } from './transport.ts';
import type { FileAnswer } from './files.ts';
import type { Model, Models } from './shell.ts';

/** What the transport needs from the browser: injectable, so a test can stand in for the server. */
export interface Web {
  readonly EventSource: new (url: string) => EventSourceLike;
  readonly fetch: (url: string, init?: RequestInit) => Promise<Response>;
}

/** The part of `EventSource` used here. */
export interface EventSourceLike {
  readonly readyState: number;
  onopen: ((event: Event) => void) | null;
  onmessage: ((event: MessageEvent<string>) => void) | null;
  onerror: ((event: Event) => void) | null;
  /** A named event's listener: `waiting` and `answered` (#389), and `skipped`. */
  addEventListener(type: string, listener: (event: MessageEvent<string>) => void): void;
  close(): void;
}

const CONNECTING = 0;
const CLOSED = 2;
/** Resumes after a probe answered 200, in a row, before the stream is called lost. */
const MAX_RETRIES = 3;
/** A lost link's first wait before it asks again, and the most any wait grows to (the app audit, finding 4). */
const FIRST_BACKOFF_MS = 1_000;
const MAX_BACKOFF_MS = 30_000;
/** How long the browser retries a stream before the transport asks why (finding 4). */
const SLOW_MS = 10_000;

/** What stands beside the tag of an `asks-first` ({@link AsksFirst}), as `stands_in_the_way` of `diet/src/drive/serve.rs` writes it. */
interface Asked {
  readonly by_command?: readonly string[];
  readonly left?: Extract<AsksFirst, { readonly left: unknown }>['left'];
  readonly all_stay?: string;
  readonly more?: number;
}

function asksFirst({ by_command: byCommand, left, all_stay: allStay, more = 0 }: Asked): AsksFirst | undefined {
  if (byCommand) return { byCommand, more };
  return left && { left, more, ...(allStay !== undefined ? { allStay } : {}) };
}

/** Why a closed stream is closed, from the status its resume was answered with. */
export function whyClosed(status: number | undefined): string {
  switch (status) {
    case undefined:
      return 'the drive cannot be reached';
    case 401:
      return 'the drive asks for credentials (401): start the surface with DIET_DRIVE_AUTH_FILE naming serve’s --auth-file, or name that file as auth_file in the desktop app’s settings.json';
    case 403:
      return "the drive refused this page: its origin or host is not allowed (start diet with --allow-origin naming this page's origin) (403)";
    case 404:
      return 'nothing serves a session here (404)';
    case 503:
      return 'the drive is at its connection limit, or down (503)';
    default:
      return `the drive answered ${status}`;
  }
}

export class HttpTransport implements DriveTransport {
  readonly #base: string;
  readonly #web: Web;

  readonly #log: LogLine[] = [];
  /** The next seq the stream owes: past every line held, and every line serve declared it left out (`skipped`). */
  #next = 0;
  readonly #listeners = new Set<(line: LogLine) => void>();
  readonly #watchers = new Set<(link: Link, why?: string) => void>();
  readonly #prompts = new Set<(prompt: Prompt | undefined) => void>();
  #prompt: Prompt | undefined;
  #source: EventSourceLike | undefined;
  /** The last event id seen, `<opened>-<seq>`: what a resume names. */
  #lastId: string | undefined;
  /** The session this log is: its `opened`, from its first line. */
  #opened: number | undefined;
  /** Resumes in a row that received nothing: a stream the probe says is fine but will not stay open is lost, not retried forever. */
  #retries = 0;
  #link: Link = 'reconnecting';
  #why: string | undefined;
  /** Bumped by `close()`: a probe begun before it does nothing after. */
  #epoch = 0;
  /** The next probe of a lost link (the app audit, finding 4), and how long the one before waited: it doubles to a cap. */
  #again: ReturnType<typeof setTimeout> | undefined;
  #backoff = 0;
  /** The probe that says why the browser's own retry has gone on this long. */
  #slow: ReturnType<typeof setTimeout> | undefined;

  constructor(base = '', web: Web = { EventSource: globalThis.EventSource, fetch: globalThis.fetch.bind(globalThis) }) {
    // Routes join under a named drive's base, or stay relative to the page when none is named (#716): never root-absolute.
    this.#base = base === '' || base.endsWith('/') ? base : `${base}/`;
    this.#web = web;
  }

  subscribe(listener: (line: LogLine) => void): () => void {
    for (const line of this.#log) listener(line);
    this.#listeners.add(listener);
    if (!this.#source) this.#connect();
    return () => this.#listeners.delete(listener);
  }

  /** A tool call's file by its digest: unchecked bytes, or why there are none. */
  readonly file = async (sha256: string, signal?: AbortSignal): Promise<FileAnswer> => {
    if (!/^[0-9a-f]{64}$/.test(sha256)) return { kind: 'not-found' };
    let reply: Response;
    try {
      reply = await this.#web.fetch(`${this.#base}files/${sha256}`, signal ? { signal } : undefined);
    } catch {
      return { kind: 'unreachable', why: whyClosed(undefined) };
    }
    if (reply.status === 404) return { kind: 'not-found' };
    if (!reply.ok) return { kind: 'unreachable', why: whyClosed(reply.status) };
    return { kind: 'bytes', bytes: new Uint8Array(await reply.arrayBuffer()) };
  };

  /** The project's files and folders like TYPED, or why they could not be listed (`GET /paths`). */
  readonly paths = async (typed: string, signal?: AbortSignal): Promise<Paths | undefined> => {
    // An accent is one letter or two: a file's name holds it as whoever named the file did, so it is sought as both.
    const forms = [...new Set([typed.normalize('NFC'), typed.normalize('NFD')])];
    try {
      const reply = await this.#web.fetch(`${this.#base}paths?${forms.map((form) => `like=${encodeURIComponent(form)}`).join('&')}`, signal ? { signal } : undefined);
      const said = (await reply.json()) as { readonly paths?: unknown; readonly missing?: unknown; readonly reason?: unknown };
      if (Array.isArray(said.paths)) return { paths: said.paths.map(String), ...(said.missing === 'reading' || said.missing === 'cut' ? { missing: said.missing } : {}) };
      return typeof said.reason === 'string' ? { why: said.reason } : undefined;
    } catch {
      return undefined;
    }
  };

  /** The person's own slash commands (`GET /slash-commands`). */
  readonly slashCommands = async (signal?: AbortSignal): Promise<SlashCommands | undefined> => {
    try {
      const reply = await this.#web.fetch(`${this.#base}slash-commands`, signal ? { signal } : undefined);
      const said = (await reply.json()) as Partial<SlashCommands>;
      return said.commands && said.left_out ? { commands: said.commands, left_out: said.left_out } : undefined;
    } catch {
      return undefined;
    }
  };

  /** What a wrap of the result of the line CALL has the server read again, in tokens (`GET /wrap-preview/<seq>`). */
  readonly wrapPreview = async (call: number): Promise<number | undefined> => {
    try {
      const said = (await (await this.#web.fetch(`${this.#base}wrap-preview/${call}`)).json()) as { readonly tokens?: unknown };
      return typeof said.tokens === 'number' ? said.tokens : undefined;
    } catch {
      return undefined;
    }
  };

  /** The operator's PNG, sent ahead of the ask that names it (`POST /files`). */
  async upload(bytes: Uint8Array, signal?: AbortSignal): Promise<Uploaded> {
    let reply: Response;
    try {
      reply = await this.#web.fetch(`${this.#base}files`, { method: 'POST', headers: { 'Content-Type': 'image/png' }, body: bytes as Uint8Array<ArrayBuffer>, ...(signal ? { signal } : {}) });
    } catch {
      return { ok: false, refused: 'unreachable' };
    }
    if (reply.status === 400 || reply.status === 415) return { ok: false, refused: 'not-a-png' };
    if (reply.status === 413) return { ok: false, refused: 'too-large' };
    const said = (await reply.json().catch(() => ({}))) as { readonly sha256?: unknown; readonly bytes?: unknown; readonly check?: unknown };
    // The drive could not keep it, and says why.
    if (!reply.ok) return { ok: false, refused: typeof said.check === 'string' ? said.check : `http-${reply.status}` };
    return typeof said.sha256 === 'string' && typeof said.bytes === 'number' ? { ok: true, sha256: said.sha256, bytes: said.bytes } : { ok: false, refused: 'http-200' };
  }

  /** The server's models, each once; none when it has no list to give, or there is no asking for one. */
  async models(): Promise<readonly Model[]> {
    try {
      const reply = await this.#web.fetch(`${this.#base}models`);
      const said = (await reply.json()) as Partial<Models>;
      const listed = 'models' in said && said.models ? said.models : [];
      return [...new Map(listed.map((model) => [model.id, model])).values()];
    } catch {
      return [];
    }
  }

  watchPrompt(listener: (prompt: Prompt | undefined) => void): () => void {
    listener(this.#prompt);
    this.#prompts.add(listener);
    return () => this.#prompts.delete(listener);
  }

  watchLink(listener: (link: Link, why?: string) => void): () => void {
    listener(this.#link, this.#why);
    this.#watchers.add(listener);
    return () => this.#watchers.delete(listener);
  }

  /**
   * One command, and the idle gap it ends as `idle_gap` (#146): logged by
   * `diet` just before the command's outcome if the command is admitted,
   * dropped if it is refused. A gap `diet` cannot log turns the whole command
   * away (400, nothing logged) -- then the command goes again without it:
   * a measurement never costs a person their ask.
   */
  async dispatch(command: Command, extras?: { readonly idle_gap?: IdleGapBody }): Promise<Ack> {
    if (command.kind === 'approve') {
      const answered = this.#prompt;
      const { ack } = await this.#post({ call: command.call, scope: command.scope }, 'approve');
      // The same call may have asked again before the reply came.
      if (ack.ok && this.#prompt === answered && answered?.id === command.call) this.#setPrompt(undefined);
      return ack;
    }
    const plain = this.#body(command);
    if (typeof plain['refused'] === 'string') return { ok: false, refused: plain['refused'] };
    // What the drive answered rides back for the operator's gestures (#1021), and for an ask (below): a fork's seq, a keep's or a pin's entry,
    // and an accepted suggestion's fork (#1031).
    if (command.kind === 'fork' || command.kind === 'keep' || command.kind === 'pin' || command.kind === 'steer' || command.kind === 'suggestion' || command.kind === 'wrap' || command.kind === 'correction' || command.kind === 'retire-entry') return (await this.#post(plain, 'commands', true)).ack;
    const gap = extras?.idle_gap;
    // An ask's answer may say that a word of it names no picture.
    const answered = command.kind === 'ask';
    const first = await this.#post(gap ? { ...plain, idle_gap: gap } : plain, 'commands', answered);
    // An ask whose attachment the drive refused is refused for that, gap or none: it does not go again.
    return gap && first.status === 400 && !first.unattachable ? (await this.#post(plain, 'commands', answered)).ack : first.ack;
  }

  /** One post, and what it came to: its status (0 when nothing answered), and the ack. */
  async #post(body: Readonly<Record<string, unknown>>, route = 'commands', answered = false): Promise<{ readonly status: number; readonly ack: Ack; readonly unattachable?: true }> {
    let reply: Response;
    try {
      reply = await this.#web.fetch(`${this.#base}${route}`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
    } catch {
      return { status: 0, ack: { ok: false, refused: 'unreachable' } };
    }
    if (reply.ok) {
      if (!answered) return { status: reply.status, ack: { ok: true } };
      // What the drive answered: a fork's seq, a keep's entry (#1021).
      const said: unknown = await reply.json().catch(() => undefined);
      const answer = said !== null && typeof said === 'object' && Object.keys(said).length > 0 ? (said as Readonly<Record<string, unknown>>) : undefined;
      return { status: reply.status, ack: answer ? { ok: true, answer } : { ok: true } };
    }
    if (reply.status === 409) {
      const said = (await reply.json().catch(() => ({}))) as { readonly refused?: unknown; readonly entry?: unknown } & Asked;
      const refused = typeof said.refused === 'string' ? said.refused : 'refused';
      const asks = refused === 'asks-first' ? asksFirst(said) : undefined;
      return { status: 409, ack: { ok: false, refused, ...(typeof said.entry === 'string' ? { entry: said.entry } : {}), ...(asks ? { asks } : {}) } };
    }
    if (reply.status === 400) {
      // An attachment the drive would not take (#372): a digest it has no picture under, or a named path it refused -- by its check.
      const said = (await reply.json().catch(() => ({}))) as { readonly unattachable?: { readonly check?: unknown } };
      const check = said.unattachable?.check;
      if (typeof check === 'string') return { status: 400, ack: { ok: false, refused: check }, unattachable: true };
    }
    return { status: reply.status, ack: { ok: false, refused: `http-${reply.status}` } };
  }

  /** Stop listening. The log stays, and the next subscriber resumes from it (React mounts, unmounts and remounts). */
  close(): void {
    this.#epoch += 1;
    this.#source?.close();
    this.#source = undefined;
    this.#stopTimers();
  }

  /** Ask the drive again now, when the link is lost (the app audit, finding 4): the operator's own retry. */
  reconnect(): void {
    if (this.#link !== 'lost' || this.#source) return;
    this.#stopTimers();
    this.#retries = 0;
    void this.#probe();
  }

  #stopTimers(): void {
    clearTimeout(this.#again);
    clearTimeout(this.#slow);
    this.#again = undefined;
    this.#slow = undefined;
  }

  /** A command as `serve.rs` takes it; one the log cannot place yet is refused here. */
  #body(command: Exclude<Command, { kind: 'approve' }>): Readonly<Record<string, unknown>> {
    switch (command.kind) {
      case 'ask':
        // The operator's mark rides on the ask it marks, and on no other (#453): serve refuses it anywhere else.
        return { kind: 'ask', text: command.text, ...(command.scoping ? { scoping: true } : {}), ...(command.files && command.files.length > 0 ? { files: command.files } : {}) };
      case 'cancel': {
        // A stop names the turn it is for: the latest asked.
        const turn = this.#log.findLast((l) => l.kind === 'ask');
        return turn?.kind === 'ask' ? { kind: 'cancel', turn: turn.turn } : { refused: 'nothing-in-flight' };
      }
      case 'meditation':
        // The phase to move to, when the operator picked one (log v7, #563); without one the session stays in its phase.
        return { kind: 'declare-meditation', ...(command.to !== undefined ? { phase: command.to } : {}) };
      case 'end':
        return { kind: 'end' };
      // A tangent's open and close, as serve takes them (#608).
      case 'open-tangent':
        return { kind: 'open-tangent', id: command.id };
      case 'close-tangent':
        return { kind: 'close-tangent', dispositions: command.dispositions };
      case 'edit-entry':
        return { kind: 'edit-entry', id: command.id, content: command.content };
      case 'flag-entry':
        return { kind: 'flag-entry', id: command.id, note: command.note };
      case 'ratify-phase':
        return { kind: 'ratify-phase', call: command.call, choice: command.choice };
      case 'start-phase':
        return { kind: 'start-phase', phase: command.phase };
      case 'propose-phase':
        return { kind: 'propose-phase', to: command.to, ...(command.meditate !== undefined ? { meditate: command.meditate } : {}) };
      case 'move-phase':
        return { kind: 'move-phase', to: command.to, meditate: command.meditate };
      case 'background':
        return { kind: 'background' };
      case 'refill-anyway':
        return { kind: 'refill-anyway' };
      // The operator's gestures (#1021), as serve takes them.
      case 'fork':
        return { kind: 'fork', ...(command.at !== undefined ? { at: command.at } : {}), ...('ask' in command ? { ask: command.ask } : { text: command.text }) };
      case 'keep':
        return { kind: 'keep', from: command.from, span: command.span, ...(command.tag !== undefined ? { tag: command.tag } : {}) };
      case 'pin':
        return { kind: 'pin', text: command.text };
      case 'steer':
        return { kind: 'steer', text: command.text, ...(command.files ? { files: command.files } : {}) };
      case 'take-back':
        return { kind: 'take-back', steer: command.steer };
      case 'shell':
        return { kind: 'shell', command: command.command };
      case 'stop-shell':
        return { kind: 'stop-shell', shell: command.shell };
      case 'suggestion':
        return { kind: 'suggestion', shadow: command.shadow, answer: command.answer };
      case 'wrap':
        return { kind: 'wrap', call: command.call, from: command.from, span: command.span };
      // The operator's answer to a correction, and their retire of their own entry (#1050).
      case 'correction':
        return { kind: 'correction', refused: command.refused, answer: command.answer };
      case 'retire-entry':
        return { kind: 'retire-entry', id: command.id };
      case 'undo':
        return { kind: 'undo', turn: command.turn, ...(command.files !== undefined ? { files: command.files } : {}) };
      case 'change-model':
        return { kind: 'change-model', model: command.model };
      case 'change-effort':
        return { kind: 'change-effort', ...(command.effort !== undefined ? { effort: command.effort } : {}) };
    }
  }

  #connect(): void {
    const source = new this.#web.EventSource(`${this.#base}events?from=${this.#next}`);
    this.#source = source;
    source.onopen = () => {
      this.#backoff = 0;
      this.#stopTimers();
      this.#setLink('live');
    };
    // A source this transport has let go of -- closed, or replaced while a probe was out -- is not heard.
    source.onmessage = (event) => {
      if (source === this.#source) this.#receive(event);
    };
    source.addEventListener('waiting', (event) => {
      if (source === this.#source) this.#waiting(event);
    });
    // A line serve leaves out (a shadow while the shadows are hidden), declared: read on past its seq.
    source.addEventListener('skipped', (event) => {
      if (source === this.#source) this.#skipped(event);
    });
    source.addEventListener('answered', (event) => {
      if (source !== this.#source) return;
      const said = parse(event.data);
      if (said && said['id'] === this.#prompt?.id && said['request'] === this.#prompt?.request) this.#setPrompt(undefined);
    });
    source.onerror = () => {
      if (source !== this.#source) return;
      // The session ended and serve exits (#289): its stream closing is the end, not a link to restore.
      const last = this.#log.at(-1);
      if (last?.kind === 'settlement' && last.to === 'ended') {
        source.close();
        this.#source = undefined;
        return this.#setLink('live');
      }
      // Still trying: the browser retries a dropped stream itself, resuming from the last id.
      if (source.readyState === CONNECTING) {
        // Past a while, ask once why, and say it beside the browser's retry, which goes on (the app audit, finding 4).
        if (this.#slow === undefined) this.#slow = setTimeout(() => void this.#whyStill(source), SLOW_MS);
        if (this.#link !== 'reconnecting') this.#setLink('reconnecting');
        return;
      }
      if (source.readyState === CLOSED) void this.#probe();
    };
  }

  #receive(event: MessageEvent<string>): void {
    let line: LogLine;
    try {
      line = JSON.parse(event.data) as LogLine;
    } catch {
      return;
    }
    if (typeof line.seq !== 'number') return;
    // Every id names its session: one that is not this log's is another process's -- a drive restarted under a
    // resume that could not name the old one (a new EventSource sends no Last-Event-ID). Start over, from 0.
    const opened = event.lastEventId ? Number(event.lastEventId.split('-')[0]) : undefined;
    if (opened !== undefined && this.#opened !== undefined && opened !== this.#opened) return this.#restart();
    // Gapless, from 0: a line already held is a resume's overlap; one past the next is a gap the resume closes.
    if (line.seq !== this.#next) return;
    if (line.kind === 'session.start') this.#opened = line.opened;
    this.#lastId = event.lastEventId || this.#lastId;
    this.#retries = 0;
    // The call's outcome is known: whatever it waited on is decided.
    if (line.kind === 'tool_call' && line.id === this.#prompt?.id && line.request === this.#prompt?.request) this.#setPrompt(undefined);
    this.#log.push(line);
    this.#next = line.seq + 1;
    for (const listener of this.#listeners) listener(line);
  }

  /** A line serve declares it left out of the stream: the next seq moves past it, and nothing is held for it. */
  #skipped(event: MessageEvent<string>): void {
    const said = parse(event.data);
    if (!said || said['seq'] !== this.#next) return;
    this.#next += 1;
    this.#lastId = event.lastEventId || this.#lastId;
  }

  /** A call waits on the operator: the page shows it until it is decided. One that does not read as a prompt is not shown. */
  #waiting(event: MessageEvent<string>): void {
    const said = parse(event.data);
    if (!said || typeof said['request'] !== 'number' || typeof said['id'] !== 'string' || typeof said['name'] !== 'string' || typeof said['arguments'] !== 'string') return;
    const text = (of: Readonly<Record<string, unknown>>, key: string) => (typeof of[key] === 'string' ? { [key]: of[key] } : {});
    const replaces = said['replaces'];
    this.#setPrompt({
      request: said['request'],
      id: said['id'],
      name: said['name'],
      arguments: said['arguments'],
      ...text(said, 'cwd'),
      ...text(said, 'server'),
      ...text(said, 'title'),
      ...(typeof replaces === 'object' && replaces !== null ? { replaces: text(replaces as Record<string, unknown>, 'text') } : {}),
      ...(typeof said['again'] === 'number' ? { again: said['again'] } : {}),
    });
  }

  #setPrompt(prompt: Prompt | undefined): void {
    if (prompt === this.#prompt) return;
    this.#prompt = prompt;
    for (const listener of this.#prompts) listener(prompt);
  }

  /** Another session: drop this log and read the new one from its first line. */
  #restart(): void {
    this.#source?.close();
    this.#source = undefined;
    this.#setPrompt(undefined);
    this.#log.length = 0;
    this.#next = 0;
    this.#lastId = undefined;
    this.#opened = undefined;
    this.#setLink('reconnecting', 'the drive restarted: a new session');
    this.#connect();
  }

  /** The stream closed for good: ask what it was answered with (finding 17). */
  async #probe(): Promise<void> {
    const source = this.#source;
    const epoch = this.#epoch;
    source?.close();
    this.#source = undefined;
    let status: number | undefined;
    const abort = new AbortController();
    try {
      const reply = await this.#web.fetch(`${this.#base}events?from=${this.#next}`, {
        headers: this.#lastId ? { 'Last-Event-ID': this.#lastId } : {},
        signal: abort.signal,
      });
      status = reply.status;
    } catch {
      status = undefined;
    } finally {
      abort.abort();
    }
    // Closed since, or subscribed again while the probe was out (which connected): this probe's answer is stale.
    if (epoch !== this.#epoch || this.#source) return;
    // Another process's log: this session is gone. Start over, from the new one's first line.
    if (status === 410) return this.#restart();
    // Fine now: resume from the next line -- a few times, and then say so rather than loop.
    if (status === 200 && this.#retries < MAX_RETRIES) {
      this.#retries += 1;
      this.#setLink('reconnecting');
      this.#connect();
      return;
    }
    this.#setLink('lost', status === 200 ? 'the drive answers, but its stream keeps closing' : whyClosed(status));
    // Lost is never for good (the app audit, finding 4): ask again, each wait twice the last, to a cap.
    this.#backoff = Math.min(MAX_BACKOFF_MS, this.#backoff === 0 ? FIRST_BACKOFF_MS : this.#backoff * 2);
    this.#again = setTimeout(() => {
      this.#again = undefined;
      this.#retries = 0;
      void this.#probe();
    }, this.#backoff);
  }

  /** The browser still retrying SOURCE: what the drive answers now, said beside it. */
  async #whyStill(source: EventSourceLike): Promise<void> {
    this.#slow = undefined;
    const epoch = this.#epoch;
    let status: number | undefined;
    const abort = new AbortController();
    try {
      status = (await this.#web.fetch(`${this.#base}events?from=${this.#next}`, { signal: abort.signal })).status;
    } catch {
      status = undefined;
    } finally {
      abort.abort();
    }
    if (epoch !== this.#epoch || source !== this.#source || source.readyState !== CONNECTING) return;
    if (status !== 200) this.#setLink('reconnecting', whyClosed(status));
  }

  #setLink(link: Link, why?: string): void {
    if (link === this.#link && why === this.#why) return;
    this.#link = link;
    this.#why = why;
    for (const watcher of this.#watchers) watcher(link, why);
  }
}

/** A named event's data as an object, or undefined. */
function parse(data: string): Readonly<Record<string, unknown>> | undefined {
  try {
    const value: unknown = JSON.parse(data);
    return typeof value === 'object' && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : undefined;
  } catch {
    return undefined;
  }
}
