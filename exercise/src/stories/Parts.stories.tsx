import type { Meta, StoryObj } from '@storybook/react-vite';
import { useEffect, useState } from 'react';
import type { ReactNode } from 'react';
import { flushSync } from 'react-dom';
import { expect, userEvent, waitFor, within as canvas } from 'storybook/test';

import { Block } from '../ui/Block.tsx';
import type { Tone } from '../ui/Block.tsx';
import { Branch } from '../ui/Branch.tsx';
import { Cable } from '../ui/Cable.tsx';
import { Copy } from '../ui/Copy.tsx';
import { Flowing } from '../ui/Flowing.tsx';
import { Composer } from '../ui/Composer.tsx';
import type { Ack, Command, Uploaded } from '../drive/transport.ts';
import type { ComposerProps } from '../ui/Composer.tsx';
import { Preferred, Settings } from '../ui/Prefs.tsx';
import { Memory } from '../ui/Memory.tsx';
import { Prose, ProseProbe } from '../ui/Prose.tsx';
import { AssistantMessage, SystemMessage, UserMessage } from '../ui/Message.tsx';
import { Meditation } from '../ui/Meditation.tsx';
import { Segments } from '../ui/Segments.tsx';
import { SessionHeader } from '../ui/SessionHeader.tsx';
import { Titlebar } from '../ui/titlebar.ts';
import { ms, rate, tokens, took } from '../ui/format.ts';
import { laneStyle } from '../ui/sets.ts';
import { ToolBlock } from '../ui/ToolCall.tsx';
import { ClockContext } from '../ui/surface.tsx';
import { PHASES } from '../App.tsx';
import { apart, contrast } from './contrast.ts';
import { Day, muchPrinted } from './day.ts';
import { UNCLOSED_FENCE, WHAT_MODELS_WRITE } from './markdown.ts';
import type { Cursor } from '../drive/canned.ts';
import { MOMENTS, branchAt, sessionAt, trunkNodeAt, variantAt } from './moments.ts';
import { fold } from '../session/fold.ts';
import { AUTHORED } from '../drive/examples.ts';
import { placed } from '../drive/recorded.ts';
import type { Session, SessionState } from '../session/fold.ts';
import type { LogLine } from '../drive/log.ts';
import { useIdleGap } from '../session/useIdleGap.ts';

/**
 * One component, one story per state it distinguishes. Every node comes out
 * of the folded specimen at a named moment; only `Block` -- the primitive
 * every other part refines -- `Prose`, which takes text rather than a node
 * (its stories use a hand-written fixture, so the specimen never grows to
 * show off a table), and `Composer`, which takes no node, get plain props.
 */
const meta = {
  title: 'Parts',
  parameters: { layout: 'padded' },
  decorators: [
    (Story) => (
      <div style={{ maxWidth: 'var(--trunk-width)' }}>
        <Story />
      </div>
    ),
  ],
} satisfies Meta;

export default meta;
type Story = StoryObj<typeof meta>;

// ---------------------------------------------------------------- Block

const TRUNK_TONES: readonly Tone[] = ['system', 'user', 'assistant', 'tool'];
/** Every lane the registry knows, and one it does not. */
const LANES = ['interview', 'ratify', 'extraction', 'audit', 'tangent'] as const;

/** The session event: every fill, with and without a body. The footer is what the harness measured. */
export const BlockTones: Story = {
  name: 'Block · every tone',
  render: () => (
    <div style={{ display: 'grid', gap: '0.9rem' }}>
      {TRUNK_TONES.map((tone) => (
        <Block key={tone} tone={tone} label={tone} stats={[{ value: '2.12 s' }, { value: '71', unit: 'tok' }]} provenance={{ from: [0], needs: [] }}>
          <p style={{ margin: 0 }}>The {tone} fill.</p>
        </Block>
      ))}
      {LANES.map((lane) => (
        <Block key={lane} tone="lane" lane={lane} label={lane} thin stats={[{ value: '2.12 s' }, { value: '71', unit: 'tok' }]} provenance={{ from: [0], needs: [] }} />
      ))}
    </div>
  ),
  // A lane the registry does not know is drawn, neutrally, under its own name.
  play: async ({ canvasElement }) => {
    const bar = (lane: string) => canvasElement.querySelector(`[data-lane='${lane}']`);
    await expect(bar('tangent')?.textContent).toContain('tangent');
    const ink = (lane: string) => getComputedStyle(bar(lane) as Element).color;
    await expect(ink('tangent')).not.toBe(ink('interview'));
    await expect(ink('extraction')).not.toBe(ink('interview'));
    await expect(new Set(LANES.map(ink)).size).toBe(LANES.length);
  },
};

/**
 * The header and footer are quiet, not illegible: on every fill, the trunk's
 * and the lanes', what went in and came out, and a number, read at WCAG AA for
 * small text (4.5:1), and a unit and the role chip at 3:1.
 * Checked here in the default look, and in bloom in daylight below.
 */
export const BlockFooterContrast: Story = {
  name: 'Block · footer contrast',
  render: () => (
    <div style={{ display: 'grid', gap: '0.9rem' }}>
      {[...TRUNK_TONES.map((tone) => ({ tone, label: tone })), ...LANES.map((lane) => ({ tone: 'lane' as const, lane, label: lane }))].map((fill) => (
        <Block key={fill.label} {...fill} input="+1,507 tok in 1.2 s (1,256 t/s pp)" output="+64 tok in 2.6 s (24.2 t/s tg)" stats={[{ value: 'exit 0' }, { value: '64', unit: 'tok' }]} provenance={{ from: [0], needs: [] }}>
          <p style={{ margin: 0 }}>The {fill.label} fill.</p>
        </Block>
      ))}
    </div>
  ),
  play: async ({ canvasElement }) => {
    const floors = [['.ex-block__flow', 4.5], ['.ex-stat', 4.5], ['.ex-stat__unit', 3], ['.ex-block__label', 3]] as const;
    await expect(floors.filter(([selector]) => canvasElement.querySelector(selector) === null).map(([selector]) => selector)).toEqual([]);
    const failing = floors.flatMap(([selector, floor]) =>
      [...canvasElement.querySelectorAll(selector)]
        .map((el) => ({ el, ratio: contrast(el) }))
        .filter(({ ratio }) => ratio < floor)
        .map(({ el, ratio }) => `${el.closest('[data-tone]')?.querySelector('.ex-block__label')?.textContent ?? '?'} ${selector} ${ratio.toFixed(2)} < ${floor}`),
    );
    await expect([...new Set(failing)]).toEqual([]);
  },
};

export const BlockFooterContrastLight: Story = { ...BlockFooterContrast, name: 'Block · footer contrast, bloom in daylight', globals: { theme: 'bloom', mode: 'light' } };
export const BlockFooterContrastPaper: Story = { ...BlockFooterContrast, name: 'Block · footer contrast, paper', globals: { theme: 'paper', mode: 'light' } };
export const BlockFooterContrastPaperDark: Story = { ...BlockFooterContrast, name: 'Block · footer contrast, paper in the dark', globals: { theme: 'paper', mode: 'dark' } };
export const BlockFooterContrastEmboss: Story = { ...BlockFooterContrast, name: 'Block · footer contrast, emboss', globals: { theme: 'emboss', mode: 'dark' } };
export const BlockFooterContrastEmbossLight: Story = { ...BlockFooterContrast, name: 'Block · footer contrast, emboss in daylight', globals: { theme: 'emboss', mode: 'light' } };

/**
 * The settings, behind a button: each pick redraws the root as it asks, a
 * trace's details show only while connectors are traces, and every pick is
 * remembered.
 */
export const SettingsPanel: Story = {
  name: 'Settings · the preferences',
  render: () => (
    <Preferred>
      <Settings />
    </Preferred>
  ),
  play: async ({ canvasElement }) => {
    try {
      const root = canvasElement.querySelector('.ex-settings')?.closest('.ex-root');
      const group = (label: string) => canvas(canvasElement).getByRole('radiogroup', { name: label });
      await userEvent.click(canvas(canvasElement).getByRole('button', { name: 'settings' }));
      await userEvent.click(canvas(group('theme')).getByRole('radio', { name: 'paper' }));
      await userEvent.click(canvas(group('mode')).getByRole('radio', { name: 'light' }));
      await expect([root?.getAttribute('data-theme'), root?.getAttribute('data-mode')]).toEqual(['paper', 'light']);
      await userEvent.click(canvas(group('motion')).getByRole('radio', { name: 'off' }));
      await expect(root?.getAttribute('data-motion')).toBe('still');
      await expect(canvas(canvasElement).queryByRole('radiogroup', { name: 'corners' })).not.toBeNull();
      await userEvent.click(canvas(group('connectors')).getByRole('radio', { name: 'sweep' }));
      await expect(canvas(canvasElement).queryByRole('radiogroup', { name: 'corners' })).toBeNull();
      await expect(JSON.parse(localStorage.getItem('exercise.prefs') ?? '{}')).toMatchObject({ theme: 'paper', mode: 'light', motion: 'off', connectors: 'sweep' });
    } finally {
      // Whatever happened, nothing is remembered for the stories after.
      localStorage.removeItem('exercise.prefs');
    }
    await userEvent.keyboard('{Escape}');
    await expect(canvas(canvasElement).queryByRole('group', { name: 'settings' })).toBeNull();
  },
};

// ---------------------------------------------------------------- Cables

/** The ways a cable can end, as token values a theme sets (tokens.css, `--cable-*`). */
const CABLE_OPTIONS = [
  { name: 'line', title: 'A · a hairline and an arrow, no glow', vars: { '--cable-width': '1px', '--cable-rest': '60%', '--cable-arrow': 'inline', '--cable-ports': 'none', '--cable-glow': '0px' } },
  { name: 'lane', title: 'B · a line and an arrow, in its lane’s colour', vars: { '--cable-width': '1.5px', '--cable-rest': '60%', '--cable-arrow': 'inline', '--cable-ports': 'none', '--cable-glow': '3px' } },
  { name: 'patch', title: 'C · a patch cable, jacked in at both ends', vars: { '--cable-width': '1.5px', '--cable-rest': '45%', '--cable-arrow': 'none', '--cable-ports': 'inline', '--cable-glow': '3px' } },
] as const;

function CableBench({ vars }: { readonly vars: Readonly<Record<string, string>> }) {
  const side = (lane: string, top: number, live: boolean, drop: number) => (
    <div style={{ position: 'absolute', left: 170, width: 190, top, ...laneStyle(lane) }}>
      <Cable reach={40} drop={drop} top={15 - drop} live={live} />
      <Block tone="lane" lane={lane} label={lane} thin live={live} stats={[{ value: live ? '4.1 s' : '2.12 s' }]} provenance={{ from: [0], needs: [] }} />
    </div>
  );
  return (
    <div style={{ position: 'relative', height: 190, ...vars }}>
      <div className="ex-block ex-block--assistant" style={{ position: 'absolute', left: 0, top: 0, width: 130, height: 56 }} />
      <div className="ex-block ex-block--user" style={{ position: 'absolute', left: 0, top: 72, width: 130, height: 56 }} />
      {side('extraction', 0, false, 0)}
      {side('interview', 72, true, 0)}
      {side('ratify', 130, true, 58)}
    </div>
  );
}

/**
 * How a cable ends, three ways, each at rest (extraction), running straight
 * across (interview) and stacked below a busy slot (ratify): the running
 * ones carry travelling light. `bloom` draws C, `paper` and `emboss` A.
 */
export const CableOptions: Story = {
  name: 'Cable · three ways to end',
  render: () => (
    <div style={{ display: 'grid', gridTemplateColumns: 'repeat(3, 380px)', gap: '2rem' }}>
      {CABLE_OPTIONS.map((o) => (
        <div key={o.name} data-option={o.name}>
          <p style={{ margin: '0 0 1rem', color: 'var(--ink-muted)' }}>{o.title}</p>
          <CableBench vars={o.vars} />
        </div>
      ))}
    </div>
  ),
  play: async ({ canvasElement }) => {
    const shown = (option: string, selector: string) =>
      [...canvasElement.querySelectorAll(`[data-option='${option}'] ${selector}`)].some((el) => getComputedStyle(el).display !== 'none');
    await expect(shown('line', '.ex-cable__arrow')).toBe(true);
    await expect(shown('line', '.ex-cable__port')).toBe(false);
    await expect(shown('patch', '.ex-cable__port')).toBe(true);
    await expect(shown('patch', '.ex-cable__arrow')).toBe(false);
    // Light travels only down a cable whose side call is running.
    const moving = (el: Element) => getComputedStyle(el).display !== 'none' && el.getAnimations().length > 0;
    const pulses = [...canvasElement.querySelectorAll('.ex-cable')].map((c) => [c.hasAttribute('data-live'), moving(c.querySelector('.ex-cable__pulse') as Element)]);
    await expect(pulses.every(([live, travels]) => live === travels)).toBe(true);
    await expect(pulses.filter(([live]) => live)).toHaveLength(6);
  },
};

/**
 * A cable says which lane it runs to by its colour, at rest as well as lit:
 * any two lanes' cables at rest are visibly apart, in every theme and mode
 * (OKLab distance; 0.02 is about the least a person can see, and this asks
 * for four times that -- the closest pair is diet asking and deciding,
 * violet and magenta).
 */
export const CableLanesApart: Story = {
  name: 'Cable · lanes tell apart at rest, every look',
  render: () => (
    <div style={{ display: 'flex', gap: '2rem' }}>
      {['interview', 'extraction', 'ratify'].map((lane) => (
        <div key={lane} data-lane={lane} style={{ position: 'relative', width: 120, height: 40, ...laneStyle(lane) }}>
          <div style={{ position: 'absolute', left: 60, top: 0 }}>
            <Cable reach={60} drop={20} top={10} live={false} />
          </div>
        </div>
      ))}
    </div>
  ),
  play: async ({ canvasElement }) => {
    const root = canvasElement.querySelector('.ex-root') as HTMLElement;
    const cable = (lane: string) => canvasElement.querySelector(`[data-lane="${lane}"] .ex-cable`) as Element;
    // A cable fades between colours; measure where it lands, not where it is fading from.
    for (const c of canvasElement.querySelectorAll<SVGElement>('.ex-cable')) c.style.transition = 'none';
    const close: string[] = [];
    for (const theme of ['bloom', 'paper', 'emboss'])
      for (const mode of ['dark', 'light']) {
        root.setAttribute('data-theme', theme);
        root.setAttribute('data-mode', mode);
        for (const [a, b] of [['interview', 'extraction'], ['interview', 'ratify'], ['extraction', 'ratify']] as const) {
          const d = apart(cable(a), cable(b));
          if (d < 0.08) close.push(`${theme} ${mode}: ${a}/${b} ${d.toFixed(3)}`);
        }
      }
    await expect(close).toEqual([]);
  },
};

// ---------------------------------------------------------------- Messages

export const SystemPriming: Story = {
  name: 'Message · system, the phase’s priming',
  render: () => <SystemMessage node={sessionAt(MOMENTS.opened).eras[0]!.system} />,
  play: async ({ canvasElement }) => {
    const prose = () => canvasElement.querySelector('.ex-prose')?.textContent ?? '';
    await expect(prose()).toMatch(/^You are a coding agent working in \/work\/tally/);
    // Its first lines, then the rest on request.
    const more = canvasElement.querySelector('.ex-more') as HTMLElement;
    await expect(more.getAttribute('aria-expanded')).toBe('false');
    const shown = prose().length;
    await userEvent.click(more);
    await expect(prose().length).toBeGreaterThan(shown);
  },
};

export const SystemRender: Story = {
  name: 'Message · system, working memory rendered',
  render: () => <SystemMessage node={sessionAt(MOMENTS.refilled).eras[1]!.system} />,
  play: async ({ canvas }) => {
    await expect(canvas.getByText(/render v1/)).toBeInTheDocument();
  },
};

export const UserCold: Story = {
  name: 'Message · user, the first ask (a cold prefix)',
  render: () => <UserMessage node={trunkNodeAt(MOMENTS.firstSettled, 'ask/1', 'user')} />,
  play: async ({ canvasElement }) => {
    // Cold: every token it put in front of the model was new, none warm in the slot.
    const read = canvasElement.querySelector('[title^="new tokens this ask put in front of the model"]');
    await expect(read?.textContent).toBe(`+${tokens(1236)} tok`);
    await expect(read?.getAttribute('title')).toContain(`; ${tokens(0)} before it were warm`);
  },
};

export const UserAfterRefill: Story = {
  name: 'Message · user, after the refill (12 new, 1.5k warm)',
  render: () => <UserMessage node={trunkNodeAt(MOMENTS.done, 'ask/3', 'user')} />,
  play: async ({ canvasElement }) => {
    // What the ask put in front of the model: new tokens, in its header; the warm part says why so few.
    // A line after the chip, as the assistant's reading is: not a chip of its own.
    await expect(canvasElement.querySelector('.ex-block__head .ex-stat')).toBeNull();
    const line = canvasElement.querySelector('.ex-block__head > .ex-block__label + .ex-block__flow') as HTMLElement;
    await expect(line.textContent).toBe('+12 tok');
    await expect((line.querySelector('[title]') as HTMLElement).title).toMatch(/1\.5k before it were warm/);
  },
};

/** Before the server has said how far it has read: one line, the cursor where the first token will land. */
export const AssistantPrefill: Story = {
  name: 'Message · assistant, in prefill',
  render: () => {
    // No progress frame yet: the first arrives a quarter-second in.
    const unread = variantAt({ beat: 2, t: 5_000 }, (e) => (e['kind'] === 'progress' ? [] : e));
    const node = unread.eras.flatMap((era) => era.nodes).find((n) => n.id === unread.idOf('q/3') && n.kind === 'assistant');
    if (node?.kind !== 'assistant') throw new Error('no assistant q/3 in prefill');
    return <AssistantMessage node={node} />;
  },
  play: async ({ canvasElement }) => {
    // One line, the answer's first: the cursor where its first token will land.
    const waiting = canvasElement.querySelector('.ex-waiting') as HTMLElement;
    await expect(waiting.querySelectorAll('.ex-caret')).toHaveLength(1);
    const line = parseFloat(getComputedStyle(waiting).lineHeight);
    await expect(waiting.getBoundingClientRect().height).toBeLessThanOrEqual(line + 1);
    // The header says it is reading, with nothing known yet: light sweeps the top edge, and follows the corners.
    await expect(canvasElement.querySelector('.ex-block__head .ex-block__flow')?.textContent).toMatch(/^reading · \d/);
    const block = canvasElement.querySelector('.ex-block--live') as HTMLElement;
    const edge = block.querySelector('.ex-block__edge[data-unknown]') as HTMLElement;
    await expect(getComputedStyle(edge).borderRadius).toBe(getComputedStyle(block).borderRadius);
    await expect(edge.getBoundingClientRect().height).toBeCloseTo(block.getBoundingClientRect().height, 0);
    // Nothing is written yet: the bottom edge rests, and there is no footer.
    await expect(getComputedStyle(block, '::after').display).toBe('none');
    await expect(block.querySelector('.ex-block__foot')).toBeNull();
  },
};

/** The server limits how fast it is asked: the request says when its retry goes out, and no more once it has (#555). */
export const AssistantHeldBack: Story = {
  name: 'Message · assistant, held back by a rate limit',
  render: () => {
    const unread = variantAt({ beat: 2, t: 5_000 }, (e) => (e['kind'] === 'progress' ? [] : e));
    const node = unread.eras.flatMap((era) => era.nodes).find((n) => n.id === unread.idOf('q/3') && n.kind === 'assistant');
    if (node?.kind !== 'assistant') throw new Error('no assistant q/3 in prefill');
    const until = node.startedAt + 8_000;
    return (
      <>
        {[until - 7_400, until].map((now) => (
          <ClockContext.Provider key={now} value={now}>
            <AssistantMessage node={{ ...node, heldBack: { status: 429, until, attempt: 2 } }} />
          </ClockContext.Provider>
        ))}
      </>
    );
  },
  play: async ({ canvasElement }) => {
    const [waits, sent] = canvasElement.querySelectorAll('.ex-block');
    await expect(waits?.querySelector('.ex-heldback')?.textContent).toBe('The model server limits how fast it is asked (HTTP 429). Retry 2 goes out in 8 s.');
    await expect(sent?.querySelector('.ex-heldback')).toBeNull();
  },
};

/**
 * A 16k-token prompt, half read: the header says how many of how many new,
 * over how much warm, how fast and how long is left, and the top edge fills
 * with the new part -- only the new part, so a long session's warm prefix
 * never dominates it, and a cache miss is a long fill.
 */
export const AssistantPrefillMetered: Story = {
  name: 'Message · assistant, prefill metered',
  render: () => <AssistantMessage node={trunkNodeAt({ beat: 2, t: 10_000 }, 'q/3', 'assistant')} />,
  play: async ({ canvasElement }) => {
    // New tokens read of those to read, for how long so far, and the rate those two make.
    const line = canvasElement.querySelector('.ex-block__head .ex-block__flow')?.textContent ?? '';
    await expect(line).toMatch(/^\+\d+(\.\d)?k of 16\.4k tok in \d+\.\d s \([\d,]+ t\/s pp\)$/);
    const edge = canvasElement.querySelector('.ex-block__edge[data-reading]') as HTMLElement;
    // The edge is the new part alone: nothing of the warm part is drawn.
    await expect(edge.style.getPropertyValue('--warm')).toBe('');
    // As far through the new part as the server has read it -- not through the whole prompt.
    const m = trunkNodeAt({ beat: 2, t: 10_000 }, 'q/3', 'assistant').meter;
    await expect(m).toBeDefined();
    // `processed` counts the warm part in (#288): the new part read is what is past it.
    await expect(Number(edge.style.getPropertyValue('--read'))).toBeCloseTo(((m?.processed ?? 0) - (m?.cache ?? 0)) / ((m?.total ?? 0) - (m?.cache ?? 0)), 2);
    // The role's chip leads the header, before what it reads.
    await expect(canvasElement.querySelector('.ex-block__head > .ex-block__label')?.textContent).toBe('assistant');
  },
};

export const AssistantStreaming: Story = {
  name: 'Message · assistant, streaming',
  render: () => <AssistantMessage node={trunkNodeAt(MOMENTS.streaming, 'q/3', 'assistant')} />,
  // At this moment the answer ends in a list item with nothing in it yet: the caret still has to show.
  play: async ({ canvasElement }) => {
    await expect(canvasElement.querySelectorAll('.ex-caret')).toHaveLength(1);
    // Writing, the footer times it from the first token; nothing in the log counts what is generated until the
    // response's timings do (#288), so it says how long and not how much.
    const foot = canvasElement.querySelector('.ex-block__foot')?.textContent ?? '';
    await expect(foot).toMatch(/^writing · \d+\.\d s$/);
  },
};

/**
 * What a generation read, apart from what it wrote: the reading is a header
 * along the block's top edge -- right under the ask or tool output it mostly
 * is -- and the writing is the body, from line 1, and the footer. A side
 * call's bar reads along its top edge, and its opened exchange starts with
 * what it read.
 */
export const ReadApartFromWritten: Story = {
  name: 'Message · what it read, apart from what it wrote',
  render: () => {
    const moments = [
      ['reading', trunkNodeAt({ beat: 2, t: 10_000 }, 'q/3', 'assistant')],
      ['writing', trunkNodeAt(MOMENTS.streaming, 'q/3', 'assistant')],
      ['written', trunkNodeAt({ beat: 2 }, 'q/2', 'assistant')],
    ] as const;
    const side = (t: number | undefined, open: boolean) => (
      <div style={laneStyle('interview')}>
        <Branch node={branchAt(t === undefined ? MOMENTS.firstSettled : { beat: 2, t }, 'i/1')} open={open} />
      </div>
    );
    return (
      <div style={{ display: 'grid', gridTemplateColumns: '7rem minmax(0, 1fr)', gap: '1.25rem 2rem', alignItems: 'start' }}>
        {moments.map(([name, node]) => (
          <Row key={name} name={name}>
            <div data-moment={name}>
              <AssistantMessage node={node} />
            </div>
          </Row>
        ))}
        <Row name="side call, reading">
          <div data-moment="side">{side(27_800, false)}</div>
        </Row>
        <Row name="side call, opened">
          <div data-moment="side-open">{side(undefined, true)}</div>
        </Row>
      </div>
    );
  },
  play: async ({ canvasElement }) => {
    const at = (name: string) => canvasElement.querySelector(`[data-moment="${name}"]`) as HTMLElement;
    const text = (name: string, sel: string) => at(name).querySelector(sel)?.textContent ?? '';
    // Reading: the header says how far; the body is one line with the cursor; nothing is written, so no footer.
    await expect(text('reading', '.ex-block__flow')).toMatch(/^\+.+ of 16\.4k tok in .+ pp\)$/);
    await expect(at('reading').querySelectorAll('.ex-block__body .ex-caret')).toHaveLength(1);
    await expect(at('reading').querySelector('.ex-block__foot')).toBeNull();
    // Writing and written: what was read stays at the top; the footer is only what was written -- how long while
    // writing (nothing counts it before the timings, #288), and how much once written.
    for (const name of ['writing', 'written']) {
      await expect(text(name, '.ex-block__head .ex-block__flow')).toMatch(/^\+.+ tok in .+ t\/s pp\)$/);
    }
    await expect(text('writing', '.ex-block__foot')).toMatch(/^writing · /);
    await expect(text('written', '.ex-block__foot')).toMatch(/^\+.+ tok in .+ t\/s tg\)/);
    // A side call reads its edge too, and says what it read when opened: a warm fork, a few new tokens.
    await expect(at('side').querySelector('.ex-block__edge')).not.toBeNull();
    // Opened, it is a block as the trunk's: what it read heads it -- new tokens, the warm part on hover -- and what it wrote closes it.
    const head = at('side-open').querySelector('.ex-block__head .ex-block__flow') as HTMLElement;
    await expect(head.textContent).toMatch(/^\+38 tok in .+ pp\)$/);
    await expect((head.querySelector('[title]') as HTMLElement).title).toMatch(/17\.8k more were warm/);
    await expect(text('side-open', '.ex-block__foot .ex-block__flow')).toMatch(/^\+71 tok in .+ tg\)$/);
  },
};

function Row({ name, children }: { readonly name: string; readonly children: ReactNode }) {
  return (
    <>
      <span style={{ color: 'var(--ink-faint)', paddingTop: '0.5rem' }}>{name}</span>
      {children}
    </>
  );
}

export const AssistantDone: Story = {
  name: 'Message · assistant, done, long reasoning clipped',
  render: () => <AssistantMessage node={trunkNodeAt(MOMENTS.firstSettled, 'q/3', 'assistant')} />,
  play: async ({ canvas }) => {
    await expect(canvas.getByText('all reasoning')).toBeInTheDocument();
  },
};

export const AssistantWithCode: Story = {
  name: 'Message · assistant, with a code block',
  render: () => <AssistantMessage node={trunkNodeAt(MOMENTS.done, 'q/8', 'assistant')} />,
  play: async ({ canvasElement }) => {
    const code = canvasElement.querySelector('.ex-prose .ex-prose__code');
    await expect(code).not.toBeNull();
    await expect(code?.textContent?.trim().length).toBeGreaterThan(0);
  },
};

// ---------------------------------------------------------------- Prose

/** Every construct a model's answer uses, and the ones the renderer refuses: no markup, no script links, no images fetched. */
export const ProseWhatModelsWrite: Story = {
  name: 'Prose · what models write',
  render: () => <Prose text={WHAT_MODELS_WRITE} kind="answer" />,
  play: async ({ canvas, canvasElement }) => {
    await expect(canvas.getByRole('heading', { name: 'What I found' })).toBeVisible();
    const table = canvas.getByRole('table');
    await expect(table.querySelectorAll('tbody tr')).toHaveLength(2);
    await expect([...table.querySelectorAll('th')].map((th) => th.getAttribute('data-align'))).toEqual(['left', 'center', 'right']);
    // A bolded URL stays bold, and the link stops at the URL (GFM's trailing-punctuation rule).
    const url = canvas.getByRole('link', { name: 'http://localhost:5173/?speed=4' });
    await expect(url.getAttribute('href')).toBe('http://localhost:5173/?speed=4');
    await expect(url.closest('strong')).not.toBeNull();
    const boxes = canvas.getAllByRole('checkbox');
    await expect(boxes.map((b) => [(b as HTMLInputElement).checked, (b as HTMLInputElement).disabled])).toEqual([[true, true], [false, true]]);
    await expect(canvasElement.querySelector('li ul li')?.textContent).toBe('one object per file');
    await expect(canvasElement.querySelector('ol')?.children).toHaveLength(2);
    await expect(canvasElement.querySelector('blockquote del')?.textContent).toBe('a new data model');
    const text = canvasElement.textContent ?? '';
    await expect(text).toContain('the harness & its canned transport © 2026');
    await expect(text).toContain('none of this costs $5 or $10');
    await expect(canvasElement.querySelector('code')?.textContent).toBe('Report::print');
    await expect(text).toContain('<b>raw html</b>');
    await expect(canvasElement.querySelector('b')).toBeNull();
    await expect([...canvasElement.querySelectorAll('a')].some((a) => a.getAttribute('href')?.startsWith('javascript'))).toBe(false);
    await expect(text).toContain('a script');
    await expect(canvasElement.querySelector('img')).toBeNull();
    await expect(canvas.getByRole('link', { name: /diagram/ }).getAttribute('href')).toBe('https://example.com/d.png');
    await expect(canvasElement.querySelector('pre')?.textContent).toContain('let args = Args::parse();');
  },
};

/**
 * An answer cut off just after a bullet's marker -- a failed or cancelled
 * reply -- ends on no empty bullet. While it streams, the caret still waits
 * in that bullet, where the next word will land.
 */
export const ProseCutAtABullet: Story = {
  name: 'Prose · cut off at a bullet',
  render: () => (
    <div style={{ display: 'grid', gap: '1rem' }}>
      <div data-case="finished">
        <Prose text={'Next:\n\n- read the config\n- '} kind="answer" />
      </div>
      <div data-case="streaming">
        <Prose text={'Next:\n\n- read the config\n- '} kind="answer" caret />
      </div>
    </div>
  ),
  play: async ({ canvasElement }) => {
    const items = (c: string) => canvasElement.querySelectorAll(`[data-case="${c}"] li`);
    await expect(items('finished')).toHaveLength(1);
    await expect(items('streaming')).toHaveLength(2);
    await expect(items('streaming')[1]?.querySelector('.ex-caret')).not.toBeNull();
  },
};

export const ProseUnclosedFence: Story = {
  name: 'Prose · cut off inside a code block',
  render: () => <Prose text={UNCLOSED_FENCE} kind="answer" caret />,
  play: async ({ canvasElement }) => {
    await expect(canvasElement.querySelector('pre')?.textContent).toContain('cargo test --workspace');
    await expect(canvasElement.querySelector('pre .ex-caret')).not.toBeNull();
  },
};

/** Driven by the play function: the streamed text so far, and how many blocks rendered for it. */
let stream: ((length: number) => void) | undefined;
let renders = 0;
const countRender = () => {
  renders += 1;
};
const STREAMED = Array.from({ length: 6 }, () => WHAT_MODELS_WRITE).join('\n');

function Streaming() {
  const [length, setLength] = useState(0);
  useEffect(() => {
    stream = setLength;
    return () => {
      stream = undefined;
    };
  }, []);
  return <Prose text={STREAMED.slice(0, length)} kind="answer" caret />;
}

/**
 * Streaming costs the growing block, not the answer: finished blocks keep
 * their identity and are never rendered again. Every update renders the last
 * block (and, as a block closes, the one before it) -- one or two, however
 * long the answer is.
 */
export const ProseStreaming: Story = {
  name: 'Prose · streaming renders only the growing block',
  render: () => (
    <ProseProbe.Provider value={countRender}>
      <Streaming />
    </ProseProbe.Provider>
  ),
  play: async ({ canvasElement }) => {
    await expect(stream).toBeDefined();
    const perStep: number[] = [];
    for (let length = 12; length <= STREAMED.length; length += 12) {
      renders = 0;
      flushSync(() => stream?.(length));
      perStep.push(renders);
    }
    await expect(perStep.length).toBeGreaterThan(200);
    await expect(perStep.filter((n) => n < 1 || n > 2)).toEqual([]);
    await expect(canvasElement.querySelectorAll('table')).toHaveLength(6);
  },
};

// ---------------------------------------------------------------- Tool calls

/** A read outside the worktree, its path long (the T1 smoke run's): the whole command shows, wrapped, never clipped. */
const LONG_READ = `cat ${'/a-long-reference-checkout'.repeat(6)}/examples/minecraft/main.js`;
export const ToolLongCommand: Story = {
  name: 'Tool · a long command wraps, so its path is read whole',
  render: () => {
    const node = trunkNodeAt(MOMENTS.testsRunning, 't/5', 'tool');
    return (
      <div style={{ width: 420 }}>
        <ToolBlock node={{ ...node, args: { command: LONG_READ }, arguments: JSON.stringify({ command: LONG_READ }) }} />
      </div>
    );
  },
  play: async ({ canvasElement }) => {
    const call = canvasElement.querySelector('.ex-tool__call') as HTMLElement;
    await expect(call.textContent).toContain('main.js');
    await expect(call.scrollWidth).toBeLessThanOrEqual(call.clientWidth);
  },
};

export const ToolRunning: Story = {
  name: 'Tool · running',
  render: () => <ToolBlock node={trunkNodeAt(MOMENTS.testsRunning, 't/5', 'tool')} />,
  play: async ({ canvasElement }) => {
    const block = canvasElement.querySelector('.ex-block--tool') as HTMLElement;
    await expect(block.classList.contains('ex-block--live')).toBe(true);
    await expect(block.querySelector('.ex-block__foot')?.textContent).toMatch(/^running · /);
    await expect(block.querySelector('.ex-tool__output')).toBeNull();
  },
};

export const ToolKeptInPart: Story = {
  name: 'Tool · it printed more than is kept, and one was stopped for it',
  render: () => (
    <>
      {muchPrinted()
        .session()
        .eras[0]!.nodes.flatMap((node) => (node.kind === 'tool' ? [<ToolBlock key={node.id} node={node} />] : []))}
    </>
  ),
  play: async ({ canvasElement }) => {
    await expect(canvasElement.querySelector('.ex-pruned')?.textContent).toBe('it printed 3.1 GB · the file holds the beginning of that, 256.0 MB');
    await expect(canvasElement.querySelector('.ex-background')?.textContent).toBe('background bg_0123abcd · cancelled · stopped, since it had printed more than 1 GB');
  },
};

/**
 * A message, and the call it ended in: one block, set as a message is --
 * its header what went in, what writing the call took; its body like a
 * REPL, the command and what it printed, their first lines until opened;
 * its footer what came out, the tool's stats (lines and bytes and how long,
 * its exit), not tokens. The drive here did not say where the call began:
 * what was written is known only as a whole, so the message has no footer
 * and the call's header carries the whole, marked as both.
 */
export const ToolWrittenAsOne: Story = {
  name: 'Tool · a message and its call -- written as one',
  render: () => <Pair at={MOMENTS.firstSettled} message="q/2" tool="t/2" />,
  play: async ({ canvasElement }) => {
    const [message, call] = [...canvasElement.querySelectorAll('.ex-block')] as HTMLElement[];
    await expect(message?.querySelector('.ex-block__foot')).toBeNull();
    await expect(call?.querySelector('.ex-block__head .ex-block__label')?.textContent).toBe('bash');
    await expect(call?.querySelector('.ex-block__head .ex-block__flow')?.textContent).toMatch(/^\+41 tok in 1\.1 s \(35\.\d t\/s tg\) · message and call$/);
    await expect(call?.querySelector('.ex-block__body > .ex-tool__call')?.textContent).toBe('$ cat src/report.rs');
    // What came out is the tool's: lines and bytes and how long, its exit; no tokens.
    const foot = call?.querySelector('.ex-block__foot')?.textContent ?? '';
    await expect(foot).toMatch(/^1,860 lines · .+ in \d+ ms/);
    await expect(foot).toMatch(/exit 0/);
    await expect(foot).not.toMatch(/tok/);
    const output = () => call?.querySelector('.ex-block__body > .ex-tool__call + .ex-tool__output')?.textContent?.split('\n');
    await expect(output()).toHaveLength(3);
    // What it holds back is said under what it shows, not in the header.
    await expect(call?.querySelector('.ex-block__head [aria-expanded]')).toBeNull();
    const more = call?.querySelector('.ex-block__body > .ex-tool__output + .ex-more') as HTMLElement;
    await expect(more.textContent).toBe('1,857 more lines');
    await userEvent.click(more);
    await expect(output()).toHaveLength(1860);
    await expect(more.textContent).toBe('less');
  },
};

/** The same, where the drive said where the call began (`calls_from`): the message counts its text, the call itself. */
export const ToolWrittenApart: Story = {
  name: 'Tool · a message and its call -- written apart',
  render: () => <Pair at={MOMENTS.firstSettled} message="q/2" tool="t/2" callsFrom={{ predicted_n: 14, predicted_ms: 400 }} />,
  play: async ({ canvasElement }) => {
    const [message, call] = [...canvasElement.querySelectorAll('.ex-block')] as HTMLElement[];
    await expect(message?.querySelector('.ex-block__foot')?.textContent).toBe('+14 tok in 400 ms (35.0 t/s tg)');
    await expect(call?.querySelector('.ex-block__head .ex-block__flow')?.textContent).toBe('+27 tok in 750 ms (36.0 t/s tg)');
    // The corner has no backing of its own to clip: shown, the header's line fades out under it, as wide as it is.
    const corner = call?.querySelector('.ex-block__head > .ex-block__corner') as HTMLElement;
    await expect([getComputedStyle(corner).backgroundColor, getComputedStyle(corner).backgroundImage]).toEqual(['rgba(0, 0, 0, 0)', 'none']);
    // Shown by focus as by hover (a synthetic hover does not set :hover).
    (corner.querySelector('button') as HTMLElement).focus();
    const head = call?.querySelector('.ex-block__head') as HTMLElement;
    await waitFor(async () => expect(head.style.getPropertyValue('--corner-w')).toBe(`${Math.ceil(corner.getBoundingClientRect().width)}px`));
    await expect(getComputedStyle(head.querySelector('.ex-block__flow') as HTMLElement).maskImage).toMatch(/^linear-gradient/);
    await expect(Math.round(head.getBoundingClientRect().right - corner.getBoundingClientRect().right)).toBe(Math.round(parseFloat(getComputedStyle(head).paddingRight)));
    // Every header is set alike: its band meets the block's top and sides, a tool's as a message's.
    for (const block of canvasElement.querySelectorAll('.ex-block')) {
      const outer = block.getBoundingClientRect();
      const head = block.querySelector(':scope > .ex-block__head')?.getBoundingClientRect();
      await expect([head?.top, head?.left, head?.right].map((v, i) => Math.round((v ?? NaN) - [outer.top, outer.left, outer.right][i]!))).toEqual([0, 0, 0]);
    }
  },
};

/** A call whose script runs to 27 lines, and printed nothing: its first lines, cut, and what opening shows. */
export const ToolScriptNoOutput: Story = {
  name: 'Tool · a multi-line call that printed nothing',
  render: () => <Pair at={MOMENTS.done} message="q/6" tool="t/4" />,
  play: async ({ canvasElement }) => {
    const call = canvasElement.querySelector('.ex-block--tool') as HTMLElement;
    await expect(call.querySelector('.ex-block__foot')?.textContent).toMatch(/^no output in \d+ ms/);
    await expect(call.querySelector('.ex-tool__output')).toBeNull();
    const script = () => call.querySelector('.ex-tool__call')?.textContent ?? '';
    await expect(script().split('\n')).toHaveLength(4);
    await expect(script()).toMatch(/^\$ cat > \/tmp\/json\.diff <<'EOF'\n[^]*\n…$/);
    await userEvent.click(call.querySelector('.ex-more') as HTMLElement);
    await expect(script().split('\n')).toHaveLength(27);
  },
};

/** The turn was stopped in the first of these calls, and the last one's session ended over it. Only what had begun was cut off. */
export const ToolStopped: Story = {
  name: 'Tool · stopped as it ran, before it began, and where the log does not say which',
  render: () => {
    const cancelled = { outcome: 'cancelled' };
    const stopped = new Day().asks('Clean up, and build it again.').step({
      calls: [
        { name: 'bash', args: { command: 'npm run build' }, gave: { ...cancelled, confined: ['bash', '-c', 'npm run build'] } },
        { name: 'bash', args: { command: 'rm -rf build' }, gave: cancelled },
        { name: 'edit', args: { file_path: 'src/cli.rs', old_string: 'x', new_string: 'y' }, gave: cancelled },
        { name: 'web_search', args: { query: 'jq' }, gave: cancelled },
      ],
    });
    const cut = new Day().asks('Build it.').step({ calls: [{ name: 'bash', args: { command: 'npm run build' } }] });
    const calls = [stopped.ends('cancelled').session(), fold(cut.log, { over: true })].flatMap((session) => session.eras.flatMap((era) => era.nodes)).filter((node) => node.kind === 'tool');
    return (
      <div style={{ display: 'grid', gap: '0.5rem' }}>
        {calls.map((node, i) => (
          <ToolBlock key={i} node={node} />
        ))}
      </div>
    );
  },
  play: async ({ canvasElement }) => {
    const feet = [...canvasElement.querySelectorAll('.ex-block__foot')].map((foot) => [foot.querySelector('.ex-block__flow')?.textContent, foot.querySelector('.ex-call-outcome')?.textContent]);
    await expect(feet).toEqual([
      ['cut off before it finished', 'cancelled'],
      ['did not run', 'cancelled'],
      ['did not run', 'cancelled'],
      ['did not finish', 'cancelled'],
      ['did not finish', 'the session stopped'],
    ]);
  },
};

/** A message and the call after it, as the trunk draws them; `callsFrom` says where the call began, as a drive may. */
function Pair({ at, message, tool, callsFrom }: { readonly at: Cursor; readonly message: string; readonly tool: string; readonly callsFrom?: { readonly predicted_n: number; readonly predicted_ms: number } }) {
  const session = callsFrom ? variantAt(at, (e) => (e['kind'] === 'response' && e['to_request'] === message ? { ...e, calls_from: callsFrom } : e)) : sessionAt(at);
  const nodes = session.eras.flatMap((era) => era.nodes);
  const caller = nodes.find((n) => n.id === session.idOf(message));
  const call = nodes.find((n) => n.id === session.idOf(tool));
  if (caller?.kind !== 'assistant' || call?.kind !== 'tool') throw new Error(`no ${message} and ${tool}`);
  return (
    <div style={{ display: 'grid', gap: '0.5rem' }}>
      <AssistantMessage node={caller} calls={[call]} />
      <ToolBlock node={call} caller={caller} first />
    </div>
  );
}

// ---------------------------------------------------------------- Branches

const lane = (children: ReactNode) => <div style={{ maxWidth: 'var(--lane-width)' }}>{children}</div>;

/** A side call opened, and what it landed: each patch's op and entry, in order. */
async function landed(root: HTMLElement) {
  await userEvent.click(root.querySelector('.ex-branch__why') as HTMLElement);
  return [...root.querySelectorAll('.ex-patch')].map((p) => `${p.getAttribute('data-op') ?? ''} ${p.querySelector('.ex-patch__id')?.textContent ?? ''}`);
}

export const BranchRunning: Story = {
  name: 'Branch · interview, running',
  render: () => lane(<Branch node={branchAt(MOMENTS.idleGapInterview, 'i/1')} />),
  play: async ({ canvasElement }) => {
    await expect(canvasElement.querySelector('.ex-branch')?.getAttribute('data-outcome')).toBe('running');
    await expect(canvasElement.querySelector('.ex-patchsum')).toBeNull();
  },
};

export const BranchLanded: Story = {
  name: 'Branch · interview, three facts landed',
  render: () => lane(<Branch node={branchAt(MOMENTS.firstSettled, 'i/1')} />),
  play: async ({ canvasElement }) => {
    await expect(canvasElement.querySelector('.ex-branch')?.getAttribute('data-outcome')).toBe('value');
    await expect(await landed(canvasElement)).toEqual(['add #f1', 'add #f2', 'add #f3']);
  },
};

export const BranchOpened: Story = {
  name: 'Branch · interview, question and answer opened',
  render: () => lane(<Branch node={branchAt(MOMENTS.firstSettled, 'i/1')} open />),
  play: async ({ canvasElement }) => {
    const block = canvasElement.querySelector('.ex-block--lane') as HTMLElement;
    await expect(block.classList.contains('ex-block--thin')).toBe(false);
    // The body is the exchange, in order: the question, the answer, what landed.
    const body = [...(block.querySelector('.ex-block__body > .ex-branch__exchange')?.children ?? [])].map((c) => c.className);
    await expect(body).toEqual(['ex-branch__question', 'ex-tagged', 'ex-branch__patches']);
    // The footer counts what landed, beside what it wrote; the why is under the block, and closes it.
    await expect(block.querySelector('.ex-block__foot .ex-patchsum')?.textContent).toBe('+3');
    const why = canvasElement.querySelector('.ex-block--lane + .ex-branch__why') as HTMLElement;
    await userEvent.click(why);
    await expect(block.classList.contains('ex-block--thin')).toBe(true);
    await expect(block.querySelector('.ex-branch__exchange')).toBeNull();
  },
};

export const BranchSupersede: Story = {
  name: 'Branch · interview, superseding an open question',
  render: () => lane(<Branch node={branchAt(MOMENTS.specSettled, 'i/3')} />),
  play: async ({ canvasElement }) => {
    await expect(await landed(canvasElement)).toEqual(['supersede #d3', 'add #c1']);
    // The entry it replaces is the open question.
    await expect(canvasElement.querySelector('.ex-patch[data-op="supersede"]')?.textContent).toContain('replaces #o1');
  },
};

export const BranchRatify: Story = {
  name: 'Branch · ratify, retiring and adding',
  render: () => lane(<Branch node={branchAt(MOMENTS.refilled, 'r/1')} />),
  play: async ({ canvasElement }) => {
    await expect(canvasElement.querySelector('.ex-branch')?.getAttribute('data-lane')).toBe('ratify');
    await expect(await landed(canvasElement)).toEqual(['retire #f3', 'add #n1']);
  },
};

// ---------------------------------------------------------------- Working memory

/** Working memory's entries as drawn: id and state, and whether it is new. */
const entriesOf = (root: HTMLElement) =>
  [...root.querySelectorAll('.ex-memory__entry')].map((e) => `${e.querySelector('.ex-memory__id')?.textContent ?? ''} ${e.getAttribute('data-state') ?? ''}${e.hasAttribute('data-fresh') ? ' new' : ''}`);

export const MemoryEmpty: Story = {
  name: 'Memory · empty',
  render: () => lane(<Memory entries={sessionAt(MOMENTS.opened).memory} />),
  play: async ({ canvasElement }) => {
    await expect(entriesOf(canvasElement)).toEqual([]);
    await expect(canvasElement.querySelector('.ex-memory__empty')?.textContent).toBe('The facts here stay with the model when its context is rebuilt.');
  },
};

export const MemoryFresh: Story = {
  name: 'Memory · six fresh entries',
  render: () => lane(<Memory entries={sessionAt(MOMENTS.firstSettled).memory} />),
  play: async ({ canvasElement }) => {
    await expect([...entriesOf(canvasElement)].sort()).toEqual(['#d1 live new', '#d2 live new', '#f1 live new', '#f2 live new', '#f3 live new', '#o1 live new']);
    await expect(canvasElement.querySelector('.ex-memory__fresh')?.textContent).toBe('+6 new');
  },
};

/** `diet`'s own entry ids, as a served interview writes them (`interview-t4-0`): longer than the surface's `d1`. */
export const MemoryDietIds: Story = {
  name: 'Memory · diet’s long entry ids keep clear of the text',
  render: () => lane(<Memory entries={sessionAt(MOMENTS.firstSettled).memory.map((e, i) => ({ ...e, id: `interview-t4-${i}` }))} />),
  play: async ({ canvasElement }) => {
    const entries = [...canvasElement.querySelectorAll('.ex-memory__entry')];
    await expect(entries.length).toBeGreaterThan(0);
    for (const entry of entries) {
      const id = entry.querySelector('.ex-memory__id') as HTMLElement;
      // The id's text fits its own box -- none of it spills into the entry's text beside it.
      await expect(id.scrollWidth).toBeLessThanOrEqual(id.clientWidth);
      await expect(id.getBoundingClientRect().right).toBeLessThanOrEqual((entry.querySelector('.ex-memory__text') as HTMLElement).getBoundingClientRect().left + 0.5);
    }
  },
};

export const MemoryAfterRefill: Story = {
  name: 'Memory · superseded and retired, kept visible',
  render: () => lane(<Memory entries={sessionAt(MOMENTS.refilled).memory} />),
  play: async ({ canvasElement }) => {
    const drawn = entriesOf(canvasElement).map((e) => e.replace(/ new$/, ''));
    // Kept, not dropped: the superseded question and the retired fact are still there, marked.
    await expect(drawn).toContain('#o1 superseded');
    await expect(drawn).toContain('#f3 retired');
    await expect(drawn).toHaveLength(9);
  },
};

// ---------------------------------------------------------------- Meditation

export const MeditationRefill: Story = {
  name: 'Meditation · the refill',
  render: () => <Meditation node={sessionAt(MOMENTS.refilled).eras[1]!.meditation!} />,
  play: async ({ canvasElement }) => {
    const label = canvasElement.querySelector('.ex-meditation__label')?.textContent ?? '';
    await expect(canvasElement.querySelector('.ex-meditation__kind')?.textContent).toBe('refill');
    for (const said of ['spec → build', `${tokens(18_009)} → ${tokens(1_512)} tok`, 'a41c09e2 → 7e02b5d1', `warm ${ms(1_050)}`]) await expect(label).toContain(said);
  },
};

/** The kitchen sink's every refill (the app audit's page walk, F13): a pre-warm whose timings carry no `prompt_ms` says no NaN. */
export const MeditationKitchenSinkRefills: Story = {
  name: 'Meditation · every kitchen-sink refill, timed or not',
  render: () => (
    <div>
      {fold(placed(AUTHORED['kitchen-sink']))
        .eras.flatMap((era) => (era.meditation ? [era.meditation] : []))
        .map((node) => (
          <Meditation key={node.id} node={node} />
        ))}
    </div>
  ),
  play: async ({ canvasElement }) => {
    await expect(canvasElement.querySelectorAll('.ex-meditation').length).toBeGreaterThan(1);
    await expect(canvasElement.textContent).not.toContain('NaN');
  },
};

// ---------------------------------------------------------------- What this surface does not know

/**
 * The open sets' fallbacks. Each story folds the specimen with one event
 * saying something this surface has no entry for; each thing is drawn
 * neutrally, under its own name, and nothing else changes.
 */
const unknownBranch = () => {
  const session = variantAt(MOMENTS.firstSettled, (e) => {
    if (e['kind'] === 'fork' && e['id'] === 'i/1') return { ...e, lane: 'tangent' };
    if (e['kind'] === 'fork.settled' && e['id'] === 'i/1') return { ...e, outcome: 'deferred' };
    if (e['kind'] === 'patch' && e['from'] === 'i/1') return { ...e, op: 'amend', authority: 'observed-momentum' };
    return e;
  });
  const branch = [...session.branches.values()].flat().find((b) => b.id === session.idOf('i/1'));
  if (!branch) throw new Error('no branch i/1');
  return branch;
};

export const UnknownLaneOutcomeOp: Story = {
  name: 'Unknown · a lane, an outcome and a patch op',
  render: () => <Branch node={unknownBranch()} open />,
  play: async ({ canvasElement }) => {
    // At rest the footer counts the op under its own name; opened, the patch is listed.
    const counted = canvasElement.querySelector('.ex-patchsum__op:not([data-known])');
    await expect(counted?.getAttribute('title')).toBe('amend');
    const bar = canvasElement.querySelector('[data-lane="tangent"]');
    await expect(bar?.textContent).toContain('tangent');
    const outcome = canvasElement.querySelector('.ex-branch__outcome');
    await expect(outcome?.textContent).toBe('deferred');
    await expect(outcome?.hasAttribute('data-known')).toBe(false);
    const patch = canvasElement.querySelector('.ex-patch');
    await expect(patch?.textContent).toContain('amend');
    await expect(patch?.hasAttribute('data-known')).toBe(false);
    await expect(patch?.getAttribute('title')).toContain('observed-momentum');
  },
};

export const UnknownTool: Story = {
  name: 'Unknown · a tool',
  render: () => {
    const session = variantAt(MOMENTS.firstSettled, (e) =>
      e['kind'] === 'tool.begin' && e['id'] === 't/1' ? { ...e, tool: 'fetch', args: { url: 'docs/report.md', lines: [40, 88] } } : e,
    );
    const node = session.eras[0]?.nodes.find((n) => n.id === session.idOf('t/1'));
    if (node?.kind !== 'tool') throw new Error('no tool t/1');
    return <ToolBlock node={node} first />;
  },
  play: async ({ canvasElement }) => {
    await expect(canvasElement.querySelector('.ex-block--tool .ex-block__label')?.textContent).toBe('fetch');
    await expect(canvasElement.textContent).toContain('fetch({"url":"docs/report.md","lines":[40,88]})');
    await expect(canvasElement.querySelector('.ex-tool__prompt')).toBeNull();
  },
};

export const UnknownMeditation: Story = {
  name: 'Unknown · a meditation reason, with no phase recorded',
  render: () => {
    const session = variantAt(MOMENTS.refilled, (e) => {
      if (e['kind'] !== 'meditation') return e;
      const rest: Record<string, unknown> = { ...e, reason: 'drift' };
      delete rest['phase'];
      return rest;
    });
    const meditation = session.eras[1]?.meditation;
    if (!meditation) throw new Error('no meditation');
    return <Meditation node={meditation} />;
  },
  play: async ({ canvasElement }) => {
    await expect(canvasElement.textContent).toContain('drift');
    await expect(canvasElement.textContent).toContain('phase not recorded');
  },
};

export const UnknownEvents: Story = {
  name: 'Unknown · event kinds, counted in the header',
  render: () => (
    <SessionHeader
      session={variantAt(MOMENTS.firstSettled, (e) => (e['kind'] === 'turn.settled' ? [e, { kind: 'gate.verdict', t: e['t'], verdict: 'pass' }] : e))}
      surface={{ curtain: true, gaps: false }}
    />
  ),
  play: async ({ canvasElement }) => {
    const chip = canvasElement.querySelector('.ex-header__unknown');
    await expect(chip?.textContent).toBe('1 unknown');
    await expect(chip?.getAttribute('title')).toContain('gate.verdict ×1');
  },
};

/**
 * The macOS shell's overlay title bar: the header is the window's drag region, inset past the traffic lights' edge the
 * shell measured, and its controls stay controls; in a browser it is neither.
 */
export const HeaderUnderTheOverlayTitleBar: Story = {
  name: 'Header · under the shell’s overlay title bar, a drag region clear of the traffic lights',
  render: () => (
    <>
      <div data-view="shell">
        <Titlebar.Provider value={78}>
          <SessionHeader session={sessionAt(MOMENTS.opened)} surface={{ curtain: true, gaps: false }} />
        </Titlebar.Provider>
      </div>
      <div data-view="browser">
        <SessionHeader session={sessionAt(MOMENTS.opened)} surface={{ curtain: true, gaps: false }} />
      </div>
    </>
  ),
  play: async ({ canvasElement }) => {
    const header = (view: string) => canvasElement.querySelector<HTMLElement>(`[data-view="${view}"] .ex-header`)!;
    const shell = header('shell');
    const browser = header('browser');
    await expect(shell.hasAttribute('data-tauri-drag-region')).toBe(true);
    await expect(browser.hasAttribute('data-tauri-drag-region')).toBe(false);
    // The logo, the header's first thing, starts past the traffic lights' edge; in a browser it does not move.
    const logoLeft = (h: HTMLElement) => h.querySelector('.ex-header__logo')!.getBoundingClientRect().left - h.getBoundingClientRect().left;
    await expect(logoLeft(shell)).toBeGreaterThanOrEqual(78);
    await expect(logoLeft(browser)).toBeLessThan(78);
    // Its controls are not drag regions themselves, so a press on one is a press, not a drag.
    const controls = [...shell.querySelectorAll('button, summary, select, a, input')];
    await expect(controls.length).toBeGreaterThan(0);
    await expect(controls.filter((c) => c.hasAttribute('data-tauri-drag-region'))).toEqual([]);
  },
};

/** The logo (#351): the file for the surface's own mode, in every look, and only that one -- loaded, not a broken image. */
export const HeaderLogo: Story = {
  name: 'Header · the logo, by the surface’s mode',
  render: () => <SessionHeader session={sessionAt(MOMENTS.opened)} surface={{ curtain: true, gaps: false }} />,
  play: async ({ canvasElement }) => {
    const root = canvasElement.querySelector('.ex-root') as HTMLElement;
    const logos = [...canvasElement.querySelectorAll<HTMLImageElement>('.ex-header__logo-img')];
    await waitFor(async () => expect(logos.every((img) => img.complete && img.naturalWidth > 0)).toBe(true));
    const shown: string[] = [];
    for (const theme of ['bloom', 'paper', 'emboss'])
      for (const mode of ['dark', 'light']) {
        root.setAttribute('data-theme', theme);
        root.setAttribute('data-mode', mode);
        const visible = logos.filter((img) => getComputedStyle(img).display !== 'none');
        // The file it loaded, not only its label: a swapped `src` shows the other mode's logo under the right label.
        shown.push(`${theme} ${mode}: ${visible.map((img) => `${/logo-(dark|light)/.exec(img.currentSrc)?.[1]} ${img.alt}`).join(', ')}`);
      }
    await expect(shown).toEqual(['bloom', 'paper', 'emboss'].flatMap((theme) => [`${theme} dark: dark Discipline`, `${theme} light: light Discipline`]));
  },
};

export const UnknownRefusal: Story = {
  name: 'Unknown · a refusal',
  render: () => <Composer state="awaiting" phase="spec" phases={PHASES} dispatch={async () => ({ ok: false, refused: 'quota' })} />,
  play: async ({ canvas, userEvent }) => {
    await userEvent.type(canvas.getByRole('textbox'), 'go{Enter}');
    await expect(await canvas.findByText('not taken: quota')).toBeVisible();
  },
};

// ---------------------------------------------------------------- Composer

const composer = (state: ComposerProps['state'], phase = 'spec') => (
  <Composer state={state} phase={phase} phases={PHASES} dispatch={async () => ({ ok: true })} />
);

/** What the composer says, and what it lets a person do: type, refill, cancel. */
const composerSays = (root: HTMLElement) => ({
  state: root.querySelector('.ex-composer__state')?.textContent,
  typing: !(root.querySelector('textarea') as HTMLTextAreaElement).disabled,
  refill: !(root.querySelector('.ex-composer__meditation button') as HTMLButtonElement).disabled,
  cancel: root.querySelector('.ex-composer__cancel:not([hidden])') !== null,
});

export const ComposerAwaiting: Story = {
  name: 'Composer · your turn',
  render: () => composer('awaiting'),
  play: async ({ canvasElement }) => {
    await expect(composerSays(canvasElement)).toEqual({ state: 'your turn', typing: true, refill: true, cancel: false });
  },
};
export const ComposerTurn: Story = {
  name: 'Composer · the trunk is working',
  render: () => composer('turn'),
  play: async ({ canvasElement }) => {
    await expect(composerSays(canvasElement)).toEqual({ state: 'working · esc cancels', typing: true, refill: false, cancel: true });
  },
};
export const ComposerCapture: Story = {
  name: 'Composer · an interview in the idle gap',
  render: () => composer('capture'),
  play: async ({ canvasElement }) => {
    await expect(composerSays(canvasElement)).toEqual({ state: 'interview running · send when it settles', typing: true, refill: false, cancel: true });
  },
};
export const ComposerRatify: Story = {
  name: 'Composer · ratifying',
  render: () => composer('ratify', 'spec'),
  play: async ({ canvasElement }) => {
    await expect(composerSays(canvasElement)).toEqual({ state: 'ratifying before the refill', typing: true, refill: false, cancel: true });
  },
};
export const ComposerEnded: Story = {
  name: 'Composer · ended',
  render: () => composer('ended', 'build'),
  play: async ({ canvasElement }) => {
    await expect(composerSays(canvasElement)).toEqual({ state: 'the session has ended', typing: false, refill: false, cancel: false });
  },
};

/**
 * The operator's scope mark (#453): pressed, the next ask goes as the scope
 * answer, `scoping: true`, and the mark clears once it is taken -- the ask
 * after it goes unmarked.
 */
export const ComposerScopeAnswer: Story = {
  name: 'Composer · the scope answer: marked on that ask only',
  render: () => {
    const sent: Command[] = [];
    return (
      <div data-sent="">
        <Composer
          state="awaiting"
          phase="spec"
          phases={PHASES}
          dispatch={async (command) => {
            sent.push(command);
            document.querySelector('[data-sent]')?.setAttribute('data-sent', JSON.stringify(sent));
            return { ok: true };
          }}
        />
      </div>
    );
  },
  play: async ({ canvasElement }) => {
    const sent = () => JSON.parse(canvasElement.querySelector('[data-sent]')?.getAttribute('data-sent') || '[]') as unknown[];
    const mark = canvasElement.querySelector('.ex-composer__scope') as HTMLButtonElement;
    const input = canvasElement.querySelector('textarea') as HTMLTextAreaElement;
    await expect(mark.getAttribute('aria-pressed')).toBe('false');
    await userEvent.click(mark);
    await expect(mark.getAttribute('aria-pressed')).toBe('true');
    await expect(canvasElement.querySelector('.ex-composer__send')?.textContent).toBe('send as scope answer');
    await userEvent.type(input, 'a web app with a login{Enter}');
    await waitFor(async () => expect(sent()).toEqual([{ kind: 'ask', text: 'a web app with a login', scoping: true }]));
    await waitFor(async () => expect(mark.getAttribute('aria-pressed')).toBe('false'));
    await userEvent.type(input, 'and a dark mode{Enter}');
    await waitFor(async () => expect(sent()).toEqual([{ kind: 'ask', text: 'a web app with a login', scoping: true }, { kind: 'ask', text: 'and a dark mode' }]));
  },
};

/**
 * Narrow -- the trunk's column beside lanes and memory -- the composer's bar
 * is two rows by design, not by wrapping: what the session is doing on the
 * first, the phase controls and the one action (send or cancel) on the second,
 * the action at its right end.
 */
export const ComposerNarrow: Story = {
  name: 'Composer · narrow: two rows by design',
  render: () => (
    <div style={{ width: 560 }}>
      <Composer state="capture" phase="not recorded" phases={PHASES} dispatch={async () => ({ ok: true })} hint="recorded: a first drive, across two refills" />
    </div>
  ),
  play: async ({ canvasElement }) => {
    const box = (sel: string) => (canvasElement.querySelector(sel) as HTMLElement).getBoundingClientRect();
    const state = box('.ex-composer__state');
    const meditation = box('.ex-composer__meditation');
    const action = box('.ex-composer__cancel');
    const bar = box('.ex-composer__bar');
    await expect(meditation.top).toBeGreaterThanOrEqual(state.bottom);
    await expect(Math.abs(action.top - meditation.top)).toBeLessThan(4);
    await expect(Math.abs(action.right - bar.right)).toBeLessThan(2);
    await expect(Math.abs(box('.ex-composer__phase').top - meditation.top)).toBeLessThan(6);
  },
};

/** Copy: says it copied, or that it could not -- the clipboard stood in for, both ways. */
export const CopySaysSo: Story = {
  name: 'Copy · says it copied, or that it could not',
  render: () => <Copy text="cargo test --all" />,
  play: async ({ canvasElement }) => {
    const clipboard = navigator.clipboard;
    const button = canvasElement.querySelector('button') as HTMLButtonElement;
    let written: string | undefined;
    try {
      clipboard.writeText = async (text: string) => void (written = text);
      await userEvent.click(button);
      await waitFor(async () => expect(button.textContent).toBe('copied'));
      await expect(written).toBe('cargo test --all');
      await waitFor(async () => expect(button.textContent).toBe('copy'), { timeout: 3_000 });
      clipboard.writeText = () => Promise.reject(new Error('denied'));
      await userEvent.click(button);
      await waitFor(async () => expect(button.textContent).toBe('not copied'));
    } finally {
      // The stand-in was an own property over the prototype's method: removing it restores the real one.
      delete (clipboard as { writeText?: unknown }).writeText;
    }
  },
};

/** Flowing: a running flow counts, coloured by how worrying its time is; a finished one says tokens, time and rate. */
export const FlowingRunningAndDone: Story = {
  name: 'Flowing · running, counted and coloured; finished, with its rate',
  render: () => (
    <p>
      <Flowing flow={{ phase: 'pp', ms: 2_400, running: true }} level="slow" /> ·{' '}
      <Flowing flow={{ phase: 'tg', n: 1_200, ms: 2_000, running: false }} level="slow" />
    </p>
  ),
  play: async ({ canvasElement }) => {
    const [running, done] = [...canvasElement.querySelectorAll('p > span')] as HTMLElement[];
    await expect([running?.className, running?.dataset['level'], running?.textContent]).toEqual(['ex-elapsed', 'slow', `reading · ${took(2_400)}`]);
    // Finished, it is no longer coloured: the level is only for what is still running.
    await expect([done?.className, done?.dataset['level'], done?.textContent]).toEqual(['', undefined, `+${tokens(1_200)} tok in ${took(2_000)} (${rate(1_200, 2_000)} t/s tg)`]);
  },
};

function PickOne() {
  const [value, setValue] = useState<'trace' | 'sweep' | 'off'>('trace');
  return <Segments name="connectors" options={['trace', 'sweep', 'off'] as const} value={value} onPick={setValue} unavailable={['off']} why="not while the curtain is open" />;
}

/** Segments: one of a few, as radios -- a pick moves it; what cannot be picked now says why. */
export const SegmentsPick: Story = {
  name: 'Segments · a pick moves it; an unavailable option says why',
  render: () => <PickOne />,
  play: async ({ canvasElement }) => {
    const group = canvas(canvasElement).getByRole('radiogroup', { name: 'connectors' });
    const on = () => group.querySelector('[data-on]')?.textContent;
    await expect(on()).toBe('trace');
    await userEvent.click(canvas(group).getByRole('radio', { name: 'sweep' }));
    await expect(on()).toBe('sweep');
    const off = canvas(group).getByRole('radio', { name: 'off' }) as HTMLInputElement;
    await expect(off.disabled).toBe(true);
    await expect(off.closest('label')?.getAttribute('title')).toBe('not while the curtain is open');
  },
};

/**
 * The idle gap's composing, probed on the page (#289): the hook as `App` uses it, after a turn settled, beside a
 * composer. A paste puts text in without a keystroke -- by menu, by mouse, by drag, by an automation's `fill` -- and
 * the time after it is composing, not reading. The rehearsal drive's one page-sent ask logged `compose: 0`.
 */
function GapProbe() {
  const gap = useIdleGap({ lastSettled: 7, state: 'awaiting' } as unknown as Session);
  const [carried, setCarried] = useState('');
  return (
    <div className="ex-composer">
      <textarea className="ex-composer__input" aria-label="your ask" />
      <button type="button" onClick={() => setCarried(JSON.stringify(gap.carry('ask')))}>
        carry
      </button>
      <output data-testid="carried">{carried}</output>
    </div>
  );
}

export const GapPasteIsComposing: Story = {
  name: 'Idle gap · a paste starts composing, without a keystroke',
  render: () => <GapProbe />,
  play: async ({ canvasElement }) => {
    const input = canvasElement.querySelector('textarea') as HTMLTextAreaElement;
    await userEvent.click(input);
    await userEvent.paste('Here is the part of diet/src/bin/drive.rs that writes the log.');
    await new Promise((resolve) => setTimeout(resolve, 400));
    await userEvent.click(canvasElement.querySelector('button') as HTMLButtonElement);
    const carried = JSON.parse(canvasElement.querySelector('output')?.textContent ?? '{}') as { compose?: number; read?: number };
    // What was measured is said, whichever way it goes, before it is held to anything.
    console.info(`idle gap carried after a paste: ${JSON.stringify(carried)}`);
    await expect(carried.compose, JSON.stringify(carried)).toBeGreaterThanOrEqual(350);
  },
};

/**
 * A turn cancelled before it said anything (#289, #575): its ask and its empty answer are gone from what the model
 * reads next -- `diet` keeps a cancelled turn's steps and what it had said, and this one had neither -- and both say
 * so. The log as `diet` writes a turn stopped during its prefill.
 */
const CANCELLED_TURN = [
  { seq: 0, t: 0, kind: 'session.start', version: 2, opened: 1_790_000_000_000, model: 'm', head: [{ role: 'system', content: 's' }] },
  { seq: 1, t: 10, kind: 'ask', turn: 1, text: 'Walk me through what happens when the disk fills.' },
  { seq: 2, t: 10, kind: 'settlement', from: 'awaiting', to: 'turn' },
  { seq: 3, t: 10, kind: 'request', turn: 1, lane: 'trunk' },
  { seq: 4, t: 900, kind: 'stop.asked', turn: 1 },
  { seq: 5, t: 901, kind: 'cancelled', request: 3, partial: '' },
  { seq: 6, t: 901, kind: 'turn.settled', turn: 1, reason: 'cancelled' },
  { seq: 7, t: 901, kind: 'settlement', from: 'turn', to: 'awaiting' },
] as unknown as LogLine[];

export const CancelledOutOfContext: Story = {
  name: 'Message · a turn cancelled before a word, not in the model’s context',
  render: () => {
    const nodes = fold(CANCELLED_TURN).eras[0]?.nodes ?? [];
    return (
      <>
        {nodes.map((n) => (n.kind === 'user' ? <UserMessage key={n.id} node={n} /> : n.kind === 'assistant' ? <AssistantMessage key={n.id} node={n} /> : null))}
      </>
    );
  },
  play: async ({ canvasElement }) => {
    const marks = [...canvasElement.querySelectorAll('.ex-context-out')].map((m) => m.textContent);
    await expect(marks).toEqual(["not in the model's context", "not in the model's context"]);
  },
};

/**
 * The end control, armed and then not idle (#289): a busy session or a dropped link disables it. Armed by a
 * click that never focused it -- Safari does not focus a button on click -- it is never blurred either, so only
 * leaving idle can disarm it; idle again, it asks again.
 */
function EndHarness() {
  const [state, setState] = useState<SessionState>('awaiting');
  const [sent, setSent] = useState<string[]>([]);
  return (
    <div>
      <Composer state={state} phase="spec" phases={PHASES} dispatch={async (c) => (setSent((s) => [...s, c.kind]), { ok: true })} />
      <button type="button" data-probe="busy" onClick={() => setState('turn')}>
        busy
      </button>
      <button type="button" data-probe="idle" onClick={() => setState('awaiting')}>
        idle
      </button>
      <output data-probe="sent">{sent.join(',')}</output>
    </div>
  );
}

export const EndDisarmedWhenNotIdle: Story = {
  name: 'Composer · end, armed, is disarmed when the session stops being idle',
  render: () => <EndHarness />,
  play: async ({ canvasElement }) => {
    const end = canvasElement.querySelector('.ex-composer__end') as HTMLButtonElement;
    // Armed as Safari arms it: a click that leaves the focus where it was.
    end.click();
    await waitFor(async () => expect(end.textContent).toBe('end the session?'));
    await expect(document.activeElement).not.toBe(end);
    (canvasElement.querySelector('[data-probe="busy"]') as HTMLButtonElement).click();
    await waitFor(async () => expect(end.disabled).toBe(true));
    (canvasElement.querySelector('[data-probe="idle"]') as HTMLButtonElement).click();
    await waitFor(async () => expect(end.disabled).toBe(false));
    await expect(end.textContent).toBe('end');
    await new Promise((resolve) => setTimeout(resolve, 600));
    await userEvent.click(end);
    await expect(canvasElement.querySelector('[data-probe="sent"]')?.textContent).toBe('');
  },
};

/** Held open until the story lets go: an upload, or an ask's answer. */
function held<T>() {
  let release!: (value: T) => void;
  const promise = new Promise<T>((resolve) => (release = resolve));
  return { promise, release };
}

/**
 * The composer's attachments against a drive the story paces (#515's review): each upload waits on `uploads[i]`,
 * each ask on `asks[i]`, and what was asked is listed. The state toggles between idle and a running turn.
 */
const attachDrive = { uploads: [] as ReturnType<typeof held<Uploaded>>[], asks: [] as ReturnType<typeof held<Ack>>[], sent: [] as Command[] };
function AttachHarness() {
  const [state, setState] = useState<SessionState>('awaiting');
  return (
    <div>
      <Composer
        state={state}
        phase="spec"
        phases={PHASES}
        dispatch={(c) => {
          attachDrive.sent.push(c);
          const ask = held<Ack>();
          attachDrive.asks.push(ask);
          return ask.promise;
        }}
        upload={() => {
          const upload = held<Uploaded>();
          attachDrive.uploads.push(upload);
          return upload.promise;
        }}
      />
      <button type="button" data-probe="busy" onClick={() => setState('turn')}>
        busy
      </button>
    </div>
  );
}
const pick = async (root: HTMLElement, name: string) =>
  userEvent.upload(root.querySelector('input[aria-label="attach a PNG"]') as HTMLInputElement, new File([new Uint8Array([0x89, 0x50, 0x4e, 0x47])], name, { type: 'image/png' }));
const chips = (root: HTMLElement) => [...root.querySelectorAll('.ex-composer__file img')].map((i) => i.getAttribute('alt'));
const fresh = () => Object.assign(attachDrive, { uploads: [], asks: [], sent: [] });

export const AttachHoldsSend: Story = {
  name: 'Composer · send waits for an upload in flight, and takes only the chips it sent',
  render: () => <AttachHarness />,
  play: async ({ canvasElement }) => {
    fresh();
    const send = canvasElement.querySelector('.ex-composer__send') as HTMLButtonElement;
    await pick(canvasElement, 'a.png');
    await userEvent.type(canvasElement.querySelector('textarea') as HTMLTextAreaElement, 'look{Enter}');
    // The upload is still out: nothing goes, and the button says it cannot.
    await expect(attachDrive.sent).toEqual([]);
    await expect(send.disabled).toBe(true);
    attachDrive.uploads[0]!.release({ ok: true, sha256: 'a'.repeat(64), bytes: 4 });
    await waitFor(async () => expect(chips(canvasElement)).toEqual(['a.png']));
    await waitFor(async () => expect(send.disabled).toBe(false));
    const revoked: string[] = [];
    const revoke = URL.revokeObjectURL;
    URL.revokeObjectURL = (url: string) => (revoked.push(url), revoke.call(URL, url));
    try {
      const urlA = (canvasElement.querySelector('.ex-composer__file img') as HTMLImageElement).src;
      await userEvent.click(send);
      await expect(attachDrive.sent).toEqual([{ kind: 'ask', text: 'look', files: ['a'.repeat(64)] }]);
      // A chip added while that ask is out is not the ask's: taken, the ask clears only its own.
      await pick(canvasElement, 'b.png');
      attachDrive.uploads[1]!.release({ ok: true, sha256: 'b'.repeat(64), bytes: 4 });
      await waitFor(async () => expect(chips(canvasElement)).toEqual(['a.png', 'b.png']));
      attachDrive.asks[0]!.release({ ok: true });
      await waitFor(async () => expect(chips(canvasElement)).toEqual(['b.png']));
      await expect(revoked).toEqual([urlA]);
    } finally {
      URL.revokeObjectURL = revoke;
    }
  },
};

export const AttachWhileRunning: Story = {
  name: 'Composer · a screenshot can be attached while a turn runs',
  render: () => <AttachHarness />,
  play: async ({ canvasElement }) => {
    fresh();
    (canvasElement.querySelector('[data-probe="busy"]') as HTMLButtonElement).click();
    await waitFor(async () => expect(canvasElement.querySelector('.ex-composer__cancel:not([hidden])')).not.toBeNull());
    await pick(canvasElement, 'during.png');
    await waitFor(async () => expect(attachDrive.uploads).toHaveLength(1));
    attachDrive.uploads[0]!.release({ ok: true, sha256: 'c'.repeat(64), bytes: 4 });
    await waitFor(async () => expect(chips(canvasElement)).toEqual(['during.png']));
  },
};

// ---------------------------------------------------------------- the app audit (finding 4)

/** A composer the story can mount afresh, as a reload mounts it. */
function RemountHarness() {
  const [mount, setMount] = useState(0);
  return (
    <div>
      <Composer key={mount} state="awaiting" link="lost" phase="spec" phases={PHASES} dispatch={async () => ({ ok: true })} />
      <button type="button" data-probe="remount" onClick={() => setMount((n) => n + 1)}>
        remount
      </button>
    </div>
  );
}

/** Audit finding 4: "your draft is kept" holds across a reload, which is how a lost link used to end. */
export const AuditDraftKeptAcrossAReload: Story = {
  name: 'audit 4: the draft is kept across a reload',
  render: () => <RemountHarness />,
  play: async ({ canvasElement }) => {
    // The test browser keeps session storage; a story that could not use it would say nothing, so it is not optional here.
    sessionStorage.clear();
    const ask = () => canvasElement.querySelector('textarea[aria-label="your ask"]') as HTMLTextAreaElement;
    const first = ask();
    await userEvent.type(first, 'half a thought');
    await expect(first.value).toBe('half a thought');
    (canvasElement.querySelector('[data-probe="remount"]') as HTMLButtonElement).click();
    // A new composer, not the one typed into.
    await waitFor(async () => expect(ask()).not.toBe(first));
    await expect(ask().value).toBe('half a thought');
    sessionStorage.clear();
  },
};
