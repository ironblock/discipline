import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { FormEvent, KeyboardEvent, ReactNode } from 'react';

import { sentenceOf } from '../drive/shell.ts';
import type { Kept, RecommendedServer, Shell, TriedServer } from '../drive/shell.ts';
import { count } from './format.ts';
import { ADVICE, USUAL } from './levels.ts';
import { Name, Names, Recommends } from './Names.tsx';
import { addedOf, byHand, canStart, EMPTY, entered, fieldOf, fieldsAfter, hasServers, isSameStart, isWhole, keyIsHere, keyOf, offered, offers, ownServers, unfilledSays, worthSeeing } from './setup.ts';
import type { Asked, Fields, Happening, Trying } from './setup.ts';
import { CONFIRM_AFTER_MS } from './typing.ts';
import { Words } from './Words.tsx';

/**
 * The setup page: what a session needs before it can start, for a person who has no settings yet, and the same page
 * filled in for one who changes them (Settings…). The shell keeps what is entered and starts the session; the page
 * asks it to, and says what it answers.
 */
export function Setup({ shell }: { readonly shell: Shell }) {
  // The fields as they are now, for a start that waited for an answer, and as they are drawn.
  const now = useRef(EMPTY);
  const [fields, draw] = useState(EMPTY);
  const happen = (happening: Happening) => {
    const { tried } = now.current;
    draw((now.current = fieldsAfter(now.current, happening)));
    // A try of what is not in the fields any more would go on for minutes, and the next one waits for its end.
    if (tried.state === 'trying' && tried.at === 'runs' && now.current.tried.state === 'not-tried') stopTrying();
  };
  // What the page opens with: nothing is drawn before it, so that no field is typed over.
  const [kept, setKept] = useState<Pick<Kept, 'back' | 'instead' | 'serversUnread'>>();
  const [starting, setStarting] = useState(false);
  const [refused, setRefused] = useState<string>();
  const form = useRef<HTMLFormElement>(null);
  /** The MCP servers are folded away until one is kept: a session needs none. */
  const [unfolded, unfold] = useState(false);
  /** The last start that went no further than the MCP servers. */
  const [stopped, stop] = useState<symbol>();
  // What came of the servers stands over the button that was pressed, and has moved it down.
  useLayoutEffect(() => {
    if (stopped) form.current?.querySelector('.ex-shell__actions')?.scrollIntoView({ block: 'nearest' });
  }, [stopped]);

  /** Ask the server in the fields for its models, and say what the fields then hold of it. */
  const list = async (): Promise<Asked['state']> => {
    const ask = Symbol('ask');
    happen({ kind: 'asking', ask });
    const said = await shell.listModels(now.current.endpoint, keyOf(now.current)).catch((why: unknown) => ({ ok: false as const, error: sentenceOf(why), kind: 'not-asked' }));
    happen({ kind: 'answered', ask, said });
    return now.current.asked.state;
  };

  const stopTrying = () => void shell.stopTrying().catch((why: unknown) => setRefused(sentenceOf(why)));
  /** The person waits no longer. This button goes once the servers are gone, so the keyboard goes on at the one that began the try. */
  const stopWaiting = () => {
    happen({ kind: 'stop-trying' });
    stopTrying();
    form.current?.querySelector<HTMLElement>(starting ? '.ex-shell__go' : '.ex-setup__tried button')?.focus();
  };
  /** The last try of the MCP servers, whether it is over or not. */
  const lastTry = useRef<Promise<unknown>>(Promise.resolve());
  /**
   * Start the MCP servers in the fields once, and show where their text breaks when it is no JSON. There is one try at
   * a time, since two of the same server may want the same port. A second one of the same fields is the first.
   */
  const tryServers = async (): Promise<Trying> => {
    if (now.current.tried.state !== 'trying') lastTry.current = tryOnce(lastTry.current);
    await lastTry.current;
    return now.current.tried;
  };
  const tryOnce = async (before: Promise<unknown>) => {
    const ask = Symbol('try');
    const wanted = () => now.current.tried.state === 'trying' && now.current.tried.ask === ask;
    happen({ kind: 'trying', ask });
    unfold(true);
    await before;
    // The fields may hold something else by now.
    if (!wanted()) return;
    happen({ kind: 'try-runs' });
    const { servers, removed, contextWindow } = now.current;
    const said = await shell.tryServers(servers, removed, addedOf(now.current), contextWindow).catch((why: unknown) => ({ ok: false as const, error: sentenceOf(why) }));
    happen({ kind: 'tried', ask, said, beside: contextWindow });
    const block = form.current?.querySelector('textarea');
    if (block && placeIn(now.current.tried) !== undefined) pointAt(block, placeIn(now.current.tried)!);
  };

  /** When the servers that the project recommends came on the page. */
  const offeredAt = useRef(0);
  /** Read which MCP servers FOLDER recommends. That starts none of them. */
  const look = async (folder: string) => {
    // There is nothing to say where the shell shows another page by now.
    const said = await shell.recommended().catch(() => undefined);
    if (!said) return;
    offeredAt.current = performance.now();
    happen({ kind: 'recommended', folder, said });
  };

  useEffect(() => {
    let gone = false;
    shell.kept().then(
      (opened) => {
        if (gone) return;
        happen({ kind: 'opened', kept: opened });
        setKept(opened);
        unfold(opened.servers.length > 0 || opened.serversUnread !== null);
        if (opened.folder !== null) void look(opened.folder);
        // A server that is kept is asked at once, so that another of its models is a choice away.
        if (opened.endpoint !== null) void list();
      },
      (why: unknown) => {
        if (gone) return;
        setKept({ back: false, instead: null, serversUnread: null });
        setRefused(sentenceOf(why));
      },
    );
    return () => {
      gone = true;
    };
  }, [shell]);

  if (!kept) return null;

  const choose = () =>
    shell.chooseFolder().then(
      (folder) => {
        if (folder === null) return;
        happen({ kind: 'folder', folder });
        void look(folder);
      },
      (why: unknown) => setRefused(sentenceOf(why)),
    );
  /** The person asks for the models: when they come, the model is the next thing to choose. */
  const ask = async () => {
    const from = document.activeElement;
    await list();
    if (document.activeElement === from) requestAnimationFrame(() => form.current?.querySelector<HTMLElement>('select[name="model"]')?.focus());
  };
  /** What was pressed goes with what it removes, so the keyboard goes on at the first that is there of PLACES, unless the person is elsewhere by then. */
  const goOnAt = (...places: readonly string[]) =>
    requestAnimationFrame(() => {
      if (document.activeElement !== document.body) return;
      const there = places.map((place) => form.current?.querySelector<HTMLElement>(place));
      there.find((el) => el)?.focus();
    });
  const enter = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key !== 'Enter' || e.nativeEvent.isComposing) return;
    e.preventDefault();
    void ask();
  };
  /** They come between the fields once the shell has read the files. A press that was meant for what stood there answers nothing. */
  const isRead = () => performance.now() - offeredAt.current >= CONFIRM_AFTER_MS;
  const add = (server: RecommendedServer) => {
    if (!isRead()) return;
    happen({ kind: 'add-server', server });
    unfold(true);
  };
  /** The person adds none of the servers that the page still offers, and is asked about them again once their file has changed. */
  const decline = () => {
    if (!isRead()) return;
    const digests = new Set(offers(now.current).flatMap(({ digest, copies }) => [digest, ...copies]));
    shell.declineServers([...digests]).then(
      () => {
        happen({ kind: 'decline-servers' });
        goOnAt('#ex-setup-endpoint');
      },
      (why: unknown) => setRefused(sentenceOf(why)),
    );
  };
  const start = async (e: FormEvent) => {
    e.preventDefault();
    if (starting) return;
    setStarting(true);
    setRefused(undefined);
    try {
      // A session starts with a wrong key, and fails at the first message. So a server that has not answered for what is
      // entered is asked first. One that has failed already is started on all the same: not every server lists models.
      const { state } = now.current.asked;
      if (isWhole(now.current) && state !== 'listed' && state !== 'failed' && (await list()) !== 'listed') return setStarting(false);
      // The same for the MCP servers: a wrong command is seen here and not in the session. One that did not start stops
      // the start once, and the session can do without it. So does a value that nothing fills in.
      if (isWhole(now.current) && hasServers(now.current) && !canStart(now.current.tried)) {
        const pressed = now.current;
        const tried = await tryServers();
        // That may have taken minutes. What was typed meanwhile is not started with before the person says so.
        if (!canStart(tried) || worthSeeing(tried) || !isSameStart(pressed, now.current)) {
          // Where the text breaks is in view, and has the focus.
          if (placeIn(tried) === undefined) stop(Symbol('stopped'));
          return setStarting(false);
        }
      }
      // Started, the window goes on to the session. Not started, the person kept the turn that runs.
      if (!(await shell.start(entered(now.current)))) setStarting(false);
    } catch (why) {
      setRefused(sentenceOf(why));
      setStarting(false);
    }
  };

  const wrong = fieldOf(fields.asked);
  const own = ownServers(fields);
  return (
    <form ref={form} className="ex-setup" aria-labelledby="ex-setup-title" onSubmit={(e) => void start(e)} noValidate>
      <h1 className="ex-shell__title" id="ex-setup-title">
        {kept.back ? 'Settings' : 'Start a session'}
      </h1>
      {kept.instead !== null ? <p className="ex-setup__instead">The app now uses {kept.instead}. If you start a session here, what this page holds takes its place.</p> : null}

      <Field name="folder" label="Project folder" hint="The model works in this folder, and it can change the files in it.">
        <output className="ex-setup__folder" id="ex-setup-folder" aria-labelledby="ex-setup-folder-label" data-none={fields.folder === null ? '' : undefined}>
          {fields.folder ?? 'No folder is chosen yet.'}
        </output>
        <button type="button" autoFocus aria-describedby="ex-setup-folder-label ex-setup-folder" onClick={() => void choose()}>
          Choose…
        </button>
      </Field>
      <RecommendedServers fields={fields} onAdd={add} onDecline={decline} />

      <Field name="endpoint" label="Model server" hint="The address of an OpenAI-compatible server.">
        <input
          id="ex-setup-endpoint"
          type="url"
          value={fields.endpoint}
          placeholder="http://localhost:8000/v1"
          autoComplete="off"
          autoCapitalize="off"
          autoCorrect="off"
          spellCheck={false}
          aria-describedby="ex-setup-endpoint-hint ex-setup-asked"
          aria-invalid={wrong === 'endpoint'}
          onChange={(e) => happen({ kind: 'endpoint', endpoint: e.target.value })}
          onKeyDown={enter}
        />
      </Field>

      <Field name="key" label="API key" hint={keyHint(fields)}>
        <input
          id="ex-setup-key"
          type="password"
          value={fields.key}
          autoComplete="off"
          spellCheck={false}
          aria-describedby="ex-setup-key-hint ex-setup-asked"
          aria-invalid={wrong === 'key'}
          onChange={(e) => happen({ kind: 'key', key: e.target.value })}
          onKeyDown={enter}
        />
        {fields.keyFor !== null ? (
          <button type="button" onClick={() => (happen({ kind: 'remove-key' }), goOnAt('#ex-setup-key'))}>
            Remove the key
          </button>
        ) : null}
      </Field>

      <div className="ex-setup__asked">
        <button type="button" onClick={() => void ask()}>
          List models
        </button>
        <AskedLine asked={fields.asked} />
      </div>

      <Field name="model" label="Model" hint={fields.asked.state === 'listed' && fields.asked.models.length > 0 ? undefined : 'List the server’s models to choose one, or type its name.'}>
        <ModelField fields={fields} onModel={(model) => happen({ kind: 'model', model })} />
      </Field>

      <Field name="effort" label="Effort" hint={`How much the model is asked to think. Not every model has levels of effort. ${ADVICE}`}>
        <EffortField effort={fields.effort} onEffort={(effort) => happen({ kind: 'effort', effort })} />
      </Field>

      <Field name="context" label="Context window" hint={windowHint(fields)}>
        <input
          id="ex-setup-context"
          type="text"
          inputMode="numeric"
          value={fields.contextWindow}
          autoComplete="off"
          aria-describedby="ex-setup-context-hint"
          onChange={(e) => happen({ kind: 'context-window', contextWindow: e.target.value })}
        />
        <span className="ex-setup__unit">tokens</span>
      </Field>

      <div className="ex-setup__field">
        <label className="ex-setup__label ex-setup__switch">
          <input type="checkbox" checked={fields.askFirst} aria-describedby="ex-setup-ask-first-hint" onChange={(e) => happen({ kind: 'ask-first', askFirst: e.target.checked })} />
          Ask me before the model does something
        </label>
        <p className="ex-setup__hint" id="ex-setup-ask-first-hint">
          Each command, each change to a file and each tool of an MCP server then waits for your yes. The model still reads and searches files without asking. The choice counts once you start a session from this page.
        </p>
      </div>

      <details className="ex-setup__more" open={unfolded} onToggle={(e) => unfold(e.currentTarget.open)}>
        <summary className="ex-setup__label">MCP servers</summary>
        <div className="ex-setup__field">
          {kept.serversUnread !== null ? (
            <p className="ex-shell__why" role="alert">
              {kept.serversUnread}
            </p>
          ) : null}
          {own.length > 0 ? (
            <ul className="ex-setup__kept" aria-label="the MCP servers that are kept">
              {own.map((name, at) => (
                <li className="ex-setup__row" key={name}>
                  <b>{name}</b>
                  <button
                    type="button"
                    aria-label={`Remove ${name}`}
                    onClick={() => (happen({ kind: 'remove-server', name }), goOnAt(`.ex-setup__kept li:nth-child(${at + 1}) button`, '.ex-setup__kept li:last-child button', '#ex-setup-servers'))}
                  >
                    Remove
                  </button>
                </li>
              ))}
            </ul>
          ) : null}
          <div className="ex-setup__row">
            <textarea
              id="ex-setup-servers"
              aria-label="MCP servers"
              rows={5}
              value={fields.servers}
              placeholder={BLOCK}
              autoComplete="off"
              autoCapitalize="off"
              autoCorrect="off"
              spellCheck={false}
              aria-describedby="ex-setup-servers-hint ex-setup-tried"
              aria-invalid={fields.tried.state === 'tried' && !fields.tried.said.ok}
              onChange={(e) => happen({ kind: 'servers', servers: e.target.value })}
            />
          </div>
          <p className="ex-setup__hint" id="ex-setup-servers-hint">
            {serversHint(fields)}
          </p>
          {hasServers(fields) ? (
            <div className="ex-setup__tried">
              <div className="ex-setup__row">
                <button type="button" onClick={() => void tryServers()}>
                  Try the servers
                </button>
              </div>
              <TriedServers tried={fields.tried} added={fields.added} onStop={stopWaiting} />
            </div>
          ) : null}
        </div>
      </details>

      <div className="ex-shell__actions">
        {/* It keeps the focus while it waits, for the second press that it may need. */}
        <button type="submit" className="ex-shell__go" aria-disabled={starting}>
          {/* Over a session, the one that starts is another, and takes its place. */}
          {starting ? 'Starting…' : isWhole(fields) && (fields.asked.state === 'failed' || (canStart(fields.tried) && worthSeeing(fields.tried))) ? 'Start anyway' : kept.back ? 'Start a new session' : 'Start session'}
        </button>
        {kept.back ? (
          <button type="button" onClick={() => void shell.goBack()}>
            Cancel
          </button>
        ) : null}
        {refused !== undefined ? (
          <p className="ex-shell__why" role="alert">
            {refused}
          </p>
        ) : null}
      </div>
    </form>
  );
}

/** One thing to enter: its label, its control in a row with what belongs to it, and a line that explains it. */
function Field({ name, label, hint, children }: { readonly name: string; readonly label: string; readonly hint: ReactNode; readonly children: ReactNode }) {
  const id = `ex-setup-${name}`;
  return (
    <div className="ex-setup__field">
      {/* The folder is no field that a label could name. */}
      {name === 'folder' ? (
        <span className="ex-setup__label" id={`${id}-label`}>
          {label}
        </span>
      ) : (
        <label className="ex-setup__label" htmlFor={id}>
          {label}
        </label>
      )}
      <div className="ex-setup__row">{children}</div>
      {hint !== undefined ? (
        <p className="ex-setup__hint" id={`${id}-hint`}>
          {hint}
        </p>
      ) : null}
    </div>
  );
}

/**
 * The MCP servers that the project recommends, for the person to add or not: what each would run, from the project's own
 * files. It is text of whoever wrote the project, so it is drawn as text, and what is not shown of it is said.
 */
function RecommendedServers({ fields, onAdd, onDecline }: { readonly fields: Fields; readonly onAdd: (server: RecommendedServer) => void; readonly onDecline: () => void }) {
  const { recommended, removed, added } = fields;
  const { servers } = recommended;
  const files = [...new Set(servers.map(({ file }) => file))];
  const one = servers.length === 1;
  if (servers.length + added.length + recommended.more + recommended.unread.length === 0) return null;
  return (
    <div className="ex-setup__recommended" role="group" aria-label="the MCP servers that this project recommends">
      {servers.length > 0 ? (
        <>
          <p>
            <Recommends names={[...new Set(servers.map(({ name }) => name))]} />
          </p>
          <ul>
            {servers.map((server) => {
              const { name } = server;
              // Its button stays where it is and keeps the focus, so that a second press adds no other server.
              const taken = added.includes(server);
              return (
                <li key={`${server.file} ${name}`}>
                  <div className="ex-setup__row">
                    <b>
                      <Name name={name} />
                    </b>
                    {server.kind === 'program' ? (
                      <button type="button" aria-label={taken ? `"${name}" is added` : `Add "${name}"`} aria-disabled={taken} onClick={() => (taken ? undefined : onAdd(server))}>
                        {taken ? 'Added' : 'Add'}
                      </button>
                    ) : null}
                  </div>
                  <Offered server={server} replaces={(server.replaces && !removed.includes(name)) || added.some((other) => other !== server && other.name === name)} />
                </li>
              );
            })}
          </ul>
          <p className="ex-setup__hint">
            The project names {one ? 'it' : 'them'} in the {files.length === 1 ? 'file' : 'files'} {new Intl.ListFormat('en').format(files)}.
            {servers.some(({ kind }) => kind === 'program')
              ? ` ${one ? 'It does not start' : 'None of them starts'} unless you add it. An added server is a program that runs on this computer with your own rights, and it can reach files outside the project folder. It starts with every session, in every project. Add only servers that you trust.`
              : null}
          </p>
          {offers(fields).length > 0 ? (
            <div className="ex-setup__row">
              <button type="button" onClick={onDecline}>
                Not now
              </button>
              <span className="ex-setup__hint">{files.length === 1 ? 'The page asks again once the file has changed.' : 'The page asks again once one of the files has changed.'}</span>
            </div>
          ) : null}
        </>
      ) : null}
      {recommended.more > 0 ? (
        <p className="ex-setup__hint">
          The project names {count(recommended.more)} {servers.length > 0 ? 'more, which this page does not show' : `MCP ${recommended.more === 1 ? 'server' : 'servers'} that this page cannot show`}.
        </p>
      ) : null}
      <div role="status">{added.length > 0 ? <p>You added <Names names={added.map(({ name }) => name)} />. See MCP servers below. {added.length === 1 ? 'It is' : 'They are'} kept once you start a session from this page.</p> : null}</div>
      {recommended.unread.map((says) => (
        <p className="ex-setup__hint" key={says}>
          {says}
        </p>
      ))}
    </div>
  );
}

/** What SERVER would run, and what the page does not show of that. It REPLACES one of the person's own that has its name. */
function Offered({ server, replaces }: { readonly server: RecommendedServer; readonly replaces: boolean }) {
  const { file, kind, runs, folder, values, headers, cut } = server;
  if (kind === 'unread') return <p>The app cannot read what {file} says of it, so no session can start it.</p>;
  return (
    <>
      <p>
        {kind === 'program'
          ? 'It would run:'
          : `It is reached over the network, and a session starts only programs that run here. To have it, paste this into the field for MCP servers below${runs.includes('"THE ADDRESS"') ? `, with its address from ${file}` : ''}:`}
      </p>
      <code>{runs}</code>
      {folder !== null ? (
        <p>
          It starts in the folder <code>{folder}</code>.
        </p>
      ) : null}
      {values !== '' ? (
        <p>
          The project gives it values for <code>{values}</code>, which are not shown here. Such a value can be a key, and it can also change what the program does. You find them in {file}.
        </p>
      ) : null}
      {headers !== '' ? (
        <p>
          This block leaves out the headers that the project gives: <code>{headers}</code>. Their values can be keys. You find them in {file}.
        </p>
      ) : null}
      {cut > 0 ? (
        <p className="ex-shell__why">
          {count(cut)} more characters are not shown here. Read {file} before you add this server.
        </p>
      ) : null}
      {replaces ? <p className="ex-shell__why">You have another server with this name. If you add this one, it takes the place of yours, and the values that yours has, such as keys, are gone.</p> : null}
    </>
  );
}

/** What an empty key field stands for. */
function keyHint(fields: Fields): string {
  if (fields.keyFor === null) return 'Leave this empty if the server asks for none. The key is kept in a file that only you can read.';
  return keyIsHere(fields)
    ? 'The key for this server is kept. Leave this empty to use it.'
    : `The key that is kept is for ${fields.keyFor}, and it goes to no other server. Leave this empty if this server asks for none.`;
}

/** What the server has answered, beside the button that asks it. */
function AskedLine({ asked }: { readonly asked: Asked }) {
  const none = asked.state === 'listed' && asked.models.length === 0;
  const failed = asked.state === 'failed' ? asked.why : none ? 'The server lists no models. Type the name of the model.' : undefined;
  return (
    <span id="ex-setup-asked">
      <span role="status">
        {asked.state === 'asking' ? 'Asking the server for its models…' : null}
        {asked.state === 'listed' && !none ? (asked.models.length === 1 ? 'The server lists one model.' : `The server lists ${asked.models.length} models.`) : null}
      </span>
      {failed !== undefined ? (
        <span className="ex-shell__why" role="alert">
          {failed}
        </span>
      ) : null}
    </span>
  );
}

/** Where the text of the MCP servers stops being JSON, when that is what a try came to. */
const placeIn = (tried: Trying): number | undefined => (tried.state === 'tried' && !tried.said.ok ? tried.said.at : undefined);

/** Select what stands at AT in FIELD and bring its line into view, which the browsers do not do by themselves. */
function pointAt(field: HTMLTextAreaElement, at: number): void {
  field.focus();
  field.setSelectionRange(at, at + 1);
  // A copy that holds the text before it is as high as the place is deep.
  const before = field.cloneNode() as HTMLTextAreaElement;
  before.removeAttribute('id');
  before.value = field.value.slice(0, at);
  before.style.cssText = `position: absolute; visibility: hidden; width: ${field.offsetWidth}px; height: 0`;
  field.after(before);
  field.scrollTop = before.scrollHeight - field.clientHeight / 2;
  before.remove();
}

/** How the block of a server's own page looks. */
const BLOCK = '{"mcpServers": {"NAME": {"command": "npx", "args": ["-y", "NAME-mcp"]}}}';

/** What the field for the MCP servers is for, and what a person allows with one. */
function serversHint({ keptServers, askFirst }: Fields): string {
  const adds = keptServers.length === 0 ? 'An MCP server gives the model more tools. Paste the block that the page of a server gives.' : 'Paste a block here to add a server. It takes the place of a kept one with the same name.';
  return `${adds} Each server is a program that runs on this computer with your own rights, and it can reach files outside the project folder.${askFirst ? '' : ' The model uses its tools without asking you.'} Add only servers that you trust.`;
}

/** What came of a try of the MCP servers: each one with what it offers, or why it did not start, and what all of them take. Those that were ADDED are known by their file. While it runs, what may take a while, and the way to wait no longer. */
function TriedServers({ tried, added, onStop }: { readonly tried: Trying; readonly added: Fields['added']; readonly onStop: () => void }) {
  const said = tried.state === 'tried' ? tried.said : undefined;
  const servers = said?.ok ? said.servers : [];
  const started = servers.filter((server) => !('failed' in server));
  const tokens = servers.reduce((all, server) => all + ('failed' in server ? 0 : server.tools_tokens), 0);
  const wrong = said?.ok === false ? said.error : said?.crowded;
  return (
    <div className="ex-setup__outcome" id="ex-setup-tried">
      <div className="ex-setup__row">
        <span role="status">
          {tried.state === 'trying' ? 'Waiting for each server to start. A download, or a sign-in in your browser, can take a few minutes.' : null}
          {said?.ok ? outcome(servers) : null}
        </span>
        {tried.state === 'trying' && tried.at !== 'waits' ? (
          <button type="button" aria-disabled={tried.at === 'ends'} onClick={onStop}>
            {tried.at === 'ends' ? 'Stopping…' : 'Stop waiting'}
          </button>
        ) : null}
      </div>
      {servers.length > 0 ? (
        <ul className="ex-setup__servers">
          {servers.map((server) => (
            <TriedLine key={server.name} server={server} late={said?.ok === true && said.late?.includes(server.name) === true} from={added.find(({ name }) => name === server.name)} />
          ))}
        </ul>
      ) : null}
      {tokens > 0 && wrong === undefined ? (
        <p className="ex-setup__hint">
          {started.length === 1 ? 'Its' : 'Their'} tools add about {count(tokens)} tokens to every request.{said?.ok && said.room !== undefined ? ` The context window has room for about ${count(said.room)}.` : null}
        </p>
      ) : null}
      {wrong !== undefined ? (
        <p className="ex-shell__why" role="alert">
          <Words text={wrong} />
        </p>
      ) : null}
    </div>
  );
}

/** How many of the servers started, in a sentence. */
function outcome(servers: readonly TriedServer[]): string {
  const all = servers.length;
  const failed = servers.filter((server) => 'failed' in server).length;
  if (all === 0) return 'The block names no server.';
  if (failed === 0) return all === 1 ? 'The server starts.' : all === 2 ? 'Both servers start.' : `All ${all} servers start.`;
  if (failed === all) return all === 1 ? 'The server does not start.' : 'No server starts.';
  return `${failed} of ${all} servers ${failed === 1 ? 'does' : 'do'} not start.`;
}

/**
 * One MCP server as a try left it: with its tools to open, which are what a person allows the model, or with what it wrote,
 * where a program often says why it stopped. LATE: it was still waited for when the waiting ended. FROM is the
 * server of the project that was added, whose block is not on this page. One that names no folder is started in the project
 * folder by other programs, and in an empty one here.
 */
function TriedLine({ server, late, from }: { readonly server: TriedServer; readonly late: boolean; readonly from: RecommendedServer | undefined }) {
  /** The person may have to change its block. */
  const changes = from !== undefined && !late && ('failed' in server || server.unfilled !== undefined);
  return (
    <li>
      {'failed' in server ? (
        <>
          <b>{server.name}</b>:{' '}
          <span className="ex-shell__why">
            <Words text={server.failed} />
          </span>
          {late ? ' A session that you start now leaves it out. Try the servers again to give it more time.' : null}
          {server.said !== undefined ? (
            <details open>
              <summary>What it wrote</summary>
              <pre>{server.said}</pre>
            </details>
          ) : null}
        </>
      ) : server.titles.length === 0 ? (
        <>
          <b>{server.name}</b>: no tools.
        </>
      ) : (
        <details>
          <summary>
            <b>{server.name}</b>: {server.titles.length} {server.titles.length === 1 ? 'tool' : 'tools'}, about {count(server.tools_tokens)} tokens
          </summary>
          <ul className="ex-setup__tools">
            {server.titles.map((title, at) => (
              <li key={at}>{title}</li>
            ))}
          </ul>
        </details>
      )}
      {server.unfilled !== undefined ? (
        <p className="ex-shell__why">
          <Words text={unfilledSays(server.unfilled)} />
        </p>
      ) : null}
      {changes ? (
        <p>
          {'failed' in server && from.folder === null ? 'This app starts it in an empty folder, and not in the project folder. So a file of the project needs its full path. ' : null}
          To change the block of this server, copy it from {from.file} into the field above, and change it there.
        </p>
      ) : null}
      {changes && from.cwd !== null ? (
        <p>
          The <code>cwd</code> in it would be another folder in each project. So write this in its place: <code>{from.cwd}</code>
        </p>
      ) : null}
      {changes && from.project !== null ? (
        <p>
          Nothing fills in <code>{'${workspaceFolder}'}</code> there. So write the full path of this project in its place: <code>{from.project}</code>
        </p>
      ) : null}
    </li>
  );
}

/** The model: chosen from the server's list, or typed when the server gives none. */
function ModelField({ fields, onModel }: { readonly fields: Fields; readonly onModel: (model: string) => void }) {
  const { asked, model } = fields;
  if (asked.state === 'listed' && asked.models.length > 0) {
    return (
      <select id="ex-setup-model" name="model" value={model} onChange={(e) => onModel(e.target.value)}>
        <option value="" disabled>
          Choose a model…
        </option>
        {asked.models.map(({ id }) => (
          <option key={id} value={id}>
            {id}
          </option>
        ))}
      </select>
    );
  }
  return (
    <input
      id="ex-setup-model"
      name="model"
      type="text"
      value={model}
      placeholder="my-model"
      autoComplete="off"
      autoCapitalize="off"
      autoCorrect="off"
      spellCheck={false}
      aria-describedby="ex-setup-model-hint"
      onChange={(e) => onModel(e.target.value)}
    />
  );
}

/** The value of the choice that opens a field, which no level has. */
const ANOTHER = '…';

/** The level of effort: the server's own default, a usual one, or one that is typed, since no server lists its levels. */
function EffortField({ effort, onEffort }: { readonly effort: string; readonly onEffort: (effort: string) => void }) {
  const [typing, setTyping] = useState(effort !== '' && !USUAL.some((level) => level === effort));
  return (
    <>
      <select
        id="ex-setup-effort"
        value={typing ? ANOTHER : effort}
        aria-describedby="ex-setup-effort-hint"
        onChange={(e) => {
          setTyping(e.target.value === ANOTHER);
          onEffort(e.target.value === ANOTHER ? '' : e.target.value);
        }}
      >
        <option value="">The server’s default</option>
        {USUAL.map((level) => (
          <option key={level} value={level}>
            {level}
          </option>
        ))}
        <option value={ANOTHER}>Another level…</option>
      </select>
      {typing ? (
        <input
          type="text"
          aria-label="Another level of effort"
          value={effort}
          placeholder="xhigh"
          autoComplete="off"
          autoCapitalize="off"
          autoCorrect="off"
          spellCheck={false}
          onChange={(e) => onEffort(e.target.value)}
        />
      ) : null}
    </>
  );
}

/** Where the number of tokens comes from, and the server's own beside it when that is larger. */
function windowHint(fields: Fields): string {
  const listed = offered(fields);
  if (!listed) return 'How much text the model can hold at once. The server may say.';
  const { context, session } = listed;
  const silent = 'The server does not say how much this model can hold';
  if (context === null) return byHand(fields) ? `${silent}.` : `${silent}, so the session assumes ${count(session)}. Type the number if you know it.`;
  if (context > session) return `${count(session)} is the default. The server offers ${count(context)}. Type a larger number to use more of it.`;
  return `The server says that this model holds ${count(context)}.`;
}
