import { memo, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { flushSync } from 'react-dom';

import type { Command, Link } from '../drive/transport.ts';
import type { AssistantNode, BranchNode, Folded, Session, ToolNode, TrunkNode, UserNode } from '../session/fold.ts';
import { Branch, BranchBar } from './Branch.tsx';
import { Cable } from './Cable.tsx';
import { Wiring } from './Wiring.tsx';
import type { Cabled } from './Wiring.tsx';
import { cabling, draw, HARNESS } from './harness.ts';
import type { Tap } from './harness.ts';
import { Links } from './Links.tsx';
import type { Wire } from './Links.tsx';
import { ENTER, place } from './placement.ts';
import type { Placed, Side, Span } from './placement.ts';
import { Composer } from './Composer.tsx';
import { EffortLevel } from './Effort.tsx';
import { EarlierSessions, GoesOn } from './GoesOn.tsx';
import type { Box, ComposerProps } from './Composer.tsx';
import { Memory, isUnseen } from './Memory.tsx';
import { chain } from './chain.ts';
import type { Pointed } from './chain.ts';
import { Minimap } from './Minimap.tsx';
import { ModelName } from './Models.tsx';
import type { Picking } from './Models.tsx';
import { First, PlainBlock, PlainHeader, PlainRefill, PlainWaiting, RecommendsLine, ServerGone, Status, TakenBack, TurnCame, useBeside, WhatNext } from './Plain.tsx';
import { roomMade, serversThere, TRY_THEM, undoableIn } from './plain.ts';
import { wiringOf } from './prefs.ts';
import { usePlain, usePrefs } from './Prefs.tsx';
import { hold } from './inHand.ts';
import { AssistantMessage, EffortChange, ModelChange, ServerEnd, SystemMessage, TurnEnd, UserMessage, WaitingMessage } from './Message.tsx';
import { Receipt } from './Receipt.tsx';
import { Meditation } from './Meditation.tsx';
import { SessionHeader } from './SessionHeader.tsx';
import { callOf, laneStyle, refusalOf } from './sets.ts';
import { ClockContext, HotEntriesContext, SurfaceContext, TargetContext } from './surface.tsx';
import type { Room, Surface } from './surface.tsx';
import { ToolBlock } from './ToolCall.tsx';
import { OwnCommand } from './OwnCommand.tsx';
import { ApprovalContext, ApprovalPrompt } from './Approval.tsx';
import { GestureContext, GestureMomentContext } from './Gestures.tsx';
import { capturingOf } from './stateWords.ts';
import type { GestureMoment } from './Gestures.tsx';
import type { Approving } from './Approval.tsx';
import { FilesContext } from './Files.tsx';
import type { FileSource } from '../drive/files.ts';
import './session.css';

export interface SessionViewProps {
  readonly session: Session;
  /** The connection to the drive. Absent: live. */
  readonly link?: Link;
  /** Why the link is not live, when the transport says (finding 17: a status the author must see). */
  readonly linkWhy?: string;
  /** The operator's own retry of a lost link (the app audit, finding 4). */
  readonly onReconnect?: () => void;
  readonly surface: Surface;
  readonly onSurface?: (next: Surface) => void;
  /** The box to ask in, and where commands go. Absent: a session to read, which takes none. */
  readonly composer?: Omit<ComposerProps, 'state' | 'phase'>;
  /** Opens the session that this one goes on from, to read. Absent: the page has no way to it. */
  readonly onReadEarlier?: () => Promise<void>;
  /** Shows the list of the kept sessions. Absent: the page has no way to it, or none is kept. */
  readonly onSessions?: () => Promise<void>;
  /** The names of the MCP servers that the project recommends and that the person has not added: the desktop app's. */
  readonly recommended?: readonly string[];
  /** A recording plays here, which takes no message: the plain page has no box then. */
  readonly playing?: boolean;
  /** Keep the newest content in view while it arrives, unless the person scrolled away. */
  readonly follow?: boolean;
  /** The call waiting on the operator, and how to answer it (#389). Absent: nothing waits. */
  readonly approving?: Approving;
  /** Where a tool call's files are read from, by digest (#372). Absent: none can be, and each says so. */
  readonly files?: FileSource;
  /** What a wrap of a call's result has the server read again, in tokens (#1035). Absent: the wrap's dialog does not say. */
  readonly wrapPreview?: (call: number) => Promise<number | undefined>;
  /** How the operator changes to another of the server's models (#1182). Absent: the model never changes. */
  readonly picking?: Picking;
  /** How many of the trunk's newest blocks are mounted per page asked for: TRUNK_SHOWN on the page; a story of a
   * whole session's layout mounts them all. */
  readonly trunkShown?: number;
}

/** Vertical space between two branches stacked in one slot: whole, and condensed to bars. */
const STACK_GAP = 14;
const STACK_GAP_CONDENSED = 4;
/** How many of the trunk's blocks are mounted, newest first, per page the person has asked for. */
export const TRUNK_SHOWN = 80;
/** Below the header of either page: where what a person reads begins. */
const UNDER_THE_HEADER = 60;
/** How near the bottom still counts as at it, for following. */
const LOCK_SLACK = 48;
/** How long after a wheel, a touch or a key a scroll is still the person's: a trackpad's momentum, a smooth scroll's animation. */
const HAND_MS = 750;
/**
 * And for how many frames at least. The page hears of a scroll in a frame, and of one that glides in several. On a slow
 * machine a frame can take longer than that time, which is then over before the page has heard of the scroll.
 */
const HAND_FRAMES = 3;
/** Keys that scroll the page, when they are not typing. */
const SCROLL_KEYS: ReadonlySet<string> = new Set(['ArrowUp', 'ArrowDown', 'PageUp', 'PageDown', 'Home', 'End', ' ']);
interface Placement extends Placed {
  /** From the trunk's right edge to the side call's left: what the cable spans. */
  readonly reach: number;
}

/**
 * The surface. It is the plain page (Plain.tsx) until the person opens its
 * details: the trunk as a conversation on the left and, behind the
 * curtain, one column per other server slot. A branch sits level with the
 * trunk node it came from, in the column of the slot that served it; when
 * an earlier branch in the same slot is still in the way it stacks below
 * and its cable bends to reach it. The trunk never moves for a branch.
 */
const NOTHING_WAITS: Approving = { waiting: undefined };

export function SessionView({ session, link = 'live', linkWhy, onReconnect, surface, onSurface, composer, onReadEarlier, onSessions, recommended = [], playing = false, follow = false, approving = NOTHING_WAITS, files, wrapPreview, picking, trunkShown = TRUNK_SHOWN }: SessionViewProps) {
  // What the row has room for beside the trunk (measured below): whole side calls, bars, or neither. With
  // less room than the curtain asks for, side calls condense to bars; with none, the curtain draws closed.
  // Either way a side call that cannot open in its lane opens under the message it came from (`inline`).
  const [room, setRoom] = useState<Room>('whole');
  const [inline, setInline] = useState<ReadonlySet<string>>(new Set());
  // Where each side call opened under its message is: its cable leaves the trunk there, to its bar.
  const inlines = useRef(new Map<string, HTMLElement>());
  const slots = laneSlots(session);
  // The plain page draws none of what stands beside the trunk, and measures none of it.
  const { plain, onDetails } = usePlain();
  const beside = useBeside(session, plain);
  const box = useRef<Box>(null);
  const putBack = useCallback((node: Pick<UserNode, 'text' | 'files'>) => box.current?.put(node.text, node.files ?? []), []);
  // The box takes the turn back, since what the person had said in it goes there.
  const undoes = composer?.tangents === true && composer.dispatch !== undefined && !playing;
  const undo = useMemo(() => (undoes ? undoableIn(session) : undefined), [session.memory, session.state, undoes]);
  const takeBack = useCallback(async () => box.current?.undo(), []);
  // Under a turn that ended short and changed no file, Undo would stand alone over the buttons of what a person can do next.
  const undoNext = undo?.short === true && beside.next !== undefined && !beside.changed.has(undo.last);
  const curtain = surface.curtain && room !== 'none' && !plain;
  const lanes = curtain ? slots : [];
  const condensed = curtain && (surface.condensed === true || room === 'bars');
  const opened = useMemo(() => (room === 'bars' ? [...inline] : []), [room, inline]);
  const gap = condensed ? STACK_GAP_CONDENSED : STACK_GAP;
  // A bar pressed while condensed: that side call, opened, once the curtain is.
  const [revealed, setRevealed] = useState<string>();
  const scrolledTo = useRef<string>(undefined);
  const stage = useRef<HTMLDivElement>(null);
  const anchors = useRef(new Map<string, HTMLElement>());
  const cells = useRef(new Map<string, HTMLElement>());
  const [placed, setPlaced] = useState<ReadonlyMap<string, Placement>>(new Map());
  // Where the trunk ends and each slot's gutter lies, in the stage's coordinates: for cables routed as a harness.
  const [columns, setColumns] = useState<Columns>();
  const [height, setHeight] = useState(0);
  const meditations = useRef(new Map<number, HTMLElement>());
  const [meditationPad, setMeditationPad] = useState<ReadonlyMap<number, number>>(new Map());
  // What the person has acknowledged in working memory: a log position, local to this view.
  const [seenThrough, setSeenThrough] = useState(-1);
  const lastEra = session.eras.length - 1;
  // Working memory is always on the right: a column when the row has room for it, a drawer when not.
  const root = useRef<HTMLDivElement>(null);
  const need = useRef<HTMLDivElement>(null);
  const needWhole = useRef<HTMLDivElement>(null);
  const needBars = useRef<HTMLDivElement>(null);
  const [drawer, setDrawer] = useState(false);
  const [drawerOpen, setDrawerOpen] = useState(false);
  // The composer's height, kept on the session as `--ex-composer-height`: the drawer stops above it (session.css), so
  // however tall its panels grow, the composer's buttons under its right edge stay reachable.
  const composerStrip = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const strip = composerStrip.current;
    const host = root.current;
    if (!strip || !host || typeof ResizeObserver === 'undefined') return;
    const keep = () => host.style.setProperty('--ex-composer-height', `${strip.offsetHeight}px`);
    keep();
    const observer = new ResizeObserver(keep);
    observer.observe(strip);
    return () => observer.disconnect();
  }, []);
  useLayoutEffect(() => {
    const el = root.current;
    const probe = need.current;
    if (!el || !probe) return;
    const fit = () => {
      const width = el.clientWidth;
      setDrawer(probe.offsetWidth > width);
      const whole = needWhole.current?.offsetWidth ?? 0;
      const bars = needBars.current?.offsetWidth ?? 0;
      setRoom(whole <= width ? 'whole' : bars <= width ? 'bars' : 'none');
    };
    fit();
    // The row's width, and each probe's: a probe's changes with the settings too (condensed lanes, traces, the minimap).
    const observer = new ResizeObserver(fit);
    for (const watched of [el, probe, needWhole.current, needBars.current]) if (watched) observer.observe(watched);
    return () => observer.disconnect();
  }, [lanes.length, slots.length]);
  useEffect(() => {
    if (!drawer || !drawerOpen) return;
    const close = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setDrawerOpen(false);
    };
    window.addEventListener('keydown', close);
    return () => window.removeEventListener('keydown', close);
  }, [drawer, drawerOpen]);
  // Side calls opened under their message, all together or none: for a peek, every one off a message.
  const toggleInline = (ids: readonly string[]) =>
    setInline((was) => {
      const next = new Set(was);
      const opening = ids.some((id) => !was.has(id));
      for (const id of ids) {
        if (opening) next.add(id);
        else next.delete(id);
      }
      return next;
    });
  // The address's `#<id>`, if any (see the deep-link effect below).
  const [target, setTarget] = useState<string>();
  const wentTo = useRef<string>(undefined);
  // What each side call wrote, as wires into working memory; and what is lit.
  const wires = useMemo<readonly Wire[]>(
    () =>
      curtain
        ? [...session.branches.values()].flat().flatMap((b) => b.patches.map((p) => ({ branch: b.id, entry: p.entryId, lane: b.lane, op: p.op })))
        : [],
    [session, curtain],
  );
  // What is pointed at, else what is focused, and the chain it lights (chain.ts); the address's target when
  // neither is. Two states, not one: a pointer over nothing that points -- which Chromium also reports under a
  // mouse left still while the page moves beneath it -- falls back to the focus rather than taking it away.
  const [pointed, setPointed] = useState<Pointed>({});
  const [focused, setFocused] = useState<Pointed>({});
  const hot = useMemo(() => {
    const sideOf = new Map([...session.branches.values()].flat().map((b) => [b.id, b] as const));
    const some = (p: Pointed) => p.node !== undefined || p.branches !== undefined || p.entry !== undefined;
    const aimed: Pointed = some(pointed)
      ? pointed
      : some(focused)
        ? focused
        : target === undefined
          ? // A side call opened under its message is lit, with its bar and what it wrote, until something else is pointed at.
            opened.length > 0
            ? { branches: opened }
            : {}
          : target.startsWith('memory/')
            ? { entry: target.slice('memory/'.length) }
            : sideOf.has(target)
              ? { branches: [target] }
              : session.branches.has(target)
                ? { node: target }
                : {};
    return chain(aimed, wires, (node) => (session.branches.get(node) ?? []).map((b) => b.id), (branch) => sideOf.get(branch)?.at);
  }, [wires, pointed, focused, target, session, opened]);
  const pointAt = (el: Element | null) => {
    const next = el ? pointedAt(el) : {};
    if (!samePointed(pointed, next)) setPointed(next);
  };
  const focusAt = (el: Element | null) => {
    const next = el ? pointedAt(el) : {};
    if (!samePointed(focused, next)) setFocused(next);
  };
  const liveEntries = session.memory.filter((m) => m.state === 'live').length;
  const unseen = session.memory.filter((m) => isUnseen(m, seenThrough)).length;

  // The clock: in the live app (`follow`), session time advances between events
  // while something runs, the model's work or a command of the person's own, a
  // tick a second; otherwise it is the last event's time.
  const receivedAt = useMemo(() => performance.now(), [session.events]);
  const commanded = useMemo(() => session.eras.some((era) => era.nodes.some((node) => node.kind === 'shell' && node.running)), [session]);
  const running = commanded || session.state === 'turn' || session.state === 'capture' || session.state === 'ratify';
  const [, setTick] = useState(0);
  useEffect(() => {
    if (!follow || !running) return;
    // Five times a second: running counts are said in tenths of a second, and on the plain page in whole ones.
    const id = setInterval(() => setTick((n) => n + 1), plain ? 1_000 : 200);
    return () => clearInterval(id);
  }, [follow, running, plain]);
  const now = follow && running ? session.now + (performance.now() - receivedAt) : session.now;
  const seen = useRef(0);
  if (approving.waiting) seen.current = now;
  const approval = useMemo(() => ({ ...approving, seen }), [approving]);

  // The operator's fork queued for the turn's next step (N4), as the log carries it (audit 7): every window, and one
  // reloaded, shows it until it fires.
  const waiting = session.queuedFork;
  const trunkOrder = session.eras.flatMap((era) => era.nodes.map((n) => n.id));
  // The trunk as mounted: its newest TRUNK_SHOWN blocks, and as many pages before them as the person asked for. A
  // three-hour session mounted every block it had (28.5k DOM nodes at 105k log lines), and every click waited on them.
  const [pages, setPages] = useState(0);
  const locked = useRef(true);
  /** What let go of the end was no scroll: the person opened something there, and reads it. What they send is at the end again. */
  const openedAtEnd = useRef(false);
  // The window's start holds while a dialog is open on the trunk -- a keep, fork or wrap picker on a block near its top
  // would unmount with that block as newer ones land -- or while the reader has scrolled away from the newest, and lets
  // go when both are over.
  const [dialogOpen, setDialogOpen] = useState(false);
  useEffect(() => {
    const root = stage.current;
    if (!root) return;
    const seen = () => setDialogOpen(root.querySelector('dialog[open]') !== null);
    const observer = new MutationObserver(seen);
    observer.observe(root, { subtree: true, attributes: true, attributeFilter: ['open'] });
    seen();
    return () => observer.disconnect();
  }, []);
  const heldFirst = useRef<string>(undefined);
  const natural = Math.max(0, trunkOrder.length - trunkShown * (pages + 1));
  if (!(dialogOpen || (follow && !locked.current))) heldFirst.current = undefined;
  else heldFirst.current ??= trunkOrder[natural];
  const heldAt = heldFirst.current === undefined ? -1 : trunkOrder.indexOf(heldFirst.current);
  const hidden = heldAt >= 0 ? Math.min(natural, heldAt) : natural;
  const shown = new Set(trunkOrder.slice(hidden));
  // What the mounted side calls wrote: the entries their lines into working memory run to, kept mounted there.
  const linked = new Set([...session.branches.entries()].flatMap(([at, branches]) => (shown.has(at) ? branches.flatMap((b) => b.patches.map((p) => p.entryId)) : [])));
  // A link to a block, or to a side call off one, the window has not reached widens it to reach it.
  useEffect(() => {
    if (target === undefined) return;
    const side = [...session.branches.values()].flat().find((b) => b.id === target);
    const at = trunkOrder.indexOf(side?.at ?? target);
    if (at >= 0 && at < hidden) setPages(Math.ceil((trunkOrder.length - at) / trunkShown) - 1);
    // `trunkOrder` is derived from `session`.
  }, [target, hidden, session, trunkShown]);
  const Waits = plain ? PlainWaiting : WaitingMessage;
  const eraOf = new Map(session.eras.flatMap((era) => era.nodes.map((n) => [n.id, era.index] as const)));
  // What serve takes a fork or a wrap at (the app audit, finding 10): a line of the latest era's, while the session awaits.
  const onTrunk = new Set(session.eras.at(-1)?.nodes.flatMap((n) => ((n as { readonly logged?: { readonly seq: number } }).logged ? [(n as { readonly logged: { readonly seq: number } }).logged.seq] : [])) ?? []);
  // Each result on the trunk by its call's line: named for the wrap dialog, and whether it can still be wrapped (F17).
  const results = new Map(
    (session.eras.at(-1)?.nodes ?? []).flatMap((n) =>
      n.kind === 'tool' && n.logged
        ? [[n.logged.seq, { name: `call ${n.call?.id ?? n.id}'s result (${callOf(n.tool, n.args).text.split('\n')[0]})`, wrapped: n.wrapped !== undefined || n.wrapWaiting === true || n.leftOut === true }] as const]
        : [],
    ),
  );
  const texts = new Map(session.memory.filter((e) => e.state === 'live').map((e) => [e.id, e.text] as const));
  // Every block that offers a gesture reads this, and is drawn again when it changes. A piece of an answer changes nothing in
  // it, and leaves working memory the very one that it was. Any other line makes both anew (`folding`).
  const moment = useMemo<GestureMoment>(() => ({
    awaiting: session.state === 'awaiting',
    queueing: session.state === 'turn',
    ...(waiting ? { queued: waiting.question } : {}),
    onTrunk: (seq) => onTrunk.has(seq),
    wrappable: (call) => results.get(call)?.wrapped !== true,
    ...(wrapPreview ? { wrapPreview } : {}),
    resultOf: (call) => results.get(call)?.name,
    entryText: (id) => texts.get(id),
  }), [session.memory, session.state, waiting]);
  // A side call is mounted with the block it came off.
  const laneBranches = (slot: number) =>
    trunkOrder.flatMap((id) => (shown.has(id) ? (session.branches.get(id) ?? []).filter((b) => b.slot === slot) : []));

  // The trunk's cables routed as a harness (harness.ts), when the surface asks.
  // How lines are drawn, and which: the person's preferences.
  const prefs = usePrefs();
  // One object while the settings it reads hold: the harness below, and the lines into memory, are laid out again when it changes.
  const wiring = useMemo(
    () => (curtain ? wiringOf({ connectors: prefs.connectors, crossings: prefs.crossings, corners: prefs.corners }) : undefined),
    [curtain, prefs.connectors, prefs.crossings, prefs.corners],
  );
  const minimap = !plain && prefs.minimap === 'on';
  const cabled = useMemo<readonly Cabled[]>(() => {
    if (!wiring || !columns) return [];
    const byId = new Map(lanes.flatMap((slot) => laneBranches(slot).map((b) => [b.id, b] as const)));
    const taps: Tap[] = lanes.flatMap((slot) =>
      laneBranches(slot).flatMap((b) => {
        const p = placed.get(b.id);
        const gutter = columns.gutters.get(slot);
        return p && gutter ? [{ id: b.id, anchor: b.at, slot, leave: p.leave, enter: { x: gutter.right, y: p.top + ENTER }, pending: p.pending }] : [];
      }),
    );
    const options = { ...HARNESS, ...wiring };
    const routed = cabling(taps, columns.trunkRight, columns.gutters, options);
    const drawn = draw(routed, options);
    return routed.map((net, i) => {
      const lines = drawn[i];
      const first = byId.get(net.pins[0]?.entries[0] ?? '');
      return {
        key: net.key,
        node: first?.at ?? '',
        lane: first?.lane ?? '',
        pending: net.pending,
        d: lines?.d ?? '',
        dots: lines?.dots ?? [],
        source: net.source,
        pins: net.pins,
        wires: (lines?.wires ?? []).map((w) => {
          const b = byId.get(w.entry);
          return { id: w.entry, lane: b?.lane ?? '', d: w.d, live: b?.outcome === undefined && placed.get(w.entry)?.pending === false };
        }),
      };
    });
    // `lanes` and `laneBranches` are derived from `session` and `surface`.
  }, [wiring, columns, placed, session, curtain]);

  const layout = useCallback(() => {
    const root = stage.current;
    if (!root || plain) return;
    const base = root.getBoundingClientRect().top;
    // What the trunk drew, where, and when each node finished: the rule in placement.ts reads time down the page.
    const trunk: Span[] = session.eras.flatMap((era) =>
      era.nodes.flatMap((n) => {
        const r = anchors.current.get(n.id)?.getBoundingClientRect();
        return r ? [{ id: n.id, top: r.top - base, bottom: r.bottom - base, ...(n.endedAt !== undefined ? { endedAt: n.endedAt } : {}) }] : [];
      }),
    );
    const sides: Side[] = lanes.flatMap((slot) =>
      laneBranches(slot).flatMap((b) => {
        const cellEl = cells.current.get(b.id);
        if (!cellEl) return [];
        return [
          {
            id: b.id,
            at: b.at,
            slot,
            height: cellEl.offsetHeight,
            ...(b.startedAt !== undefined ? { startedAt: b.startedAt } : {}),
            ...(b.endedAt !== undefined ? { endedAt: b.endedAt } : {}),
          },
        ];
      }),
    );
    // In trunk order, whatever the slot: `place` orders them by when they started.
    const order = new Map(trunkOrder.map((id, i) => [id, i] as const));
    sides.sort((x, y) => (order.get(x.at) ?? 0) - (order.get(y.at) ?? 0));
    const spots = place(sides, trunk, session.now, gap);
    const next = new Map<string, Placement>();
    // When each branch settled and where it was placed, for the meditations after it.
    const spans: { readonly settled: number; readonly bottom: number }[] = [];
    let bottom = 0;
    for (const side of sides) {
      const spot = spots.get(side.id);
      const cellEl = cells.current.get(side.id);
      const anchorEl = anchors.current.get(side.at);
      if (!spot || !cellEl || !anchorEl) continue;
      // Opened under its message, it is where its cable leaves from, level with its header: one line from it to its bar.
      const opened = inlines.current.get(side.id);
      const leave = opened ? opened.getBoundingClientRect().top - base + ENTER : spot.leave;
      next.set(side.id, { ...spot, leave, reach: cellEl.getBoundingClientRect().left - anchorEl.getBoundingClientRect().right });
      if (side.endedAt !== undefined) spans.push({ settled: side.endedAt, bottom: spot.top + side.height });
      bottom = Math.max(bottom, spot.top + side.height + gap);
    }
    // A meditation is a barrier: the refill happens after every side call before it
    // has finished, so it is drawn below all of them, and only it moves the trunk.
    // Before it is settled before its line -- its audit's chunks, stacked in
    // their slot below one another, among them (#854). One still running when it
    // refilled (a window meditation does not wait for the forks in flight,
    // diet/src/formats/log.rs:2603) runs across it, and is not counted. `place`
    // puts a side call by when it started, or settled if it never did: for one
    // settled before the meditation, above everything that came after it, so it
    // does not move with the pad, and the pad settles. One placed at `now` would
    // move down with the trunk the pad pushed, and be padded below again on every
    // layout (#862).
    const pads = new Map<number, number>();
    for (const [era, el] of meditations.current) {
      // The wrapper's own top does not move with its padding: the pad is inside it.
      const natural = el.getBoundingClientRect().top - base;
      const at = session.eras[era]?.meditation?.t ?? Number.NEGATIVE_INFINITY;
      let before = 0;
      for (const span of spans) if (span.settled < at) before = Math.max(before, span.bottom);
      const pad = Math.max(0, Math.ceil(before + gap - natural));
      if (pad > 0) pads.set(era, pad);
    }
    setPlaced((prev) => (samePlacements(prev, next) ? prev : next));
    const box = root.getBoundingClientRect();
    const trunkRight = (root.querySelector('.ex-trunk')?.getBoundingClientRect().right ?? box.left) - box.left;
    const gutters = new Map<number, { left: number; right: number }>();
    let before = trunkRight;
    for (const el of root.querySelectorAll<HTMLElement>('.ex-lane')) {
      const r = el.getBoundingClientRect();
      gutters.set(Number(el.dataset.slot), { left: before, right: r.left - box.left });
      before = r.right - box.left;
    }
    setColumns((prev) => (prev && sameColumns(prev, { trunkRight, gutters }) ? prev : { trunkRight, gutters }));
    setHeight((prev) => (prev === bottom ? prev : bottom));
    setMeditationPad((prev) => (sameNumbers(prev, pads) ? prev : pads));
    // `lanes`, `laneBranches` and `gap` are derived from `session` and `surface`, and `laneBranches` from which blocks
    // are mounted too: earlier blocks bring their side calls, also once the session says nothing more.
  }, [session, curtain, condensed, hidden, plain]);

  useLayoutEffect(() => {
    layout();
    const root = stage.current;
    if (!root) return;
    const observer = new ResizeObserver(() => layout());
    observer.observe(root);
    for (const el of cells.current.values()) observer.observe(el);
    return () => observer.disconnect();
  }, [layout]);

  useLayoutEffect(() => {
    if (revealed === undefined || condensed || scrolledTo.current === revealed || !placed.has(revealed)) return;
    scrolledTo.current = revealed;
    cells.current.get(revealed)?.scrollIntoView({ block: 'center' });
  }, [revealed, condensed, placed]);

  // A deep link, `#<id>`: go to that node once it is drawn and placed (the
  // browser's own jump can come before either), and stop following. `:target`
  // is not enough to mark it (see TargetContext), so the target is state.
  useEffect(() => {
    const read = () => {
      wentTo.current = undefined;
      setTarget(decodeURIComponent(window.location.hash.slice(1)) || undefined);
    };
    read();
    window.addEventListener('hashchange', read);
    return () => window.removeEventListener('hashchange', read);
  }, []);
  useLayoutEffect(() => {
    if (target === undefined || wentTo.current === target) return;
    const el = document.getElementById(target);
    if (!el || el.closest<HTMLElement>('.ex-branchcell')?.style.visibility === 'hidden') return;
    wentTo.current = target;
    locked.current = false;
    el.scrollIntoView({ block: 'center' });
  }, [target, placed]);

  // Following: the bottom of the page is now -- the newest trunk node, or the
  // side calls queued past it -- so the view is locked to it while the page
  // grows, until the person scrolls away from it or opens something there, and
  // again once they return.
  // (`locked` is declared above, where the trunk's window reads it.)
  useEffect(() => {
    if (!follow) return;
    const page = document.documentElement;
    const atBottom = () => window.innerHeight + window.scrollY >= page.scrollHeight - LOCK_SLACK;
    // Only the person lets go: scrolling up away from the bottom, with a hand
    // on it -- a wheel or a trackpad, a touch, a key that scrolls, the
    // scrollbar held. The page moves the view too -- scroll anchoring as a
    // placement lands above it, clamping as it briefly shrinks during a layout
    // pass -- and none of that is someone reading. Where the view was is not
    // enough to tell them apart: WebKit reports a clamp's scroll after the
    // page has grown back, so it looks like a scroll up away from the bottom.
    // Reaching the bottom, by any means, takes hold again.
    let last = window.scrollY;
    // A hand is on the page from its last wheel, touch or key on, until this has counted its frames and its time.
    let counting: number | undefined;
    let touched = 0;
    let frames = 0;
    let holding = false;
    // It goes up. Until it is gone, or has let go, the page does not go to its end: WebKit glides, and to move the page ends
    // a glide, also one that has not begun yet.
    let leaving = false;
    // In each frame, this comes after the scrolls that it tells of.
    const count = () => {
      frames -= 1;
      counting = frames > 0 || performance.now() - touched < HAND_MS ? requestAnimationFrame(count) : undefined;
      if (counting !== undefined || holding) return;
      // The hand is gone. Where it went no further, the page goes on with its end.
      leaving = false;
      stick();
    };
    const hand = (up = false) => {
      if (up) leaving = true;
      touched = performance.now();
      frames = HAND_FRAMES;
      counting ??= requestAnimationFrame(count);
    };
    const byHand = () => holding || counting !== undefined;
    const onKey = (e: KeyboardEvent) => {
      const typing = e.target instanceof HTMLElement && (e.target.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(e.target.tagName));
      if (!typing && SCROLL_KEYS.has(e.key)) hand(['ArrowUp', 'PageUp', 'Home'].includes(e.key) || (e.key === ' ' && e.shiftKey));
    };
    const onWheel = (e: WheelEvent) => hand(e.deltaY < 0);
    const onTouch = () => hand();
    const onDown = () => {
      holding = true;
    };
    const onUp = () => {
      holding = false;
      hand();
    };
    const onScroll = () => {
      const y = window.scrollY;
      if (y > last && atBottom()) {
        locked.current = true;
        openedAtEnd.current = false;
        leaving = false;
      } else if (y < last - 1 && byHand()) {
        // Near the bottom only what is held goes up for certain: a click may have made the page shorter.
        if (!atBottom()) locked.current = openedAtEnd.current = false;
        else if (holding) leaving = true;
      }
      last = y;
    };
    const stick = () => {
      if (!locked.current || leaving) return;
      window.scrollTo(0, page.scrollHeight);
      // Scroll events are coalesced a frame at a time: a person's scroll in the
      // same frame as this one must be measured from here, not from before it.
      last = window.scrollY;
    };
    // What a person opens stays where they pressed it. What it adds is not the page going on, so with it the page lets go of
    // its end, and takes hold again where it closes there. A press is drawn in the next frame, before this counts it off.
    let presses = 0;
    let tall = page.scrollHeight;
    const onClick = (e: MouseEvent) => {
      const opens = e.target instanceof Element ? e.target.closest('[aria-expanded], [aria-pressed], summary') : null;
      if (!opens || !stage.current?.contains(opens)) return;
      presses += 1;
      requestAnimationFrame(() => requestAnimationFrame(() => (presses -= 1)));
    };
    const onSize = () => {
      const more = page.scrollHeight - tall;
      tall = page.scrollHeight;
      if (presses === 0 || more === 0) return stick();
      if (more > 0 && locked.current) {
        locked.current = false;
        openedAtEnd.current = true;
      } else if (more < 0 && atBottom()) {
        locked.current = true;
        openedAtEnd.current = false;
      }
      last = window.scrollY;
    };
    window.addEventListener('click', onClick);
    window.addEventListener('scroll', onScroll, { passive: true });
    window.addEventListener('wheel', onWheel, { passive: true });
    window.addEventListener('touchmove', onTouch, { passive: true });
    window.addEventListener('keydown', onKey);
    window.addEventListener('pointerdown', onDown);
    window.addEventListener('pointerup', onUp);
    window.addEventListener('pointercancel', onUp);
    const observer = new ResizeObserver(onSize);
    if (root.current) observer.observe(root.current);
    stick();
    return () => {
      window.removeEventListener('click', onClick);
      window.removeEventListener('scroll', onScroll);
      window.removeEventListener('wheel', onWheel);
      window.removeEventListener('touchmove', onTouch);
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('pointerdown', onDown);
      window.removeEventListener('pointerup', onUp);
      window.removeEventListener('pointercancel', onUp);
      if (counting !== undefined) cancelAnimationFrame(counting);
      observer.disconnect();
    };
  }, [follow]);

  /**
   * Open the details, or close them. Each page draws a block at another height, so the one that the person reads stays where
   * it stood; and someone at the end stays at the end. The button that was pressed is gone with its page: the focus goes to
   * the one that goes back.
   */
  const turnTo = (open: boolean) => {
    const top = (id: string) => anchors.current.get(id)?.getBoundingClientRect().top;
    const read = locked.current ? undefined : trunkOrder.find((id) => (anchors.current.get(id)?.getBoundingClientRect().bottom ?? 0) > UNDER_THE_HEADER);
    const was = read === undefined ? undefined : top(read);
    flushSync(() => onDetails?.(open));
    const is = read === undefined ? undefined : top(read);
    if (was !== undefined && is !== undefined) window.scrollBy(0, is - was);
    root.current?.querySelector<HTMLElement>('[data-details]')?.focus({ preventScroll: true });
  };

  /** DISPATCH, for what the person says or runs: it comes in at the end, and they look for it there, also from what they opened. */
  const toTheEnd = (dispatch: NonNullable<ComposerProps['dispatch']>) => (command: Command) => {
    if (openedAtEnd.current && (command.kind === 'ask' || command.kind === 'steer' || command.kind === 'shell')) {
      locked.current = true;
      openedAtEnd.current = false;
    }
    return dispatch(command);
  };

  const anchorRef = (id: string) => (el: HTMLElement | null) => {
    if (el) anchors.current.set(id, el);
    else anchors.current.delete(id);
  };
  const meditationRef = (era: number) => (el: HTMLElement | null) => {
    if (el) meditations.current.set(era, el);
    else meditations.current.delete(era);
  };
  const cellRef = (id: string) => (el: HTMLElement | null) => {
    if (el) cells.current.set(id, el);
    else cells.current.delete(id);
  };

  return (
    <SurfaceContext.Provider value={surface}>
    <ApprovalContext.Provider value={approval}>
    <FilesContext.Provider value={files}>
      <TargetContext.Provider value={target}>
      {/* The operator's fork and keep (#1021): where the drive takes them, as it does the edit and flag. */}
      <GestureContext.Provider value={composer?.tangents && composer.dispatch ? composer.dispatch : undefined}>
      <GestureMomentContext.Provider value={moment}>
      <HotEntriesContext.Provider value={hot.entries}>
      <div
        ref={root}
        className={`ex-session${minimap ? ' ex-session--minimap' : ''}${surface.gaps ? ' ex-gaps' : ''}${curtain ? ' ex-session--curtain' : ''}${condensed ? ' ex-session--condensed' : ''}`}
        style={{ ['--lanes' as string]: lanes.length, ['--slots' as string]: slots.length, ...laneStyle(busyLane(session)) }}
        data-plain={plain ? '' : undefined}
        data-room={room}
        data-state={session.state}
        data-link={link}
        data-lanes-busy={session.occupancy.some((holder, slot) => holder !== undefined && slot !== session.trunkSlot) ? '' : undefined}
        data-fresh={unseen > 0 ? '' : undefined}
        data-drawer={drawer ? '' : undefined}
        data-wiring={wiring ? 'harness' : undefined}
        onPointerOver={(e) => pointAt(e.target as Element)}
        onPointerLeave={() => pointAt(null)}
        onFocus={(e) => focusAt(e.target)}
        onBlur={(e) => {
          if (!e.currentTarget.contains(e.relatedTarget)) focusAt(null);
        }}
      >
        {!plain && prefs.memoryLines === 'on' ? <Links wires={wires} hot={hot} {...(wiring ? { wiring } : {})} revision={[session, placed, meditationPad, drawer, drawerOpen, condensed]} /> : null}
        {/* As wide as the row must be for working memory to sit beside it (session.css, --need). */}
        <div className="ex-session__need" ref={need} aria-hidden="true" />
        <div className="ex-session__need" data-for="whole" ref={needWhole} aria-hidden="true" />
        <div className="ex-session__need" data-for="bars" ref={needBars} aria-hidden="true" />
        {minimap ? <Minimap stage={stage} revision={[session, placed, meditationPad, curtain]} curtain={curtain} /> : null}
        <div className="ex-session__header">
          {plain ? (
            <PlainHeader session={session} {...(onDetails ? { onDetails: () => turnTo(true) } : {})} />
          ) : (
            <SessionHeader session={session} link={link} {...(linkWhy !== undefined ? { linkWhy } : {})} {...(onReconnect ? { onReconnect } : {})} surface={surface} room={room} {...(onSurface ? { onSurface } : {})} {...(picking ? { picking } : {})} {...(onDetails ? { onPlain: () => turnTo(false) } : {})} />
          )}
        </div>
        <div className="ex-session__main">
          <div className="ex-session__columns">
            {lanes.length > 0 ? (
              <div className="ex-lanehead-row" aria-hidden="true">
                <div className="ex-lanehead">slot {session.trunkSlot} · trunk</div>
                {lanes.map((slot) => (
                  <div
                    className="ex-lanehead"
                    key={slot}
                    data-busy={session.occupancy[slot] === undefined ? undefined : ''}
                    data-lane={session.occupancy[slot]?.lane}
                    style={laneStyle(session.occupancy[slot]?.lane)}
                    title={session.occupancy[slot] ? `slot ${slot}: ${session.occupancy[slot]?.lane} ${session.occupancy[slot]?.id}` : `slot ${slot}: idle`}
                  >
                    <span className="ex-lanehead__long">slot </span>
                    {slot}
                    <span className="ex-lanehead__long"> · {session.occupancy[slot]?.lane ?? 'idle'}</span>
                  </div>
                ))}
              </div>
            ) : null}
            <div className="ex-stage" ref={stage}>
              <div className="ex-trunk">
                {session.goesOnFrom ? <GoesOn from={session.goesOnFrom} {...(onReadEarlier ? { onRead: onReadEarlier } : {})} /> : null}
                {plain && session.goesOnFrom && recommended.length > 0 ? <RecommendsLine names={recommended} /> : null}
                {session.servers.map((server) => {
                  if (server.failed === undefined) return null;
                  const missing = { ...server, failed: server.failed };
                  // The desktop app alone has a page that tries them, and it alone reads the earlier session.
                  return plain ? <ServerGone key={server.name} server={missing} {...(onReadEarlier ? { helps: TRY_THEM } : {})} /> : <ServerEnd key={server.name} server={missing} />;
                })}
                {hidden > 0 ? (
                  <button type="button" className={plain ? 'ex-push ex-earlier' : 'ex-trunk__earlier'} onClick={() => setPages((n) => n + 1)}>
                    {plain ? 'Show what came before' : `show ${Math.min(trunkShown, hidden)} earlier blocks (${hidden} not shown)`}
                  </button>
                ) : null}
                {session.eras.map((era) => (era.nodes.length > 0 && !era.nodes.some((n) => shown.has(n.id)) ? null : (
                  <section className="ex-era" key={era.index} data-era={era.index}>
                    {era.meditation ? (
                      <div
                        className="ex-era__meditation"
                        ref={meditationRef(era.index)}
                        style={curtain ? { paddingTop: meditationPad.get(era.index) ?? 0 } : undefined}
                      >
                        {plain ? <PlainRefill node={era.meditation} says={roomMade(session, era.index)} /> : <SteadyMeditation node={era.meditation} />}
                      </div>
                    ) : null}
                    {plain ? null : <SteadySystem node={era.system} />}
                    {plain ? (
                      // A server that has stopped by then is said over it.
                      era.index === 0 && era.nodes.every((node) => node.kind === 'server') && session.state === 'awaiting' && !session.goesOnFrom ? (
                        <First files={composer?.paths !== undefined} commands={composer?.slashCommands !== undefined} shell={composer?.tangents === true} servers={serversThere(session.servers)} recommended={recommended} {...(onSessions ? { onSessions } : {})} />
                      ) : null
                    ) : era.index === 0 && era.nodes.length === 0 && session.state === 'awaiting' ? (
                      <>
                        <p className="ex-hint">
                          Your turn. Ask for something, and the answer lands here.
                          {/* Only a session that interviews has side calls to promise (BEGIN's dry run: the floor's has none). */}
                          {session.levers.table?.['fork_warrant'] === 'none'
                            ? null
                            : ' Behind the curtain, side calls run in the slots to the right while you read, and what they learn lands in working memory.'}
                        </p>
                        {onSessions && !session.goesOnFrom ? <EarlierSessions onOpen={onSessions} /> : null}
                      </>
                    ) : null}
                    {era.nodes.filter((node) => shown.has(node.id)).map((node, i, nodes) => {
                      const branches = session.branches.get(node.id) ?? [];
                      return (
                        <div
                          className="ex-trunk__node"
                          key={node.id}
                          ref={anchorRef(node.id)}
                          data-node={curtain && branches.length > 0 ? node.id : undefined}
                          data-hot={hot.nodes.has(node.id) ? '' : undefined}
                          data-kind={node.kind}
                        >
                          {/* Only a node that has not finished is given the clock, so that no other is drawn again as it goes. */}
                          <ClockContext.Provider value={node.endedAt === undefined ? now : STOPPED}>
                            {plain ? (
                              <PlainBlock
                                node={node}
                                {...(node.kind === 'settled' ? { above: nodes.slice(0, i).findLast((before) => before.kind === 'assistant') } : {})}
                                over={session.state === 'ended'}
                                {...(composer?.tangents && composer.dispatch ? { act: composer.dispatch } : {})}
                                {...(composer?.dispatch && !playing && session.state !== 'ended' && beside.next?.ask !== node ? { onPutBack: putBack } : {})}
                              />
                            ) : (
                              <SteadyBlock node={node} era={era.nodes} over={session.state === 'ended'} {...(composer?.tangents && composer.dispatch ? { act: composer.dispatch } : {})} {...(undoes && session.state !== 'ended' ? { onPutBack: putBack } : {})} />
                            )}
                          </ClockContext.Provider>
                          {plain && (beside.changed.has(node.id) || (undo?.last === node.id && !undoNext)) ? <TurnCame changed={beside.changed.get(node.id)} onUndo={undo?.last === node.id ? takeBack : undefined} again={undo?.again} /> : null}
                          {!plain && !curtain && branches.length > 0 ? (
                            <button
                              type="button"
                              className="ex-peek"
                              title={`${branches.length} side call${branches.length === 1 ? '' : 's'} off this message`}
                              aria-label={`${branches.length} side call${branches.length === 1 ? '' : 's'} off this message`}
                              aria-expanded={room === 'none' ? branches.some((b) => inline.has(b.id)) : undefined}
                              onClick={() => (room === 'none' ? toggleInline(branches.map((b) => b.id)) : onSurface?.({ ...surface, curtain: true }))}
                            >
                              ↳ {branches.length}
                            </button>
                          ) : null}
                          {!plain && room !== 'whole'
                            ? branches
                                .filter((b) => inline.has(b.id))
                                .map((b) => (
                                  <div
                                    className="ex-inline"
                                    key={b.id}
                                    style={laneStyle(b.lane)}
                                    data-branch-inline={b.id}
                                    ref={(el) => {
                                      if (el) inlines.current.set(b.id, el);
                                      else inlines.current.delete(b.id);
                                    }}
                                  >
                                    <ClockContext.Provider value={b.outcome === undefined ? now : STOPPED}>
                                      <SteadyBranch node={b} open />
                                    </ClockContext.Provider>
                                  </div>
                                ))
                            : null}
                        </div>
                      );
                    })}
                    {/* What the operator said since, under the step that runs, until a request carries it (log v53). */}
                    {era.index === lastEra
                      ? session.waiting.map((said) => (
                          <div className="ex-trunk__node" key={`waiting/${said.steer}`} data-kind="waiting">
                            <Waits
                              node={said}
                              inTurn={session.state === 'turn'}
                              over={session.state === 'ended'}
                              {...(composer?.tangents && composer.dispatch
                                ? {
                                    onTakeBack: () => {
                                      hold(said.steer, said.text);
                                      void composer.dispatch?.({ kind: 'take-back', steer: said.steer });
                                    },
                                  }
                                : {})}
                            />
                          </div>
                        ))
                      : null}
                  </section>
                )))}
                {plain && beside.next && composer?.dispatch && !playing ? <WhatNext next={beside.next} act={toTheEnd(composer.dispatch)} onPutBack={putBack} undo={undoNext ? { onUndo: takeBack, again: undo.again } : undefined} /> : null}
              </div>
              {cabled.length > 0 ? <Wiring nets={cabled} lit={hot.branches} /> : null}
              {lanes.map((slot) => (
                <div className="ex-lane" key={slot} data-slot={slot} style={{ minHeight: height }}>
                  {laneBranches(slot).map((branch) => (
                    <BranchCell
                      key={branch.id}
                      branch={branch}
                      now={now}
                      placement={placed.get(branch.id)}
                      cellRef={cellRef(branch.id)}
                      evicted={(eraOf.get(branch.at) ?? lastEra) < lastEra}
                      condensed={condensed}
                      wired={wiring !== undefined}
                      hot={hot.branches.has(branch.id)}
                      // The operator's own fork is what they forked to read: it opens unfolded (the app audit's page walk, F10).
                      open={branch.id === revealed || branch.why === 'operator'}
                      {...(room === 'bars'
                        ? { onOpen: () => toggleInline([branch.id]) }
                        : onSurface
                          ? {
                              onOpen: () => {
                                setRevealed(branch.id);
                                scrolledTo.current = undefined;
                                onSurface({ ...surface, condensed: false });
                              },
                            }
                          : {})}
                    />
                  ))}
                </div>
              ))}
            </div>
            {/* The composer: its own width from the trunk's left edge, whatever the lanes (--composer-width). */}
            {composer ? (
            <div ref={composerStrip} className="ex-session__composer" data-waiting={approving.waiting ? '' : undefined}>
              {plain ? <Status session={session} link={link} {...(linkWhy !== undefined ? { why: linkWhy } : {})} asks={approving.waiting !== undefined} now={now} playing={playing} {...(onReconnect ? { onReconnect } : {})} /> : null}
              {approving.waiting && approving.decide ? <ApprovalPrompt key={`${approving.waiting.request}/${approving.waiting.id}/${approving.waiting.again ?? 0}`} prompt={approving.waiting} decide={approving.decide} /> : null}
              {/* The fork the operator queued during the turn (N4), until it fires. */}
              {waiting && !plain ? (
                <p className="ex-session__queued" role="status">
                  fork queued for the next step: {waiting.question}
                </p>
              ) : null}
              {session.refusedFork && !plain ? (
                <p className="ex-session__queued" role="status">
                  the fork “{session.refusedFork.question}” was {refusalOf(session.refusedFork.because).label}
                </p>
              ) : null}
              <Composer
                ref={box}
                state={session.state}
                {...(plain ? { model: <><ModelName session={session} {...(picking ? { picking } : {})} /><EffortLevel session={session} {...(picking ? { picking } : {})} /></> } : {})}
                returned={session.returned}
                {...(undo ? { undo } : {})}
                capturing={capturingOf(session)}
                asks={approving.waiting !== undefined}
                // The mark for a scope answer is offered where something follows it: the start row's `fork_warrant` names a scoping message, or its `interview_shadow` does.
                scopes={session.levers.table === undefined || `${session.levers.table['fork_warrant']} ${session.levers.table['interview_shadow']}`.includes('scoping')}
                link={link}
                phase={session.phase}
                tangent={{
                  next: `t/${session.tangentsOpened + 1}`,
                  ...(session.tangent
                    ? { open: { id: session.tangent.id, entries: session.tangent.entries.map((entry) => ({ id: entry, text: session.memory.find((m) => m.id === entry)?.text ?? entry })) } }
                    : {}),
                }}
                // A bash call running in the foreground (#614): what "move to background" moves.
                foreground={session.eras.at(-1)?.nodes.some((n) => n.kind === 'tool' && n.running && n.tool === 'bash') ?? false}
                // That command near its timeout (#613): the move asks itself.
                {...(session.proposal ? { proposal: session.proposal } : {})}
                {...(session.phaseDocument ? { phaseDocument: session.phaseDocument } : {})}
                {...(session.asked ? { asked: session.asked } : {})}
                {...(session.answered ? { answered: session.answered } : {})}
                {...(session.startable ? { startable: session.startable } : {})}
                // The start row's `operator_unilateral` (#805): on, off, or undeclared -- only `off` withholds the move.
                unilateral={session.levers.table?.['operator_unilateral'] !== 'off'}
                // A meditation held for the operator (#150's gate): what its reconcile left unaddressed, with each entry's text.
                {...(session.held
                  ? { held: { unaddressed: session.held.unaddressed.map((id) => ({ id, text: session.memory.find((m) => m.id === id)?.text ?? id })) } }
                  : {})}
                // Nothing to meditation (#685), as serve decides it: no turn has settled, or working memory holds no live entry.
                {...(session.lastSettled === undefined
                  ? { noMeditation: 'no turn has settled yet' }
                  : !session.memory.some((m) => m.state === 'live')
                    ? { noMeditation: 'working memory holds nothing yet' }
                    : {})}
                nearTimeout={session.eras.at(-1)?.nodes.some((n) => n.kind === 'tool' && n.running && n.tool === 'bash' && n.nearTimeout !== undefined) ?? false}
                copying={session.eras.at(-1)?.nodes.some((n) => n.kind === 'tool' && n.running && n.copying) ?? false}
                playing={playing}
                {...composer}
                {...(composer.dispatch ? { dispatch: toTheEnd(composer.dispatch) } : {})}
              />
            </div>
            ) : null}
          </div>
          {plain ? null : (
            <aside className="ex-session__memory" data-open={drawer && drawerOpen ? '' : undefined}>
              {drawer ? (
                <button
                  type="button"
                  className="ex-drawer__tab"
                  aria-expanded={drawerOpen}
                  data-fresh={unseen > 0 ? '' : undefined}
                  onClick={() => setDrawerOpen(!drawerOpen)}
                >
                  working memory <span className="ex-drawer__count">{liveEntries}</span>
                  {unseen > 0 ? <span className="ex-drawer__fresh">+{unseen}</span> : null}
                </button>
              ) : null}
              <div className="ex-drawer__body" inert={drawer && !drawerOpen}>
                <Memory
                  entries={session.memory}
                  linked={linked}
                  seenThrough={seenThrough}
                  onSeen={() => setSeenThrough(session.events - 1)}
                  // The served drive takes the operator's edits and flags (#150); the canned script and a replay do not.
                  {...(composer?.tangents && composer.dispatch ? { act: composer.dispatch } : {})}
                  pinnable={session.keepsMemory && session.state !== 'ended'}
                />
                <Receipt receipt={session.receipt} />
              </div>
            </aside>
          )}
        </div>
      </div>
      </HotEntriesContext.Provider>
      </GestureMomentContext.Provider>
      </GestureContext.Provider>
      </TargetContext.Provider>
    </FilesContext.Provider>
    </ApprovalContext.Provider>
    </SurfaceContext.Provider>
  );
}

/**
 * One node of the trunk. A tool node is a call and what it printed
 * (ToolBlock); the assistant message that wrote the call is found by it, as the calls it
 * ended in are found by the message, among the era's nodes.
 */
function TrunkBlock({ node, era, over, act, onPutBack }: { readonly node: TrunkNode; readonly era: readonly TrunkNode[]; readonly over: boolean; readonly act?: ComposerProps['dispatch']; readonly onPutBack?: (said: Pick<UserNode, 'text' | 'files'>) => void }) {
  switch (node.kind) {
    case 'user':
      return <UserMessage node={node} />;
    case 'assistant':
      return <AssistantMessage node={node} calls={era.filter((n): n is Folded<ToolNode> => n.kind === 'tool' && n.after === node.id)} />;
    case 'tool': {
      const caller = era.find((n): n is Folded<AssistantNode> => n.kind === 'assistant' && n.id === node.after);
      const first = era.find((n) => n.kind === 'tool' && n.after === node.after) === node;
      return <ToolBlock node={node} caller={caller} first={first} />;
    }
    case 'settled':
      return <TurnEnd node={node} />;
    case 'model':
      return <ModelChange node={node} />;
    case 'effort':
      return <EffortChange node={node} />;
    case 'server':
      return <ServerEnd server={node} />;
    case 'shell':
      return <OwnCommand node={node} over={over} {...(act ? { onStop: () => void act({ kind: 'stop-shell', shell: Number(node.id) }) } : {})} />;
    case 'undone':
      return <TakenBack node={node} {...(onPutBack ? { onPutBack } : {})} />;
    default: {
      // Node kinds are the surface's own, a closed set: a new one must be drawn here.
      const unhandled: never = node;
      return unhandled;
    }
  }
}

/** The clock of a node that has finished. It stands still, since nothing in the node counts on. */
const STOPPED = 0;

/** Whether NODE's block reads the same nodes of its era in WAS and in IS: a message its calls, and a call its message and the calls beside it. */
function sameBeside(node: TrunkNode, was: readonly TrunkNode[], is: readonly TrunkNode[]): boolean {
  const message = node.kind === 'tool' ? node.after : node.id;
  const reads = (other: TrunkNode) => (other.kind === 'tool' ? other.after : other.id) === message;
  return was === is || (was.length === is.length && was.every((other, i) => other === is[i] || !reads(other)));
}

/** A block of the trunk, drawn again only when something that it draws has changed. */
const SteadyBlock = memo(TrunkBlock, (before, after) =>
  (Object.keys({ ...before, ...after }) as (keyof typeof after)[]).every((prop) => (prop === 'era' ? sameBeside(after.node, before.era, after.era) : Object.is(before[prop], after[prop]))),
);

/** And so a side call, an era's system prompt, and the meditation that it began with. */
const SteadyBranch = memo(Branch);
const SteadySystem = memo(SystemMessage);
const SteadyMeditation = memo(Meditation);

function BranchCell({
  branch,
  now,
  placement,
  cellRef,
  evicted,
  condensed,
  wired,
  hot,
  open,
  onOpen,
}: {
  readonly branch: Folded<BranchNode>;
  /** The session's clock. */
  readonly now: number;
  readonly placement: Placement | undefined;
  readonly cellRef: (el: HTMLElement | null) => void;
  /** Its trunk node was evicted at a later meditation. */
  readonly evicted: boolean;
  /** Drawn as a bar that keeps its place (the curtain's `condensed`). */
  readonly condensed: boolean;
  /** Its cable is drawn with the others, routed as a harness (Wiring.tsx), not here. */
  readonly wired: boolean;
  /** Lit: it, or an entry it wrote, is pointed at. */
  readonly hot: boolean;
  /** Opened when it is drawn whole: the person pressed its bar. */
  readonly open: boolean;
  readonly onOpen?: () => void;
}) {
  // Until the first layout pass the cell is measured in place, invisibly.
  const drop = placement ? placement.top + ENTER - placement.leave : 0;
  const pending = placement?.pending ?? false;
  return (
    <div
      className="ex-branchcell"
      ref={cellRef}
      style={{ ...laneStyle(branch.lane), ...(placement ? { top: placement.top } : { top: 0, visibility: 'hidden' }) }}
      data-branch={branch.id}
      data-evicted={evicted ? '' : undefined}
      data-pending={pending ? '' : undefined}
      data-hot={hot ? '' : undefined}
    >
      {placement && !wired ? (
        <Cable reach={placement.reach} drop={drop} top={ENTER - drop} live={branch.outcome === undefined && !pending} pending={pending} hot={hot} point={branch.id} />
      ) : null}
      {condensed ? (
        <BranchBar node={branch} {...(onOpen ? { onOpen } : {})} />
      ) : (
        <ClockContext.Provider value={branch.outcome === undefined ? now : STOPPED}>
          <SteadyBranch node={branch} open={open} />
        </ClockContext.Provider>
      )}
    </div>
  );
}

interface Columns {
  /** The trunk's right edge. */
  readonly trunkRight: number;
  /** Per slot, the gutter before its column. */
  readonly gutters: ReadonlyMap<number, { readonly left: number; readonly right: number }>;
}

function sameColumns(a: Columns, b: Columns): boolean {
  if (Math.abs(a.trunkRight - b.trunkRight) > 0.5 || a.gutters.size !== b.gutters.size) return false;
  for (const [slot, g] of b.gutters) {
    const h = a.gutters.get(slot);
    if (!h || Math.abs(h.left - g.left) > 0.5 || Math.abs(h.right - g.right) > 0.5) return false;
  }
  return true;
}

/**
 * What an element under the pointer (or focused) points at: a connector
 * names its ends (`data-point`); otherwise a side call, a trunk node that
 * has side calls, or a working-memory entry.
 */
function pointedAt(el: Element): Pointed {
  const hit = el.closest('[data-point]');
  if (hit) {
    const node = hit.getAttribute('data-node');
    const branches = hit.getAttribute('data-branches');
    const entry = hit.getAttribute('data-entry');
    return { ...(node ? { node } : {}), ...(branches ? { branches: branches.split(' ') } : {}), ...(entry ? { entry } : {}) };
  }
  const side = el.closest('.ex-branchcell')?.getAttribute('data-branch');
  if (side) return { branches: [side] };
  const node = el.closest('.ex-trunk__node[data-node]')?.getAttribute('data-node');
  if (node) return { node };
  const entry = el.closest('.ex-memory__entry')?.id.replace(/^memory\//, '');
  return entry ? { entry } : {};
}

function samePointed(a: Pointed, b: Pointed): boolean {
  return a.node === b.node && a.entry === b.entry && (a.branches ?? []).join(' ') === (b.branches ?? []).join(' ');
}

function sameNumbers(a: ReadonlyMap<number, number>, b: ReadonlyMap<number, number>): boolean {
  if (a.size !== b.size) return false;
  for (const [k, v] of b) if (Math.abs((a.get(k) ?? -1) - v) > 0.5) return false;
  return true;
}

function samePlacements(a: ReadonlyMap<string, Placement>, b: ReadonlyMap<string, Placement>): boolean {
  if (a.size !== b.size) return false;
  for (const [id, p] of b) {
    const q = a.get(id);
    if (!q || q.pending !== p.pending || Math.abs(q.top - p.top) > 0.5 || Math.abs(q.leave - p.leave) > 0.5 || Math.abs(q.reach - p.reach) > 0.5) return false;
  }
  return true;
}

/** The lane of the first side call running now: the session's light while it runs. */
function busyLane(session: Session) {
  return session.occupancy.find((holder, slot) => holder !== undefined && slot !== session.trunkSlot)?.lane;
}

/** Every slot but the trunk's, in order. */
function laneSlots(session: Session): number[] {
  return Array.from({ length: session.slots }, (_, i) => i).filter((i) => i !== session.trunkSlot);
}
