/**
 * AN AUTHORED SESSION for the approval prompt (#389): T1's opening (#177), the
 * operator asking for the dependencies and the port of the dev server. Not a
 * record: hand-written in the script language of `script.ts`, so that the canned
 * transport asks the operator as `serve` does (#298 point 8). Its numbers are
 * plausible, not measured.
 *
 * `npm install` waits on the operator. With a yes the beat plays on: it runs,
 * carrying the decision, and then a change to `vite.config.ts` waits, unless the
 * yes was to everything; and the model answers. Declined, a call is refused
 * `declined`, and the model says that it leaves it.
 *
 * Placed, it is a v61 log: every bash call carries its `cwd`, a decision has no
 * `why`, and `projections.ts` hands it to `diet check-log` with the rest.
 */

import type { Beat } from './specimen.ts';
import type { Timings, Unplaced } from './script.ts';

const timings = (prompt_n: number, cache_n: number, prompt_ms: number, predicted_n: number, predicted_ms: number): Timings => ({ prompt_n, cache_n, prompt_ms, predicted_n, predicted_ms });

/** Where T1's experiment lives: a tilde path, never expanded (#388 5982826236). */
export const T1_CWD = '~/git/experiments/t1';

export const APPROVAL: readonly Beat[] = [
  {
    trigger: 'open',
    events: [
      {
        kind: 'session.start',
        t: 0,
        arm: 'diet',
        model: 'a 27B instruct model, Q4, one 24 GB GPU',
        slots: 1,
        trunk_slot: 0,
        phase: 'build',
        version: 61,
        system: { text: 'You are working in a fresh Vite project. Run commands with the bash tool.', tokens: 640 },
      },
    ],
  },
  {
    trigger: 'send',
    events: [
      { kind: 'ask', t: 0, turn: 1, text: 'Install the dependencies, and let the dev server use port 5187.' },
      { kind: 'request', t: 30, id: 'q/1', lane: 'trunk', slot: 0, turn: 1 },
      {
        kind: 'response',
        t: 1400,
        id: 'q/1#response',
        to_request: 'q/1',
        reasoning: 'A fresh project: install first.',
        text: 'Installing the dependencies first.',
        stop: 'tool',
        timings: timings(700, 0, 410, 38, 940),
      },
      {
        kind: 'tool.begin',
        t: 1420,
        id: 't/1',
        turn: 1,
        after: 'q/1#response',
        tool: 'bash',
        args: { command: 'npm install' },
        cwd: T1_CWD,
        prompt: {
          declined: [
            { kind: 'request', t: 20, id: 'q/1d', lane: 'trunk', slot: 0, turn: 1 },
            {
              kind: 'response',
              t: 900,
              id: 'q/1d#response',
              to_request: 'q/1d',
              text: 'Understood: I will not install anything. Tell me how you would like the dependencies installed and I will go from there.',
              stop: 'stop',
              timings: timings(64, 738, 60, 31, 820),
            },
            { kind: 'turn.settled', t: 910, turn: 1, reason: 'final' },
          ],
        },
      },
      { kind: 'tool.end', t: 9400, id: 't/1', exit: 0, output: '\nadded 212 packages, and audited 213 packages in 8s\n\nfound 0 vulnerabilities\n' },
      { kind: 'request', t: 9420, id: 'q/2', lane: 'trunk', slot: 0, turn: 1 },
      {
        kind: 'response',
        t: 10600,
        id: 'q/2#response',
        to_request: 'q/2',
        reasoning: 'The port stands in the config of the dev server.',
        text: 'Now the port.',
        stop: 'tool',
        timings: timings(96, 738, 80, 30, 1050),
      },
      {
        kind: 'tool.begin',
        t: 10620,
        id: 't/2',
        turn: 1,
        after: 'q/2#response',
        tool: 'edit',
        args: { file_path: 'vite.config.ts', old_string: 'export default defineConfig({});', new_string: 'export default defineConfig({\n  server: { port: 5187 },\n});' },
        cwd: T1_CWD,
        prompt: {
          declined: [
            { kind: 'request', t: 20, id: 'q/2d', lane: 'trunk', slot: 0, turn: 1 },
            {
              kind: 'response',
              t: 900,
              id: 'q/2d#response',
              to_request: 'q/2d',
              text: 'The dependencies are installed, and I leave the config as it is.',
              stop: 'stop',
              timings: timings(58, 864, 50, 20, 640),
            },
            { kind: 'turn.settled', t: 910, turn: 1, reason: 'final' },
          ],
        },
      },
      { kind: 'tool.end', t: 10700, id: 't/2', exit: 0, output: 'The file: vite.config.ts has been updated.', standard: true },
      { kind: 'request', t: 10640, id: 'q/3', lane: 'trunk', slot: 0, turn: 1 },
      {
        kind: 'response',
        t: 12100,
        id: 'q/3#response',
        to_request: 'q/3',
        text: 'The dependencies are installed, and the dev server uses port 5187. Run `npm run dev` to start it when you want it.',
        stop: 'stop',
        timings: timings(58, 864, 50, 44, 1400),
      },
      { kind: 'turn.settled', t: 12110, turn: 1, reason: 'final' },
    ],
  },
];

/**
 * The approved session as its log has it, with no operator at the keyboard: a yes to everything 4.2 s after `t/1` was
 * held, which each line has, and no prompt (the log has none). What the replay story draws and `projections.ts` hands
 * to `diet check-log`.
 */
export const APPROVED: readonly Beat[] = APPROVAL.map((beat) => ({
  ...beat,
  events: beat.events.map((e): Unplaced => {
    if (e.kind === 'tool.begin') return Object.fromEntries(Object.entries(e).filter(([key]) => key !== 'prompt')) as Unplaced;
    return e.kind === 'tool.end' ? { ...e, approval: { scope: 'session', decided_at: 1420 + 4200 } } : e;
  }),
}));
