/**
 * A person's working day, WRITTEN HERE and not recorded: a session told a step at a time, as `diet` logs it. The stories of
 * the plain page stop it where they need it. Every node still comes out of `fold()`.
 */

import { BACKGROUND_OUTPUT_MOST, OUTPUT_FILE_MOST, holding } from '../drive/log.ts';
import type { FileRef, LogLine } from '../drive/log.ts';
import { fold } from '../session/fold.ts';
import type { Session } from '../session/fold.ts';

type Loose = Readonly<Record<string, unknown>>;

/** A call as the model makes it, and what comes of it: with no end, it runs still. */
export interface Call {
  readonly name: string;
  readonly args: Loose;
  /** What it gave: an output, or the more that its line says. */
  readonly gave?: string | Loose;
  readonly ms?: number;
}

export interface Step {
  /** The server refuses the pictures of its request, in these words, and it goes again without them. */
  readonly refuses?: string;
  readonly thinks?: string;
  readonly says?: string;
  readonly calls?: readonly Call[];
  /** More of its answer's line. */
  readonly ends?: Loose;
  /** The request has gone and nothing has come back, so far of so many tokens read; or the answer is still being written. */
  readonly so?: { readonly reads: number; readonly of: number } | 'writes';
}

/** The words that the standard tools end with, which is how a call of theirs is known to have landed. */
export const EDITED = (path: string) => `The file: ${path} has been updated. Here is the updated code:\n...`;
export const MADE = (path: string) => `Successfully created and wrote to new file: ${path}.`;

export class Day {
  readonly log: LogLine[] = [];
  #t = 0;
  #turn = 0;
  #calls = 0;

  constructor(more: Loose = {}) {
    this.put({
      kind: 'session.start',
      version: 60,
      opened: 1790000000000,
      model: 'my-model',
      substrate: 'own-server',
      registry_sha256: '0'.repeat(64),
      cwd: '~/projects/tally',
      fork_delivery: 'meditation',
      tools: ['bash', 'read', 'edit', 'write', 'grep', 'glob'],
      head: [{ role: 'system', content: 'You work in the project folder.' }],
      levers: { step_and_output_limits: 'max_steps:none:output_cap:none:clamped:131072:reported' },
      ...more,
    });
  }

  /** One line, MS after the one before. Its number, which later lines name it by. */
  put(line: Loose, ms = 200): number {
    this.#t += this.log.length === 0 ? 0 : ms;
    const seq = this.log.length;
    this.log.push({ seq, t: this.#t, ...line } as unknown as LogLine);
    return seq;
  }

  asks(text: string, more: Loose = {}): this {
    this.#turn += 1;
    this.put({ kind: 'ask', turn: this.#turn, text, ...more }, 4_000);
    this.put({ kind: 'settlement', from: 'awaiting', to: 'turn' }, 5);
    return this;
  }

  /** What the person says while the turn runs. READ: the model has read it since. */
  adds(text: string, read = false, more: Loose = {}): this {
    const steer = this.put({ kind: 'steer', turn: this.#turn, text, ...more });
    if (read) this.put({ kind: 'steered', turn: this.#turn, steer });
    return this;
  }

  step({ refuses, thinks, says, calls = [], ends = {}, so }: Step): this {
    const turn = this.#turn;
    const request = this.put({ kind: 'request', lane: 'trunk', turn });
    if (refuses !== undefined) this.put({ kind: 'request.retried', request, status: 400, attempt: 1, wait_ms: 0, image_refused: refuses });
    if (typeof so === 'object') {
      this.put({ kind: 'progress', request, total: so.of, cache: 0, processed: so.reads, time_ms: 4_000 }, 4_000);
      return this;
    }
    if (thinks !== undefined) this.put({ kind: 'delta', request, reasoning: thinks }, 900);
    if (says !== undefined) this.put({ kind: 'delta', request, text: says }, 600);
    const ids = calls.map(({ name, args }, index) => {
      const id = `call-${(this.#calls += 1)}`;
      const whole = JSON.stringify(args);
      // A call that is still being written breaks off before the end of its last text.
      this.put({ kind: 'delta', request, tool_call: { index, id, name, arguments: so === 'writes' ? whole.slice(0, -2) : whole } }, 700);
      return id;
    });
    if (so === 'writes') return this;
    this.put({ kind: 'response', to_request: request, text: says ?? '', ...(thinks !== undefined ? { reasoning: thinks } : {}), finish_reason: calls.length > 0 ? 'tool_calls' : 'stop', usage: { prompt_tokens: 9_000 + 700 * this.log.length, completion_tokens: 120 }, ...ends });
    calls.forEach(({ name, args, gave, ms = 60 }, i) => {
      if (gave === undefined) return;
      const more = typeof gave === 'string' ? (name === 'bash' ? { exit: 0, stdout: gave, stderr: '', shown: gave } : { shown: gave }) : gave;
      const ran = name === 'bash' ? { argv: ['bash', '-c', String(args['command'])], cwd: '~/projects/tally', isolation: 'sandbox', network: 'host', approval: { scope: 'off' } } : {};
      this.put({ kind: 'tool_call', request, turn, id: ids[i], name, arguments: JSON.stringify(args), outcome: 'ran', ...ran, ...more }, ms);
    });
    return this;
  }

  /** The last request fails. */
  fails(reason: string, message: string, more: Loose = {}): this {
    const request = this.put({ kind: 'request', lane: 'trunk', turn: this.#turn });
    this.put({ kind: 'request.failed', request, reason, message, partial: '', ...more }, 900);
    return this;
  }

  ends(reason = 'final'): this {
    this.put({ kind: 'turn.settled', turn: this.#turn, reason });
    this.put({ kind: 'settlement', from: 'turn', to: 'awaiting' }, 5);
    return this;
  }

  /** What the files of the turn that is over came to, as the log says a moment after it. */
  changes(changes: readonly Loose[], more: Loose = {}): this {
    this.put({ kind: 'files.changed', turn: this.#turn, changes, ...more });
    return this;
  }

  /** The person takes the last turn back. */
  undoes(more: Loose = {}): this {
    const ask = holding(this.log).findLast((line) => line.kind === 'ask');
    this.put({ kind: 'turn.undone', turn: this.#turn, from: ask?.seq, ...more }, 2_000);
    this.#turn -= 1;
    return this;
  }

  /** The context is rebuilt, between turns or under the one that runs. */
  refills(more: Loose = {}): this {
    this.put({ kind: 'meditation', at_turn: this.#turn, reason: 'window', prefix_hash_before: 'a'.repeat(64), prefix_hash_after: 'b'.repeat(64), ...more }, 3_000);
    return this;
  }

  session(): Session {
    return fold(this.log);
  }
}

/** What a server says that takes no pictures. */
export const NO_PICTURES = 'At most 0 image(s) may be provided in one prompt.';

/**
 * A server that refuses pictures, FILES: with the person's message, with what the model reads, and with what they say while
 * it works. In a second turn it refuses the rest of the request too, so the model has nothing of what stood in it.
 */
export function picturesRefused(...files: readonly FileRef[]): Day {
  const one = { files: files.slice(0, 1) };
  const reads = (path: string): Step => ({ says: 'I look at it.', calls: [{ name: 'read', args: { path }, gave: { shown: '', ...one } }] });
  const day = new Day()
    .asks('Make the scene look like this.', { files })
    .step({ refuses: NO_PICTURES, ...reads('shots/scene.png') })
    .adds('The shadows are the hard part.', true, one)
    .step({ refuses: NO_PICTURES, says: 'I cannot see pictures here. Say in words what is different.' })
    .ends()
    .asks('Then compare it with the old one.')
    .step(reads('shots/old.png'))
    .adds('This is an older one still.', true, one);
  const request = day.put({ kind: 'request', lane: 'trunk', turn: 2 });
  day.put({ kind: 'request.retried', request, status: 400, attempt: 1, wait_ms: 0, image_refused: NO_PICTURES });
  day.put({ kind: 'request.failed', request, reason: 'server', message: 'The model server does not allow this request (HTTP 403).', status: 403, partial: '' });
  return day.ends('failed');
}

/** Another model of the server refuses the pictures, FILES, that the one before it had taken. */
export function olderPicturesRefused(...files: readonly FileRef[]): Day {
  const day = new Day().asks('Make the scene look like this.', { files }).step({ says: 'The light has to come from the left.' }).ends();
  day.put({ kind: 'model.changed', from: 'my-model', to: 'small-model', window: 65_536, window_by: 'reported' });
  return day.asks('And how long is the shadow?').step({ refuses: NO_PICTURES, says: 'I cannot see the picture.' }).ends();
}

/** A command that printed more than the session keeps, and one in the background that was stopped for how much it printed. */
export function muchPrinted(): Day {
  const kept = (bytes: number) => ({ files: [{ path: `files/${'c'.repeat(64)}`, sha256: 'c'.repeat(64), media_type: 'text/plain', bytes }] });
  const day = new Day().asks('Count to the end, and watch the folder.').step({
    calls: [
      { name: 'bash', args: { command: './count --all' }, gave: { exit: 0, stdout: '1\n2\n3\n', stdout_bytes: Math.round(3.1 * 1024 ** 3), stderr: '', stderr_bytes: 0, shown: '1\n2\n3\n', ...kept(OUTPUT_FILE_MOST + 120) }, ms: 9_000 },
      { name: 'bash', args: { command: './watch', is_background: true }, gave: { stdout: '', stdout_bytes: 0, stderr: '', stderr_bytes: 0, shown: 'Background shell started.', background: 'bg_0123abcd' } },
    ],
  });
  day.step({ says: 'It has counted, and it watches.' }).ends();
  day.put({ kind: 'background.ended', job: 'bg_0123abcd', status: 'cancelled', ...kept(BACKGROUND_OUTPUT_MOST + 5_000) }, 60_000);
  return day;
}

const REPORT = { file_path: 'src/report.rs', old_string: '    pub fn print(&self, args: &Args) -> io::Result<()> {\n        let mut out = io::stdout().lock();', new_string: '    pub fn print(&self, args: &Args) -> io::Result<()> {\n        let mut out = io::stdout().lock();\n        if args.json {\n            return self.print_json(&mut out);\n        }' };
const CLI = { file_path: 'src/cli.rs', old_string: '    #[arg(long)]\n    pub no_header: bool,', new_string: '    #[arg(long)]\n    pub no_header: bool,\n    /// Print one JSON object for each file.\n    #[arg(long, conflicts_with = "no_header")]\n    pub json: bool,' };
const JSON_RS = 'use std::io::{self, Write};\n\nuse crate::report::Report;\n\nimpl Report {\n    /// One object for each file, and then one with the totals.\n    pub fn print_json(&self, out: &mut impl Write) -> io::Result<()> {\n        for file in &self.files {\n            serde_json::to_writer(&mut *out, file)?;\n            writeln!(out)?;\n        }\n        serde_json::to_writer(&mut *out, &self.total)?;\n        writeln!(out)\n    }\n}\n';
const FAILS = '   Compiling tally v0.3.1 (~/projects/tally)\n    Finished `test` profile [unoptimized + debuginfo] target(s) in 13.62s\n     Running unittests src/main.rs\n\nrunning 9 tests\ntest json::prints_one_object_for_each_file ... FAILED\n\nfailures:\n    json::prints_one_object_for_each_file\n        left: {"words":412}\n        right: {"file":"README.md","words":412}\n\ntest result: FAILED. 8 passed; 1 failed; 0 ignored; finished in 0.04s\n';

/** A long turn: a flag for a small command-line tool, through three files and a test that fails once. UPTO stops it after that many steps. */
export function flag(upto = Infinity): Day {
  const steps: readonly Step[] = [
    {
      thinks: 'They want a --json flag. I need to know where the arguments are read and where the output is printed, so I look at the layout of src/ first.',
      says: 'I look at how the tool is laid out first.',
      calls: [
        { name: 'glob', args: { pattern: '**/*.rs', path: 'src' }, gave: 'Found 3 file(s) matching "**/*.rs" in the workspace directory, sorted by modification time (newest first):\n---\nsrc/report.rs\nsrc/cli.rs\nsrc/main.rs' },
        { name: 'grep', args: { pattern: 'fn print', path: 'src' }, gave: 'Found 1 match for pattern "fn print" in path "src":\n---\nsrc/report.rs:41:    pub fn print(&self, args: &Args) -> io::Result<()> {' },
      ],
    },
    { calls: [{ name: 'read', args: { path: 'src/report.rs', offset: 40, limit: 49 }, gave: Array.from({ length: 49 }, (_, i) => `    line ${i + 40} of the report`).join('\n') }] },
    {
      thinks: 'The format is decided in one place, Report::print. The table stays the default, so an early return for JSON is enough.',
      says: 'The output is decided in one place, `Report::print`. I add the flag, and a branch there that prints JSON.',
      calls: [
        { name: 'edit', args: CLI, gave: EDITED('src/cli.rs') },
        { name: 'edit', args: REPORT, gave: EDITED('src/report.rs') },
        { name: 'write', args: { path: 'src/json.rs', content: JSON_RS }, gave: MADE('src/json.rs') },
      ],
    },
    { says: 'Now the tests.', calls: [{ name: 'bash', args: { command: 'cargo test --quiet' }, gave: { exit: 101, stdout: FAILS, stderr: '', shown: FAILS }, ms: 14_200 }] },
    {
      thinks: 'The file name is missing from each object. `Counts` has no field for it.',
      says: 'The name of the file is missing from each object.',
      calls: [
        { name: 'edit', args: { file_path: 'src/report.rs', old_string: 'pub struct Counts {', new_string: 'pub struct Counts {\n    pub file: String,' }, gave: EDITED('src/report.rs') },
        { name: 'bash', args: { command: 'cargo test --quiet' }, gave: 'running 9 tests\n.........\ntest result: ok. 9 passed; 0 failed; 0 ignored; finished in 0.04s\n', ms: 9_400 },
      ],
    },
    {
      says: 'Done. `tally --json` prints one object for each file, and a last one with the totals:\n\n```\n$ tally --json README.md src/main.rs\n{"file":"README.md","words":412,"lines":61,"bytes":2710}\n{"file":"src/main.rs","words":131,"lines":48,"bytes":1204}\n{"total":{"words":543,"lines":109,"bytes":3914}}\n```\n\n- The table stays the default, and the exit codes are as they were.\n- `--json` and `--no-header` together are refused, since only the table has a header.\n- All nine tests pass. Two of them are new, one for each shape.',
    },
  ];
  const day = new Day().asks('Add a --json flag to tally, so that I can pipe the counts into jq. Keep the table as the default.');
  for (const step of steps.slice(0, upto)) day.step(step);
  return upto >= steps.length ? day.ends() : day;
}
