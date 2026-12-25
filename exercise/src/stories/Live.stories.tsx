import type { Meta, StoryObj } from '@storybook/react-vite';
import { useState } from 'react';
import { expect, userEvent, waitFor, within } from 'storybook/test';

import capped from '../../../diet/drive/fixtures/a-capped-turn.jsonl?raw';
import cutOff from '../../../diet/formats/log/fixtures/valid/an-answer-cut-off-inside-a-call.jsonl?raw';
import phaseLibrary from '../../../diet/formats/log/fixtures/valid/a-v8-session-in-a-phase-library.jsonl?raw';
import toolCallFailed from '../../../diet/formats/log/fixtures/valid/a-v3-tool-call-failed-under-policy.jsonl?raw';
import toolCallRefused from '../../../diet/formats/log/fixtures/valid/a-v3-tool-call-refused.jsonl?raw';
import approvalsOff from '../../../diet/formats/log/fixtures/valid/a-v7-call-that-ran-with-approvals-off.jsonl?raw';
import phaseMoved from '../../../diet/formats/log/fixtures/valid/a-v7-seam-that-moved-a-phase.jsonl?raw';
import deliveredNote from '../../../diet/formats/log/fixtures/valid/a-v7-imperative-delivery-after-an-ask.jsonl?raw';
import recalledNote from '../../../diet/formats/log/fixtures/valid/a-v7-recall-after-an-ask.jsonl?raw';
import refillMessage from '../../../diet/formats/log/fixtures/valid/a-v7-seam-whose-refill-is-a-message.jsonl?raw';
import leversDeclared from '../../../diet/formats/log/fixtures/valid/a-v7-session-declaring-its-levers.jsonl?raw';
import selfCapturePatch from '../../../diet/formats/log/fixtures/valid/a-v7-self-capture-patch-named-by-its-lane.jsonl?raw';
import keptFromAsk from '../../../diet/formats/log/fixtures/valid/a-v39-note-vouched-user-stated-and-a-keep-from-the-ask.jsonl?raw';
import overflowInferred from '../../../diet/formats/log/fixtures/valid/a-v7-overflow-told-from-the-prompts-size.jsonl?raw';
import windowMeditation from '../../../diet/formats/log/fixtures/valid/a-v7-window-seam-under-the-turn-it-makes-fit.jsonl?raw';
import poolRefused from '../../../diet/formats/log/fixtures/valid/a-v7-fork-refused-for-the-pool-and-one-that-may-displace-the-trunk-cache.jsonl?raw';
import backgroundCalls from '../../../diet/formats/log/fixtures/valid/a-v7-call-started-in-the-background.jsonl?raw';
import triggeredForks from '../../../diet/formats/log/fixtures/valid/a-v7-gap-with-two-triggered-forks.jsonl?raw';
import auditedMeditation from '../../../diet/formats/log/fixtures/valid/a-v7-seam-audited-on-its-lane-and-warmed.jsonl?raw';
import operatorEdits from '../../../diet/formats/log/fixtures/valid/a-v7-operator-edit-and-flag-carried-by-a-seam.jsonl?raw';
import meditationBackground from '../../../diet/formats/log/fixtures/valid/a-v7-seam-that-listed-a-running-background-command.jsonl?raw';
import meditationHeld from '../../../diet/formats/log/fixtures/valid/a-v7-seam-held-for-the-operator-then-refilled-anyway.jsonl?raw';
import tailKeptNone from '../../../diet/formats/log/fixtures/valid/a-v7-seam-whose-tail-kept-no-turn.jsonl?raw';
import stepKeptCollapsed from '../../../diet/formats/log/fixtures/valid/a-v51-refill-that-keeps-a-step-collapsed.jsonl?raw';
import answeredTurn from '../../../diet/formats/log/fixtures/valid/an-answered-turn.jsonl?raw';
import meditationReconciles from '../../../diet/formats/log/fixtures/valid/a-v8-meditation-right-after-a-meditation-audits-its-refill.jsonl?raw';
import toolCallRan from '../../../diet/formats/log/fixtures/valid/a-v3-tool-call-that-ran.jsonl?raw';
import forks from '../../../diet/formats/log/fixtures/valid/a-v5-scoping-fork-that-patched-and-a-read-fork-that-declined.jsonl?raw';
import gestures from '../../../diet/formats/log/fixtures/valid/a-v32-operator-keep-fork-and-shadow.jsonl?raw';
import suggestions from '../../../diet/formats/log/fixtures/valid/a-v34-shadow-suggestions.jsonl?raw';
import pins from '../../../diet/formats/log/fixtures/valid/a-v52-the-operators-pin-told-edited-and-retired.jsonl?raw';
import steered from '../../../diet/formats/log/fixtures/valid/a-v53-messages-sent-while-a-turn-ran.jsonl?raw';
import changedEffort from '../../../diet/formats/log/fixtures/valid/a-change-of-effort-and-a-refused-one.jsonl?raw';
import changedModel from '../../../diet/formats/log/fixtures/valid/a-change-of-model-and-back.jsonl?raw';
import takenBack from '../../../diet/formats/log/fixtures/valid/a-turn-that-was-taken-back.jsonl?raw';
import ownCommands from '../../../diet/formats/log/fixtures/valid/the-operators-own-commands.jsonl?raw';
import refusedCommand from '../../../diet/formats/log/fixtures/valid/a-command-whose-message-the-server-refused.jsonl?raw';
import closedCommand from '../../../diet/formats/log/fixtures/valid/a-command-told-in-a-tangent-that-was-closed.jsonl?raw';
import fromNotes from '../../../diet/formats/log/fixtures/valid/a-session-that-goes-on-from-its-notes-alone.jsonl?raw';
import leftOut from '../../../diet/formats/log/fixtures/valid/a-session-that-goes-on-without-the-end-of-the-one-before.jsonl?raw';
import corrections from '../../../diet/formats/log/fixtures/valid/a-v41-a-refused-change-accepted-and-one-left-open.jsonl?raw';
import wrapped from '../../../diet/formats/log/fixtures/valid/a-v35-operator-wrap.jsonl?raw';
import { App, PHASES } from '../App.tsx';
import { RECORDINGS } from '../drive/recordings.ts';
import { fold } from '../session/fold.ts';
import { SessionView } from '../ui/SessionView.tsx';
import { Composer } from '../ui/Composer.tsx';
import type { SessionState } from '../session/fold.ts';
import { respelled } from '../drive/spelling.ts';
import { tokens } from '../ui/format.ts';
import { outcomeOf } from '../ui/sets.ts';
import { png } from '../drive/png.ts';
import { contrast } from './contrast.ts';
import type { EventSourceLike, Web } from '../drive/http.ts';
import rehearsal from '../drive/served/rehearsal-turns-1-4.log?raw';
import { TANGENT_OPEN } from '../drive/served/tangent.ts';
import { SELF_CAPTURE } from '../drive/served/self-capture.ts';
import { PHASE_PROPOSED, PHASE_PROPOSED_WITH_MEMORY, PHASE_RULED_CONTINUE } from '../drive/served/phase-proposal.ts';
import type { LogLine } from '../drive/log.ts';
import { MODEL_PROPOSED, OPERATOR_ASKED, PHASE_IDLE, PHASE_OPENED } from '../drive/phase-keys.ts';
import { NO_COMMANDS } from '../drive/served/no-commands.ts';
import { STOPPED_IN_PREFILL, STOPPED_IN_PREFILL_AFTER } from '../drive/served/stopped-in-prefill.ts';

/**
 * The canned transport, driven for real: type an ask, watch it stream, let
 * the interviews run in the idle gap, move to build, refill. The model's
 * side is scripted (the specimen); the timing is real unless sped up.
 */
const meta = {
  title: 'Session/Live',
  component: App,
  parameters: { layout: 'fullscreen' },
  args: { speed: 1 },
  argTypes: { speed: { control: { type: 'select' }, options: [1, 2, 4, 10] } },
} satisfies Meta<typeof App>;

export default meta;
type Story = StoryObj<typeof meta>;

/** What the composer says about the session now. */
const says = (root: HTMLElement) => root.querySelector('.ex-composer__state')?.textContent;

/** To drive by hand. As a test it only looks: the session opened, primed, and it is your turn. */
export const Canned: Story = {
  name: 'drive the canned session',
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(canvasElement.querySelector('.ex-trunk .ex-block')).not.toBeNull());
    await waitFor(async () => expect(says(canvasElement)).toBe('your turn'));
  },
};

/** Driven: an ask, sent from the composer, runs its turn -- the trunk writes, the turn settles -- and hands it back. */
export const Driven: Story = {
  name: 'an ask, driven, settles and hands back the turn',
  // Faster than a person would watch: the turn is the test, not its pace.
  args: { speed: 40 },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(says(canvasElement)).toBe('your turn'));
    const blocks = () => canvasElement.querySelectorAll('.ex-trunk .ex-block').length;
    const answers = () => canvasElement.querySelectorAll('.ex-trunk [data-tone="assistant"]').length;
    const before = blocks();
    const answered = answers();
    await userEvent.type(canvasElement.querySelector('textarea') as HTMLTextAreaElement, 'Where is the output format decided?{Enter}');
    // Ordered by events, not caught in passing: a new answer exists only once the ask's turn ran, so it stands in for
    // seeing the turn start -- a transient state a loaded browser can stall past. The turn is over when that answer is
    // drawn and the turn is handed back. Under the browser project's 15 s test timeout, so a turn that never runs or
    // never settles fails here, saying so.
    await waitFor(
      async () => {
        await expect(answers()).toBeGreaterThan(answered);
        await expect(says(canvasElement)).toBe('your turn');
      },
      { timeout: 10_000 },
    );
    await expect(blocks()).toBeGreaterThan(before + 1);
  },
};

/**
 * A stand-in for `diet-drive serve` (#288): LOG, line by line, as the server-sent events its `/events` sends --
 * each line a `data:` with its `<opened>-<seq>` id -- once the stream opens; every `fetch` answered 200.
 */
function serving(log: string): Web {
  const lines = log.trimEnd().split('\n');
  const opened = (JSON.parse(lines[0] ?? '{}') as { opened?: number }).opened;
  class Served implements EventSourceLike {
    readyState = 0;
    onopen: ((event: Event) => void) | null = null;
    onmessage: ((event: MessageEvent<string>) => void) | null = null;
    onerror: ((event: Event) => void) | null = null;
    addEventListener(): void {}
    constructor(readonly url: string) {
      setTimeout(() => {
        if (this.readyState === 2) return;
        this.readyState = 1;
        this.onopen?.(new Event('open'));
        for (const data of lines) this.onmessage?.(new MessageEvent('message', { data, lastEventId: `${opened}-${(JSON.parse(data) as { seq: number }).seq}` }));
      }, 0);
    }
    close(): void {
      this.readyState = 2;
    }
  }
  return { EventSource: Served, fetch: async () => new Response('{}', { status: 200 }) };
}

/** What the stand-in below was posted, in order: each command's JSON body. */
const posted: unknown[] = [];

/** `serving`, keeping what the page posts to `/commands`. */
function posting(log: string): Web {
  return {
    ...serving(log),
    fetch: async (url, init) => {
      if (/(^|\/)commands$/.test(String(url)) && typeof init?.body === 'string') posted.push(JSON.parse(init.body));
      return new Response('{}', { status: 200 });
    },
  };
}

/** `posting`, with no file that the log names. */
function keepingNoFile(log: string): Web {
  const web = posting(log);
  return { ...web, fetch: async (url, init) => (/(^|\/)files\//.test(String(url)) ? new Response(null, { status: 404 }) : web.fetch(url, init)) };
}

/** `posting`, and what a wrap of the result at line CALL has the server read again: TOKENS (#1035). */
function costing(log: string, call: number, tokens: number): Web {
  const web = posting(log);
  return { ...web, fetch: async (url, init) => (String(url).endsWith(`wrap-preview/${call}`) ? Response.json({ tokens }) : web.fetch(url, init)) };
}

/** `posting`, every command refused with REFUSED, as serve refuses one (409). */
function refusing(log: string, refused: string): Web {
  return {
    ...serving(log),
    fetch: async (url, init) => {
      if (/(^|\/)commands$/.test(String(url)) && typeof init?.body === 'string') posted.push(JSON.parse(init.body));
      return new Response(JSON.stringify({ refused }), { status: 409, headers: { 'Content-Type': 'application/json' } });
    },
  };
}

/** `posting`, every command held unanswered: what a second press sends while the first is still out. */
function holding(log: string): Web {
  return {
    ...serving(log),
    fetch: async (url, init) => {
      if (/(^|\/)commands$/.test(String(url)) && typeof init?.body === 'string') posted.push(JSON.parse(init.body));
      return new Promise<Response>(() => {});
    },
  };
}

/** A log, its last line -- the session's end -- cut: the session awaits the operator. */
const open = (log: string) => log.trimEnd().split('\n').slice(0, -1).join('\n');
/** A log, as it stands, then an ask taken: a turn runs. */
const asked = (log: string) => {
  const lines = log.trimEnd().split('\n');
  const seq = lines.length;
  return [...lines, JSON.stringify({ seq, t: 99, kind: 'ask', turn: 9, text: 'and then?' }), JSON.stringify({ seq: seq + 1, t: 99, kind: 'settlement', from: 'awaiting', to: 'turn' })].join('\n');
};

/** A log that awaits the operator, then an ask taken: a turn runs. */
const inTurn = (log: string) => {
  const lines = open(log).split('\n');
  const seq = lines.length;
  return [...lines, JSON.stringify({ seq, t: 99, kind: 'ask', turn: 9, text: 'and then?' }), JSON.stringify({ seq: seq + 1, t: 99, kind: 'settlement', from: 'awaiting', to: 'turn' })].join('\n');
};

/** The rehearsal's log up to the line with SEQ (#177): a session as `serve` wrote it, from its start. */
const rehearsalTo = (seq?: number) => {
  const lines = rehearsal.trimEnd().split('\n');
  const end = seq === undefined ? lines.length : lines.findIndex((line) => (JSON.parse(line) as { seq: number }).seq === seq) + 1;
  return lines.slice(0, end).join('\n') + '\n';
};

/**
 * `?drive`, served a real session (#288): four turns from the rehearsal drive, the fourth stopped mid-answer with
 * its prefill's progress lines and no response. The page went blank on such a line until it read the log's own
 * frame shape; here it draws all four.
 */
export const Served: Story = {
  name: '?drive: a session serve wrote, a stopped turn among it',
  args: { drive: true, web: serving(rehearsalTo()) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(canvasElement.querySelectorAll('.ex-trunk [data-tone="assistant"]').length).toBe(4));
    await expect(canvasElement.querySelectorAll('.ex-trunk [data-tone="user"]').length).toBe(4);
    await waitFor(async () => expect(says(canvasElement)).toBe('your turn'));
    // Turn 4 was stopped while writing, its prompt read whole: its footer says how far it wrote, beside the `cancelled` badge (#294).
    const feet = [...canvasElement.querySelectorAll('.ex-trunk [data-tone="assistant"] .ex-block__foot')].map((f) => f.textContent ?? '');
    await expect(feet.some((line) => line.includes('wrote for 3.5 s'))).toBe(true);
  },
};

/** `?drive` mid-prefill on a warm turn: the header counts the new part read, past the cache, of the new part. */
export const ServedReading: Story = {
  name: '?drive: a warm prefill in flight, metered as serve framed it',
  // Turn 4's third progress line: total 2334, cache 1767, processed 1818 -- 51 of 567 new tokens read.
  args: { drive: true, web: serving(rehearsalTo(1185)) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(canvasElement.querySelectorAll('.ex-trunk [data-tone="assistant"]').length).toBe(4));
    const reading = [...canvasElement.querySelectorAll('.ex-trunk .ex-block__head .ex-block__flow')].map((f) => f.textContent ?? '');
    await expect(reading.some((line) => line.startsWith('+51 of 567 tok in '))).toBe(true);
  },
};

/**
 * `?drive`, a turn stopped mid-prefill (#294). No turn in the rehearsal stopped in prefill, so the log past turn 4's
 * third progress line is CONSTRUCTED (`served/stopped-in-prefill.ts`, ruled on #294): the block says how far the
 * read got and that it was cut short, and that nothing was written.
 */
export const ServedStoppedReading: Story = {
  name: '?drive: a turn stopped mid-prefill, drawn as read that far (a constructed stop)',
  args: {
    drive: true,
    web: serving(rehearsalTo(STOPPED_IN_PREFILL_AFTER) + STOPPED_IN_PREFILL.map((line) => JSON.stringify(line)).join('\n') + '\n'),
  },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(says(canvasElement)).toBe('your turn'));
    const last = [...canvasElement.querySelectorAll('.ex-trunk [data-tone="assistant"]')].at(-1) as HTMLElement;
    await expect(last.querySelector('.ex-block__head .ex-block__flow')?.textContent).toMatch(/^\+51 of 567 tok in 148 ms \(.+ t\/s pp\) · cut short$/);
    await expect(last.querySelector('.ex-block__foot')?.textContent).toContain('wrote nothing');
  },
};

/** Ended from the page (#289): the end control asks once, then sends `end`; the session says it has ended. */
export const Ended: Story = {
  name: 'end, from the page: asked once, then the session has ended',
  args: { speed: 40 },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(says(canvasElement)).toBe('your turn'));
    const end = canvasElement.querySelector('.ex-composer__end') as HTMLButtonElement;
    await userEvent.click(end);
    await expect(end.textContent).toBe('end the session?');
    await expect(says(canvasElement)).toBe('your turn');
    // Answered once the question has been there to read.
    await new Promise((resolve) => setTimeout(resolve, 600));
    await userEvent.click(end);
    await waitFor(async () => expect(says(canvasElement)).toBe('the session has ended'));
    await expect((canvasElement.querySelector('.ex-composer__end') as HTMLButtonElement).disabled).toBe(true);
  },
};

/** Not ended by accident (#289): a double click, or Enter pressed twice at once, only asks. */
export const NotEndedByAccident: Story = {
  name: 'end, not by a double click or a double Enter: it only asks',
  args: { speed: 40 },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(says(canvasElement)).toBe('your turn'));
    const end = canvasElement.querySelector('.ex-composer__end') as HTMLButtonElement;
    await userEvent.dblClick(end);
    await expect(end.textContent).toBe('end the session?');
    end.blur();
    await waitFor(async () => expect(end.textContent).toBe('end'));
    end.focus();
    await userEvent.keyboard('{Enter}{Enter}');
    await waitFor(async () => expect(end.textContent).toBe('end the session?'));
    await new Promise((resolve) => setTimeout(resolve, 300));
    await expect(says(canvasElement)).toBe('your turn');
  },
};

/**
 * `?drive`, a turn that hit its output cap (#290): `capped` on the response, the turn settled `failed` -- track three's
 * fixture. The answer says it hit max tokens, the turn's end says so in place of a failed request, and neither the
 * ask nor what it wrote is in the model's context (ruled 5969941559).
 */
export const ServedCapped: Story = {
  name: '?drive: a turn that hit max tokens, so no answer',
  args: { drive: true, web: serving(capped) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(canvasElement.querySelector('.ex-turnend')).not.toBeNull());
    const answer = canvasElement.querySelector('.ex-trunk [data-tone="assistant"]') as HTMLElement;
    await expect(answer.querySelector('.ex-stop[data-level="warn"]')?.textContent).toBe('hit max tokens');
    await expect(answer.querySelector('.ex-context-out')).not.toBeNull();
    await expect(canvasElement.querySelector('.ex-trunk [data-tone="user"] .ex-context-out')).not.toBeNull();
    const end = canvasElement.querySelector('.ex-turnend') as HTMLElement;
    await expect(end.dataset['level']).toBe('warn');
    await expect(end.textContent).toContain('hit max tokens, so no answer');
    await expect(end.textContent).not.toContain('a request failed');
  },
};

/** `?drive`, an answer that max tokens cut off inside a `write` (#431): neither that call nor the one before it ran, and each says so. */
export const ServedCutOffInsideACall: Story = {
  name: '?drive: a call that max tokens cut off wrote nothing',
  args: { drive: true, web: serving(cutOff) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(canvasElement.querySelector('.ex-turnend')).not.toBeNull());
    const calls = [...canvasElement.querySelectorAll<HTMLElement>('.ex-trunk [data-tone="tool"]')];
    await expect(calls.map((call) => call.querySelector('.ex-call-outcome')?.textContent ?? null)).toEqual([null, null, 'cut off at max tokens', 'cut off at max tokens']);
    await expect(calls[2]!.textContent).toContain('did not run');
    await expect(calls[3]!.textContent).toContain('nothing was written');
    await expect(canvasElement.querySelector('.ex-trunk')!.textContent).not.toContain('running ·');
  },
};

/** The same turn with the finish spelled `max_tokens`, diet's other capped spelling: the badge reads `capped`, not the word. */
export const ServedCappedMaxTokens: Story = {
  name: '?drive: a turn capped under another finish spelling, still hit max tokens',
  args: { drive: true, web: serving(capped.replace('"finish_reason":"length"', '"finish_reason":"max_tokens"')) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(canvasElement.querySelector('.ex-turnend')).not.toBeNull());
    const answer = canvasElement.querySelector('.ex-trunk [data-tone="assistant"]') as HTMLElement;
    await expect(answer.querySelector('.ex-stop[data-level="warn"]')?.textContent).toBe('hit max tokens');
  },
};

/**
 * The one tool call `serve` drew from a courier's v3 fixture (#297), once its outcome line has arrived: the fixture
 * ends there, the turn still open, as a drive's log does between a call and the step after it.
 */
const servedCall = async (root: HTMLElement) => {
  await waitFor(async () => {
    const calls = root.querySelectorAll<HTMLElement>('.ex-trunk [data-tone="tool"]');
    await expect(calls.length).toBe(1);
    await expect(calls[0]!.textContent).not.toContain('running ·');
  });
  return root.querySelector<HTMLElement>('.ex-trunk [data-tone="tool"]')!;
};

/** `?drive`, log v3 (#300): a call that ran -- I0's streamed turn, its fragments assembled -- and what confined it. */
export const ServedToolCallRan: Story = {
  name: '?drive: a tool call that ran, and what confined it (v3)',
  args: { drive: true, web: serving(toolCallRan) },
  play: async ({ canvasElement }) => {
    const call = await servedCall(canvasElement);
    await expect(call.querySelector('.ex-call-outcome')).toBeNull();
    await expect(call.querySelector('.ex-exit')?.textContent).toBe('exit 0');
    await expect(call.querySelector('.ex-confinement')?.textContent).toBe('isolation sandbox · network none');
    await expect(call.querySelector('.ex-tool__call')?.textContent).toContain('ls | wc -l');
  },
};

/** `?drive`, log v3 (#300): a call the drive refused, drawn as refused with its reason, never as ran. */
export const ServedToolCallRefused: Story = {
  name: '?drive: a tool call the drive refused (v3)',
  args: { drive: true, web: serving(toolCallRefused) },
  play: async ({ canvasElement }) => {
    const call = await servedCall(canvasElement);
    await expect(call.querySelector('.ex-call-outcome[data-outcome="refused"]')?.textContent).toBe('refused · not on the allowlist');
    await expect(call.querySelector('.ex-exit')).toBeNull();
    await expect(call.querySelector('.ex-confinement')).toBeNull();
  },
};

/** `?drive`, log v3 (#300): a call that failed under its policy, drawn as that, never as a plain failure. */
export const ServedToolCallFailedUnderPolicy: Story = {
  name: '?drive: a tool call that failed under its policy (v3)',
  args: { drive: true, web: serving(toolCallFailed) },
  play: async ({ canvasElement }) => {
    const call = await servedCall(canvasElement);
    await expect(call.querySelector('.ex-call-outcome[data-outcome="command_failed"]')?.textContent).toBe('failed under policy');
    await expect(call.querySelector('.ex-tool__stderr')?.textContent).toContain('Operation not permitted');
  },
};

/** `?drive`, log v5: `diet`'s forks, whose lines name no slot, drawn in a lane behind the curtain -- one branch per fork. */
export const ServedForks: Story = {
  name: '?drive: the interview forks, drawn in their lane (v5)',
  args: { drive: true, web: serving(forks) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(canvasElement.querySelectorAll('.ex-lane .ex-branch')).toHaveLength(2));
    // Settled, each is a thin bar: its lane and how it ended -- the scoping fork patched, the read fork declined.
    const drawn = [...canvasElement.querySelectorAll<HTMLElement>('.ex-lane .ex-branch')].map((b) => [b.dataset['lane'], b.dataset['outcome']]);
    await expect(drawn).toEqual([
      ['interview', 'value'],
      ['interview', 'decline'],
    ]);
  },
};

/** `?drive`, log v5 (#453): the ask the operator marked `scoping: true` carries the scope-answer mark; the next, unmarked, does not. */
export const ServedScopeAnswerMark: Story = {
  name: '?drive: the scope answer is marked on its ask, and only there (v5)',
  args: { drive: true, web: serving(forks) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(canvasElement.querySelectorAll('.ex-trunk [data-tone="user"]')).toHaveLength(2));
    const asks = [...canvasElement.querySelectorAll<HTMLElement>('.ex-trunk [data-tone="user"]')];
    await expect(asks.map((ask) => [ask.textContent?.includes('what are we building'), ask.querySelector('.ex-scope-answer')?.textContent ?? null])).toEqual([
      [true, 'scope answer'],
      [false, null],
    ]);
  },
};

/**
 * The operator's screenshot (#372), attached in the composer: picked, shown as a chip, sent ahead of the ask by
 * the transport's upload, named on the ask by digest -- and drawn on the operator's message, read back by that digest.
 */
export const AttachAScreenshot: Story = {
  name: 'attach a screenshot to the ask',
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(says(canvasElement)).toBe('your turn'));
    const shot = new File([png(8, 6, (x) => [x * 30, 90, 160]) as Uint8Array<ArrayBuffer>], 'shot.png', { type: 'image/png' });
    await userEvent.upload(canvasElement.querySelector('input[aria-label="attach a PNG"]') as HTMLInputElement, shot);
    await waitFor(async () => expect(canvasElement.querySelectorAll('.ex-composer__file img')).toHaveLength(1));
    await userEvent.type(canvasElement.querySelector('textarea') as HTMLTextAreaElement, 'Where is the output format decided?{Enter}');
    await waitFor(async () => expect(canvasElement.querySelector('.ex-trunk [aria-label="what the operator attached"] img')).not.toBeNull());
    // Taken, the chip is gone: the next ask attaches nothing unless the operator says so.
    await expect(canvasElement.querySelector('.ex-composer__file')).toBeNull();
  },
};

/**
 * `?drive`: a log that declares no phase graph -- so the composer offers no move, says so, and its refill sends a
 * declare-meditation naming no phase.
 */
export const ServedRefillNamesNoPhase: Story = {
  name: '?drive: refill offers no phase, since the drive declares none',
  args: { drive: true, web: posting(answeredTurn) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(says(canvasElement)).toBe('your turn'));
    await expect(canvasElement.querySelector('select[aria-label="move to"]')).toBeNull();
    await expect(canvasElement.querySelector('.ex-composer__phase')?.textContent).toBe('phase not declared');
    posted.length = 0;
    await userEvent.click([...canvasElement.querySelectorAll('button')].find((b) => b.textContent === 'refill')!);
    // The bare declare-meditation (with the idle gap it ends): no phase named.
    await waitFor(async () => expect(posted.map((p) => (p as { kind: string }).kind)).toEqual(['declare-meditation']));
    await expect(posted.some((p) => 'to' in (p as object))).toBe(false);
  },
};

/** The canned demo declares its phases: the composer offers the move. */
export const CannedRefillOffersPhases: Story = {
  name: 'canned: refill offers the next phase',
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(says(canvasElement)).toBe('your turn'));
    await expect(canvasElement.querySelector('select[aria-label="move to"]')).not.toBeNull();
  },
};

/**
 * `?drive`, log v7 (#544): a session run with approvals off. The header says so for the whole session, and the
 * call says so on itself -- every command ran with no gate decision and no prompt, the sandbox still confining it.
 */
export const ServedApprovalsOff: Story = {
  name: '?drive: a session with approvals off says so, and so does each call (v7)',
  args: { drive: true, web: serving(approvalsOff) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(canvasElement.querySelectorAll('.ex-trunk [data-tone="tool"]').length).toBeGreaterThan(0));
    await expect(canvasElement.querySelector('.ex-header__lever[data-lever="approvals"]')?.textContent).toBe('approvals off');
    const call = canvasElement.querySelector('.ex-trunk [data-tone="tool"]') as HTMLElement;
    await expect(call.textContent).toContain('approvals off');
  },
};

/** A log from before the lever was declared (v3) says nothing about it: the header says so, rather than assume the gate. */
export const ServedApprovalsUndeclared: Story = {
  name: '?drive: a log that does not declare the approval lever shows it undeclared',
  args: { drive: true, web: serving(toolCallRan) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(canvasElement.querySelectorAll('.ex-trunk [data-tone="tool"]').length).toBeGreaterThan(0));
    const approvals = canvasElement.querySelector<HTMLElement>('.ex-header__lever[data-lever="approvals"]');
    await expect(approvals?.textContent).toBe('approvals undeclared');
    await expect(approvals?.dataset['undeclared']).toBe('');
  },
};

/** A served log, from lines the surface holds: one per line, as `serving` streams it. */
const jsonl = (lines: readonly unknown[]) => lines.map((l) => JSON.stringify(l)).join('\n');

/** `?drive` (#608): with no tangent open, the composer offers to open one, as `t/1`. */
export const ServedOpenTangent: Story = {
  name: '?drive: open a tangent',
  args: { drive: true, web: posting(answeredTurn) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(says(canvasElement)).toBe('your turn'));
    posted.length = 0;
    await userEvent.click([...canvasElement.querySelectorAll('button')].find((b) => b.textContent === 'open tangent')!);
    await waitFor(async () => expect(posted).toEqual([{ kind: 'open-tangent', id: 't/1' }]));
  },
};

/** `?drive` (#608): a tangent open with two entries of its own -- end it, keeping one and dropping the other. */
export const ServedEndTangent: Story = {
  name: '?drive: end a tangent, ruling on each of its entries',
  args: { drive: true, web: posting(jsonl(TANGENT_OPEN)) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(says(canvasElement)).toBe('your turn'));
    await userEvent.click([...canvasElement.querySelectorAll('button')].find((b) => b.textContent === 'end tangent…')!);
    const panel = await waitFor(async () => {
      const found = canvasElement.querySelector<HTMLElement>('fieldset[aria-label="end tangent t/1"]');
      await expect(found).not.toBeNull();
      return found!;
    });
    await expect([...panel.querySelectorAll('li')].map((li) => li.dataset['entry'])).toEqual(['e1', 'e2']);
    await userEvent.click(panel.querySelector('li[data-entry="e2"] input[value="drop"]')!);
    posted.length = 0;
    await userEvent.click([...panel.querySelectorAll('button')].find((b) => b.textContent === 'close tangent')!);
    await waitFor(async () => expect(posted).toEqual([{ kind: 'close-tangent', dispositions: { e1: 'keep', e2: 'drop' } }]));
  },
};

/**
 * `?drive`, log v7 (#563): a session with a phase graph. The composer names the phase the log says it is in, offers
 * exactly the moves the graph allows from there, and its refill sends the phase picked.
 */
export const ServedPhaseGraph: Story = {
  name: '?drive: refill offers staying and the moves the logged phase graph allows, and sends the one picked',
  args: { drive: true, web: posting(phaseMoved) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(canvasElement.querySelector('.ex-composer__phase')?.textContent).toBe('phase build'));
    const select = canvasElement.querySelector<HTMLSelectElement>('select[aria-label="move to"]');
    await expect([...(select?.options ?? [])].map((o) => o.value)).toEqual(['', 'review']);
    await userEvent.selectOptions(select!, 'review');
    posted.length = 0;
    await userEvent.click([...canvasElement.querySelectorAll('button')].find((b) => b.textContent === 'refill')!);
    await waitFor(async () => expect(posted.map((p) => (p as { kind: string }).kind)).toEqual(['declare-meditation']));
    await expect((posted[0] as { phase?: string }).phase).toBe('review');
  },
};

/** diet's call that ran, cut before its outcome line: a log mid-call, the bash command still running in the foreground. */
const callRunning = toolCallRan.trimEnd().split('\n').filter((line) => !line.includes('"kind":"tool_call"')).join('\n');

/** `?drive` (#614): while a bash call runs in the foreground, the composer offers to move it to the background. */
export const ServedMoveToBackground: Story = {
  name: '?drive: move a running command to the background',
  args: { drive: true, web: posting(callRunning) },
  play: async ({ canvasElement }) => {
    const move = await waitFor(async () => {
      const found = [...canvasElement.querySelectorAll('button')].find((b) => b.textContent === 'move to background');
      await expect(found).toBeDefined();
      return found!;
    });
    posted.length = 0;
    await userEvent.click(move);
    await waitFor(async () => expect(posted).toEqual([{ kind: 'background' }]));
  },
};

/** And with the call answered, nothing runs in the foreground: there is nothing to move. */
export const ServedNothingToBackground: Story = {
  name: '?drive: with no command running, nothing to move to the background',
  args: { drive: true, web: posting(toolCallRan) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(canvasElement.querySelectorAll('.ex-trunk [data-tone="tool"]').length).toBe(1));
    await expect([...canvasElement.querySelectorAll('button')].some((b) => b.textContent === 'move to background')).toBe(false);
  },
};

/** The harness's note on an ask, as drawn: under the operator's words, named as the harness's, never as theirs. */
const harnessNote = async (root: HTMLElement, note: string) =>
  waitFor(async () => {
    const found = root.querySelector<HTMLElement>(`.ex-trunk .ex-harness-note[data-note="${note}"]`);
    await expect(found).not.toBeNull();
    return found!;
  });

/** `?drive`, log v7 (#574): the fork-delivery note sent after turn 2's ask, drawn as the harness's. */
export const ServedDeliveredNote: Story = {
  name: '?drive: the fork-delivery note after an ask, marked as the harness’s',
  args: { drive: true, web: serving(deliveredNote) },
  play: async ({ canvasElement }) => {
    const note = await harnessNote(canvasElement, 'delivered');
    await expect(note.querySelector('.ex-harness-note__label')?.textContent).toBe('harness · fork delivery · imperative');
    await expect(note.textContent).toContain('Working record');
  },
};

/** `?drive`, log v7 (#574): archive recall's note, drawn as the harness's. */
export const ServedRecalledNote: Story = {
  name: '?drive: the recall note after an ask, marked as the harness’s',
  args: { drive: true, web: serving(recalledNote) },
  play: async ({ canvasElement }) => {
    const note = await harnessNote(canvasElement, 'recalled');
    await expect(note.querySelector('.ex-harness-note__label')?.textContent).toBe('harness · recall · literal');
  },
};

/** `?drive` (#574): self-capture's reminder note, and its call on the trunk with what it recorded. */
export const ServedSelfCapture: Story = {
  name: '?drive: self-capture’s reminder and its recorded call',
  args: { drive: true, web: serving(SELF_CAPTURE.map((l) => JSON.stringify(l)).join('\n')) },
  play: async ({ canvasElement }) => {
    const note = await harnessNote(canvasElement, 'reminded');
    await expect(note.querySelector('.ex-harness-note__label')?.textContent).toBe('harness · self-capture reminder');
    const call = canvasElement.querySelector<HTMLElement>('.ex-trunk [data-tone="tool"]');
    await expect(call?.querySelector('.ex-capture')?.textContent).toBe('self-capture · recorded r10/c1/fact');
  },
};

/** `?drive`, log v7 (#604): the meditation's refill sent as a user message -- the harness's summary, not the operator's ask. */
export const ServedRefillSummary: Story = {
  name: '?drive: the meditation’s refill message is labelled as the harness’s summary',
  args: { drive: true, web: serving(refillMessage) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(canvasElement.querySelectorAll('.ex-trunk [data-tone="system"]').length).toBeGreaterThan(1));
    const labels = [...canvasElement.querySelectorAll('.ex-trunk [data-tone="system"] .ex-block__label')].map((l) => l.textContent ?? '');
    await expect(labels.some((l) => l.startsWith('harness summary'))).toBe(true);
    await expect(labels.some((l) => l.startsWith('user'))).toBe(false);
  },
};

/** `?drive` (#573): a session.start with the whole lever table -- the header lists every lever and its state, as given. */
export const ServedLeverTable: Story = {
  name: '?drive: the header lists every lever the session declares',
  args: { drive: true, web: serving(leversDeclared) },
  play: async ({ canvasElement }) => {
    const table = await waitFor(async () => {
      const found = canvasElement.querySelector<HTMLDetailsElement>('.ex-header__levers');
      await expect(found).not.toBeNull();
      return found!;
    });
    const start = JSON.parse(leversDeclared.split('\n')[0]!) as { levers: Record<string, string> };
    const rows = [...table.querySelectorAll<HTMLElement>('[data-lever-row]')].map((row) => [row.dataset['leverRow'], row.querySelector('dd')?.textContent]);
    await expect(rows).toEqual(Object.entries(start.levers));
  },
};

/** A log from before the table (#623) has none to list: the header keeps its three, and offers no table. */
export const ServedNoLeverTable: Story = {
  name: '?drive: a log without the lever table offers none',
  args: { drive: true, web: serving(answeredTurn) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(says(canvasElement)).toBe('your turn'));
    await expect(canvasElement.querySelector('.ex-header__levers')).toBeNull();
  },
};

/** `?drive`, log v7 (#627): a self-captured entry in the working-memory panel, marked with the lane that wrote it. */
export const ServedSelfCapturedEntry: Story = {
  name: '?drive: a self-captured entry in working memory, marked self-capture',
  args: { drive: true, web: serving(selfCapturePatch) },
  play: async ({ canvasElement }) => {
    const entry = await waitFor(async () => {
      const found = canvasElement.querySelector<HTMLElement>('.ex-memory__entry[data-lane="self-capture"]');
      await expect(found).not.toBeNull();
      return found!;
    });
    await expect(entry.querySelector('.ex-memory__source')?.textContent).toBe('self-capture');
    await expect(entry.querySelector('.ex-memory__text')?.textContent).toContain('The parser drops blank lines');
  },
};

/**
 * `?drive`, log v39: an entry the operator kept says so once. "kept by you" is its authority, so the source word
 * `operator` would only say it again; another lane's entry keeps its source word.
 */
export const ServedOperatorEntrySaysItsYoursOnce: Story = {
  name: '?drive: an entry you kept says "kept by you" once, with no source word beside it',
  args: { drive: true, web: serving(keptFromAsk) },
  play: async ({ canvasElement }) => {
    const yours = await waitFor(async () => {
      const found = canvasElement.querySelector<HTMLElement>('.ex-memory__entry[data-lane="operator"]');
      await expect(found).not.toBeNull();
      return found!;
    });
    await expect(yours.querySelector('.ex-memory__authority')?.textContent).toBe('kept by you');
    await expect(yours.querySelector('.ex-memory__source')).toBeNull();
    const theirs = canvasElement.querySelector<HTMLElement>('.ex-memory__entry[data-lane="self-capture"]');
    await expect(theirs?.querySelector('.ex-memory__source')?.textContent).toBe('self-capture');
  },
};

/** `?drive`, log v7 (#628): an overflow says so with its sizes, and that serve told it from the prompt's size. */
export const ServedOverflowInferred: Story = {
  name: '?drive: an overflow names its sizes and who told it',
  args: { drive: true, web: serving(overflowInferred) },
  play: async ({ canvasElement }) => {
    const overflow = await waitFor(async () => {
      const found = canvasElement.querySelector<HTMLElement>('.ex-trunk .ex-overflow');
      await expect(found).not.toBeNull();
      return found!;
    });
    await expect(overflow.textContent).toBe('161.8k tok against a 163.8k window · serve inferred it from the prompt’s size');
  },
};

/** `?drive`, log v7 (#633): an automatic meditation where it fell -- between the ask and its answer -- with the size that fired it. */
export const ServedWindowMeditation: Story = {
  name: '?drive: an automatic window meditation where it falls, with the size that fired it',
  args: { drive: true, web: serving(windowMeditation) },
  play: async ({ canvasElement }) => {
    const meditation = await waitFor(async () => {
      const found = canvasElement.querySelector<HTMLElement>('.ex-meditation[data-reason="window"]');
      await expect(found).not.toBeNull();
      return found!;
    });
    await expect(meditation.querySelector('.ex-meditation__size')?.textContent).toBe('automatic · 150k of a 163.8k window');
    // Where it fell: after turn 2's ask, before its answer.
    const order = [...canvasElement.querySelectorAll('.ex-trunk [data-tone="user"], .ex-trunk .ex-meditation, .ex-trunk [data-tone="assistant"]')].map((n) =>
      n.classList.contains('ex-meditation') ? 'meditation' : (n as HTMLElement).dataset['tone'],
    );
    await expect(order.slice(-3)).toEqual(['user', 'meditation', 'assistant']);
  },
};

/** `?drive`, log v7 (#637): a fork refused for the pool, never sent, and the cache hazard it would have carried. */
export const ServedForkRefusedForPool: Story = {
  name: '?drive: a fork refused for the pool, and its cache hazard',
  args: { drive: true, web: serving(poolRefused) },
  play: async ({ canvasElement }) => {
    const branch = await waitFor(async () => {
      const found = canvasElement.querySelector<HTMLElement>('.ex-lane .ex-branch');
      await expect(found).not.toBeNull();
      return found!;
    });
    await expect(branch.querySelector('.ex-branch__outcome')?.textContent).toBe('refused · pool · never sent');
    await expect(branch.querySelector('.ex-branch__hazard')?.textContent).toBe('may displace the trunk’s cache');
  },
};

/** `?drive`, log v7 (#614): calls run in the background name their job and how it ended; the harness's notice after an ask. */
export const ServedBackgroundCalls: Story = {
  name: '?drive: background calls, how their jobs ended, and the notice after an ask',
  args: { drive: true, web: serving(backgroundCalls) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(canvasElement.querySelectorAll('.ex-trunk .ex-background')).toHaveLength(2));
    const jobs = [...canvasElement.querySelectorAll('.ex-trunk .ex-background')].map((b) => b.textContent);
    await expect(jobs).toEqual(['background bg_0123abcd · completed · exit 0', 'background bg_4567cdef · cancelled']);
    const note = await harnessNote(canvasElement, 'notice');
    await expect(note.querySelector('.ex-harness-note__label')?.textContent).toBe('harness · notice');
  },
};

/** `?drive`, log v7 (#620): what triggered each fork, on its branch. */
export const ServedForkTriggers: Story = {
  name: '?drive: each fork names what triggered it',
  args: { drive: true, web: serving(triggeredForks) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(canvasElement.querySelectorAll('.ex-lane .ex-branch')).toHaveLength(2));
    const triggers = [...canvasElement.querySelectorAll('.ex-lane .ex-branch')].map((b) => b.querySelector('.ex-branch__trigger')?.textContent);
    await expect(triggers).toEqual(['call:document-read:c1', 'turn_end']);
  },
};

/** The same call, still running, warned near its timeout (#613) -- the line serve logs 15 s before it times out. */
const callNearTimeout = `${callRunning}\n${JSON.stringify({ seq: 18, t: 90, kind: 'timeout.near', request: 3, call: '7GJeYs3ux1SaqFVPB5ee2AExFLbsukd7', timeout_ms: 120000 })}`;

/** `?drive` (#613): near its timeout, the running command's move asks itself -- "move to background?" -- and posts the move. */
export const ServedNearTimeout: Story = {
  name: '?drive: a command near its timeout offers "move to background?"',
  args: { drive: true, web: posting(callNearTimeout) },
  play: async ({ canvasElement }) => {
    const move = await waitFor(async () => {
      const found = canvasElement.querySelector<HTMLButtonElement>('.ex-composer__background[data-urgent]');
      await expect(found).not.toBeNull();
      return found!;
    });
    await expect(move.textContent).toBe('move to background?');
    posted.length = 0;
    await userEvent.click(move);
    await waitFor(async () => expect(posted).toEqual([{ kind: 'background' }]));
  },
};

/** The audit branch, once drawn in its lane. */
const auditBranch = (root: HTMLElement) =>
  waitFor(async () => {
    const found = root.querySelector<HTMLElement>('.ex-lane .ex-branch[data-lane="audit"]');
    await expect(found).not.toBeNull();
    return found!;
  });

/** `?drive`, log v7 (#646): a meditation's audit runs in its own lane, coloured as itself, and says what it did to working memory. */
export const ServedMeditationAudit: Story = {
  name: '?drive: a meditation’s audit in its own lane, with what it kept, updated and removed',
  args: { drive: true, web: serving(auditedMeditation) },
  play: async ({ canvasElement }) => {
    const branch = await auditBranch(canvasElement);
    await expect(branch.querySelector('.ex-branch__audit')?.textContent).toBe('kept 0 · updated 1 · removed 0');
    // Its own lane colours, not the neutral fallback an unknown lane gets.
    const block = branch.querySelector<HTMLElement>('.ex-block');
    await expect(block?.style.getPropertyValue('--lane-ink')).toBe('var(--ink-audit)');
  },
};

/** The same audit answered in words the grammar cannot read: drawn as unparseable, with nothing changed. */
export const ServedMeditationAuditUnparseable: Story = {
  name: '?drive: a meditation’s audit the grammar could not read',
  args: {
    drive: true,
    web: serving(
      auditedMeditation
        .trimEnd()
        .split('\n')
        .filter((l) => !(l.includes('"kind":"patch"') && l.includes('"fork":8')))
        .map((l, i) => {
          const e = JSON.parse(l) as Record<string, unknown>;
          return JSON.stringify({ ...(e['kind'] === 'fork.settled' ? { ...e, outcome: 'unparseable' } : e), seq: i });
        })
        .join('\n'),
    ),
  },
  play: async ({ canvasElement }) => {
    const branch = await auditBranch(canvasElement);
    await expect(branch.querySelector('.ex-branch__outcome')?.textContent).toBe(outcomeOf('unparseable').label);
    await expect(branch.querySelector('.ex-branch__audit')).toBeNull();
  },
};

/** `?drive` (#124): the model's phase proposal, waiting on the operator -- three answers, each posting the ruling. */
export const ServedPhaseProposal: Story = {
  name: '?drive: the model proposes a phase move, and the operator rules',
  args: { drive: true, web: posting(PHASE_PROPOSED.map((l) => JSON.stringify(l)).join('\n')) },
  play: async ({ canvasElement }) => {
    // One control for the model's key (#789), named with its target (#759).
    const ruling = await within(canvasElement).findByRole('region', { name: 'the model proposes plan → build' });
    await expect(ruling).toHaveTextContent('the spec is settled');
    await expect(within(ruling).getAllByRole('button').map((b) => b.getAttribute('aria-label'))).toEqual(['Meditate and move to build', 'Keep, move to build', 'Stay in plan']);
    // Working memory holds nothing, so there is nothing to meditate on: serve would refuse it (#685).
    await expect(within(ruling).getByRole('button', { name: 'Meditate and move to build' })).toBeDisabled();
    await expect(ruling).toHaveTextContent('no meditation: working memory holds nothing yet');
    await expect(canvasElement.querySelector('.ex-composer__proposal')).toBeNull();
    posted.length = 0;
    // Keep is #788's word, and serve reads v7's `continue` as it.
    await userEvent.click(within(ruling).getByRole('button', { name: 'Keep, move to build' }));
    await waitFor(async () => expect(posted).toEqual([{ kind: 'ratify-phase', call: 'p1', choice: 'keep' }]));
  },
};

/** `?drive` (#787, #789): the phase the log says is in force -- its moves with their kinds, its ground rules on asking. */
const PHASE_LIBRARY = phaseLibrary.trim().split('\n');

export const ServedPhaseDocument: Story = {
  name: '?drive: the phase in force, its moves and its ground rules',
  args: { drive: true, web: serving(PHASE_LIBRARY.slice(0, PHASE_LIBRARY.findIndex((l) => l.includes('"phase.ruled"'))).join('\n')) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    const moves = await page.findByRole('list', { name: 'moves from plan' });
    await expect(within(moves).getAllByRole('listitem').map((li) => li.textContent)).toEqual(['build · suggested']);
    await userEvent.click(page.getByRole('button', { name: 'Ground rules of plan' }));
    await expect(page.getByText('Settle the approach before any change.', { selector: '.ex-phases__rules' })).toBeVisible();
  },
};

const lines = (log: readonly LogLine[]) => log.map((l) => JSON.stringify(l)).join('\n');

/** `?drive` (#788): the model's proposal from the kitchen sink's `phase.proposed`, ruled with the evidence it was logged with. */
export const ServedPhaseEvidence: Story = {
  name: '?drive: the model’s proposal is ruled with its evidence',
  args: { drive: true, web: posting(lines(MODEL_PROPOSED)) },
  play: async ({ canvasElement }) => {
    const ruling = await within(canvasElement).findByRole('region', { name: 'the model proposes orient → plan' });
    // The evidence as logged (#875): read from the proposal's line, not pinned.
    const proposed = MODEL_PROPOSED.findLast((line) => line.kind === 'phase.proposed') as { phase_steps: number; phase_tokens: number; tokens_since_meditation: number };
    await expect(within(ruling).getByRole('definition', { name: 'phase length' })).toHaveTextContent(`${proposed.phase_steps} steps · ${tokens(proposed.phase_tokens)} tokens`);
    await expect(within(ruling).getByRole('definition', { name: 'since the last meditation' })).toHaveTextContent(`${tokens(proposed.tokens_since_meditation)} tokens`);
    posted.length = 0;
    await userEvent.click(within(ruling).getByRole('button', { name: 'Stay in orient' }));
    await waitFor(async () => expect(posted).toEqual([{ kind: 'ratify-phase', call: 'call-plan', choice: 'stay' }]));
  },
};

/** `?drive` (#788): the operator's key -- propose a move to the model, or take it alone, through a meditation or not. */
export const ServedOperatorKey: Story = {
  name: '?drive: the operator proposes a move, or takes it',
  args: { drive: true, web: posting(lines(PHASE_IDLE)) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    await page.findByRole('region', { name: 'move from build' });
    posted.length = 0;
    await userEvent.click(page.getByRole('button', { name: 'Propose test to the model' }));
    await waitFor(async () => expect(posted).toEqual([{ kind: 'propose-phase', to: 'test' }]));
    posted.length = 0;
    await userEvent.click(page.getByRole('button', { name: 'Keep, move to plan' }));
    await waitFor(async () => expect(posted).toEqual([{ kind: 'move-phase', to: 'plan', meditate: false }]));
  },
};

/** `?drive` (#788, #805): a regimen with `operator_unilateral` off -- the operator only proposes; no move is offered. */
export const ServedProposeOnly: Story = {
  name: '?drive: with operator_unilateral off, the operator only proposes',
  args: {
    drive: true,
    web: posting(lines(PHASE_IDLE.map((line) => (line.kind === 'session.start' ? { ...line, levers: { ...line.levers, operator_unilateral: 'off' } } : line)))),
  },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    await page.findByRole('region', { name: 'move from build' });
    await expect(page.getByRole('button', { name: 'Propose test to the model' })).toBeEnabled();
    await expect(page.queryByRole('button', { name: 'Keep, move to test' })).toBeNull();
    await expect(page.queryByRole('button', { name: 'Meditate and move to test' })).toBeNull();
  },
};

/** `?drive` (#788): the operator's proposal waits on the model's answer. */
export const ServedOperatorAsked: Story = {
  name: '?drive: the operator’s proposal waits on the model',
  args: { drive: true, web: serving(lines(OPERATOR_ASKED)) },
  play: async ({ canvasElement }) => {
    await expect(await within(canvasElement).findByRole('status', { name: 'asked the model' })).toHaveTextContent('asked the model: build → test, keeping the trunk');
  },
};

/** `?drive` (#788): before the first ask, the session may start in any phase of its library. */
export const ServedStartingPhase: Story = {
  name: '?drive: the starting phase, chosen before the first ask',
  args: { drive: true, web: posting(lines(PHASE_OPENED)) },
  play: async ({ canvasElement }) => {
    const picker = (await within(canvasElement).findByRole('combobox', { name: 'starting phase' })) as HTMLSelectElement;
    await expect(picker.value).toBe('plan');
    posted.length = 0;
    await userEvent.selectOptions(picker, 'build');
    await waitFor(async () => expect(posted).toEqual([{ kind: 'start-phase', phase: 'build' }]));
  },
};

/** `?drive` (#685): the same proposal with a live entry in working memory -- the meditation is offered, and posts the ruling. */
export const ServedPhaseProposalWithMemory: Story = {
  name: '?drive: a phase proposal offers the meditation when working memory has something to refill from',
  args: { drive: true, web: posting(PHASE_PROPOSED_WITH_MEMORY.map((l) => JSON.stringify(l)).join('\n')) },
  play: async ({ canvasElement }) => {
    const ruling = await within(canvasElement).findByRole('region', { name: 'the model proposes plan → build' });
    const meditate = within(ruling).getByRole('button', { name: 'Meditate and move to build' });
    await expect(meditate).toBeEnabled();
    await expect(ruling).not.toHaveTextContent('no meditation');
    posted.length = 0;
    await userEvent.click(meditate);
    await waitFor(async () => expect(posted).toEqual([{ kind: 'ratify-phase', call: 'p1', choice: 'meditation' }]));
  },
};

/** Ruled "continue": no proposal waits, the phase is the new one, and the call says how it was ruled. */
export const ServedPhaseRuled: Story = {
  name: '?drive: a ruled proposal moves the phase and says how it was ruled',
  args: { drive: true, web: serving(PHASE_RULED_CONTINUE.map((l) => JSON.stringify(l)).join('\n')) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(canvasElement.querySelector('.ex-composer__phase')?.textContent).toBe('phase build'));
    await expect(canvasElement.querySelector('.ex-composer__proposal')).toBeNull();
    await expect(canvasElement.querySelector('.ex-trunk .ex-ruled')?.textContent).toBe('ruled · continue → build');
  },
};

/** `?drive`, log v7 (#150): the operator's edited entry, their flag on it, the model's writes refused over it, and the meditation's account. */
export const ServedOperatorEdits: Story = {
  name: '?drive: the operator’s edit and flag in working memory, and what the meditation left unaddressed',
  args: { drive: true, web: serving(operatorEdits) },
  play: async ({ canvasElement }) => {
    const entry = await waitFor(async () => {
      const found = canvasElement.querySelector<HTMLElement>('.ex-memory__entry[data-lane="operator"]');
      await expect(found).not.toBeNull();
      return found!;
    });
    // The meditation left the flag unaddressed, so it stays pending to the next one (#749).
    await expect(entry.querySelector('.ex-memory__flag')?.textContent).toBe('flag · is one team enough?');
    await expect(entry.querySelector('.ex-memory__refused')?.textContent).toBe('refused: retire by self-capture, supersede by fork 7');
    const meditation = canvasElement.querySelector<HTMLElement>('.ex-meditation');
    await expect(meditation?.querySelector('.ex-meditation__operator')?.textContent).toBe('operator: edit d2, flag d2 · unaddressed: d2');
  },
};

/** `?drive`, log v7 (#614, #667): a meditation lists each background command still running, as the refill sent it. */
export const ServedMeditationBackground: Story = {
  name: '?drive: a meditation lists the background commands still running',
  args: { drive: true, web: serving(meditationBackground) },
  play: async ({ canvasElement }) => {
    const job = await waitFor(async () => {
      const found = canvasElement.querySelector<HTMLElement>('.ex-meditation .ex-meditation__job');
      await expect(found).not.toBeNull();
      return found!;
    });
    await expect(job.dataset.job).toBe('bg_0123abcd');
    await expect(job.querySelector('.ex-meditation__job-command')?.textContent).toBe('python3 -m http.server 8765');
    await expect(job.querySelector('.ex-meditation__job-since')?.textContent).toBe('no output since it started');
    await expect(job.querySelector('.ex-meditation__job-output')?.textContent).toBe('background/shell-bg_0123abcd.output');
  },
};

/** `?drive`, log v7 (#693): a compaction tail that kept no turn warns the operator, in the maintainer's words. */
export const ServedTailKeptNoTurn: Story = {
  name: '?drive: a meditation whose tail kept no turn warns the operator',
  args: { drive: true, web: serving(tailKeptNone) },
  play: async ({ canvasElement }) => {
    const warning = await waitFor(async () => {
      const found = canvasElement.querySelector<HTMLElement>('.ex-meditation .ex-meditation__zero');
      await expect(found).not.toBeNull();
      return found!;
    });
    await expect(warning.textContent).toBe('Zero turns retained: last turn was 27 against budget 20');
  },
};

/** `?drive`, log v51: a refill in the middle of a turn says which of its steps the model still has. */
export const ServedStepsKept: Story = {
  name: '?drive: a refill in the middle of a turn says which steps it kept',
  args: { drive: true, web: serving(stepKeptCollapsed) },
  play: async ({ canvasElement }) => {
    const steps = await waitFor(async () => {
      const found = canvasElement.querySelector<HTMLElement>('.ex-meditation .ex-meditation__steps');
      await expect(found).not.toBeNull();
      return found!;
    });
    await expect(steps.textContent).toBe('kept 2 steps of this turn, the oldest with long outputs cut to a line');
  },
};

/** The held-meditation fixture up to its hold: the meditation waits on the operator, nothing refilled yet. */
// The fixture is a v7 log: its line is found as the surface reads it, in either spelling (#583).
const UNTIL_HELD = meditationHeld
  .split('\n')
  .slice(0, meditationHeld.split('\n').findIndex((line) => respelled(JSON.parse(line) as { kind: string }).kind === 'meditation.held') + 1)
  .join('\n');

/** `?drive`, log v7 (#150's gate, #698): a meditation held for the operator names what is unaddressed and offers refill anyway. */
export const ServedMeditationHeld: Story = {
  name: '?drive: a meditation held for the operator, with refill anyway and the alternatives',
  args: { drive: true, web: posting(UNTIL_HELD) },
  play: async ({ canvasElement }) => {
    const held = await waitFor(async () => {
      const found = canvasElement.querySelector<HTMLElement>('.ex-composer__held');
      await expect(found).not.toBeNull();
      return found!;
    });
    await expect(held.querySelector('.ex-composer__held-entry')?.textContent).toBe('d2 · a tracker for one team');
    await expect(held.querySelector('.ex-composer__held-else')?.textContent).toBe('or edit or flag those entries, or declare the refill again');
    posted.length = 0;
    await userEvent.click([...held.querySelectorAll('button')].find((b) => b.textContent === 'refill anyway')!);
    await waitFor(async () => expect(posted).toEqual([{ kind: 'refill-anyway' }]));
  },
};

/** The whole fixture: the operator refilled anyway -- no hold waits, and the meditation says how it was refilled. */
export const ServedMeditationRefilledAnyway: Story = {
  name: '?drive: a meditation refilled anyway over unaddressed changes',
  args: { drive: true, web: serving(meditationHeld) },
  play: async ({ canvasElement }) => {
    const meditation = await waitFor(async () => {
      const found = canvasElement.querySelector<HTMLElement>('.ex-meditation .ex-meditation__anyway');
      await expect(found).not.toBeNull();
      return found!;
    });
    await expect(meditation.textContent).toBe('refilled anyway');
    await expect(canvasElement.querySelector('.ex-composer__held')).toBeNull();
  },
};

/** `?drive`, log v8 (#150 DoD 4): a meditation's reconcile is its own row -- before, the changes, the answer, after. */
export const ServedMeditationReconcile: Story = {
  name: '?drive: a meditation’s reconcile, as its own row',
  args: { drive: true, web: serving(meditationReconciles) },
  play: async ({ canvasElement }) => {
    const row = await waitFor(async () => {
      const found = [...canvasElement.querySelectorAll<HTMLElement>('.ex-meditation__reconcile')].find((r) => r.querySelector('[data-part="changes"] li'));
      await expect(found).toBeDefined();
      return found!;
    });
    const items = (part: string) => [...row.querySelectorAll(`[data-part="${part}"] li`)].map((li) => li.textContent);
    const three = ['interview-t1-0 · decision: a tracker', 'interview-t1-1 · decision: for one team', 'interview-t1-2 · decision: no login'];
    await expect(items('before')).toEqual(three);
    await expect(items('changes')).toEqual(['flag interview-t1-0 · still so?']);
    await expect(row.querySelector('[data-part="answer"] pre')?.textContent).toBe('1. KEEP\n2. KEEP\n3. KEEP');
    await expect(items('after')).toEqual(three);
  },
};

/**
 * `?drive` (BEGIN's dry run): a session that runs no commands and asks no interviews says so -- no "approvals gate"
 * over commands that never run, no promise of side calls that will not come, and no mark for a scope answer, which
 * nothing would ask about.
 */
export const ServedNoCommands: Story = {
  name: '?drive: a session with no commands and no interviews promises neither',
  args: { drive: true, web: serving(NO_COMMANDS.map((l) => JSON.stringify(l)).join('\n')) },
  play: async ({ canvasElement }) => {
    const lever = await waitFor(async () => {
      const found = canvasElement.querySelector<HTMLElement>('.ex-header__lever[data-lever="approvals"]');
      await expect(found).not.toBeNull();
      return found!;
    });
    await expect(lever.textContent).toBe('approvals no commands');
    await expect(canvasElement.querySelector('.ex-hint')?.textContent).toBe('Your turn. Ask for something, and the answer lands here.');
    await expect(canvasElement.querySelector('.ex-composer__scope')).not.toBeVisible();
  },
};

/** `?drive` (#453): where the start row names a scoping message among what warrants a side question, its mark is offered. */
export const ServedScopeOffered: Story = {
  name: '?drive: the mark for a scope answer is offered where a question follows it',
  args: { drive: true, web: serving(NO_COMMANDS.map((l) => JSON.stringify({ ...l, levers: { fork_warrant: 'one-per-gap-gated:scoping' } })).join('\n')) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(canvasElement.querySelector('.ex-hint')).not.toBeNull());
    await expect(canvasElement.querySelector('.ex-composer__scope')).toBeVisible();
  },
};

/** `?drive=<url>` or `<meta name="diet-drive">` (#733): a page talking to a drive it was pointed at says which. */
export const ServedNamedDrive: Story = {
  name: '?drive: a named drive is named on the page',
  args: { drive: true, base: 'http://127.0.0.1:7802/', web: serving(answeredTurn) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(canvasElement.textContent).toContain("driving: diet's session at http://127.0.0.1:7802/, over HTTP"));
  },
};

/** `?drive`: the drive that the page came from has nothing to say of itself, nor has the desktop app's own. */
export const ServedOwnDrive: Story = {
  name: '?drive: the page’s own drive is not named, and nor is the desktop app’s',
  args: { drive: true, web: serving(answeredTurn) },
  render: (args) => (
    <>
      <App {...args} />
      <App {...args} base="http://127.0.0.1:7802/" onReadEarlier={async () => undefined} />
    </>
  ),
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(canvasElement.querySelectorAll('.ex-trunk [data-tone="user"]')).toHaveLength(2));
    await expect(canvasElement.querySelector('.ex-composer__hint')).toBeNull();
  },
};

/** `?drive` (#759): an operator by keyboard or an agent -- each action named with its target, Return submits, the edit
 * field opens on the entry's text, all of it selected, so typing replaces it. */
export const ServedOperableByName: Story = {
  name: '?drive: memory actions are named with their entry, and Return submits them',
  args: { drive: true, web: posting(operatorEdits) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    const entry = await waitFor(async () => {
      const found = canvasElement.querySelector<HTMLElement>('.ex-memory__entry[data-state="live"]');
      await expect(found).not.toBeNull();
      return found!;
    });
    const id = entry.id.replace('memory/', '');
    // One query, one control, however long the list.
    await userEvent.click(page.getByRole('button', { name: `Edit ${id}` }));
    const field = page.getByRole('textbox', { name: `Edit ${id}` }) as HTMLTextAreaElement;
    await expect(field.tagName).toBe('TEXTAREA');
    await expect(document.activeElement).toBe(field);
    await expect([field.selectionStart, field.selectionEnd]).toEqual([0, field.value.length]);
    await userEvent.keyboard('a tracker for two teams');
    posted.length = 0;
    await userEvent.keyboard('{Enter}');
    await waitFor(async () => expect(posted).toEqual([{ kind: 'edit-entry', id, content: 'a tracker for two teams' }]));
    await userEvent.click(page.getByRole('button', { name: `Flag ${id}` }));
    await userEvent.type(page.getByRole('textbox', { name: `Flag ${id}` }), 'check with the team');
    posted.length = 0;
    await userEvent.keyboard('{Enter}');
    await waitFor(async () => expect(posted).toEqual([{ kind: 'flag-entry', id, note: 'check with the team' }]));
  },
};

/** A block's corner action, as a person reaches it by keyboard: focused, which shows the corner (a synthetic hover sets no
 * :hover), then clicked. */
async function cornerClick(button: HTMLElement) {
  button.focus();
  await userEvent.click(button);
}

/** `?drive` (#1021): the operator forks at a step -- a pinned ask, its text shown, or their own words -- and the picker
 * closes on the post. */
export const ServedForkAtAStep: Story = {
  name: '?drive: fork at a step with a pinned ask or your own words',
  // Open: serve takes a fork only while the session awaits (the app audit, finding 10).
  args: { drive: true, web: posting(open(gestures)) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement.ownerDocument.body);
    // The whole log folded first, then each dialog awaited open, and each post given time: a loaded runner is slow.
    await waitFor(async () => expect(says(canvasElement)).toBe('your turn'));
    const slow = { timeout: 5_000 };
    await cornerClick(await page.findByRole('button', { name: 'Fork at step 7' }));
    const pinned = await page.findByRole('button', { name: 'Fork at step 7 asking TURN_BOUNDARY' }, slow);
    // What it sends is shown beside its name.
    await expect(pinned.textContent).toContain('Pause.');
    posted.length = 0;
    // A card opens to its whole ask, and sends from its own button (the app audit's page walk, F4).
    await userEvent.click(pinned);
    await userEvent.click(await page.findByRole('button', { name: 'Ask TURN_BOUNDARY at step 7' }, slow));
    await waitFor(async () => expect(posted).toEqual([{ kind: 'fork', at: 9, ask: 'TURN_BOUNDARY' }]), slow);
    await waitFor(async () => expect(page.queryByRole('button', { name: 'Fork at step 7 asking TURN_BOUNDARY' })).toBeNull(), slow);
    await cornerClick(page.getByRole('button', { name: 'Fork at step 7' }));
    await userEvent.type(await page.findByRole('textbox', { name: 'Your own question at step 7' }, slow), 'Why two tables?');
    posted.length = 0;
    await userEvent.keyboard('{Enter}');
    await waitFor(async () => expect(posted).toEqual([{ kind: 'fork', at: 9, text: 'Why two tables?' }]), slow);
  },
};

/** `?drive` (#1021): the operator keeps an exact span of a tool result from its logged text, tagged, and the view closes;
 * no shadow warrant's would-be fork is shown during the drive, so the operator's own forks stay an independent label. */
export const ServedKeepFromTheRawText: Story = {
  name: '?drive: keep an exact span from the logged text; no shadow is shown while driving',
  args: { drive: true, web: posting(gestures) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement.ownerDocument.body);
    // The whole log folded first, as above.
    await waitFor(async () => expect(says(canvasElement)).toBe('the session has ended'));
    const slow = { timeout: 5_000 };
    await cornerClick(await page.findByRole('button', { name: 'Keep from call call-1' }));
    // The log holds a shadow at this step; the live drive shows none, as a mark or as a suggestion: its start line
    // names no `chips` (#1031).
    await expect(page.queryByText('would fork · read → finding')).toBeNull();
    await expect(page.queryByText('this automatic fork would have fired, using this question:')).toBeNull();
    const raw = await page.findByLabelText('What call call-1 logged', undefined, slow);
    await expect(raw.textContent).toBe('a note\n');
    // Select "a note" in the raw view, as a person would.
    const text = raw.firstChild!;
    const range = document.createRange();
    range.setStart(text, 0);
    range.setEnd(text, 'a note'.length);
    const selection = window.getSelection()!;
    selection.removeAllRanges();
    selection.addRange(range);
    await userEvent.type(page.getByRole('textbox', { name: 'Tag for the keep from call call-1' }), 'notes');
    // Typing moved the selection into the tag field: select the span again, then keep it.
    selection.removeAllRanges();
    selection.addRange(range);
    posted.length = 0;
    await userEvent.click(page.getByRole('button', { name: 'Keep the selection from call call-1' }));
    await waitFor(async () => expect(posted).toEqual([{ kind: 'keep', from: 6, span: 'a note', tag: 'notes' }]), slow);
    await waitFor(async () => expect(page.queryByLabelText('What call call-1 logged')).toBeNull(), slow);
  },
};

/** The v52 fixture's session as it stood awaiting: a pin of two lines, told to the model, then edited. */
const pinned = pins
  .trimEnd()
  .split('\n')
  .filter((line) => (JSON.parse(line) as { seq: number }).seq <= 19)
  .join('\n');

/** `?drive`: the operator pins a fact in their own words, from the keyboard -- Shift+Enter is a new line, Enter pins it,
 * and an empty field pins nothing. What they pinned before shows as theirs, edited or not, and the turn it was told
 * with shows what the model was told. */
export const ServedPinAFact: Story = {
  name: '?drive: pin a fact in your own words, over two lines, from the keyboard',
  args: { drive: true, web: posting(pinned) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    const slow = { timeout: 5_000 };
    await waitFor(async () => expect(says(canvasElement)).toBe('your turn'), slow);
    const field = page.getByRole('textbox', { name: 'Pin a fact' });
    posted.length = 0;
    await userEvent.click(field);
    await expect(page.getByRole('button', { name: 'pin' })).toBeDisabled();
    await userEvent.keyboard('{Enter}');
    await expect(posted).toEqual([]);
    await userEvent.keyboard('Use pnpm.{Shift>}{Enter}{/Shift}Never npm.');
    await expect(field).toHaveValue('Use pnpm.\nNever npm.');
    await userEvent.keyboard('{Enter}');
    await waitFor(async () => expect(posted).toEqual([{ kind: 'pin', text: 'Use pnpm.\nNever npm.' }]), slow);
    await waitFor(async () => expect(field).toHaveValue(''), slow);
    // The pin as it stands, and the words it replaced, struck: both the operator's.
    const entry = canvasElement.querySelector<HTMLElement>('[id="memory/user-pin-10"]')!;
    await expect(entry.querySelector('.ex-memory__authority')?.textContent).toBe('pinned by you');
    await expect(entry.querySelector('.ex-memory__source')).toBeNull();
    await expect(page.getByRole('button', { name: 'Edit user-pin-10' })).toBeTruthy();
    await expect(page.getByRole('button', { name: 'Retire user-pin-10' })).toBeTruthy();
    await expect(canvasElement.querySelector('[id="memory/user-pin-1"]')?.getAttribute('data-state')).toBe('superseded');
    // Both of the second ask's notices, in the order the model was sent them.
    const notes = [...canvasElement.querySelectorAll('.ex-harness-note[data-note="notice"]')].map((note) => note.textContent);
    await expect(notes).toHaveLength(2);
    await expect(notes[1]).toMatch(/The user no longer pins this: The port is 5182\..*The user pinned a fact: The port is 5183\./s);
  },
};

/** `?drive`: what the drive refuses to pin is said beside the field, and the words stay there. */
export const ServedPinRefused: Story = {
  name: '?drive: a refused pin says why, and keeps the words',
  args: { drive: true, web: refusing(pinned, 'restates') },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    const slow = { timeout: 5_000 };
    await waitFor(async () => expect(says(canvasElement)).toBe('your turn'), slow);
    const field = page.getByRole('textbox', { name: 'Pin a fact' });
    await userEvent.type(field, 'The port is 5183.');
    await userEvent.click(page.getByRole('button', { name: 'pin' }));
    await waitFor(async () => expect(page.getByRole('alert').textContent).toBe('not taken: working memory already holds that text'), slow);
    await expect(field).toHaveValue('The port is 5183.');
  },
};

/** `?drive`: a session that keeps no working memory has nowhere to pin a fact, so no field is offered; nor is one once the
 * session has ended. */
export const ServedNoPinWithoutWorkingMemory: Story = {
  name: '?drive: no pin field where the session keeps no working memory',
  args: { drive: true, web: serving(answeredTurn) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(says(canvasElement)).toBe('your turn'), { timeout: 5_000 });
    await expect(canvasElement.querySelector('.ex-memory')).not.toBeNull();
    await expect(within(canvasElement).queryByRole('textbox', { name: 'Pin a fact' })).toBeNull();
  },
};
export const ServedNoPinOnceEnded: Story = {
  name: '?drive: no pin field once the session has ended',
  args: { drive: true, web: serving(pins) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(says(canvasElement)).toBe('the session has ended'), { timeout: 5_000 });
    await expect(within(canvasElement).queryByRole('textbox', { name: 'Pin a fact' })).toBeNull();
  },
};

/** The v53 fixture's session up to the line at SEQ. */
const steeredTo = (seq: number) => steered.trimEnd().split('\n').slice(0, seq + 1).join('\n');

/** `?drive`: a turn runs, and the box stays open. Enter sends what is typed to the model, stopping nothing; the state
 * line and the button say what it does; and the box is free for the next words. Esc twice still cancels. */
export const ServedSaySomethingWhileItWorks: Story = {
  name: '?drive: say something while the model works',
  args: { drive: true, web: posting(steeredTo(5)) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    const slow = { timeout: 5_000 };
    await waitFor(async () => expect(says(canvasElement)).toBe('working · enter sends after this step · esc cancels'), slow);
    const box = page.getByRole('textbox', { name: 'your ask' });
    await expect(page.getByRole('button', { name: 'send after this step' })).toBeDisabled();
    posted.length = 0;
    await userEvent.click(box);
    await userEvent.keyboard('Use pnpm.{Enter}');
    await waitFor(async () => expect(posted).toEqual([{ kind: 'steer', text: 'Use pnpm.' }]), slow);
    await waitFor(async () => expect(box).toHaveValue(''), slow);
    posted.length = 0;
    await userEvent.keyboard('{Escape}');
    await waitFor(async () => expect(says(canvasElement)).toBe('cancel the turn? esc again'), slow);
    await new Promise((resolve) => setTimeout(resolve, 600));
    await userEvent.keyboard('{Escape}');
    await waitFor(async () => expect(posted).toEqual([{ kind: 'cancel', turn: 1 }]), slow);
  },
};

/** `?drive`: what was said stands under the running step, marked as waiting, until a request carries it, and can be
 * taken back until then. */
export const ServedMessageWaits: Story = {
  name: '?drive: a message waits under the running step, and can be taken back',
  args: { drive: true, web: posting(steeredTo(6)) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    const waits = await waitFor(async () => {
      const found = canvasElement.querySelector<HTMLElement>('.ex-trunk__node[data-kind="waiting"]');
      await expect(found).not.toBeNull();
      return found!;
    });
    await expect(waits.textContent).toContain('Use pnpm.');
    await expect(waits.textContent).toContain('waiting · sent after this step');
    // The last block of the trunk, under the call it waits on.
    await expect([...canvasElement.querySelectorAll('.ex-trunk__node')].at(-1)).toBe(waits);
    posted.length = 0;
    await userEvent.click(page.getByRole('button', { name: 'Take back message 6' }));
    await waitFor(async () => expect(posted).toEqual([{ kind: 'take-back', steer: 6 }]));
  },
};

/** `?drive`: a message held since the last turn began this one, so no command of this page's ended the gap between them,
 * and a cancel carries none: the drive would refuse the cancel with it. */
export const ServedCancelOfATurnAMessageBegan: Story = {
  name: '?drive: a turn that a held message began can be cancelled',
  args: { drive: true, web: posting(steeredTo(23)) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    await waitFor(async () => expect(says(canvasElement)).toBe('working · enter sends after this step · esc cancels'), { timeout: 5_000 });
    posted.length = 0;
    await userEvent.click(page.getByRole('button', { name: 'cancel' }));
    await waitFor(async () => expect(posted).toEqual([{ kind: 'cancel', turn: 2 }]));
  },
};

/** `?drive`: read by the model, a message stands at its place in the turn, after the call it waited on, with the pin the
 * model was told of beside it; and nothing waits. */
export const ServedMessageAtItsPlace: Story = {
  name: '?drive: a message the model has read stands at its place in the turn',
  args: { drive: true, web: serving(steeredTo(13)) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(canvasElement.querySelector('[id="6"]')).not.toBeNull(), { timeout: 5_000 });
    const kinds = [...canvasElement.querySelectorAll('.ex-trunk__node')].map((node) => node.getAttribute('data-kind'));
    await expect(kinds).toEqual(['user', 'assistant', 'tool', 'user', 'assistant']);
    const said = canvasElement.querySelector<HTMLElement>('[id="6"]')!;
    await expect(said.textContent).toContain('sent while it worked');
    await expect(said.querySelector('.ex-harness-note[data-note="notice"]')?.textContent).toContain('The user pinned a fact: The port is 5182.');
  },
};

/** The session of LOG up to its first line of KIND, behind a server that lists two models. The change that the page asks
 * for is logged, as serve logs it. The lines after it come when the story lets them: all, or those before the line of that
 * kind that it counts to. */
function changing(log: string, kind: string, refuses?: (command: Readonly<Record<string, unknown>>) => string | undefined): { readonly web: Web; readonly rest: (before?: number) => void } {
  const lines = log.trimEnd().split('\n');
  const changes = lines.flatMap((line, at) => (line.includes(`"kind":"${kind}"`) ? [at] : []));
  let told = changes[0]!;
  const { EventSource: Served } = serving(lines.slice(0, told).join('\n'));
  const sources: EventSourceLike[] = [];
  const more = (to: number) => {
    for (const data of lines.slice(told, to)) sources.at(-1)?.onmessage?.(new MessageEvent('message', { data }));
    told = to;
  };
  const web: Web = {
    EventSource: class extends Served {
      constructor(url: string) {
        super(url);
        sources.push(this);
      }
    },
    fetch: async (url, init) => {
      if (/(^|\/)models$/.test(url)) return new Response('{"ok": true, "models": [{"id": "my-model", "context": 65536}, {"id": "small-model", "context": 16384}]}');
      if (typeof init?.body === 'string') {
        const command = JSON.parse(init.body) as Readonly<Record<string, unknown>>;
        posted.push(command);
        const refused = refuses?.(command);
        if (refused !== undefined) return new Response(refused, { status: 409 });
        more(told + 1);
      }
      return new Response('{}', { status: 200 });
    },
  };
  return { web, rest: (before) => more(before === undefined ? lines.length : changes[before]!) };
}
const CHANGING = changing(changedModel, 'model.changed');

/** `?drive` (#1182): another of the server's models, taken from the header. The name changes when the log says so. The
 * page says once what the change costs, until a message has gone to the new model, and marks where the change was made. */
export const ServedChangeOfModel: Story = {
  name: '?drive: another of the server’s models, for the next message',
  args: { drive: true, web: CHANGING.web },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    const slow = { timeout: 5_000 };
    posted.length = 0;
    await userEvent.click(await page.findByRole('button', { name: 'my-model: change the model' }, slow));
    const field = await page.findByRole('combobox', { name: 'Find a model' });
    // Over the minimap, which stands where the list opens.
    const { left, top, height } = field.getBoundingClientRect();
    await expect(document.elementFromPoint(left + 4, top + height / 2)).toBe(field);
    await userEvent.type(field, 'small{Enter}');
    await waitFor(async () => expect(posted).toEqual([{ kind: 'change-model', model: 'small-model' }]), slow);
    await expect(await page.findByRole('button', { name: 'small-model: change the model' }, slow)).toBeTruthy();
    const change = canvasElement.querySelector<HTMLElement>('.ex-model-change')!;
    await expect(change.textContent).toContain('the model is small-model from here on · it can take 16,384 tokens');
    const cost = 'The next message is read from the start by small-model, because the server has nothing of the conversation ready for it.';
    await expect(change.textContent).toContain(cost);
    CHANGING.rest();
    // The next message has gone, so the cost is no longer said. The page is at the model that the log changed to last.
    await waitFor(async () => expect(canvasElement.textContent).not.toContain(cost), slow);
    await waitFor(async () => expect(canvasElement.querySelector('.ex-header__model')?.textContent).toBe('my-model'), slow);
    // The bound of `--context-window` is this session's, and the server gives the window that is read again.
    const marks = [...canvasElement.querySelectorAll('.ex-model-change .ex-turnend')].map((mark) => mark.textContent);
    await expect(marks.slice(1)).toEqual([
      'the model is my-model from here on · this session sends it 65,536 tokens at most',
      'the model is still my-model · it can take 32,768 tokens',
    ]);
    // The question before the rebuild went to the model that had read the conversation, and says so.
    await expect(canvasElement.querySelector('.ex-branch__model')?.textContent).toBe('asked my-model');
  },
};

const TAKING_BACK = changing(takenBack, 'turn.undone', (command) => (command['files'] === undefined ? '{"refused": "asks-first", "by_command": ["docs/page.md"], "more": 12}' : undefined));

/** `?drive` (#1180): the last turn, taken back from the box of the page with its details. It asks first, since a command ran. The line of the turn is there too. */
export const ServedUndo: Story = {
  name: '?drive: the last turn is taken back, with the details open',
  args: { drive: true, web: TAKING_BACK.web },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    const slow = { timeout: 5_000 };
    posted.length = 0;
    await page.findByText('It is open.', {}, slow);
    const box = page.getByRole<HTMLTextAreaElement>('textbox', { name: 'your ask' });
    await userEvent.type(box, '/undo{Enter}');
    const asks = within(await page.findByRole('alertdialog', { name: 'undo the last turn' }, slow));
    await expect(asks.getAllByRole('listitem').map((file) => file.textContent)).toEqual(['docs/page.md', 'and 12 more']);
    // An answer counts from half a second on, once the question could be read.
    await new Promise((resolve) => setTimeout(resolve, 600));
    await userEvent.click(asks.getByRole('button', { name: 'Undo the turn' }));
    await waitFor(async () => expect(posted).toEqual([{ kind: 'undo', turn: 2 }, { kind: 'undo', turn: 2, files: 'back' }]), slow);
    await waitFor(async () => expect(box.value).toBe('Now open the page.'), slow);
    await waitFor(async () => expect(canvasElement.querySelector('.ex-undone > .ex-line')?.textContent).toBe('You took backNow open the page.13 files are as before'), slow);
    await expect(page.queryByText('It is open.')).toBeNull();
    await expect([...canvasElement.querySelectorAll('.ex-undone > .ex-mark')].map((mark) => mark.textContent)).toEqual([
      '.env stays as it is, because git ignores it, so there is no copy of what it was.',
      '/tmp/page.html stays as it is, because it is outside the project folder.',
      'src/page.ts stays as it is, because it was changed after the turn.',
      '1 more file stays as it is.',
      'The turn’s commits stay, and the last one is bbbbbbb.',
      'What the turn had written is in this folder: ~/drives/undone-1790000000000-8',
    ]);
  },
};

const ASKING_MORE = changing(changedEffort, 'effort.changed');

/** `?drive` (#1182): another level of effort, taken from the header. The page says what it can cost until a message has gone.
 * The server refuses that level: the page says so in its words, before the answer that came without it, and the session is
 * at the level that it had. */
export const ServedChangeOfEffort: Story = {
  name: '?drive: another level of effort, which the server refuses',
  args: { drive: true, web: ASKING_MORE.web },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    const slow = { timeout: 5_000 };
    const level = (name: string) => page.findByRole('button', { name: `effort ${name}: change how much the model is asked to think` }, slow);
    posted.length = 0;
    await userEvent.click(await level('low'));
    await userEvent.type(await page.findByRole('combobox', { name: 'Find a level of effort' }), 'high{Enter}');
    await waitFor(async () => expect(posted).toEqual([{ kind: 'change-effort', effort: 'high' }]), slow);
    await expect(await level('high')).toBeTruthy();
    const marks = () => [...canvasElement.querySelectorAll('.ex-model-change')].map((mark) => mark.textContent);
    const cost = 'For the next message, the server may read the whole conversation again, because some models are told the effort at its start.';
    await expect(marks()).toEqual([`the effort is high from here on${cost}`]);
    ASKING_MORE.rest(2);
    await expect(await level('low')).toBeTruthy();
    await expect(marks()).toEqual([
      'the effort is high from here on',
      'the server refused the effort highThe session goes on at low. The server said: Unexpected reasoning effort high. Supported types are xhigh (default), medium, and low.',
    ]);
    const kinds = [...canvasElement.querySelectorAll('.ex-trunk__node')].map((node) => node.getAttribute('data-kind'));
    await expect(kinds.slice(-3)).toEqual(['user', 'effort', 'assistant']);
  },
};

/** Some files of a project and the folders that hold them, as `serve` answers them. */
const PROJECT = ['docs/', 'src/', 'README.md', 'src/main.rs', 'docs/guide.md', 'src/drive/', 'docs/a plan.md', 'src/drive/mod.rs', 'src/drive/serve.rs', 'src/drive/session.rs', 'tests/drive_serves_a_page.rs'];

/** `posting`, in a session whose project holds PROJECT: `/paths` answers those that hold the letters typed, and MORE. */
function inProject(log: string, more: { readonly missing?: 'cut' } = {}): Web {
  const web = posting(log);
  return {
    ...web,
    fetch: async (url, init) => {
      const typed = /(?:^|\/)paths\?like=(.*)$/.exec(url)?.[1];
      return typed === undefined ? web.fetch(url, init) : Response.json({ paths: PROJECT.filter((path) => path.includes(decodeURIComponent(typed))), ...more });
    },
  };
}

/** What the list at the box offers now. */
const offered = (root: HTMLElement) => [...root.querySelectorAll('[role="option"]')].map((option) => option.textContent);
/** Type WORDS into the box of a session that has drawn. */
const typeInBox = async (root: HTMLElement, words: string) => {
  await waitFor(async () => expect(says(root)).toMatch(/^(your turn|working · )/), { timeout: 5_000 });
  const box = within(root).getByRole('textbox', { name: 'your ask' });
  await userEvent.click(box);
  await userEvent.keyboard(words);
  return box;
};

/** The list at the box, and whether all of it is on the page and none of it on the box. */
const listInView = (root: HTMLElement) => {
  const list = root.querySelector('.ex-choices')!.getBoundingClientRect();
  const box = root.querySelector('.ex-composer')!.getBoundingClientRect();
  return { above: list.bottom <= box.top, below: list.top >= box.bottom, whole: list.top >= 0 && list.bottom <= window.innerHeight };
};

/** `?drive`: `@` opens the project's files, the first of them marked for Enter. A session begins with the box at the top of
 * the page, so the list opens below it. */
export const ServedFileList: Story = {
  name: '?drive: @ lists the files of the project',
  args: { drive: true, web: inProject(steeredTo(0)) },
  play: async ({ canvasElement }) => {
    await typeInBox(canvasElement, 'Read @');
    await waitFor(async () => expect(offered(canvasElement)).toEqual(PROJECT));
    await expect(listInView(canvasElement)).toEqual({ above: false, below: true, whole: true });
    const list = within(canvasElement).getByRole('listbox', { name: 'files of the project' });
    await expect(list.querySelector('[aria-selected="true"]')?.textContent).toBe('docs/');
    for (const text of list.querySelectorAll('[role="option"], .ex-choices__folder')) await expect(contrast(text)).toBeGreaterThanOrEqual(4.5);
    await expect(says(canvasElement)).toBe('enter takes the path · esc closes the list');
  },
};

/** `?drive`: in a session that fills the page the box is at its bottom, and the list opens above it. */
export const ServedFileListAboveTheBox: Story = {
  name: '?drive: the list of files opens above a box at the bottom of the page',
  args: { drive: true, web: inProject(rehearsalTo()) },
  play: async ({ canvasElement }) => {
    await typeInBox(canvasElement, 'Read @');
    await waitFor(async () => expect(offered(canvasElement)).toEqual(PROJECT));
    await expect(listInView(canvasElement)).toEqual({ above: true, below: false, whole: true });
  },
};

/** `?drive`: what is typed after the `@` narrows the list. */
export const ServedFileListNarrowed: Story = {
  name: '?drive: the letters after @ narrow the list',
  args: { drive: true, web: inProject(steeredTo(0)) },
  play: async ({ canvasElement }) => {
    await typeInBox(canvasElement, 'Read @serve');
    await waitFor(async () => expect(offered(canvasElement)).toEqual(['src/drive/serve.rs', 'tests/drive_serves_a_page.rs']));
  },
};

/** `?drive`: a project that was too large to read whole. */
export const ServedFileListCut: Story = {
  name: '?drive: the list says when files are missing from it',
  args: { drive: true, web: inProject(steeredTo(0), { missing: 'cut' }) },
  play: async ({ canvasElement }) => {
    await typeInBox(canvasElement, 'Read @serve');
    await waitFor(async () => expect(offered(canvasElement)).toHaveLength(2));
    const beside = canvasElement.querySelector('.ex-choices__beside')!;
    await expect(beside.textContent).toBe('the project was too large to read whole, so files are missing here');
    await expect(contrast(beside)).toBeGreaterThanOrEqual(4.5);
    await expect(listInView(canvasElement).whole).toBe(true);
  },
};

/** `?drive`: a word that no file is like. */
export const ServedFileListNoMatch: Story = {
  name: '?drive: the list says when no file is like the word',
  args: { drive: true, web: inProject(steeredTo(0)) },
  play: async ({ canvasElement }) => {
    await typeInBox(canvasElement, 'Ask @nobody');
    await waitFor(async () => expect(within(canvasElement).getByText('no file or folder is like that')).toBeInTheDocument());
    await expect(offered(canvasElement)).toEqual([]);
  },
};

/** `?drive`: by the keyboard alone, a file's path goes into the message, without the `@`, and the message is sent. */
export const ServedFileTaken: Story = {
  name: '?drive: a file taken by the keyboard stands in the message as its path',
  args: { drive: true, web: inProject(steeredTo(0)) },
  play: async ({ canvasElement }) => {
    const box = await typeInBox(canvasElement, 'Read @drive');
    await waitFor(async () => expect(offered(canvasElement)).toHaveLength(5));
    await userEvent.keyboard('{ArrowDown}{ArrowDown}{Enter}');
    await waitFor(async () => expect(box).toHaveValue('Read src/drive/serve.rs '));
    await expect(offered(canvasElement)).toEqual([]);
    posted.length = 0;
    await userEvent.keyboard('{Enter}');
    await waitFor(async () => expect(posted).toEqual([expect.objectContaining({ kind: 'ask', text: 'Read src/drive/serve.rs' })]));
  },
};

/** `?drive`: while a turn runs the list opens too, and the Esc that closes it does not begin a cancel of the turn. */
export const ServedFileListClosedInATurn: Story = {
  name: '?drive: Esc closes the list during a turn, and cancels nothing',
  args: { drive: true, web: inProject(steeredTo(5)) },
  play: async ({ canvasElement }) => {
    const box = await typeInBox(canvasElement, 'Then read @main');
    await waitFor(async () => expect(offered(canvasElement)).toEqual(['src/main.rs']));
    await userEvent.keyboard('{Escape}');
    await waitFor(async () => expect(offered(canvasElement)).toEqual([]));
    await expect(says(canvasElement)).toBe('working · enter sends after this step · esc cancels');
    await expect(box).toHaveValue('Then read @main');
  },
};

/** `posting`, for a person with commands of their own, one file of which did not read. */
function withCommands(log: string): Web {
  const web = posting(log);
  const held = {
    commands: [
      { name: 'commit', description: 'Commit what is staged', text: 'Commit what is staged. Say in one line what is now true.', from: 'person' },
      { name: 'team/review', description: 'Review a file for the team', text: 'Review $1.\n\nLook for: $2', from: 'project' },
    ],
    left_out: [{ file: '.opencode/commands/long.md', reason: 'it is longer than 64 KB' }],
  };
  return { ...web, fetch: async (url, init) => (/(?:^|\/)slash-commands$/.test(url) ? Response.json(held) : web.fetch(url, init)) };
}

/** `?drive`: `/` in an empty box lists a person's own commands and the project's, what each is for, and what did not read. */
export const ServedCommandList: Story = {
  name: '?drive: / lists the commands, and the file that did not read',
  args: { drive: true, web: withCommands(steeredTo(0)) },
  play: async ({ canvasElement }) => {
    await typeInBox(canvasElement, '/');
    await waitFor(async () =>
      expect(offered(canvasElement)).toEqual([
        '/commit Commit what is staged',
        '/team/review from the project · Review a file for the team',
        '/pin and a fact, for the model to keep',
        '/undo takes back your last message, and what the model did after it',
        '/refill makes room: the model goes on from notes on the older messages',
      ]),
    );
    const list = canvasElement.querySelector('.ex-choices')!;
    await expect(list.querySelector('.ex-choices__beside')?.textContent).toBe('.opencode/commands/long.md is left out: it is longer than 64 KB');
    for (const text of list.querySelectorAll('[role="option"], span, p')) await expect(contrast(text)).toBeGreaterThanOrEqual(4.5);
    await expect(listInView(canvasElement).whole).toBe(true);
  },
};

/** `?drive`: a command's text stands in the box with the words typed after its name in it, and goes as any message. */
export const ServedCommandTaken: Story = {
  name: '?drive: a command puts its text in the box, and the person sends it',
  args: { drive: true, web: withCommands(steeredTo(0)) },
  play: async ({ canvasElement }) => {
    const box = await typeInBox(canvasElement, '/team/review src/main.rs missing tests');
    await waitFor(async () => expect(says(canvasElement)).toBe('enter puts the text of /team/review in the box'));
    posted.length = 0;
    await userEvent.keyboard('{Enter}');
    await waitFor(async () => expect(box).toHaveValue('Review src/main.rs.\n\nLook for: missing tests'));
    await expect(posted).toEqual([]);
    // Not before it could be read.
    await new Promise((resolve) => setTimeout(resolve, 600));
    await userEvent.keyboard('{Enter}');
    await waitFor(async () => expect(posted).toEqual([expect.objectContaining({ kind: 'ask', text: 'Review src/main.rs.\n\nLook for: missing tests' })]));
  },
};

/** `?drive`: `/refill` posts what the refill button posts. */
export const ServedRefillCommand: Story = {
  name: '?drive: /refill does what the refill button does',
  args: { drive: true, web: withCommands(steeredTo(0)) },
  play: async ({ canvasElement }) => {
    const box = await typeInBox(canvasElement, '/refill');
    await waitFor(async () => expect(offered(canvasElement)).toHaveLength(1));
    posted.length = 0;
    await userEvent.keyboard('{Enter}');
    await waitFor(async () => expect(posted).toHaveLength(1));
    await expect(box).toHaveValue('');
    await userEvent.click(within(canvasElement).getByRole('button', { name: 'refill' }));
    await waitFor(async () => expect(posted).toHaveLength(2));
    const [typed, pressed] = posted as Record<string, unknown>[];
    await expect({ ...typed, idle_gap: undefined }).toEqual({ ...pressed, idle_gap: undefined });
    await expect(typed).toMatchObject({ kind: 'declare-meditation' });
  },
};

/** A fixture of a person's own commands, up to the line at SEQ. */
const commandedTo = (seq: number, log = ownCommands) => log.trimEnd().split('\n').slice(0, seq + 1).join('\n');

/** `?drive`: a text that begins with `!` is a command for the shell. The box looks and says so, and Enter runs it. */
export const ServedCommandTyped: Story = {
  name: '?drive: a text that begins with ! is a command, and Enter runs it',
  args: { drive: true, web: posting(steeredTo(0)) },
  play: async ({ canvasElement }) => {
    const box = await typeInBox(canvasElement, '!npm test');
    await expect(says(canvasElement)).toBe('a command for the shell · enter runs it in the project folder');
    await expect(canvasElement.querySelector('.ex-composer')?.hasAttribute('data-shell')).toBe(true);
    await expect(contrast(box)).toBeGreaterThanOrEqual(4.5);
    posted.length = 0;
    await userEvent.keyboard('{Enter}');
    await waitFor(async () => expect(posted).toEqual([{ kind: 'shell', command: 'npm test' }]));
    await waitFor(async () => expect(box).toHaveValue(''));
  },
};

/** `?drive`: a command that runs is drawn where it was run, under the person's own name, and can be stopped. Until they
 * say something, the model knows nothing of it. */
export const ServedCommandRuns: Story = {
  name: '?drive: a command you ran stands in the conversation, and can be stopped',
  args: { drive: true, web: posting(commandedTo(3)) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(canvasElement.querySelectorAll('.ex-trunk__node')).toHaveLength(2), { timeout: 5_000 });
    const [over, runs] = [...canvasElement.querySelectorAll<HTMLElement>('.ex-trunk__node .ex-block')] as [HTMLElement, HTMLElement];
    for (const block of [over, runs]) {
      await expect(block.getAttribute('data-tone')).toBe('user');
      await expect(block.querySelector('.ex-block__head')?.textContent).toContain('you ran');
      await expect(block.textContent).toContain('sent with your next message');
    }
    await expect(over.querySelector('.ex-tool__call')?.textContent).toBe('$ git status --short');
    await expect(over.querySelector('.ex-tool__output')?.textContent).toBe(' M src/main.rs');
    await expect(over.textContent).toContain('exit 0');
    await expect(within(over).queryByRole('button', { name: /^Stop command/ })).toBeNull();
    await expect(runs.textContent).toContain('running · ');
    // Its time goes on while the model is idle.
    await waitFor(async () => expect(runs.querySelector('.ex-elapsed')?.textContent).toMatch(/^running · [1-9]/), { timeout: 3_000 });
    posted.length = 0;
    await userEvent.click(within(runs).getByRole('button', { name: 'Stop command 3' }));
    await waitFor(async () => expect(posted).toEqual([{ kind: 'stop-shell', shell: 3 }]));
  },
};

/** `?drive`: a message names the commands whose output the model was sent with it, and each command the message; one run
 * during the turn went with what was said then. */
export const ServedCommandTold: Story = {
  name: '?drive: a message says which of your commands the model was sent with it',
  args: { drive: true, web: serving(ownCommands) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(says(canvasElement)).toBe('the session has ended'), { timeout: 5_000 });
    const sentWith = (id: string) => [...canvasElement.querySelectorAll(`[id="${id}"] .ex-harness-note[data-note="ran"] a`)].map((link) => `${link.getAttribute('href')} ${link.textContent}`);
    await expect(sentWith('6')).toEqual(['#1 git status --short', '#4 cat notes.txt']);
    await expect(sentWith('15')).toEqual(['#13 npm test']);
    const block = (id: string) => canvasElement.querySelector<HTMLElement>(`[id="${id}"]`)!;
    await expect(within(block('13')).getByRole('link', { name: 'sent with your message' }).getAttribute('href')).toBe('#15');
    // The model's own call stands under its own name, between the two.
    await expect([...canvasElement.querySelectorAll('.ex-trunk__node')].map((node) => node.getAttribute('data-kind'))).toEqual(['shell', 'shell', 'shell', 'user', 'assistant', 'tool', 'shell', 'user', 'assistant', 'shell', 'shell', 'shell']);
    const ended = { 3: 'stopped after 2m 00s, the longest a command may run', 26: 'stopped', 28: 'ended by a signal', 30: 'could not be run' };
    for (const [id, how] of Object.entries(ended)) {
      await expect(block(id).querySelector('.ex-exit--bad')?.textContent).toBe(how);
      await expect(block(id).textContent).toContain('not sent: the session ended first');
    }
  },
};

/** What the block of the command with ID says of the model being told of it, and the message that it links to. */
const toldOf = (canvas: HTMLElement, id: string) => {
  const says = [...(canvas.querySelector(`[id="${id}"]`)?.querySelectorAll<HTMLElement>('.ex-block__foot :is(span, a)') ?? [])].find((el) => /^(sent|not told|not known|not sent)/.test(el.textContent ?? ''));
  return { says, text: says?.textContent, link: (says?.matches('a') ? says : says?.querySelector('a'))?.getAttribute('href') };
};

/** `?drive`: a message that the server refused told the model nothing. A command whose output it would refuse again says so,
 * and one whose message met a busy server goes with the next. */
export const ServedCommandRefused: Story = {
  name: '?drive: a command says when the server refused the message with it',
  args: { drive: true, web: posting(commandedTo(18, refusedCommand)) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(toldOf(canvasElement, '10').text).toBe('sent with your next message'), { timeout: 5_000 });
    const { says, text, link } = toldOf(canvasElement, '1');
    await expect([text, link]).toEqual(['not told: the server refused the message with it', '#3']);
    await expect(contrast(says!)).toBeGreaterThanOrEqual(4.5);
  },
};

/** `?drive`: a tangent's close takes the message that told the model of a command along, and no later one tells it again. The
 * command says so. */
export const ServedCommandToldInATangent: Story = {
  name: '?drive: a command says when the message with it was in a closed tangent',
  args: { drive: true, web: posting(commandedTo(19, closedCommand)) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(says(canvasElement)).toBe('your turn'), { timeout: 5_000 });
    const { says: said, text, link } = toldOf(canvasElement, '1');
    await expect([text, link]).toEqual(['not known any more: the message with it was in a closed tangent', '#4']);
    await expect(contrast(said!)).toBeGreaterThanOrEqual(4.5);
    await expect(canvasElement.querySelector('[id="4"] .ex-context-out')?.textContent).toBe("not in the model's context");
  },
};

/** `?drive`: a session goes on with another server, which refuses twice in a row. The end of the earlier session leaves the
 * conversation then. The page does not show it, so the turn's end says so, and what was said there is in the box (#1214). */
export const ServedEarlierEndRefused: Story = {
  name: '?drive: a turn says that it took the end of the earlier session out of the conversation',
  args: { drive: true, web: keepingNoFile(commandedTo(13, leftOut)) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(canvasElement.querySelectorAll('.ex-turnend')).toHaveLength(2), { timeout: 5_000 });
    const notes = [...canvasElement.querySelectorAll<HTMLElement>('.ex-turnend__earlier')];
    await expect(notes.map((note) => note.textContent)).toEqual(['The model no longer has the last output of the earlier session, because the server refused it. Your next message goes without it.']);
    await expect(contrast(notes[0]!)).toBeGreaterThanOrEqual(4.5);
    await waitFor(async () => expect(canvasElement.querySelector('.ex-composer textarea')).toHaveValue('see that?'));
    // The picture that was sent with it is named, since its file is gone.
    const named = () => canvasElement.querySelector<HTMLElement>('.ex-composer__unshown li')!;
    await waitFor(async () => expect(named()).toHaveTextContent('A picture is missing here, because its file is gone. Attach it again if the model needs it.'));
    await expect(contrast(named())).toBeGreaterThanOrEqual(4.5);
  },
};

/** `?drive`: the server keeps refusing, and it may be something further back in the earlier session. The turn's end says so
 * and names the way on (#1223), and the rebuild that takes it says what the model was left. */
export const ServedEarlierRefusedFurtherBack: Story = {
  name: '?drive: a turn says that the server keeps refusing something from the earlier session, and what leads on',
  args: { drive: true, web: posting(commandedTo(14, fromNotes)) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(canvasElement.querySelectorAll('.ex-turnend')).toHaveLength(2), { timeout: 5_000 });
    const notes = [...canvasElement.querySelectorAll<HTMLElement>('.ex-turnend__earlier')];
    await expect(notes.map((note) => note.textContent)).toEqual([expect.stringMatching(/^The server keeps refusing\. .* \/refill lets the model go on from its 2 notes alone/)]);
    await expect(contrast(notes[0]!)).toBeGreaterThanOrEqual(4.5);
  },
};

/** `?drive`: that rebuild. */
export const ServedFromItsNotesAlone: Story = {
  name: '?drive: a refill that left the model its notes alone',
  args: { drive: true, web: posting(commandedTo(22, fromNotes)) },
  play: async ({ canvasElement }) => {
    const alone = await waitFor(() => {
      const found = canvasElement.querySelector<HTMLElement>('.ex-meditation__alone');
      if (!found) throw new Error('the refill does not say it');
      return found;
    }, { timeout: 5_000 });
    await expect(alone.textContent).toBe('the notes alone');
    await expect(contrast(alone)).toBeGreaterThanOrEqual(4.5);
    await expect(canvasElement.querySelector('.ex-turnend__earlier')).toBeNull();
  },
};

/** `?drive`: the same of a command that went with what was said in a turn. The turn's finished step stays, and so does what
 * went with its ask. What was said goes too, and so does the output of that step (#1200). */
export const ServedCommandRefusedInATurn: Story = {
  name: '?drive: a command says when the server refused what was said with it in a turn',
  args: { drive: true, web: posting(commandedTo(41, refusedCommand)) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(says(canvasElement)).toBe('your turn'), { timeout: 5_000 });
    const of = (id: string) => { const { text, link } = toldOf(canvasElement, id); return [text, link]; };
    await expect(of('25')).toEqual(['not told: the server refused the message with it', '#27']);
    const out = (id: string) => canvasElement.querySelector(`[id="${id}"] .ex-context-out`)?.textContent;
    await expect([out('19'), out('27')]).toEqual([undefined, "not in the model's context"]);
    await expect(canvasElement.querySelector('[id="27"] [title^="the server refused the request"]')).not.toBeNull();
    const left = [...canvasElement.querySelectorAll('[data-tone="tool"] .ex-pruned')].map((line) => line.textContent);
    await expect(left).toEqual(["not in the model's context · the server refused the request that held this output"]);
    // No span can take the place of what is not there.
    const offers = [...canvasElement.querySelectorAll('[data-tone="tool"] button')].map((button) => button.textContent);
    await expect(offers).toContain('fork');
    await expect(offers).not.toContain('wrap');
    await expect(of('10')).toEqual(['sent with your message', '#19']);
  },
};

/** A recording has no project to list, and takes no command. */
export const ReplayListsNothing: Story = {
  name: 'a replay: @ and / list nothing',
  args: { recording: RECORDINGS['first-drive'], speed: 100_000 },
  play: async ({ canvasElement }) => {
    const box = await typeInBox(canvasElement, '/');
    await new Promise((resolve) => setTimeout(resolve, 300));
    await expect(canvasElement.querySelector('.ex-choices')).toBeNull();
    await userEvent.keyboard(' @main');
    await new Promise((resolve) => setTimeout(resolve, 300));
    await expect(canvasElement.querySelector('.ex-choices')).toBeNull();
    await expect(box).toHaveValue('/ @main');
  },
};

/** The v34 fixture's session as it stood awaiting, before any shadow was answered, its start line saying `chips`. */
const offering = suggestions
  .trimEnd()
  .split('\n')
  .map((line) => JSON.parse(line) as { seq: number; kind: string; levers?: Record<string, string> })
  .filter((line) => line.seq <= 15)
  .map((line) => JSON.stringify(line.kind === 'session.start' ? { ...line, levers: { interview_shadow_offer: 'chips' } } : line))
  .join('\n');

/** `?drive` (#1031): under `chips`, each shadow is a suggestion on the step it names -- the question its fork would ask --
 * which the operator accepts, firing it as their fork, or rejects; each answer is posted. */
export const ServedShadowSuggestions: Story = {
  name: '?drive: a shadow offered as a suggestion, accepted or rejected',
  args: { drive: true, web: posting(offering) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement.ownerDocument.body);
    const slow = { timeout: 5_000 };
    // Each of the three shadows is offered, with the question it would ask.
    await waitFor(async () => expect(page.getAllByText('this automatic fork would have fired, using this question:')).toHaveLength(3), slow);
    await expect(page.getByText('What did the read find?')).toBeTruthy();
    posted.length = 0;
    await userEvent.click(page.getByRole('button', { name: 'Accept: What did the read find?' }));
    await waitFor(async () => expect(posted).toEqual([{ kind: 'suggestion', shadow: 12, answer: 'accept' }]), slow);
    posted.length = 0;
    await userEvent.click(page.getByRole('button', { name: 'Reject: What went wrong?' }));
    await waitFor(async () => expect(posted).toEqual([{ kind: 'suggestion', shadow: 14, answer: 'reject' }]), slow);
  },
};

/** The v41 fixture's session before either refused change was answered (#1050). */
const correcting = corrections
  .trimEnd()
  .split('\n')
  .filter((line) => (JSON.parse(line) as { seq: number }).seq <= 15)
  .join('\n');

/** `?drive` (#1050): the fork's refused change to the operator's entry is a chip beside the turn it was cut at -- what
 * it would have written -- which the operator accepts or rejects; the entry in working memory says a correction waits,
 * linking to it, and offers the operator's retire of their own entry. Each answer is posted. */
export const ServedCorrectionChips: Story = {
  name: '?drive: a refused change to your entry, offered as a chip',
  args: { drive: true, web: posting(correcting) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement.ownerDocument.body);
    const slow = { timeout: 5_000 };
    await waitFor(async () => expect(page.getByText('The model would replace your entry with:')).toBeTruthy(), slow);
    await expect(page.getByText('a tracker for the team')).toBeTruthy();
    // The trunk capture's retire, too: with no reason, the change alone.
    await expect(page.getByText('The model would retire your entry')).toBeTruthy();
    await expect(canvasElement.ownerDocument.getElementById('correction-14')).not.toBeNull();
    const entry = canvasElement.querySelector<HTMLElement>('[id="memory/d2"]');
    // Both waiting corrections, counted, each linked to its chip (the app audit's page walk, F9).
    const marker = entry?.querySelector<HTMLElement>('.ex-memory__waiting');
    await expect(marker?.textContent).toMatch(/^2 corrections waiting/);
    await expect([...(marker?.querySelectorAll('a') ?? [])].map((a) => a.getAttribute('href'))).toEqual(['#correction-14', '#correction-15']);
    posted.length = 0;
    await userEvent.click(page.getByRole('button', { name: 'Accept: The model would replace your entry with: d2' }));
    await waitFor(async () => expect(posted).toEqual([{ kind: 'correction', refused: 15, answer: 'accept' }]), slow);
    posted.length = 0;
    // Retire asks first, and a second press after the question could be read retires (F11).
    await userEvent.click(page.getByRole('button', { name: 'Retire d2' }));
    await expect(posted).toEqual([]);
    await new Promise((resolve) => setTimeout(resolve, 600));
    await userEvent.click(page.getByRole('button', { name: 'Retire d2' }));
    await waitFor(async () => expect(posted).toEqual([{ kind: 'retire-entry', id: 'd2' }]), slow);
  },
};

/** A replay (#1050): each refused change shows on its turn as what it came to, and no chip is offered. */
export const ReplayShowsTheCorrections: Story = {
  name: 'replay: a refused change to your entry, and what it came to',
  render: () => (
    <SessionView
      session={fold(corrections.trimEnd().split('\n').map((line) => respelled(JSON.parse(line) as LogLine)))}
      surface={{ curtain: true, gaps: false }}
      composer={{ phases: PHASES }}
    />
  ),
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    await expect(await page.findByText('The model would replace your entry with: a tracker for the team · accepted')).toBeTruthy();
    await expect(page.getByText('The model would retire your entry · unanswered')).toBeTruthy();
    // Both answered, the entry waits on nothing.
    await expect(canvasElement.querySelector('.ex-memory__waiting')).toBeNull();
    await expect(page.queryByRole('button', { name: /^Accept: The model would/ })).toBeNull();
  },
};

/** A replay of a drive (#1021): where a shadow warrant would have forked shows quietly on its step, to review against
 * where the operator forked; and no gesture is offered, the session being over. */
export const ReplayShowsTheShadows: Story = {
  name: 'replay: where a shadow would have forked, and no gesture offered',
  render: () => (
    <SessionView
      session={fold(gestures.trimEnd().split('\n').map((line) => respelled(JSON.parse(line) as LogLine)))}
      surface={{ curtain: true, gaps: false }}
      composer={{ phases: PHASES }}
    />
  ),
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    await expect(await page.findByText('would fork · read → finding')).toBeTruthy();
    await expect(page.queryByRole('button', { name: /^(Fork at|Keep from) / })).toBeNull();
  },
};

/** Select TEXT's first `length` characters inside `raw`, as a person would. */
function select(raw: HTMLElement, length: number) {
  const range = document.createRange();
  range.setStart(raw.firstChild!, 0);
  range.setEnd(raw.firstChild!, length);
  const selection = window.getSelection()!;
  selection.removeAllRanges();
  selection.addRange(range);
}

/** `?drive` (#1030): the operator wraps a tool result with a span of it as shown, told what it costs (#1035), and the view
 * closes. */
export const ServedWrapFromTheRawText: Story = {
  name: '?drive: wrap a tool result with a span of it',
  args: { drive: true, web: costing(gestures, 6, 1234) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement.ownerDocument.body);
    await waitFor(async () => expect(says(canvasElement)).toBe('the session has ended'));
    const slow = { timeout: 5_000 };
    await cornerClick(await page.findByRole('button', { name: 'Wrap from call call-1' }));
    const raw = await page.findByLabelText('What call call-1 logged, to wrap', undefined, slow);
    await expect(raw.textContent).toBe('a note\n');
    await waitFor(async () => expect(page.getByText(/about 1,234 tokens$/)).toBeTruthy(), slow);
    select(raw, 'a note'.length);
    posted.length = 0;
    await userEvent.click(page.getByRole('button', { name: 'Wrap with the selection from call call-1' }));
    await waitFor(async () => expect(posted).toEqual([{ kind: 'wrap', call: 6, from: 6, span: 'a note' }]), slow);
    await waitFor(async () => expect(page.queryByLabelText('What call call-1 logged, to wrap')).toBeNull(), slow);
  },
};

/** `?drive` (#1030): the operator's fork was cut at a tool result; a span of its answer wraps that result. */
export const ServedWrapFromAForkAnswer: Story = {
  name: '?drive: wrap a tool result with a span of your fork’s answer at it',
  args: { drive: true, web: posting(gestures) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement.ownerDocument.body);
    await waitFor(async () => expect(says(canvasElement)).toBe('the session has ended'));
    const slow = { timeout: 5_000 };
    // The fork's branch, folded shut, opened first.
    // The operator's own fork opens unfolded (the app audit's page walk, F10): open it only if it is folded.
    const toggle = await page.findByRole('button', { name: /^[▸▾]? *operator$/ }, slow);
    if (toggle.getAttribute('aria-expanded') === 'false') await userEvent.click(toggle);
    await cornerClick(await page.findByRole('button', { name: /^Wrap from fork / }, slow));
    const raw = await page.findByLabelText(/^What fork .* logged, to wrap$/, undefined, slow);
    await expect(raw.textContent).toBe('It holds a note.\n\nAlso: ports.');
    select(raw, 'It holds a note.'.length);
    posted.length = 0;
    await userEvent.click(page.getByRole('button', { name: /^Wrap with the selection from fork / }));
    await waitFor(async () => expect(posted).toEqual([{ kind: 'wrap', call: 6, from: 19, span: 'It holds a note.' }]), slow);
  },
};

/** A replay of a drive the operator wrapped a result in (#1030): the result says it was wrapped, and how much was
 * prefilled again; no gesture is offered. */
export const ReplayShowsTheWrap: Story = {
  name: 'replay: a wrapped tool result, and what it cost',
  render: () => (
    <SessionView
      session={fold(wrapped.trimEnd().split('\n').map((line) => respelled(JSON.parse(line) as LogLine)))}
      surface={{ curtain: true, gaps: false }}
      composer={{ phases: PHASES }}
    />
  ),
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    await expect(await page.findByText(/^wrapped by you .* from turn 2's request · about 11 tokens prefilled again$/)).toBeTruthy();
    await expect(page.queryByRole('button', { name: /^Wrap from / })).toBeNull();
  },
};

/** A replay of a drive that offered its shadows (#1031): each mark says how the operator answered it. */
export const ReplayShowsTheAnswers: Story = {
  name: 'replay: each shadow offered, and how it was answered',
  render: () => (
    <SessionView
      session={fold(suggestions.trimEnd().split('\n').map((line) => respelled(JSON.parse(line) as LogLine)))}
      surface={{ curtain: true, gaps: false }}
      composer={{ phases: PHASES }}
    />
  ),
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    await expect(await page.findByText('would fork · read → finding · accepted')).toBeTruthy();
    await expect(page.getByText('would fork · trouble → gotchas · unanswered')).toBeTruthy();
    await expect(page.queryByRole('button', { name: /^(Accept|Reject): / })).toBeNull();
  },
};

/** `?drive` (#759): Return sends the ask, Shift+Return breaks the line. */
export const ServedReturnSends: Story = {
  name: '?drive: Return sends the ask, Shift+Return breaks the line',
  args: { drive: true, web: posting(operatorEdits) },
  play: async ({ canvasElement }) => {
    const input = await within(canvasElement).findByRole('textbox', { name: 'your ask' });
    await userEvent.click(input);
    await userEvent.keyboard('first line{Shift>}{Enter}{/Shift}second line');
    await expect((input as HTMLTextAreaElement).value).toBe('first line\nsecond line');
    posted.length = 0;
    await userEvent.keyboard('{Enter}');
    await waitFor(async () => expect(posted).toMatchObject([{ kind: 'ask', text: 'first line\nsecond line' }]));
  },
};

/** `?drive` (#150): a live entry's edit and flag actions post the operator's commands. */
export const ServedEditAndFlag: Story = {
  name: '?drive: edit and flag a working-memory entry',
  args: { drive: true, web: posting(operatorEdits) },
  play: async ({ canvasElement }) => {
    const entry = await waitFor(async () => {
      const found = canvasElement.querySelector<HTMLElement>('.ex-memory__entry[data-state="live"]');
      await expect(found).not.toBeNull();
      return found!;
    });
    const id = entry.id.replace('memory/', '');
    await userEvent.click(entry.querySelector<HTMLButtonElement>('button[data-action="edit"]')!);
    const field = entry.querySelector<HTMLTextAreaElement>('textarea[aria-label^="Edit"]')!;
    await userEvent.clear(field);
    await userEvent.type(field, 'a tracker for two teams');
    posted.length = 0;
    await userEvent.click(entry.querySelector<HTMLButtonElement>('button[data-action="save"]')!);
    await waitFor(async () => expect(posted).toEqual([{ kind: 'edit-entry', id, content: 'a tracker for two teams' }]));
    await userEvent.click(entry.querySelector<HTMLButtonElement>('button[data-action="flag"]')!);
    await userEvent.type(entry.querySelector<HTMLInputElement>('input[aria-label^="Flag"]')!, 'check with the team');
    posted.length = 0;
    await userEvent.click(entry.querySelector<HTMLButtonElement>('button[data-action="send-flag"]')!);
    await waitFor(async () => expect(posted).toEqual([{ kind: 'flag-entry', id, note: 'check with the team' }]));
  },
};

// ---------------------------------------------------------------- the app audit (findings 1, 9, 10)

/** Audit finding 1: refill stays in the phase unless the operator picks a move -- "stay" is offered first, and sent as no phase. */
export const AuditRefillStaysByDefault: Story = {
  name: 'audit 1: refill offers "stay" first, and sends no phase unless a move is picked',
  args: { drive: true, web: posting(phaseMoved) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(canvasElement.querySelector('.ex-composer__phase')?.textContent).toBe('phase build'));
    const select = canvasElement.querySelector<HTMLSelectElement>('select[aria-label="move to"]')!;
    await expect([...select.options].map((o) => o.textContent)).toEqual(['stay in build', 'review']);
    await expect(select.value).toBe('');
    posted.length = 0;
    await userEvent.click([...canvasElement.querySelectorAll('button')].find((b) => b.textContent === 'refill')!);
    await waitFor(async () => expect(posted.map((p) => (p as { kind: string }).kind)).toEqual(['declare-meditation']));
    await expect('phase' in (posted[0] as object)).toBe(false);
  },
};

/** Audit finding 9: a second Enter while the first ask is still out sends nothing. */
export const AuditOneAskPerEnter: Story = {
  name: 'audit 9: one ask per Enter, while the first is out',
  args: { drive: true, web: holding(answeredTurn) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(says(canvasElement)).toBe('your turn'));
    posted.length = 0;
    await userEvent.type(canvasElement.querySelector('textarea[aria-label="your ask"]')!, 'go{Enter}{Enter}');
    await new Promise((resolve) => setTimeout(resolve, 200));
    await expect(posted.filter((p) => (p as { kind: string }).kind === 'ask')).toHaveLength(1);
  },
};

/** The composer under a session state the story moves, each command refused with `in-flight`. */
function RefusedHarness() {
  const [state, setState] = useState<SessionState>('awaiting');
  return (
    <div>
      <Composer state={state} phase="spec" phases={PHASES} dispatch={async () => ({ ok: false, refused: 'in-flight' })} />
      <button type="button" data-probe="busy" onClick={() => setState('turn')}>
        busy
      </button>
    </div>
  );
}

/** Audit finding 9: a refusal stands until the session's state moves, and then the state line says the new state. */
export const AuditRefusalClearsOnState: Story = {
  name: "audit 9: a refusal clears when the session's state changes",
  render: () => <RefusedHarness />,
  play: async ({ canvasElement }) => {
    await userEvent.type(canvasElement.querySelector('textarea[aria-label="your ask"]')!, 'go{Enter}');
    await waitFor(async () => expect(says(canvasElement)).toBe('not taken: something is still running'));
    (canvasElement.querySelector('[data-probe="busy"]') as HTMLButtonElement).click();
    await waitFor(async () => expect(says(canvasElement)).toBe('working · esc cancels'));
  },
};

/** Audit finding 9: the fork dialog's refusal is the last attempt's; reopened, it starts clean. */
export const AuditForkRefusalResetsOnOpen: Story = {
  name: "audit 9: a reopened fork dialog shows no earlier refusal",
  args: { drive: true, web: refusing(open(gestures), 'not-a-pinned-ask') },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement.ownerDocument.body);
    const slow = { timeout: 5_000 };
    await waitFor(async () => expect(says(canvasElement)).toBe('your turn'));
    await cornerClick(await page.findByRole('button', { name: 'Fork at step 7' }));
    await userEvent.click(await page.findByRole('button', { name: 'Fork at step 7 asking TURN_BOUNDARY' }, slow));
    await userEvent.click(await page.findByRole('button', { name: 'Ask TURN_BOUNDARY at step 7' }, slow));
    await page.findByRole('alert', undefined, slow);
    await userEvent.click(page.getByRole('button', { name: 'cancel' }));
    await cornerClick(page.getByRole('button', { name: 'Fork at step 7' }));
    await page.findByRole('button', { name: 'Fork at step 7 asking TURN_BOUNDARY' }, slow);
    await expect(page.queryByRole('alert')).toBeNull();
  },
};

/**
 * Audit finding 10, as N4 changed it: while a turn runs, serve queues a fork for the turn's next step rather than refuse
 * it, so fork is offered, saying it fires at the next step, and its dialog names that place rather than this block.
 */
export const AuditForkQueuesDuringATurn: Story = {
  name: "audit 10: fork during a turn is queued for the turn's next step",
  args: { drive: true, web: posting(inTurn(gestures)) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement.ownerDocument.body);
    await waitFor(async () => expect(says(canvasElement)).toBe('working · enter sends after this step · esc cancels'));
    const fork = await page.findByRole('button', { name: 'Fork at step 7' });
    await expect(fork).toBeEnabled();
    await expect(fork.getAttribute('title')).toMatch(/^fork at the turn's next step/);
    await cornerClick(fork);
    await expect((await page.findByRole('heading', { name: "fork at the turn's next step" })).textContent).toBe("fork at the turn's next step");
  },
};

/** Audit 7 (2026-11-11): a page mounted mid-turn -- reloaded, or a second window -- reads the queued fork off its log line. */
const queuedInTurn = (log: string) => {
  const lines = inTurn(log).split('\n');
  return [...lines, JSON.stringify({ seq: lines.length, t: 99, kind: 'fork.queued', question: 'why that file?' })].join('\n');
};
/** What the page says of the operator's fork, and that nothing covers it. */
const saidOfTheFork = async (root: HTMLElement, text: string) => {
  const said = await waitFor(async () => {
    const found = root.querySelector('.ex-session__queued');
    await expect(found?.textContent).toBe(text);
    return found!;
  });
  const { left, top, height } = said.getBoundingClientRect();
  await expect(document.elementFromPoint(left + 4, top + height / 2)).toBe(said);
};
export const AuditQueuedForkSurvivesAReload: Story = {
  name: 'audit 7: a page mounted mid-turn shows the fork already queued',
  args: { drive: true, web: posting(queuedInTurn(gestures)) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement.ownerDocument.body);
    await waitFor(async () => expect(says(canvasElement)).toBe('working · enter sends after this step · esc cancels'));
    await saidOfTheFork(canvasElement, 'fork queued for the next step: why that file?');
    const fork = await page.findByRole('button', { name: 'Fork at step 7' });
    await expect(fork).toBeDisabled();
    await expect(fork.getAttribute('title')).toBe('a fork is queued for the next step: why that file?');
  },
};

/** #1254: a question that waited for a turn is refused once a meditation has followed the last answer, and the page says why. */
const queuedThenRefused = (log: string) => {
  const lines = queuedInTurn(log).split('\n');
  const turn = fold(lines.map((line) => respelled(JSON.parse(line) as LogLine))).openTurn;
  return [...lines, ...[{ kind: 'turn.settled', turn, reason: 'cancelled' }, { kind: 'refused', command: 'fork', because: 'not-on-the-trunk', during: 'awaiting' }].map((line, i) => JSON.stringify({ seq: lines.length + i, t: 100 + i, ...line }))].join('\n');
};
export const QueuedForkRefused: Story = {
  name: 'a fork that waited and was refused says why',
  args: { drive: true, web: posting(queuedThenRefused(gestures)) },
  play: async ({ canvasElement }) => {
    await saidOfTheFork(canvasElement, 'the fork “why that file?” was not taken: that point is no longer on the trunk, or a meditation has come after it');
  },
};

/** Audit finding 10: a suggestion's Accept fires a fork, so it waits for the session to await too; Reject does not. */
export const AuditAcceptWaitsForAwaiting: Story = {
  name: 'audit 10: a suggestion’s Accept is disabled while a turn runs',
  // The chips as offered, awaiting (`offering`), then an ask taken: a turn runs.
  args: { drive: true, web: posting(asked(offering)) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement.ownerDocument.body);
    await waitFor(async () => expect(says(canvasElement)).toBe('working · enter sends after this step · esc cancels'));
    const accepts = await page.findAllByRole('button', { name: /^Accept: / });
    for (const accept of accepts) await expect(accept).toBeDisabled();
    for (const reject of page.getAllByRole('button', { name: /^Reject: / })) await expect(reject).toBeEnabled();
  },
};

/** Audit finding 10: a meditation took the earlier blocks off the trunk, so they offer no fork and no wrap; keep stays. */
export const AuditNoForkBeforeTheMeditation: Story = {
  name: 'audit 10: no fork or wrap on blocks a meditation took off the trunk',
  args: { drive: true, web: posting(phaseMoved) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement.ownerDocument.body);
    await waitFor(async () => expect(canvasElement.querySelector('.ex-composer__phase')?.textContent).toBe('phase build'));
    const session = fold(phaseMoved.trimEnd().split('\n').map((l) => respelled(JSON.parse(l) as LogLine)));
    const before = session.eras.slice(0, -1).flatMap((era) => era.nodes);
    const labelled = before.filter((n) => (n.kind === 'assistant' || n.kind === 'tool') && n.logged);
    await expect(labelled.length).toBeGreaterThan(0);
    for (const node of labelled) {
      const label = node.kind === 'tool' ? `call ${node.call?.id ?? node.id}` : `step ${node.id}`;
      await expect(page.queryByRole('button', { name: `Fork at ${label}` })).toBeNull();
      await expect(page.queryByRole('button', { name: `Wrap from ${label}` })).toBeNull();
    }
  },
};

/** The gestures log while the operator's own fork runs: its request out, its answer streaming. */
const operatorForkRunning = gestures.trimEnd().split('\n').slice(0, 19).join('\n');

/** Audit finding 13: while the operator's own fork runs, the composer and the header say so -- not "interview". */
export const AuditOperatorForkIsNoInterview: Story = {
  name: 'audit 13: the operator’s own fork running is said as such, in the composer and the header',
  args: { drive: true, web: posting(operatorForkRunning) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(says(canvasElement)).toBe('your fork is running · enter sends when it settles'));
    await expect(canvasElement.querySelector('.ex-header__state')?.textContent).toBe('your fork');
  },
};

// ---------------------------------------------------------------- the app audit (findings 2, 3)

/** The gestures log, open, with its lines rewritten by seq: what a reasoning model's lines carry. */
const reworded = (changes: Readonly<Record<number, Readonly<Record<string, unknown>>>>) =>
  gestures
    .trimEnd()
    .split('\n')
    .slice(0, -1)
    .map((l) => {
      const line = JSON.parse(l) as { seq: number };
      return JSON.stringify({ ...line, ...(changes[line.seq] ?? {}) });
    })
    .join('\n');

/** The operator's fork answered with reasoning beside its text. */
const forkReasoned = reworded({ 19: { reasoning: 'The file lists ports first.' } });
/** The trunk's step 7 answered in reasoning alone. */
const stepReasonedOnly = reworded({ 8: { text: '', reasoning: 'Read it.' }, 9: { text: '', reasoning: 'Read it.' } });

/** Audit finding 3: a fork's reasoning is drawn in its branch, and its keep offers the reasoning as a text to keep from. */
export const AuditForkReasoningKept: Story = {
  name: 'audit 3: a fork’s reasoning is drawn, and can be kept from',
  args: { drive: true, web: posting(forkReasoned) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement.ownerDocument.body);
    const slow = { timeout: 5_000 };
    await waitFor(async () => expect(says(canvasElement)).toBe('your turn'));
    // The operator's own fork opens unfolded (the app audit's page walk, F10): open it only if it is folded.
    const toggle = await page.findByRole('button', { name: /^[▸▾]? *operator$/ }, slow);
    if (toggle.getAttribute('aria-expanded') === 'false') await userEvent.click(toggle);
    await waitFor(async () => expect(canvasElement.querySelector('.ex-branch')?.textContent).toContain('The file lists ports first.'), slow);
    await cornerClick(await page.findByRole('button', { name: /^Keep from fork / }, slow));
    const reasoned = await page.findByLabelText(/^What fork .* reasoned$/, undefined, slow);
    await expect(reasoned.textContent).toBe('The file lists ports first.');
  },
};

/** Audit finding 3: a step that answered in reasoning alone still offers keep. */
export const AuditReasoningOnlyStepKeeps: Story = {
  name: 'audit 3: a reasoning-only step offers keep',
  args: { drive: true, web: posting(stepReasonedOnly) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement.ownerDocument.body);
    await waitFor(async () => expect(says(canvasElement)).toBe('your turn'));
    await expect(await page.findByRole('button', { name: 'Keep from step 7' }, { timeout: 5_000 })).toBeInTheDocument();
  },
};

// ---------------------------------------------------------------- the app audit's page walk (F8, F9, F10, F17)

/** F9: a correction says which entry it would change and what the entry says now; the entry's marker counts them all. */
export const AuditCorrectionNamesItsEntry: Story = {
  name: 'audit F9: a correction names its entry and current text, and the marker counts every one',
  args: { drive: true, web: posting(correcting) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement.ownerDocument.body);
    const slow = { timeout: 5_000 };
    await waitFor(async () => expect(says(canvasElement)).toBe('your turn'));
    const chip = (await page.findAllByRole('button', { name: /^Accept: / }, slow))[0]!.closest('li')!;
    await expect(chip.textContent).toContain('#d2');
    await expect(chip.textContent).toContain('a tracker for one team');
    const entry = canvasElement.querySelector('[id="memory/d2"]')!;
    await expect(entry.querySelector('.ex-memory__waiting')?.textContent).toMatch(/^2 corrections waiting/);
    await expect(entry.querySelectorAll('.ex-memory__waiting a')).toHaveLength(2);
  },
};

/** F10: the operator's own fork opens with its question and answer showing: it is what they forked to read. */
export const AuditOwnForkOpens: Story = {
  name: 'audit F10: your own fork’s answer shows unfolded',
  args: { drive: true, web: posting(open(gestures)) },
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(says(canvasElement)).toBe('your turn'));
    const branch = canvasElement.querySelector('.ex-branch')!;
    await expect(branch.querySelector('.ex-branch__why')?.getAttribute('aria-expanded')).toBe('true');
    await expect(branch.textContent).toContain('What is in it?');
    await expect(branch.textContent).toContain('It holds a note.');
  },
};

/** The wrap fixture as it stood before the wrap: the operator's fork answered, cut at the result. */
const beforeTheWrap = wrapped
  .trimEnd()
  .split('\n')
  .filter((line) => (JSON.parse(line) as { seq: number }).seq <= 21)
  .join('\n');

/** F17: the wrap dialog names the result it replaces and says it wraps once, from the next request. */
export const AuditWrapNamesItsResult: Story = {
  name: 'audit F17: the wrap dialog names its result and says a result wraps once',
  args: { drive: true, web: posting(beforeTheWrap) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement.ownerDocument.body);
    const slow = { timeout: 5_000 };
    await waitFor(async () => expect(says(canvasElement)).toBe('your turn'));
    // Opened when it is folded: whether it opens of itself is F10's, not this story's.
    const toggle = canvasElement.querySelector<HTMLButtonElement>('.ex-branch__why[aria-expanded="false"]');
    if (toggle) await userEvent.click(toggle);
    await cornerClick(await page.findByRole('button', { name: /^Wrap from fork / }, slow));
    const title = (await page.findByRole('heading', { name: /^wrap / }, slow)).textContent ?? '';
    await expect(title).toContain('call-1');
    await expect(title).toContain('cat notes.md');
    await expect(title).toContain('once');
  },
};

/** F17: once wrapped, the result shows the span the model now sees there, and the fork's answer offers no second wrap. */
export const AuditWrappedShowsItsSpan: Story = {
  name: 'audit F17: a wrapped result shows its span, and is offered no second wrap',
  args: { drive: true, web: posting(open(wrapped)) },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement.ownerDocument.body);
    await waitFor(async () => expect(says(canvasElement)).toBe('your turn'));
    const tool = canvasElement.querySelector('.ex-trunk [data-tone="tool"]')!;
    await expect(tool.querySelector('.ex-tool__wrapped-span')?.textContent).toBe('It holds a note.');
    await expect(page.queryByRole('button', { name: /^Wrap from fork / })).toBeNull();
  },
};
