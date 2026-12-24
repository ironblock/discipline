import { useContext, useEffect, useId, useImperativeHandle, useLayoutEffect, useRef, useState } from 'react';
import type { ChangeEvent, ClipboardEvent, DragEvent, FormEvent, KeyboardEvent, MouseEvent, ReactNode, Ref } from 'react';
import { flushSync } from 'react-dom';

import { read } from '../drive/files.ts';
import type { FileSource } from '../drive/files.ts';
import type { FileRef } from '../drive/log.ts';
import type { PhaseDocument, PhaseEvidence, Returned, SessionState } from '../session/fold.ts';
import type { Ack, AsksFirst, Command, Disposition, Link, Paths, PhaseChoice, SlashCommands, Uploaded } from '../drive/transport.ts';
import { Choices } from './Choices.tsx';
import { FilesContext, said } from './Files.tsx';
import { Phases } from './Phases.tsx';
import type { PhaseMove } from './Phases.tsx';
import { asSentence, noPicture, noSuchFile, picturesGiven } from './plain.ts';
import type { Undoable } from './plain.ts';
import { useKeptFocus } from './keptFocus.ts';
import { HeldQuestion, PhaseQuestion, press, Round, TangentOpen, UndoQuestion } from './PlainBox.tsx';
import { usePlain } from './Prefs.tsx';
import { Segments } from './Segments.tsx';
import { refusalOf } from './sets.ts';
import { asMessage, foundPaths, isCommand, pathFor, putIn } from './completion.ts';
import { allGiven, headedByGiven, hold, inBox, letGo, takeGiven } from './inHand.ts';
import { captureLine } from './stateWords.ts';
import type { Capturing } from './stateWords.ts';
import { CONFIRM_AFTER_MS, composes, sends } from './typing.ts';
import { useCompletion } from './useCompletion.ts';
import { useSlash } from './useSlash.ts';
import type { Meant } from './useSlash.ts';
import { within } from './within.ts';
import './panel.css';
import './composer.css';

/** What a page can do with the box from outside it. */
export interface Box {
  /** Put a message in the box, ahead of what stands there, with the pictures that were sent with it. */
  readonly put: (text: string, files: readonly FileRef[]) => void;
  /** Take the last turn back, as `/undo` does. */
  readonly undo: () => Promise<void>;
}

export interface ComposerProps {
  readonly ref?: Ref<Box>;
  readonly state: SessionState;
  /** The connection to the drive. While it is down the draft is kept and nothing can be sent. */
  readonly link?: Link;
  readonly phase: string;
  /** Phases the person may declare a transition to. None: the drive declares none, and a refill names no phase. */
  readonly phases: readonly string[];
  /** Where commands go. Absent: a composer that only shows the session's state. */
  readonly dispatch?: (command: Command) => Promise<Ack>;
  /** A line under the input, for a transport that has something to say. */
  readonly hint?: string | undefined;
  /** Where the operator's PNGs go ahead of the ask that names them. Absent: nothing can be attached. */
  readonly upload?: (bytes: Uint8Array, signal?: AbortSignal) => Promise<Uploaded>;
  /** The project's files and folders like what was typed after `@`. Absent: `@` is a letter like any other. */
  readonly paths?: ((typed: string, signal?: AbortSignal) => Promise<Paths | undefined>) | undefined;
  /** The person's own slash commands, read now. Absent: `/` is a letter like any other. */
  readonly slashCommands?: ((signal?: AbortSignal) => Promise<SlashCommands | undefined>) | undefined;
  /** The drive takes tangents (#608): offer to open one, and to end the one open. Absent: no tangent control. */
  readonly tangents?: boolean;
  /** The tangent open now and the live entries born in it, with their text; and the id the next one opens as. */
  readonly tangent?: { readonly open?: { readonly id: string; readonly entries: readonly { readonly id: string; readonly text: string }[] }; readonly next: string };
  /** A bash command runs in the foreground now (#614): it can be moved to the background, and the turn goes on. */
  readonly foreground?: boolean;
  /** That command is near its timeout (#613): the move to the background asks itself, before the timeout kills it. */
  readonly nearTimeout?: boolean;
  /** A call waits for the first copy of the project's files (#1180), and the turn goes on after that. */
  readonly copying?: boolean;
  /** The model's phase proposal waiting on the operator (#124, #651): the move, its reason, and the call it is. */
  readonly proposal?: { readonly call: string; readonly from?: string; readonly to: string; readonly reason?: string; readonly evidence?: PhaseEvidence };
  /** The phase document in force (#787): its moves and its ground rules, on the phase control (#789). */
  readonly phaseDocument?: PhaseDocument;
  /** The operator's proposal waiting on the model, and the model's last answer (#788). */
  readonly asked?: { readonly to: string; readonly meditate: boolean };
  readonly answered?: { readonly to: string; readonly accepted: boolean; readonly reason?: string };
  /** `operator_unilateral` (#788, #805): the operator may move alone. Off only where the start row says `off`. */
  readonly unilateral?: boolean;
  /** The library the session may still start in, until the first ask (#788). */
  readonly startable?: readonly string[];
  /** Why a meditation has nothing to refill from now, when it has none (#685): serve refuses a meditation then (`nothing-to-meditate`). */
  readonly noMeditation?: string;
  /** A meditation held for the operator (#150's gate): the changes its reconcile left unaddressed, each with its entry's text. */
  readonly held?: { readonly unaddressed: readonly { readonly id: string; readonly text: string }[] };
  /** A command waits for the person's answer: what they say meanwhile reaches the model after that. */
  readonly asks?: boolean;
  /** A recording plays here, which takes no message: the plain page draws no box for it. */
  readonly playing?: boolean;
  /** What a capture runs (the app audit, finding 13): the state line says it. Absent: an interview. */
  readonly capturing?: Capturing;
  /** Whether anything follows the turn of a message that is marked as the scope answer. Where nothing does, the mark is not offered. */
  readonly scopes?: boolean;
  /** What came back unsent: this page's, and what the session this one goes on from gave back, go in the box. */
  readonly returned?: readonly Returned[];
  /** The model and the level of effort, which stand in the box of the plain page. */
  readonly model?: ReactNode;
  /** What an undo takes back now (#1180). Absent: there is no turn to take back, or the model works. */
  readonly undo?: Undoable;
}

const DISPOSITIONS: readonly Disposition[] = ['keep', 'drop', 'park'];

/** A PNG the drive has taken, waiting for the ask that names it: its digest, and a picture of it for the chip. */
interface Attached {
  readonly sha256: string;
  readonly name: string;
  readonly url: string;
}

/** A picture of the box that the page has no bytes of: the drive holds them by its digest. */
type Named = Pick<Attached, 'sha256' | 'name'>;

/** One that could not be read back: GONE where the drive does not hold it, and why in the page's own terms. */
interface Unshown extends Named {
  readonly why: string;
  readonly gone: boolean;
}

/** What the box calls one that came back: the log names no file of the person's. */
const RETURNED = 'returned image';

/** What the input says about the session, so a busy drive never looks like a stuck input. */
const STATE_LINE: Readonly<Record<SessionState, string>> = {
  connecting: 'connecting…',
  awaiting: 'your turn',
  turn: 'working · esc cancels',
  capture: captureLine('interview', false),
  ratify: 'ratifying before the refill',
  ended: 'the session has ended',
};

/** The same line for a turn whose drive takes what is said while it works. */
const STEER_LINE = 'working · enter sends after this step · esc cancels';

/** The same line while a call waits for the first copy of the project's files (#1180). */
const COPYING_LINE = 'copying the project’s files first, so that this turn can be taken back · esc cancels';

/** The same line while what is typed is a command for the shell, and not a message. */
const SHELL_LINE = 'a command for the shell · enter runs it in the project folder';

/** The same line while a file's name is being completed in such a command. */
const SHELL_LIST_LINE = 'tab takes the path · enter runs the command · esc closes the list';

/** What the state line says of a text that names a command, or is one's text and not yet sent. */
const STATED: Readonly<Record<Meant['does'], (name: string) => string>> = {
  sends: (name) => `the text of /${name} · enter sends it`,
  puts: (name) => `enter puts the text of /${name} in the box`,
  refills: () => 'enter refills',
  pins: () => 'enter pins it for the model to keep',
  undoes: () => 'enter takes back your last message, and what the model did after it',
};

/** The same, as the plain page says it. */
const PLAINLY: Readonly<Record<Meant['does'], (name: string) => string>> = {
  sends: (name) => `This is the text of /${name}. Enter sends it.`,
  puts: (name) => `Enter puts the text of /${name} in the box.`,
  refills: () => 'Enter makes room: the model goes on from notes on the older messages.',
  pins: () => 'Enter pins this, and the model keeps it.',
  undoes: () => 'Enter takes back your last message, and what the model did after it.',
};

/** A SENTENCE as the state line behind Details has it, between others. */
const inLine = (sentence: string) => sentence.charAt(0).toLowerCase() + sentence.slice(1, -1);

/** Whether FIELD holds more than it shows: more lines, or a letter that is wider than it, as a long row of joined emoji is one. */
const holdsMore = (field: HTMLTextAreaElement) => field.scrollHeight > field.clientHeight + 1 || field.scrollWidth > field.clientWidth + 1;

/** A box that holds the command to undo, and nothing else. */
const JUST_UNDO = /^\/undo\s*$/;

/** None came back: one array, so a page with none runs nothing on each line of the log. */
const NONE_RETURNED: NonNullable<ComposerProps['returned']> = [];

/** Where the draft is kept across a reload. */
const DRAFT_KEY = 'exercise.composer.draft';

/** The draft a reload left, or none. */
function storedDraft(): string {
  try {
    return sessionStorage.getItem(DRAFT_KEY) ?? '';
  } catch {
    return '';
  }
}

/** Keep DRAFT for the next reload; an empty one is nothing to keep. */
function storeDraft(draft: string): void {
  try {
    if (draft === '') sessionStorage.removeItem(DRAFT_KEY);
    else sessionStorage.setItem(DRAFT_KEY, draft);
  } catch {
    // No session storage here: the draft lives as long as the page.
  }
}

/** Where the pictures of the draft are kept with it. */
const PICTURES_KEY = 'exercise.composer.pictures';

/** The pictures that a reload left, or none. */
function storedPictures(): readonly Named[] {
  try {
    return JSON.parse(sessionStorage.getItem(PICTURES_KEY) ?? '[]') as readonly Named[];
  } catch {
    return [];
  }
}

/** Keep PICTURES for the next reload; none is nothing to keep. */
function storePictures(pictures: readonly Named[]): void {
  try {
    if (pictures.length === 0) sessionStorage.removeItem(PICTURES_KEY);
    else sessionStorage.setItem(PICTURES_KEY, JSON.stringify(pictures.map(({ sha256, name }) => ({ sha256, name }))));
  } catch {
    // No session storage here: they live as long as the page, as the draft does.
  }
}

/** How long an upload may take, also a large picture on a slow line. Then the box says that it did not come, and the message can go without it. */
const UPLOAD_WITHIN_MS = 60_000;

/** How long a message waits for the pictures that are read back from the drive. Then the box says that they are missing, and it can go without them. */
const READ_BACK_WITHIN_MS = 5_000;

/** PICTURE's bytes from SOURCE, or why there are none by then. */
async function bytesOf(picture: Named, source: FileSource | undefined) {
  if (!source) return { kind: 'unreadable' } as const;
  const answer = await within(READ_BACK_WITHIN_MS, new AbortController(), (signal) => read(picture, source, signal)).catch(() => undefined);
  return answer ?? ({ kind: 'unreachable', why: 'the drive did not answer' } as const);
}

/** How long an armed cancel waits for its second Esc before it lets go. */
const CANCEL_ARMED_MS = 3_000;

export function Composer({ ref, state, link = 'live', phase, phases, dispatch, hint, upload, paths, slashCommands, tangents = false, tangent, foreground = false, nearTimeout = false, copying = false, proposal, phaseDocument, asked, answered, startable, unilateral = true, noMeditation, held, asks = false, playing = false, capturing = 'interview', scopes = true, returned = NONE_RETURNED, model, undo }: ComposerProps) {
  // The plain page draws the same box in fewer words.
  const { plain } = usePlain();
  // Ending a tangent (#608): the operator rules on each of its entries, keep by default, then closes it.
  const [closing, setClosing] = useState(false);
  const [rulings, setRulings] = useState<Readonly<Record<string, Disposition>>>({});
  // Kept in the tab's session storage (the app audit, finding 4), so "your draft is kept" holds across a reload; a
  // browser that keeps none keeps the draft for the page's life.
  const [draft, setDraft] = useState(storedDraft);
  useEffect(() => storeDraft(draft), [draft]);
  // The operator's attachments (#372): uploaded as they are added, named by digest on the next ask, cleared once taken.
  const [attached, setAttached] = useState<readonly Attached[]>([]);
  // Uploads still out: an ask waits for them, so a screenshot never rides the ask after the one it was meant for.
  const [uploading, setUploading] = useState(0);
  const picker = useRef<HTMLInputElement>(null);
  const urls = useRef(new Set<string>());
  useEffect(() => () => urls.current.forEach((url) => URL.revokeObjectURL(url)), []);
  // The operator's mark on the next ask: the scope answer (#453). It rides on that ask only, and clears once taken.
  const [scoping, setScoping] = useState(false);
  const [refusal, setRefusal] = useState<string | undefined>();
  // A refusal says why the last command was not taken; once the session's state moves, the state line says what it is now.
  useEffect(() => setRefusal(undefined), [state]);
  // Where a refill goes (the app audit, finding 1): '' stays in the phase, and is the default; a move is picked.
  const [to, setTo] = useState('');
  // The phase moved (#733): the refill stays again, and nothing else resets -- not the draft, the attachments or the
  // scope mark, which a remount per phase used to lose.
  useEffect(() => setTo(''), [phase]);
  // The moves a refill may name: the graph's from here, where the operator may move alone (#788); else none.
  const moves = unilateral ? phases.filter((p) => p !== phase) : [];
  // An ask out and not yet answered (the app audit, finding 9): a second Enter sends nothing until it is.
  const sending = useRef(false);
  // Ending cannot be taken back: the first press asks, a second one sends (#289) -- a second the person chose after
  // seeing the question, not the other half of a double click or a held key.
  const [ending, setEnding] = useState(false);
  const armedAt = useRef(0);
  const idle = state === 'awaiting' && link === 'live';
  // Not idle, it cannot be taken; idle again, it asks again. (A disabled button keeps its focus and is never blurred.)
  useEffect(() => {
    if (!idle) setEnding(false);
  }, [idle]);
  const running = state === 'turn' || state === 'capture' || state === 'ratify';
  // The served drive takes what is said while it works (log v53): the model reads it after the step in flight, or, the
  // turn over, it starts the next one.
  const steering = tangents && dispatch !== undefined && link === 'live' && (state === 'turn' || state === 'capture');
  // The pictures of what was sent that way, by its `steer` line: they come back with it.
  const handed = useRef(new Map<number, readonly Attached[]>());
  const [sent, setSent] = useState(0);
  // A picture that came back, or that the box had before the page was loaded again: the drive holds it, for the next ask
  // to name. The ask waits for it as it does for an upload, but not for good. One that cannot be read back is named in
  // the box, until something is sent or it is attached again.
  const source = useContext(FilesContext);
  const [reading, setReading] = useState(storedPictures);
  const [unshown, setUnshown] = useState<readonly Unshown[]>([]);
  const onTheWay = uploading > 0 || reading.length > 0;
  const readBack = async (named: readonly Named[]) => {
    const pictures = named.filter(({ sha256 }, at) => named.findIndex((one) => one.sha256 === sha256) === at);
    if (pictures.length === 0) return;
    const other = ({ sha256 }: Named) => pictures.every((picture) => picture.sha256 !== sha256);
    setReading((now) => [...now.filter(other), ...pictures]);
    const answers = await Promise.all(pictures.map((picture) => bytesOf(picture, source)));
    const here: Attached[] = [];
    const not: Unshown[] = [];
    for (const [at, { sha256, name }] of pictures.entries()) {
      const answer = answers[at]!;
      if (answer.kind === 'shown') {
        const url = URL.createObjectURL(new Blob([answer.bytes as Uint8Array<ArrayBuffer>], { type: 'image/png' }));
        urls.current.add(url);
        here.push({ sha256, name, url });
      } else not.push({ sha256, name, why: said(answer, { sha256 }), gone: answer.kind === 'not-found' });
    }
    setReading((now) => now.filter(other));
    setAttached((now) => [...now, ...here.filter(({ sha256 }) => now.every((a) => a.sha256 !== sha256))]);
    setUnshown((now) => [...now.filter(other), ...not]);
  };
  // The draft outlives the page, and so do its pictures.
  useEffect(() => void readBack(storedPictures()), []);
  useEffect(() => storePictures([...attached, ...reading, ...unshown]), [attached, reading, unshown]);
  // What came back unsent goes back in the box, ahead of what was typed since. The log says so a line at a time, so one
  // that comes back next goes after those that did just before it, which still head the box.
  const box = useRef(draft);
  box.current = draft;
  const head = useRef('');
  // What the plain page says of the box until the person writes on: why a text stands in it, or what became of one.
  const [note, setNote] = useState<string>();
  // The words of the last message that name no picture, though each ends as one does: until the person writes on.
  const [noFile, setNoFile] = useState<readonly string[]>([]);
  useEffect(() => {
    const back = returned.filter(({ steer, text, given }) => (given ? takeGiven(given.session, steer) : letGo(steer, text)));
    if (back.length === 0) return;
    const joined = (texts: readonly string[]) => asMessage(texts.filter((text) => text.trim() !== '').join('\n\n'));
    const before = head.current !== '' && `${box.current}\n\n`.startsWith(`${head.current}\n\n`) ? head.current : '';
    const rest = box.current.slice(before.length).replace(/^\n\n/, '');
    // Gone on with again, an earlier session gives back what it gave before, and the box may hold it since then.
    const missing = back.filter(({ text, given }) => !given || !inBox(rest, text)).map(({ text }) => text);
    if (missing.length > 0) {
      head.current = joined([before, ...missing]);
      setDraft(joined([head.current, rest]));
      if (back.some(({ given }) => !given)) setNote('This came back, because the model had not read it.');
    }
    const chips = back.flatMap(({ steer }) => handed.current.get(steer) ?? []);
    if (chips.length > 0) setAttached((now) => [...chips, ...now.filter((a) => !chips.some((b) => b.sha256 === a.sha256))]);
    // Of the others this page has no picture: an earlier session gave them back, or it was loaded since they were sent.
    const files = back.flatMap(({ steer, given, files = given?.files ?? [] }) => (handed.current.has(steer) ? [] : files));
    void readBack(files.map(({ sha256 }) => ({ sha256, name: RETURNED })));
  }, [returned, sent]);
  // Over a draft of the person's own, it is said which part came back: they may not remember it, and one Enter sends both.
  const given = returned.flatMap(({ text, given }) => (given ? [text] : []));
  const headed = headedByGiven(draft, given);
  // A picture of theirs may have come without words.
  const pictures = attached.filter(({ sha256 }) => returned.some((back) => back.given?.files.some((file) => file.sha256 === sha256))).length;
  // This session had the file of one that came back, so it is gone. Any other was attached in another session.
  const cameBack = returned.flatMap(({ given, files = given?.files ?? [] }) => files.map(({ sha256 }) => sha256));
  const lost = unshown.map(({ sha256, name, why, gone }) => ({ sha256, why, says: noPicture(!gone ? 'unread' : cameBack.includes(sha256) ? 'gone' : 'elsewhere', name === RETURNED ? undefined : name) }));

  const answer = (ack: Ack) => {
    if (ack.ok) return setRefusal(undefined);
    const refused = refusalOf(ack.refused);
    setRefusal(refused.known ? refused.label : `not taken: ${refused.label}`);
  };
  const run = (command: Command) => dispatch && void dispatch(command).then(answer);
  const refill = () => run(to !== '' && moves.includes(to) ? { kind: 'meditation', to } : { kind: 'meditation' });

  const open = tangent?.open;
  // Every entry the tangent has, ruled: keep unless the operator said otherwise.
  const dispositions = Object.fromEntries((open?.entries ?? []).map((e) => [e.id, rulings[e.id] ?? 'keep'])) as Record<string, Disposition>;
  const closeTangent = async () => {
    if (!dispatch || !open) return;
    const ack = await dispatch({ kind: 'close-tangent', dispositions });
    answer(ack);
    if (ack.ok) {
      setClosing(false);
      setRulings({});
    }
  };

  /** The person says yes to the model's own proposal. The model waits for a message, so it gets the one that a yes means. */
  const moveOn = async (call: string) => {
    if (!dispatch) return;
    const ack = await dispatch({ kind: 'ratify-phase', call, choice: noMeditation === undefined ? 'meditation' : 'keep' });
    answer(ack.ok ? await dispatch({ kind: 'steer', text: 'Go on.' }) : ack);
  };

  // Whenever the operator can type: an upload does not depend on what the session is doing (`POST /files`).
  const attachable = dispatch !== undefined && upload !== undefined && link === 'live' && state !== 'ended' && state !== 'connecting';
  const attach = async (files: readonly File[]) => {
    if (!attachable) return;
    setUploading((n) => n + files.length);
    let answers = true;
    for (const file of files) {
      try {
        // Where one had no answer, the next is not waited for.
        const taken: Uploaded | undefined = answers ? await within(UPLOAD_WITHIN_MS, new AbortController(), async (signal) => upload(new Uint8Array(await file.arrayBuffer()), signal)) : undefined;
        if (!taken?.ok) {
          answers = taken !== undefined;
          answer(taken ?? { ok: false, refused: 'upload-late' });
          continue;
        }
        const url = URL.createObjectURL(file);
        urls.current.add(url);
        const name = file.name || 'pasted image';
        setAttached((now) => (now.some((a) => a.sha256 === taken.sha256) ? now : [...now, { sha256: taken.sha256, name, url }]));
        // It is there for one that is missing, and for no other: two pasted pictures have one name.
        setUnshown((now) => now.filter((_, at) => at !== now.findIndex((lost) => lost.sha256 === taken.sha256 || lost.name === name)));
        setRefusal(undefined);
      } finally {
        setUploading((n) => n - 1);
      }
    }
  };
  /** Take the chips whose digests are DIGESTS off the composer, and let their pictures go. */
  const detach = (digests: readonly string[]) =>
    setAttached((now) => {
      for (const gone of now.filter((a) => digests.includes(a.sha256))) {
        URL.revokeObjectURL(gone.url);
        urls.current.delete(gone.url);
      }
      return now.filter((a) => !digests.includes(a.sha256));
    });
  const onPaste = (e: ClipboardEvent<HTMLTextAreaElement>) => {
    const images = [...e.clipboardData.files].filter((f) => f.type.startsWith('image/'));
    if (images.length === 0 || !attachable) return;
    e.preventDefault();
    void attach(images);
  };
  const onDrop = (e: DragEvent<HTMLFormElement>) => {
    if (!attachable || e.dataTransfer.files.length === 0) return;
    e.preventDefault();
    void attach([...e.dataTransfer.files]);
  };
  const end = (e: MouseEvent<HTMLButtonElement>) => {
    if (!ending) {
      armedAt.current = performance.now();
      return setEnding(true);
    }
    // The second click of a double click, or a press before the question could be read, is not an answer.
    if (e.detail > 1 || performance.now() - armedAt.current < CONFIRM_AFTER_MS) return;
    setEnding(false);
    run({ kind: 'end' });
  };

  // The plain page takes what is typed before the session is there, also when it cannot connect, and keeps it.
  const typeable = state !== 'ended' && (plain || state !== 'connecting');
  // A command for the shell, which the served drive runs in the project folder, whatever the session is doing.
  const shell = tangents && dispatch !== undefined && isCommand(draft);
  const runnable = shell && typeable && state !== 'connecting' && link === 'live' && draft.slice(1).trim() !== '';
  // The drive took what the box held, and what was typed while it was out stays. The box is drawn at once: a letter that
  // came before a later drawing would be read off a box that still held the rest, and bring it back.
  const taken = () =>
    flushSync(() => {
      setDraft((now) => (now.startsWith(draft) ? now.slice(draft.length) : now));
      setNote(undefined);
      setNoFile([]);
    });
  const runInShell = async () => {
    if (!dispatch || !runnable || sending.current) return;
    sending.current = true;
    const ack = await dispatch({ kind: 'shell', command: draft.slice(1).trim() }).finally(() => {
      sending.current = false;
    });
    answer(ack);
    if (ack.ok) taken();
  };

  const send = async (e?: FormEvent) => {
    e?.preventDefault();
    if (shell) return runInShell();
    if (!dispatch || !(idle || steering) || draft.trim() === '' || onTheWay || sending.current) return;
    // The second half of a double click or a double press, before the text that the first one put here could be read.
    if (slash.justPut(draft, CONFIRM_AFTER_MS)) return;
    if (draft.startsWith('/')) {
      sending.current = true;
      const does = await slash.meaning(draft).finally(() => {
        sending.current = false;
      });
      // What was typed on meanwhile is another message.
      if (box.current !== draft) return;
      if (does) return does();
    }
    const text = draft.trim();
    const files = attached.map((a) => a.sha256);
    const named = files.length > 0 ? { files } : {};
    sending.current = true;
    let ack: Ack;
    try {
      ack = await dispatch(steering ? { kind: 'steer', text, ...named } : { kind: 'ask', text, ...(scoping ? { scoping: true as const } : {}), ...named });
    } finally {
      sending.current = false;
    }
    answer(ack);
    if (ack.ok) {
      taken();
      setUnshown([]);
      setScoping(false);
      const words = ack.answer?.['no_such_file'];
      if (Array.isArray(words)) setNoFile(words.filter((word) => typeof word === 'string'));
      // Only what this ask named: a chip added while it was out rides the next one.
      const steer = ack.answer?.['steer'];
      if (typeof steer === 'number') {
        // Held, it may come back: its pictures are kept until then.
        hold(steer, text);
        handed.current.set(steer, attached);
        setAttached((now) => now.filter((a) => !files.includes(a.sha256)));
        setSent((n) => n + 1);
      } else detach(files);
    }
  };

  // The list at the box (`useCompletion.ts`): `@` begins a file's name, whose path then stands in the message, and `/` in
  // an empty box a command (`slash.ts`), whose text then does. The caret goes after what was put there.
  const input = useRef<HTMLTextAreaElement>(null);
  // The box is as tall as its text, up to a part of the window (composer.css), so that a person sees what they send,
  // whoever wrote it; and where it holds more than it shows, it says so. A height that they dragged it to stands until the
  // text needs more.
  const [hides, setHides] = useState(false);
  const height = useRef('');
  useLayoutEffect(() => {
    const field = input.current;
    if (!field) return;
    if (field.style.height === height.current) field.style.height = height.current = '';
    if (field.scrollHeight > field.clientHeight) field.style.height = height.current = `${field.scrollHeight}px`;
    setHides(holdsMore(field));
    // Each of the two pages has a field of its own.
  }, [draft, plain]);
  useEffect(() => {
    const field = input.current;
    if (!field) return;
    const watch = new ResizeObserver(() => setHides(holdsMore(field)));
    watch.observe(field);
    return () => watch.disconnect();
  }, [plain]);
  const slash = useSlash({
    read: slashCommands,
    put: (text) => {
      if (!input.current) return;
      setRefusal(undefined);
      putIn(input.current, 0, input.current.value.length, text);
    },
    refill: () => {
      // As the button, which cannot be pressed now.
      if (!idle) return answer({ ok: false, refused: 'in-flight' });
      setDraft('');
      refill();
    },
    pin: async (text) => {
      if (!dispatch) return;
      sending.current = true;
      const ack = await dispatch({ kind: 'pin', text }).finally(() => {
        sending.current = false;
      });
      answer(ack);
      if (!ack.ok) return;
      taken();
      setNote('It is pinned. The model gets it with your next message, and keeps it.');
    },
    undo: () => void takeBack(),
    refuse: (why) => setRefusal(`not taken: ${why}`),
  });
  const list = useCompletion({
    input,
    find:
      typeable && link === 'live'
        ? async (word, signal) => {
            if (word.sign === '/') return slash.find(word.typed, signal);
            const found = await paths?.(word.typed, signal);
            return found && foundPaths(found);
          }
        : undefined,
    take: ({ folder = '', name }, word) => {
      if (word.sign === '/') return slash.take(name);
      if (!input.current) return;
      const path = pathFor(input.current.value, word, folder + name);
      putIn(input.current, word.from, path.to, path.text);
    },
    send: () => void send(),
    // In a command `@` may begin more than a file's name, as in `npm add @scope/name`: there, as in a shell, Tab
    // completes and Enter runs what is typed.
    enterTakes: !shell,
  });
  // What an undo put in the box last.
  const undid = useRef<Undoable>(undefined);
  // What the drive asks the person before it takes the last turn back; and whether it is at it.
  const [asking, setAsking] = useState<{ readonly first: AsksFirst; readonly ran: boolean; readonly opened: boolean }>();
  const [taking, setTaking] = useState(false);
  // Another turn is the last one now, or one runs: the question is over.
  const lastNow = useRef(undo?.last);
  lastNow.current = undo?.last;
  useEffect(() => {
    if (!taking) setAsking(undefined);
  }, [state, undo?.last]);
  /**
   * Take the last turn back (#1180). What the person had said in it is in the box then, so that they can change it and send it
   * again. What an undo before this one put there goes, unless they have changed it. The line of its turn has it still. The
   * drive may ask first what is to become of the FILES, and does nothing until they have said it.
   */
  const takeBack = async (files?: 'back' | 'leave') => {
    if (!dispatch || sending.current) return;
    if (!idle) return state === 'turn' ? setRefusal('not taken: the model still works. Stop it first') : answer({ ok: false, refused: 'in-flight' });
    if (!undo) return answer({ ok: false, refused: 'nothing-to-undo' });
    sending.current = true;
    setTaking(true);
    const typed = box.current;
    const ack = await dispatch({ kind: 'undo', turn: undo.turn, ...(files !== undefined ? { files } : {}) }).finally(() => {
      sending.current = false;
      setTaking(false);
    });
    if (!ack.ok && ack.asks) {
      setRefusal(undefined);
      // The keyboard goes to the question, unless they write on: a space would answer it.
      if (lastNow.current === undo.last) setAsking({ first: ack.asks, ran: undo.ran, opened: box.current === typed });
      return;
    }
    setAsking(undefined);
    answer(ack);
    if (!ack.ok) return;
    const before = undid.current;
    const untouched = before !== undefined && box.current === asMessage(before.text);
    if (untouched) {
      const pictures = before.files.map(({ sha256 }) => sha256);
      detach(pictures);
      setUnshown((now) => now.filter(({ sha256 }) => !pictures.includes(sha256)));
    }
    const rest = untouched || JUST_UNDO.test(box.current) ? '' : box.current;
    if (rest !== box.current || !inBox(rest, undo.text)) setDraft(asMessage([undo.text, rest].filter((part) => part.trim() !== '').join('\n\n')));
    void readBack(undo.files.map(({ sha256 }) => ({ sha256, name: RETURNED })));
    undid.current = undo;
    setNote('The model no longer has this. You can change it and send it.');
    focus.bring();
  };
  const undoing = asking ? (
    <UndoQuestion
      {...asking}
      out={taking}
      onUndo={(files) => void takeBack(files)}
      onCancel={() => {
        setAsking(undefined);
        if (JUST_UNDO.test(box.current)) setDraft('');
        focus.bring();
      }}
    />
  ) : null;
  const listId = useId();
  useImperativeHandle(ref, () => ({
    undo: () => takeBack(),
    put: (text, files) => {
      if (!inBox(box.current, text)) setDraft(asMessage([text, box.current].filter((part) => part.trim() !== '').join('\n\n')));
      void readBack(files.map(({ sha256 }) => ({ sha256, name: RETURNED })));
      focus.bring();
    },
  }));
  const focus = useKeptFocus(input, plain && typeable);
  // The plain page opens with the cursor in its box, unless the person is somewhere else on it.
  useEffect(() => {
    if (plain && typeable && document.activeElement === document.body) input.current?.focus({ preventScroll: true });
  }, [typeable]);

  const onKey = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (list.key(e) || !sends(e)) return;
    // A held Enter repeats: the press that took a path sends nothing after it. Nor does the second press of a button.
    if (e.repeat || focus.justBrought()) return e.preventDefault();
    void send(e);
  };

  // Esc, from anywhere on the page, arms a cancel of the running turn, and a second one sends it (the app audit's page
  // walk, F5): a cancel throws the turn away, so it asks first, as end does (#289). Out of a turn, it disarms.
  const [cancelling, setCancelling] = useState(false);
  const cancelArmedAt = useRef(0);
  useEffect(() => {
    if (!running) setCancelling(false);
  }, [running]);
  // Armed, it lets go after a few seconds, on any other key, or on a click: an Esc meant for something else is never
  // the first half of a cancel minutes later.
  useEffect(() => {
    if (!cancelling) return;
    const disarm = () => setCancelling(false);
    const timer = setTimeout(disarm, CANCEL_ARMED_MS);
    const other = (e: globalThis.KeyboardEvent) => {
      if (e.key !== 'Escape') disarm();
    };
    document.addEventListener('keydown', other);
    document.addEventListener('pointerdown', disarm);
    return () => {
      clearTimeout(timer);
      document.removeEventListener('keydown', other);
      document.removeEventListener('pointerdown', disarm);
    };
  }, [cancelling]);
  useEffect(() => {
    if (!running || !dispatch) return;
    const escape = (e: globalThis.KeyboardEvent) => {
      // An open dialog's Esc closes the dialog, and is no answer here.
      if (e.key !== 'Escape' || composes(e) || e.defaultPrevented || document.querySelector('dialog[open]')) return;
      if (!cancelling) {
        cancelArmedAt.current = performance.now();
        return setCancelling(true);
      }
      if (performance.now() - cancelArmedAt.current < CONFIRM_AFTER_MS) return;
      setCancelling(false);
      void dispatch({ kind: 'cancel' }).then(answer);
    };
    document.addEventListener('keydown', escape);
    return () => document.removeEventListener('keydown', escape);
  });

  // "/" outside a text field takes the focus to the ask box (F18): in a long session it is hundreds of tab stops away.
  useEffect(() => {
    const slash = (e: globalThis.KeyboardEvent) => {
      if (e.key !== '/' || e.metaKey || e.ctrlKey || e.altKey || e.defaultPrevented) return;
      const at = e.target instanceof HTMLElement ? e.target : undefined;
      if (at && (at.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(at.tagName))) return;
      if (!input.current || input.current.disabled) return;
      e.preventDefault();
      input.current.focus();
    };
    document.addEventListener('keydown', slash);
    return () => document.removeEventListener('keydown', slash);
  }, []);

  /** What the text field is on either page. */
  const field = {
    ref: input,
    value: draft,
    onChange: (e: ChangeEvent<HTMLTextAreaElement>) => {
      setDraft(e.target.value);
      setNote(undefined);
      setNoFile([]);
      // Why something else was not taken must not hide that Enter runs this.
      if (isCommand(e.target.value)) setRefusal(undefined);
      list.typed();
    },
    onSelect: list.moved,
    onBlur: list.left,
    onKeyDown: onKey,
    onPaste,
    // Once the session is over, what was typed can still be read and copied from the plain page.
    ...(plain ? { readOnly: !typeable } : { disabled: !typeable }),
    'aria-label': shell ? 'your command for the shell' : 'your ask',
    // A text field, until its list is open: then a combobox, whose marked choice a screen reader says.
    ...(list.choices.length > 0
      ? { role: 'combobox', 'aria-expanded': true, 'aria-haspopup': 'listbox' as const, 'aria-autocomplete': 'list' as const, 'aria-controls': listId, 'aria-activedescendant': `${listId}-${list.active}` }
      : {}),
  };
  /** The operator's screenshot (#372): picked, pasted or dropped, sent to the drive now, named by the ask. */
  const picking = (
    <input
      ref={picker}
      type="file"
      accept="image/png"
      multiple
      hidden
      aria-label="attach a PNG"
      onChange={(e) => {
        const files = [...(e.target.files ?? [])];
        e.target.value = '';
        void attach(files);
      }}
    />
  );

  const command = slash.onEnter(draft);
  if (plain) {
    const words = () => {
      if (state === 'ended') return 'This session has ended. You can still copy what you typed.';
      if (link !== 'live') return draft.trim() === '' ? undefined : 'What you typed is kept.';
      if (taking) return 'Undoing the turn…';
      if (cancelling) return 'Press Esc again to stop.';
      if (list.found && list.choices.length > 0) return shell ? 'Tab takes the path. Enter runs the command. Esc closes the list.' : 'Enter takes it. Esc closes the list.';
      if (refusal !== undefined) return asSentence(refusal);
      if (shell) return 'Enter runs this in the project folder.';
      if (command) return PLAINLY[command.does](command.name);
      if (note !== undefined) return note;
      if (noFile.length > 0) return noSuchFile(noFile);
      if (headed) return 'The first part is from the earlier session, and the model does not have it.';
      if (allGiven(draft, given)) return 'This is from the earlier session, and the model does not have it.';
      return pictures > 0 ? picturesGiven(pictures) : undefined;
    };
    const says = (
      <p className="ex-box__says" role="status">
        {[words(), hides ? 'The box holds more than it shows.' : undefined].filter((part) => part !== undefined).join(' ')}
      </p>
    );
    return (
      <form
        className="ex-box"
        onSubmit={send}
        onDragOver={(e) => attachable && e.dataTransfer.types.includes('Files') && e.preventDefault()}
        onDrop={onDrop}
        data-state={state}
        data-shell={shell || undefined}
      >
        {undoing}
        {held && dispatch ? <HeldQuestion unaddressed={held.unaddressed} idle={idle} onAnyway={() => run({ kind: 'refill-anyway' })} /> : null}
        {proposal && dispatch ? <PhaseQuestion to={proposal.to} reason={proposal.reason} idle={idle} onYes={() => void moveOn(proposal.call)} onNotYet={() => run({ kind: 'ratify-phase', call: proposal.call, choice: 'stay' })} /> : null}
        {tangents && open ? (
          <TangentOpen
            id={open.id}
            entries={open.entries}
            rulings={rulings}
            onRule={(entry, ruling) => setRulings((now) => ({ ...now, [entry]: ruling }))}
            closing={closing}
            onClosing={setClosing}
            idle={idle && dispatch !== undefined}
            onEnd={() => void closeTangent()}
          />
        ) : null}
        {playing || (state === 'ended' && draft === '') ? (
          <p className="ex-between">
            <span>{playing ? 'This is a recording. It plays by itself.' : 'This session has ended.'}</span>
          </p>
        ) : (
          <div className="ex-box__field">
            {attached.length > 0 ? (
              <ul className="ex-box__files" aria-label="goes with your message">
                {attached.map((a) => (
                  <li key={a.sha256} data-sha256={a.sha256}>
                    <img src={a.url} alt={a.name} />
                    <button type="button" aria-label={`remove ${a.name}`} title={`remove ${a.name}`} onClick={() => detach([a.sha256])}>
                      ×
                    </button>
                  </li>
                ))}
              </ul>
            ) : null}
            {lost.map(({ sha256, why, says }) => (
              <p key={sha256} className="ex-mark" data-lost="" title={why}>
                {says}
              </p>
            ))}
            {list.found ? <Choices id={listId} found={list.found} active={list.active} onPick={list.pick} /> : null}
            <textarea
              {...field}
              className="ex-box__input"
              // While a question waits, the drive holds a message until that is answered, and takes none before a rebuild that waits.
              placeholder={held ? 'Answer the question first' : asks && steering ? 'The model gets what you say here after your answer' : steering ? 'Say something while it works' : state === 'turn' ? '' : 'Ask for something'}
              rows={1}
            />
            {/* It has a row of its own. What it says of a connection that is down comes by itself, and stands between the
                buttons instead: there it moves nothing. */}
            {link === 'live' ? says : null}
            <div className="ex-box__bar">
              {upload ? (
                <>
                  {picking}
                  <Round field={input} type="button" shape="attach" label="Attach a picture" title="Attach a PNG picture: or paste or drop one here" disabled={!attachable} onClick={() => picker.current?.click()} />
                </>
              ) : null}
              {link === 'live' ? <span className="ex-box__space" /> : says}
              {model}
              {/* Each of the two has a place of its own, also while it is away. In one place they would change under the pointer,
                  and whoever clicks twice, fast or slowly, would stop what they just sent, or send again what they just stopped. */}
              <span className="ex-box__stop" {...press(undefined, input)}>{state === 'turn' ? <Round field={input} type="button" shape="stop" label="Stop" title="Stop the model: or press Esc twice" disabled={!dispatch} onClick={() => run({ kind: 'cancel' })} /> : null}</span>
              <Round
                field={input}
                type="submit"
                shape="send"
                label={shell ? 'Run' : 'Send'}
                title={shell ? 'Run it in the project folder' : onTheWay ? 'The picture is still on its way' : steering ? 'Send: the model gets it after the step that it is on' : 'Send'}
                disabled={shell ? !runnable : !(idle || steering) || !dispatch || draft.trim() === '' || onTheWay}
              />
            </div>
          </div>
        )}
      </form>
    );
  }

  return (
    <form
      className="ex-panel ex-composer"
      onSubmit={send}
      onDragOver={(e) => attachable && e.dataTransfer.types.includes('Files') && e.preventDefault()}
      onDrop={onDrop}
      data-state={state}
      data-link={link}
      data-shell={shell || undefined}
    >
      {undoing}
      {/* A meditation held for the operator (#150's gate): the reconcile left their changes unaddressed, so no refill yet. */}
      {held && dispatch ? (
        <section className="ex-composer__held" aria-label="the meditation is held for you">
          <span className="ex-composer__label">the meditation is held: the reconcile left your changes unaddressed</span>
          <ul className="ex-composer__held-list">
            {held.unaddressed.map((entry) => (
              <li key={entry.id} className="ex-composer__held-entry">{`${entry.id} · ${entry.text}`}</li>
            ))}
          </ul>
          <span className="ex-composer__held-actions">
            <span className="ex-composer__held-else">or edit or flag those entries, or declare the refill again</span>
            <button type="button" disabled={!idle} title="refill now, carrying the changes as they stand" onClick={() => run({ kind: 'refill-anyway' })}>
              refill anyway
            </button>
          </span>
        </section>
      ) : null}
      {/* The phase control (#789): the phase in force, its moves and ground rules, and both keys (#788) -- the operator's
          ruling on the model's proposal, with its evidence, and the operator's own proposal or move -- the move only where
          `operator_unilateral` allows it. */}
      {phaseDocument || startable || (proposal && dispatch) ? (
        <Phases
          phase={phase}
          moves={(phaseDocument?.transitions ?? []).filter((move): move is PhaseMove => move.kind === 'suggested' || move.kind === 'allowed')}
          {...(phaseDocument ? { groundRules: phaseDocument.groundRules } : {})}
          {...(proposal && dispatch ? { proposal } : {})}
          {...(proposal?.evidence ? { evidence: proposal.evidence } : {})}
          {...(asked ? { asked } : {})}
          {...(answered ? { answered } : {})}
          {...(noMeditation !== undefined ? { noMeditation } : {})}
          {...(startable && dispatch ? { start: { library: startable } } : {})}
          unilateral={unilateral}
          idle={idle}
          {...(dispatch
            ? {
                onRule: (choice: PhaseChoice) => proposal && void run({ kind: 'ratify-phase', call: proposal.call, choice }),
                onPropose: (to: string) => run({ kind: 'propose-phase', to }),
                onMove: (to: string, how: Exclude<PhaseChoice, 'stay'>) => run({ kind: 'move-phase', to, meditate: how === 'meditation' }),
                onStart: (start: string) => run({ kind: 'start-phase', phase: start }),
              }
            : {})}
        />
      ) : null}
      {tangents && open && closing ? (
        <fieldset className="ex-composer__tangent" aria-label={`end tangent ${open.id}`}>
          <legend>
            end tangent {open.id}: the trunk returns to where it opened; rule on what it learned
          </legend>
          {open.entries.length === 0 ? <p className="ex-composer__tangent-none">it learned nothing: closing only rolls the trunk back</p> : null}
          <ul>
            {open.entries.map((e) => (
              <li key={e.id} data-entry={e.id}>
                <span className="ex-composer__tangent-entry">{e.text}</span>
                <Segments name={`tangent-${e.id}`} label={`what to do with ${e.text}`} options={DISPOSITIONS} value={dispositions[e.id]!} onPick={(next) => setRulings((now) => ({ ...now, [e.id]: next }))} />
              </li>
            ))}
          </ul>
          <span className="ex-composer__tangent-actions">
            <button type="button" disabled={!idle} onClick={() => void closeTangent()}>
              close tangent
            </button>
            <button type="button" onClick={() => setClosing(false)}>
              not yet
            </button>
          </span>
        </fieldset>
      ) : null}
      {attached.length > 0 ? (
        <ul className="ex-composer__files" aria-label="attached to this ask">
          {attached.map((a) => (
            <li key={a.sha256} className="ex-composer__file" data-sha256={a.sha256}>
              <img src={a.url} alt={a.name} />
              <button type="button" aria-label={`remove ${a.name}`} title={`remove ${a.name}`} onClick={() => detach([a.sha256])}>
                ×
              </button>
            </li>
          ))}
        </ul>
      ) : null}
      {lost.length > 0 ? (
        <ul className="ex-composer__unshown" aria-label="pictures that did not come back">
          {lost.map(({ sha256, why, says }) => (
            <li key={sha256} title={why}>
              {says}
            </li>
          ))}
        </ul>
      ) : null}
      {list.found ? <Choices id={listId} found={list.found} active={list.active} onPick={list.pick} /> : null}
      <textarea {...field} className="ex-composer__input" placeholder={idle ? (scoping ? 'The scope answer…' : 'Ask…') : steering ? 'Say something while it works…' : ''} rows={2} />
      <div className="ex-composer__bar">
        <span className="ex-composer__state" role="status">
          {link === 'reconnecting'
            ? 'reconnecting to the drive · your draft is kept'
            : link === 'lost'
              ? 'the connection to the drive is lost · your draft is kept'
              : cancelling
                ? 'cancel the turn? esc again'
                : taking
                  ? 'undoing the turn…'
                  : list.found && list.choices.length > 0
                    ? shell
                      ? SHELL_LIST_LINE
                      : list.found.keys
                    : (refusal ?? (shell ? SHELL_LINE : command && STATED[command.does](command.name)) ?? (state === 'capture' ? captureLine(capturing, steering) : copying ? COPYING_LINE : steering ? STEER_LINE : STATE_LINE[state]))}
          {headed ? ' · the first part is from the earlier session, and the model does not have it' : null}
          {pictures > 0 && !headed && !allGiven(draft, given) ? ` · ${inLine(picturesGiven(pictures))}` : null}
          {noFile.length > 0 ? ` · ${inLine(noSuchFile(noFile))}` : null}
          {hides ? ' · the box holds more than it shows' : null}
        </span>
        <span className="ex-composer__spacer" />
        {/* As `diet` takes it: only while awaiting. Leaving the button, or the composer leaving idle, disarms it. */}
        <button
          type="button"
          className="ex-composer__end"
          data-armed={ending || undefined}
          disabled={!idle || !dispatch}
          onClick={end}
          // A held Enter repeats; a repeat is not a second answer.
          onKeyDown={(e) => e.repeat && e.preventDefault()}
          onBlur={() => setEnding(false)}
        >
          {ending ? 'end the session?' : 'end'}
        </button>
        <span className="ex-composer__phase">
          <span className="ex-composer__label">phase</span> {phase || (phases.length === 0 ? 'not declared' : 'not said')}
        </span>
        <span className="ex-composer__meditation">
          {/* The moves the graph allows from here (#563); with none -- no graph, or the last phase -- a refill names no phase. */}
          {moves.length > 0 ? (
            <>
              <span className="ex-composer__label" aria-hidden="true">move to</span>
              <select aria-label="move to" value={to} onChange={(e) => setTo(e.target.value)} disabled={!idle}>
                <option value="">stay in {phase || 'this phase'}</option>
                {moves.map((p) => (
                  <option key={p}>{p}</option>
                ))}
              </select>
            </>
          ) : null}
          <button type="button" disabled={!idle || !dispatch} onClick={refill}>
            refill
          </button>
        </span>
        {tangents && tangent ? (
          open ? (
            <button type="button" className="ex-composer__tangent-toggle" aria-pressed={closing} disabled={!idle || !dispatch} title={`end tangent ${open.id}: rule on its entries, and roll the trunk back to where it opened`} onClick={() => setClosing(!closing)}>
              end tangent…
            </button>
          ) : (
            <button
              type="button"
              className="ex-composer__tangent-toggle"
              disabled={!idle || !dispatch}
              title="open a tangent: what the session learns until you end it is yours to keep, drop or park, and the trunk returns to here"
              onClick={() => run({ kind: 'open-tangent', id: tangent.next })}
            >
              open tangent
            </button>
          )
        ) : null}
        {upload ? (
          <>
            {picking}
            <button type="button" className="ex-composer__attach" disabled={!attachable} title="attach a PNG: or paste or drop one here" onClick={() => picker.current?.click()}>
              attach
            </button>
          </>
        ) : null}
        {running && foreground ? (
          <button
            type="button"
            className="ex-composer__background"
            data-urgent={nearTimeout ? '' : undefined}
            disabled={!dispatch || link !== 'live'}
            title={
              nearTimeout
                ? 'the running command is near its timeout: move it to the background and it keeps running; leave it and the timeout stops it'
                : 'move the running command to the background: it keeps running, its output is kept, and the turn goes on'
            }
            onClick={() => run({ kind: 'background' })}
          >
            {nearTimeout ? 'move to background?' : 'move to background'}
          </button>
        ) : null}
        {/* All three are always rendered, the inapplicable ones hidden (#766): a reference taken to one outlives a turn. */}
        <button type="button" className="ex-composer__cancel" hidden={!running} disabled={!dispatch} onClick={() => run({ kind: 'cancel' })}>
          cancel
        </button>
        {/* The operator's mark (#453): this ask is the scope answer, whose settled turn warrants the interview fork. */}
        <button
          type="button"
          className="ex-composer__scope"
          hidden={running || !scopes}
          aria-pressed={scoping}
          disabled={!idle || !dispatch}
          title="mark this ask the scope answer: its turn warrants the interview fork"
          onClick={() => setScoping(!scoping)}
        >
          scope answer
        </button>
        <button
          type="submit"
          className="ex-composer__send"
          hidden={running && !steering && !shell}
          disabled={shell ? !runnable : !(idle || steering) || !dispatch || draft.trim() === '' || onTheWay}
          title={shell ? 'it runs in the project folder, under what the model’s own commands run under' : onTheWay ? 'waiting for the attachment to reach the drive' : steering ? (state === 'turn' ? 'the model reads it after the step it is on, and nothing is stopped' : 'it starts the next turn when this settles') : undefined}
        >
          {shell ? 'run' : steering ? (state === 'turn' ? 'send after this step' : 'send next') : scoping ? 'send as scope answer' : 'send'}
        </button>
      </div>
      {hint ? <p className="ex-composer__hint">{hint}</p> : null}
    </form>
  );
}
