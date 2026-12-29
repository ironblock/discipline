import { describe, expect, it } from 'vitest';

import type { Kept, Models, Recommended, RecommendedServer, Tried } from '../drive/shell.ts';
import { canStart, EMPTY, entered, fieldOf, fieldsAfter, hasServers, isSameStart, keyIsHere, keyOf, offers, ownServers, recommends, unfilledSays, worthSeeing } from './setup.ts';
import type { Fields, Happening } from './setup.ts';

/** The setup page's fields as a sequence: what each thing that happens leaves in them. */
const after = (happenings: readonly Happening[], from: Fields = EMPTY) => happenings.reduce(fieldsAfter, from);

const KEPT: Kept = {
  folder: '~/projects/my-app',
  endpoint: 'http://localhost:8000/v1',
  model: 'my-model',
  contextWindow: 65_536,
  effort: null,
  askFirst: false,
  keyFor: 'http://localhost:8000',
  servers: [],
  serversUnread: null,
  back: true,
  instead: null,
};
const TWO: Models = {
  ok: true,
  models: [
    { id: 'my-model', context: 262_144, session: 131_072 },
    { id: 'other', context: null, session: 128_000 },
  ],
};

/** One ask of a server, and its answer. */
const answered = (said: Models): Happening[] => {
  const ask = Symbol('ask');
  return [
    { kind: 'asking', ask },
    { kind: 'answered', ask, said },
  ];
};

describe('the setup page’s fields', () => {
  it('fill the context window in with what a session takes of the model that is chosen', () => {
    const listed = after(answered(TWO));
    expect(listed).toMatchObject({ model: '', contextWindow: '', asked: { state: 'listed' } });
    const chosen = after([{ kind: 'model', model: 'my-model' }], listed);
    expect(chosen).toMatchObject({ model: 'my-model', contextWindow: '131072' });
    // The next model's is not the last one's.
    expect(after([{ kind: 'model', model: 'other' }], chosen)).toMatchObject({ model: 'other', contextWindow: '128000' });
  });

  it('choose the one model that a server lists', () => {
    expect(after(answered({ ok: true, models: [{ id: 'only', context: 32_768, session: 32_768 }] }))).toMatchObject({ model: 'only', contextWindow: '32768' });
  });

  it('keep what was kept, with a window that a person typed over the server’s', () => {
    const filled = after([{ kind: 'opened', kept: KEPT }, ...answered(TWO)]);
    expect(filled).toMatchObject({ model: 'my-model', contextWindow: '65536' });
    // A kept model that the server has no more is not started from by surprise.
    const gone = after([{ kind: 'opened', kept: { ...KEPT, model: 'gone' } }, ...answered(TWO)]);
    expect(gone.model).toBe('');
    // Nothing was typed the last time, so the field shows what a session takes.
    expect(after([{ kind: 'opened', kept: { ...KEPT, contextWindow: null } }, ...answered(TWO)]).contextWindow).toBe('131072');
  });

  it('pass on the window that a person typed, and leave the one that was filled in to the session', () => {
    const chosen = after([...answered(TWO), { kind: 'model', model: 'my-model' }]);
    const typed = (contextWindow: string) => after([{ kind: 'context-window', contextWindow }], chosen);
    expect(entered(chosen).contextWindow).toBe('');
    const passed = (contextWindow: string) => entered(typed(contextWindow)).contextWindow;
    expect(['262144', '65,536', '131,072', ''].map(passed)).toEqual(['262144', '65,536', '131,072', '']);
    // It stays the person's until they choose another model, whatever the server then says of it.
    expect(after(answered(TWO), typed('65536')).contextWindow).toBe('65536');
    expect(entered(after([{ kind: 'model', model: 'other' }], typed('65536'))).contextWindow).toBe('');
  });

  it('hold the level of effort that is kept, and pass on what is chosen: nothing for the server’s own default', () => {
    expect(entered(after([])).effort).toBe('');
    const kept: Happening = { kind: 'opened', kept: { ...KEPT, effort: 'xhigh' } };
    expect(entered(after([kept, ...answered(TWO), { kind: 'model', model: 'other' }])).effort).toBe('xhigh');
    expect(entered(after([kept, { kind: 'effort', effort: '' }])).effort).toBe('');
  });

  it('ask before nothing until the person says so, and hold what they chose the last time', () => {
    const ask = (askFirst: boolean): Happening => ({ kind: 'ask-first', askFirst });
    expect(entered(after([])).askFirst).toBe(false);
    expect(entered(after([ask(true)])).askFirst).toBe(true);
    const kept: Happening = { kind: 'opened', kept: { ...KEPT, askFirst: true } };
    expect(entered(after([kept, ...answered(TWO), { kind: 'model', model: 'other' }])).askFirst).toBe(true);
    expect(entered(after([kept, ask(false)])).askFirst).toBe(false);
  });

  it('do not pass on, or keep, what another start of the server or another server said', () => {
    const small: Models = { ok: true, models: [{ id: 'my-model', context: 32_768, session: 32_768 }] };
    const filled = after(answered(small));
    expect(filled).toMatchObject({ model: 'my-model', contextWindow: '32768' });
    const elsewhere: Happening = { kind: 'endpoint', endpoint: 'https://HOST/v1' };
    for (const next of [answered(TWO), [elsewhere, ...answered(TWO)]]) {
      const again = after(next, filled);
      expect(again).toMatchObject({ model: 'my-model', contextWindow: '131072' });
      expect(entered(again).contextWindow).toBe('');
    }
    // Where the other server gives no list, nothing is known of it.
    const silent = after([elsewhere, ...answered({ ok: false, error: 'No list.', kind: 'not-a-model-server' })], filled);
    expect([silent.contextWindow, entered(silent).contextWindow]).toEqual(['', '']);
    const typed = after([{ kind: 'context-window', contextWindow: '65536' }, elsewhere], filled);
    expect([typed.contextWindow, entered(typed).contextWindow]).toEqual(['65536', '65536']);
  });

  it('leave a model that was typed when the server lists none, or fails', () => {
    const typed: Happening = { kind: 'model', model: 'by-hand' };
    expect(after([typed, ...answered({ ok: true, models: [] })]).model).toBe('by-hand');
    expect(after([typed, ...answered({ ok: false, error: 'The server did not answer.', kind: 'unreachable' })]).model).toBe('by-hand');
  });

  it('do not hear an answer for an address or a key that was typed over, nor an earlier one', () => {
    const [asking, answer] = answered(TWO);
    for (const edit of [{ kind: 'endpoint', endpoint: 'https://HOST/v1' }, { kind: 'key', key: 'k' }, { kind: 'remove-key' }] satisfies Happening[]) {
      expect(after([asking!, edit, answer!]).asked).toEqual({ state: 'not-asked' });
    }
    const [again] = answered(TWO);
    expect(after([asking!, again!, answer!]).asked.state).toBe('asking');
  });

  it('say what to do about a refused key on this page, and leave every other sentence as it came', () => {
    const why = (kind: string, from: Happening[]) => {
      const { asked } = after([...from, ...answered({ ok: false, error: 'give one (--key-file)', kind })]);
      return asked.state === 'failed' ? asked.why : undefined;
    };
    expect(why('refused', [])).toMatch(/^The server asks for a key\. Type it in the field for the API key\./);
    expect(why('refused', [{ kind: 'key', key: 'typed' }])).toMatch(/^The server refused the key\. Type the key again\./);
    expect(why('refused', [{ kind: 'opened', kept: KEPT }])).toMatch(/^The server refused the key\./);
    // A company's gateway refuses a request in the same way.
    expect(why('refused', [])).toMatch(/If a gateway stands in front of the server, it may want a header of its own\./);
    // The kept key is another server's, so this one was sent none.
    const elsewhere: Happening[] = [{ kind: 'opened', kept: KEPT }, { kind: 'endpoint', endpoint: 'https://HOST/v1' }];
    expect(why('refused', elsewhere)).toMatch(/^The server asks for a key\./);
    expect(why('unreachable', [])).toBe('give one (--key-file)');
  });

  it('say which field a failure is about', () => {
    const failed = (kind: string) => fieldOf(after(answered({ ok: false, error: 'why', kind })).asked);
    expect(failed('refused')).toBe('key');
    expect(failed('unreachable')).toBe('endpoint');
    expect(failed('not-a-model-server')).toBe('endpoint');
    expect(failed('not-asked')).toBeUndefined();
  });
});

describe('the key that the shell is given', () => {
  it('is null for the kept one, what was typed over it, or none', () => {
    const opened = after([{ kind: 'opened', kept: KEPT }]);
    expect(keyOf(opened)).toBeNull();
    expect(keyOf(after([{ kind: 'key', key: 'typed' }], opened))).toBe('typed');
    // Removed, an empty field is a server that asks for none.
    expect(keyOf(after([{ kind: 'remove-key' }], opened))).toBe('');
    expect(keyOf(EMPTY)).toBe('');
  });

  it('is known to be for the server at the address, whatever its path, or for another', () => {
    const at = (endpoint: string) => keyIsHere(after([{ kind: 'opened', kept: KEPT }, { kind: 'endpoint', endpoint }]));
    expect([at('http://localhost:8000'), at('http://localhost:8000/v1')]).toEqual([true, true]);
    expect([at('http://localhost:8001/v1'), at('https://localhost:8000/v1'), at('localh'), at('')]).toEqual([false, false, false, false]);
  });

  it('goes with everything else that a session is started from', () => {
    expect(entered(after([{ kind: 'opened', kept: KEPT }]))).toEqual({ endpoint: 'http://localhost:8000/v1', key: null, model: 'my-model', contextWindow: '65536', effort: '', askFirst: false, servers: '', removed: [] });
  });
});

describe('the MCP servers', () => {
  const BLOCK = '{"mcpServers": {"notes": {"command": "notes-mcp"}}}';
  const pasted: Happening = { kind: 'servers', servers: BLOCK };
  const kept: Happening = { kind: 'opened', kept: { ...KEPT, servers: ['notes', 'web'] } };
  /** One try of them, and what came of it. */
  const tried = (said: Tried): Happening[] => {
    const ask = Symbol('try');
    return [
      { kind: 'trying', ask },
      { kind: 'tried', ask, said, beside: '' },
    ];
  };
  const STARTS: Tried = { ok: true, servers: [{ name: 'notes', titles: ['Find a note'], tools_tokens: 412 }], room: 9_000 };

  it('are the kept ones and those that are pasted, and a kept one goes by itself', () => {
    const said = (happenings: Happening[]) => {
      const fields = after(happenings);
      const { servers, removed } = entered(fields);
      return [hasServers(fields), fields.keptServers, servers, removed];
    };
    const gone = (name: string): Happening => ({ kind: 'remove-server', name });
    expect(said([])).toEqual([false, [], '', []]);
    expect(said([kept])).toEqual([true, ['notes', 'web'], '', []]);
    expect(said([kept, pasted])).toEqual([true, ['notes', 'web'], BLOCK, []]);
    expect(said([kept, gone('notes'), pasted])).toEqual([true, ['web'], BLOCK, ['notes']]);
    expect(said([kept, gone('web'), gone('notes')])).toEqual([false, [], '', ['web', 'notes']]);
  });

  it('are known by a try, which says nothing of another block, folder or window', () => {
    const known = after([pasted, ...tried(STARTS)]);
    expect(known.tried).toEqual({ state: 'tried', said: STARTS });
    // What has nothing to do with them leaves it.
    expect(after([{ kind: 'effort', effort: 'low' }, { kind: 'key', key: 'k' }], known).tried).toEqual(known.tried);
    const others: Happening[] = [{ kind: 'servers', servers: `${BLOCK} ` }, { kind: 'folder', folder: '~/projects/other' }, { kind: 'context-window', contextWindow: '32768' }, { kind: 'remove-server', name: 'web' }];
    for (const other of others) expect(after([other], known).tried).toEqual({ state: 'not-tried' });
  });

  it('do not hear a try of a block that was typed over', () => {
    const [trying, said] = tried(STARTS) as [Happening, Happening];
    const over: Happening = { kind: 'servers', servers: '{}' };
    expect(after([pasted, trying, over, said]).tried).toEqual({ state: 'not-tried' });
  });

  it('are waited for until the person stops that, and what came of them by then is heard', () => {
    const [trying, said] = tried(STARTS) as [Happening, Happening];
    const at = (...happenings: Happening[]) => {
      const { tried } = after([pasted, trying, ...happenings]);
      return tried.state === 'trying' ? tried.at : tried.state;
    };
    const [runs, stop]: Happening[] = [{ kind: 'try-runs' }, { kind: 'stop-trying' }];
    // The servers of the try before it may still end.
    expect([at(), at(runs!), at(runs!, stop!), at(runs!, stop!, said)]).toEqual(['waits', 'runs', 'ends', 'tried']);
    // A stop that comes late stops nothing.
    expect(at(runs!, said, stop!)).toBe('tried');
  });

  it('go on being tried beside another window, of whose room the answer says nothing', () => {
    const [trying, said] = tried({ ...STARTS, late: ['web'], crowded: 'The tools leave too little room.' }) as [Happening, Happening];
    const left = (...happenings: Happening[]) => after([...answered(TWO), pasted, trying, { kind: 'try-runs' }, ...happenings]).tried;
    // It fills the window in, while the person may be signing in.
    const chosen: Happening = { kind: 'model', model: 'my-model' };
    expect(left(chosen)).toMatchObject({ state: 'trying', at: 'runs' });
    expect(left(chosen, said)).toEqual({ state: 'tried', said: { ok: true, servers: [{ name: 'notes', titles: ['Find a note'], tools_tokens: 412 }], late: ['web'] } });
    // Back at the window that it was tried beside, all of it holds.
    expect(left(chosen, { kind: 'context-window', contextWindow: '' }, said)).toEqual(left(said));
    expect(canStart(left(said))).toBe(false);
  });

  it('let a start that waited for them go on only with what it was pressed with', () => {
    const then = after([{ kind: 'opened', kept: KEPT }, ...answered(TWO)]);
    const same = (...happenings: Happening[]) => isSameStart(then, after(happenings, then));
    expect([same(), same({ kind: 'effort', effort: 'low' })]).toEqual([true, true]);
    const others: Happening[] = [{ kind: 'endpoint', endpoint: 'https://HOST/v1' }, { kind: 'key', key: 'k' }, { kind: 'remove-key' }, { kind: 'model', model: 'other' }, { kind: 'context-window', contextWindow: '32768' }];
    for (const other of others) expect(same(other), other.kind).toBe(false);
    // What was typed and taken back is nothing else.
    expect(same({ kind: 'key', key: 'k' }, { kind: 'key', key: '' })).toBe(true);
  });

  it('let a session start without one that failed, and never with too many tools or a text that is none', () => {
    const at = (said: Tried) => after([pasted, ...tried(said)]).tried;
    const failed: Tried = { ok: true, servers: [{ name: 'notes', failed: 'It stopped before it listed its tools.' }] };
    const unfilled: Tried = { ok: true, servers: [{ name: 'notes', titles: ['Find a note'], tools_tokens: 412, unfilled: ['env.NOTES_KEY'] }] };
    expect([canStart(at(STARTS)), worthSeeing(at(STARTS))]).toEqual([true, false]);
    // Each is to be seen first: the session takes the place of the page.
    for (const said of [failed, unfilled]) expect([canStart(at(said)), worthSeeing(at(said))]).toEqual([true, true]);
    expect(canStart(at({ ...STARTS, crowded: 'The tools leave too little room.' }))).toBe(false);
    expect(canStart(at({ ok: false, error: 'This is not valid JSON.', at: 3 }))).toBe(false);
    expect(canStart(after([pasted]).tried)).toBe(false);
  });

  it('let a session start without the ones that said nothing, which it would wait for again', () => {
    const one: Tried = { ok: true, servers: [{ name: 'notes', failed: 'It did not list its tools within 10 minutes.' }], late: ['notes'] };
    const known = after([pasted, ...tried(one)]);
    expect(entered(known).without).toEqual(['notes']);
    // The block that is typed over it has none that is known.
    expect(entered(after([{ kind: 'servers', servers: '{}' }], known))).not.toHaveProperty('without');
    expect(entered(after([pasted, ...tried(STARTS)]))).not.toHaveProperty('without');
  });

  describe('that the project recommends', () => {
    const server = (name: string, digest = 'one'): RecommendedServer => ({ name, file: '.mcp.json', digest, copies: [], runs: `${name}-mcp`, network: false, folder: null, values: '', headers: '', cut: 0, replaces: false });
    const [jira, web] = [server('jira'), server('web')];
    const said = (...servers: RecommendedServer[]): Recommended => ({ servers, more: 0, unread: ['The app cannot read it.'] });
    const looked: Happening = { kind: 'recommended', folder: KEPT.folder!, said: said(jira, web) };
    const add = (one: RecommendedServer): Happening => ({ kind: 'add-server', server: one });
    const names = (fields: Fields) => offers(fields).map(({ name }) => name);

    it('are none of the person’s own until they add one, and then it is started with the others', () => {
      const opened = after([kept, looked]);
      expect([names(opened), ownServers(opened)]).toEqual([['jira', 'web'], ['notes', 'web']]);
      expect(entered(opened)).not.toHaveProperty('added');
      expect(hasServers(after([{ kind: 'opened', kept: KEPT }, looked]))).toBe(false);
      const both = after([add(jira), add(web)], opened);
      // One takes the place of a kept one that has its name.
      expect([names(both), ownServers(both)]).toEqual([[], ['notes', 'web', 'jira']]);
      expect(entered(both)).toMatchObject({ servers: '', removed: [], added: { jira: 'one', web: 'one' } });
      // Taken back, it is offered again, and the kept one is there as it was.
      const back = after([{ kind: 'remove-server', name: 'web' }], both);
      expect([names(back), ownServers(back), entered(back).removed]).toEqual([['web'], ['notes', 'web', 'jira'], []]);
    });

    it('are tried again once one was added', () => {
      const known = after([kept, looked, ...tried(STARTS)]);
      expect(known.tried.state).toBe('tried');
      expect(after([looked], known).tried).toEqual(known.tried);
      expect(after([add(jira)], known).tried).toEqual({ state: 'not-tried' });
    });

    it('are of the folder that was looked in, and go with it', () => {
      const added = after([kept, looked, add(jira)]);
      const elsewhere: Happening = { kind: 'folder', folder: '~/projects/other' };
      const there = after([elsewhere], added);
      expect([names(there), ownServers(there)]).toEqual([[], ['notes', 'web']]);
      expect(entered(there)).not.toHaveProperty('added');
      // An answer for the folder before comes late.
      expect(names(after([looked], there))).toEqual([]);
    });

    it('are not offered after a “Not now”, which leaves what was added', () => {
      const declined = after([kept, looked, add(jira), { kind: 'decline-servers' }]);
      expect([names(declined), ownServers(declined)]).toEqual([[], ['notes', 'web', 'jira']]);
      expect(declined.recommended.unread).toEqual(['The app cannot read it.']);
    });

    it('are named in one sentence, however many they are', () => {
      expect(recommends(['jira'])).toBe('This project recommends the MCP server jira.');
      expect(recommends(['jira', 'web'])).toBe('This project recommends the MCP servers jira and web.');
      expect(recommends(['a', 'b', 'c', 'd'])).toBe('This project recommends the MCP servers a, b, c, and d.');
      expect(recommends(['a', 'b', 'c', 'd', 'e'])).toBe('This project recommends the MCP servers a, b, c, and 2 more.');
    });
  });

  it('say where a value stands that nothing fills in', () => {
    expect(unfilledSays(['env.NOTES_KEY'])).toBe('Its block still has a placeholder in `env.NOTES_KEY`. Nothing fills it in here, so write the value itself there.');
    expect(unfilledSays(['env.NOTES_KEY', 'args'])).toBe('Its block still has placeholders in `env.NOTES_KEY` and `args`. Nothing fills them in here, so write the values themselves there.');
  });
});
