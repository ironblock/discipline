/**
 * The fold: a session's log in, what the surface draws out.
 *
 * This is the only place a drive event becomes something a component can
 * render, and the type says so: every node is `Folded`, a brand declared
 * here and never exported, so a component cannot be handed a node that did
 * not come from the log -- a story included. The log is `diet`'s (`log.ts`):
 * a node's `id` is the `seq` of the line it began at, the identifier the log
 * issues, and every reference between nodes is one. Each node also carries `from`,
 * the log positions it was folded from, which is what the inspector shows
 * when you ask where a number came from, and `needs`, the steps of #117 the
 * node waits on, which is what the gaps overlay outlines.
 */

import type { Approval, Authority, FailReason, FileRef, ForkLane, ForkOutcome, IsolationWord, Lane, LineOf, LogLine, McpServer, Need, NetworkWord, Open, Patch, PatchOp, MeditationReason, SettleReason, TakenBack, Timings, Tool, ToolOutcome, ToolRefusal, Usage } from '../drive/log.ts';
import { BACKGROUND_OUTPUT_MOST, OUTPUT_FILE_MOST, heldAndTakenBack, holding, needsOf } from '../drive/log.ts';
import { receiptOf } from './receipt.ts';
import type { Receipt } from './receipt.ts';
import { respelled } from '../drive/spelling.ts';

declare const folded: unique symbol;

/** A node the fold made. Only this module can make one. */
export type Folded<T> = T & { readonly [folded]: true };

interface Provenance {
  /** Log positions this node was folded from. */
  readonly from: readonly number[];
  /** Steps of #117 the node waits on: what `diet` cannot emit yet. */
  readonly needs: readonly Need[];
}

export interface SystemNode extends Provenance {
  readonly kind: 'system';
  readonly id: string;
  readonly text: string;
  readonly tokens?: number;
  /** Set when this system prompt is a render of working memory: the frame it was rendered with. */
  readonly render?: string;
  /**
   * Set when the render rode in a user message after the head, which stays as the session sent it (log v7's meditation
   * `placement`, #597): `text` is that message.
   */
  readonly placement?: 'message';
}

export interface UserNode extends Provenance {
  readonly kind: 'user';
  readonly id: string;
  readonly turn: number;
  readonly text: string;
  /** Its `ask` line (#1021): what the operator keeps a span of. */
  readonly logged: LoggedText;
  /** What the ask cost: the next trunk request's prefill, new and reused. */
  readonly prefill?: { readonly fresh: number; readonly cached: number };
  /** Session time it finished: when it was asked. */
  readonly endedAt: number;
  /**
   * Not in what the model reads from here on (#289): its turn failed or timed out before any step finished, or was
   * cancelled before anything was said -- a failed or timed-out turn keeps its ask and every finished step on the trunk
   * and loses only its last request (#541); a cancelled one keeps its ask, its steps and what it had said (#575). The fact
   * is the log's `turn.settled`, and this is its word. A capped turn is `failed` (#290). `refused` is of a message that
   * joined a turn: no answer had followed it when the server refused a request that held it, and the turn stays without it
   * (log v56, #1200).
   */
  readonly outOfContext?: OffTrunk;
  /**
   * Forks' patches delivered after this ask (log v7's `delivered`, the fork delivery lever): the note the model was
   * sent at the tail of the turn's first request, and its framing. Folded, not yet drawn.
   */
  readonly delivered?: { readonly framing: string; readonly text: string };
  /**
   * Archived items recalled after this ask (log v7's `recalled`, #566): the note the model was sent after the ask,
   * and how it matched. Folded, not yet drawn.
   */
  readonly recalled?: { readonly recall: string; readonly text: string };
  /**
   * The harness's notices on this ask (log v7's `notice`): the operator's pins, ended background commands (#614), and
   * whatever else the model was told with it, in the order it was.
   */
  readonly noticed?: string;
  /** The commands of the person's own whose output the model was sent with this message, each by its `shell` line. */
  readonly ran?: readonly { readonly id: string; readonly command: string }[];
  /** Self-capture's reminder after this ask (log v7's `reminded`, #619): a note the model was sent, the harness's words. */
  readonly reminded?: string;
  /** A phase's ground rules on this ask (log v8's `phase.noted`, #787): the phase entered with no meditation, first among the notes. */
  readonly phaseNoted?: string;
  /** The files the operator attached to the ask (log v5's `ask.files`, #372): read by digest, never by path. */
  readonly files?: readonly FileRef[];
  /** The model did not get the pictures among them: the server refused them, and said this (log v60). Empty where it said nothing that can be read. */
  readonly unseen?: string;
  /** The same of the pictures from before it. Another model had seen them, or an earlier session has them. */
  readonly olderUnseen?: string;
  /** The operator marked it the scope answer (the `ask` line's `scoping`, log v5, #453): its turn warrants the interview fork. */
  readonly scoping?: true;
  /** The operator sent it while the turn ran (log v53's `steered`): it stands where the model read it, and begins no turn. */
  readonly steered?: true;
}

/** What the operator said while a turn ran and no request has carried yet (log v53): named by its `steer` line. */
export interface Waiting extends Provenance {
  readonly steer: number;
  readonly text: string;
  readonly files?: readonly FileRef[];
}

export type Progress = 'prefill' | 'streaming' | 'done' | 'cancelled' | 'failed';

/** What leaves a turn, or a message that joined one, off the trunk: the settle words that do, or one of the page's own. */
export type OffTrunk = (typeof SHORT)[number] | 'rolled-back' | 'refused';

/** How a turn ends short of an answer, as its `turn.settled` says it. */
const SHORT = ['cancelled', 'failed', 'timeout', 'api_cap', 'stopped', 'summary_failed'] as const;
const endedShort = (reason: string): reason is (typeof SHORT)[number] => (SHORT as readonly string[]).includes(reason);

/**
 * Why a generation stopped: the response's `finish_reason` as llama.cpp spells it, `cancelled` for a stopped call, or
 * `cut` for one that a log which is over leaves without an end.
 */
export type Stop = Open<'stop' | 'tool_calls' | 'length' | 'cancelled' | 'cut'>;

export interface Generation {
  readonly progress: Progress;
  readonly reasoning: string;
  readonly text: string;
  readonly stop?: Stop;
  /** Its response hit the output cap (the log's `capped`): what it wrote is not an answer (#290). */
  readonly capped?: true;
  readonly slot: number;
  readonly startedAt: number;
  /** Where its tool calls began in what it wrote (the response's `calls_from`): what came before is its text's. */
  readonly callsFrom?: { readonly predicted_n?: number; readonly predicted_ms: number };
  /** Session time it began writing: its first token. Absent while it reads. */
  readonly writingSince?: number;
  /** Session time of the last sign of life: the request, the latest delta, the response. */
  readonly lastActivityAt: number;
  /** Session time it finished -- its response, or its failure; absent while it runs. */
  readonly endedAt?: number;
  readonly timings?: Timings;
  /** The server's own token counts, on a dialect that reports no `timings`. */
  readonly usage?: Usage;
  /** Request to response, wall clock. */
  readonly wallMs?: number;
  /** Why no response will come: the request failed. */
  readonly failure?: {
    readonly reason: FailReason;
    readonly message: string;
    /** An overflow's sizes (log v7, #628): the prompt as sized, the window, and whether serve inferred it from the size. */
    readonly overflow?: { readonly promptTokens: number; readonly window: number; readonly inferred: boolean };
  };
  /** Where a running request is, from its progress frames; absent once it has answered. */
  readonly meter?: Meter;
  /** The server limits how fast it is asked, and the request waits to be sent again (#555): the retry it waits for, and the session time that goes out. */
  readonly heldBack?: { readonly status: number; readonly until: number; readonly attempt: number };
}

/**
 * A running request's prefill, as the log's `progress` lines say it: its
 * prompt (all of it, the warm part, and how much is processed so far, the
 * warm part among it -- held at the most any frame said), and the rate the
 * new part is read at by the server's own clock, in tokens per second. The
 * frames stop at the first token and never count what is generated (#288).
 */
export interface Meter {
  /** Session time of the last frame. */
  readonly at: number;
  readonly total: number;
  readonly cache: number;
  /** Prompt tokens processed, the cache among them: `cache` at the start, `total` once the prompt is read. */
  readonly processed: number;
  readonly ppRate?: number;
}

/**
 * The logged line an operator's gesture names (#1021): its `seq`, and its text exactly as serve matches a keep's span
 * against it -- an ask's or an answer's text as written, a tool result as the model was shown it.
 */
export interface LoggedText {
  readonly seq: number;
  readonly text: string;
  /** What the line reasoned, when it did (the app audit, finding 3): serve finds a keep's span in it as in the text. */
  readonly reasoning?: string;
}

/** A fork a shadow warrant would have cut at this step, never sent (log v32, #1021): where the automation would have fired. */
export interface Shadowed {
  /** Its `fork.shadowed` line's `seq` (#1031): what an answer to it names. */
  readonly seq: number;
  readonly why: string;
  readonly trigger: string;
  readonly ask: string;
  /** The question its fork would have asked (log v34, #1031). */
  readonly question?: string;
  /** Offered to the operator as a suggestion while driving (#1031): the start line's `interview_shadow_offer` is `chips`. */
  readonly offered: boolean;
  /** How the operator answered it (#1031), once a `suggestion` line says: `unanswered` when the turn moved on first, `withdrawn` when its step left the trunk (v44). */
  readonly answer?: 'accepted' | 'rejected' | 'unanswered' | 'withdrawn';
}

/**
 * A model's change to the operator's entry that the guard refused, offered as a chip (log v41, #1050): by its
 * `patch.refused` line, beside the turn that made it.
 */
export interface Correction {
  /** Its `patch.refused` line's `seq`: what an answer to it names. */
  readonly seq: number;
  /** What it would have done: `supersede`, `resolve`, `retire` or `park`. */
  readonly op: string;
  /** The operator's entry it would have changed. */
  readonly entry: string;
  /** What a supersede would have written. */
  readonly text?: string;
  /** The model's reason for the change, when it gave one. */
  readonly why?: string;
  /** How the operator answered it, once a `correction` line says: `unanswered` when the turn moved on first. */
  readonly answer?: 'accepted' | 'rejected' | 'unanswered';
}

export interface AssistantNode extends Provenance, Generation {
  readonly kind: 'assistant';
  /** Its request's `seq`: what its answer, its tool calls and its side calls name. */
  readonly id: string;
  readonly turn: number;
  /** Its `response` line (#1021), once it answered: what the operator forks at, or keeps a span of. */
  readonly logged?: LoggedText;
  /** The forks shadow warrants would have cut at this step (#1021), never sent. */
  readonly shadowed?: readonly Shadowed[];
  /** The model's refused changes to the operator's entries made at this step (#1050), each offered as a chip. */
  readonly corrections?: readonly Correction[];
  /**
   * Not in what the model reads from here on (#289): its turn failed or timed out before any step finished, or was
   * cancelled before anything was said -- a failed or timed-out turn keeps its ask and every finished step on the trunk
   * and loses only its last request (#541); a cancelled one keeps its ask, its steps and what it had said (#575). The fact
   * is the log's `turn.settled`, and this is its word. A capped turn is `failed` (#290).
   */
  readonly outOfContext?: OffTrunk;
}

/**
 * A tool call: from its first streamed fragment (its `id` is that delta's
 * `seq`, so it is the same node from the moment the model writes it) to its
 * `tool_call` line, which says what became of it (v3, #297).
 */
export interface ToolNode extends Provenance {
  readonly kind: 'tool';
  readonly id: string;
  readonly turn: number;
  readonly tool: Tool;
  /** The MCP server whose tool it calls, and what that server calls the tool for a person (log v60, #1184). */
  readonly served?: { readonly server: string; readonly title: string };
  /** The arguments text as the model wrote it, as far as it has streamed. */
  readonly arguments: string;
  /** The same, read as the JSON object a tool takes; empty while it does not read as one. */
  readonly args: Readonly<Record<string, unknown>>;
  /** The assistant node that made the call (its request's `seq`): the model wrote it, as the end of that generation. */
  readonly after: string;
  /** Which of that generation's calls it is, as the pieces that wrote it say. */
  readonly index?: number;
  /** The call as the drive names it, once its line says how: its request's `seq` and its id, which is the one that the
   * server sent unless the drive gave it another (#431). */
  readonly call: { readonly request: number; readonly id: string } | undefined;
  /** Session time the call began: its response, or the call before it ending, or its fragment if later. */
  readonly startedAt: number;
  readonly running: boolean;
  /** Not begun: a call before it on the same response is still running, and the drive runs them one at a time. */
  readonly waiting?: true;
  /** Still being written: its response has not arrived, so the drive cannot have begun it. */
  readonly writing?: true;
  /** What became of it; absent while it runs. `capped` where the answer that made it hit its output cap (#431). */
  readonly outcome?: ToolOutcome;
  /** The command as the drive asked for it. */
  readonly argv?: readonly string[];
  /** The directory it ran in, or would have (log v4's `cwd`, #388). */
  readonly cwd?: string;
  /** The decision it ran under: the operator's on its prompt, or the pre-seeded set (log v4's `approval`, #388). */
  readonly approval?: Approval;
  /** The turn was stopped while this call of a server's tool waited for a yes, or before that (log v61, #1251): it had not begun. */
  readonly unanswered?: true;
  /** The files its result is, by reference (log v4's `files`, #372): read by digest, never by path. */
  readonly files?: readonly FileRef[];
  /** The model did not get the picture among them: the server refused it, and said this (log v60). Empty where it said nothing that can be read. */
  readonly unseen?: string;
  /** It printed more than a file of the recording holds: how many bytes it printed, and how many its file has, the beginning. */
  readonly keptInPart?: { readonly printed: number; readonly kept: number };
  /** What ran, under which mechanism and network: absent where the log does not say. */
  readonly confinement?: { readonly confined?: readonly string[]; readonly isolation?: IsolationWord; readonly network?: NetworkWord };
  readonly exit?: number;
  readonly output?: string;
  readonly stderr?: string;
  /** Why the drive refused it. */
  readonly refusal?: ToolRefusal;
  /** What a self-capture call did (log v7's `capture`, #619): its outcome, the entries it wrote, and why when it did not. */
  readonly capture?: { readonly outcome: string; readonly entries: readonly string[]; readonly why?: string };
  /**
   * The background job it started (the call's `background`, #614), and how the job ended once it has (`background.ended`):
   * `cut` when a log which is over says nothing of its end. `outgrown` when the drive stopped it for the size of its output.
   */
  readonly background?: { readonly job: string; readonly status?: string; readonly exit?: number; readonly outgrown?: true };
  /**
   * The operator wrapped it (log v35, #1030): the span the trunk carries in its place from the turn named on, the bytes
   * before and after, and the tokens from it to the trunk's end, prefilled again.
   */
  readonly wrapped?: { readonly text: string; readonly turn: number; readonly bytesBefore: number; readonly bytesAfter: number; readonly tailTokens: number };
  /** The operator's wrap of it, accepted and not yet carried by a trunk request (log v35's `wrap.accepted`, #1030). */
  readonly wrapWaiting?: true;
  /** No answer had followed its result when the server refused a request that held it: a line stands there (log v56, #1200). */
  readonly leftOut?: true;
  /** A phase proposal the operator ruled on (#651): the choice, and the phase it proposed. */
  readonly ruled?: { readonly choice: string; readonly to: string };
  /** Running, it is near its timeout (log v7's `timeout.near`, #613): its timeout, and when the warning came. */
  readonly nearTimeout?: { readonly timeoutMs: number; readonly at: number };
  /** It has not begun: it waits for the first copy of the project's files (log v59's `files.awaited`, #1180). */
  readonly copying?: true;
  /** The timeout that ended it (log v7's `timeout_ms`, #613): such a command has no exit status. */
  readonly timedOutMs?: number;
  /** The policy it failed under: the Seatbelt profile's sha256. */
  readonly policy?: string;
  /** Its `tool_call` line and the result as the model was shown it (#1021): what the operator forks at, or keeps from. */
  readonly logged?: LoggedText;
  /** How long it took: from its start, or from the operator's yes where it waited for one. */
  readonly ms?: number;
  /** Session time the call ended; absent while it runs. */
  readonly endedAt?: number;
}

/** The end of a turn that did not end on its own: the step limit, a timeout, a reason from a newer drive. */
export interface SettledNode extends Provenance {
  readonly kind: 'settled';
  readonly id: string;
  readonly turn: number;
  readonly reason: SettleReason;
  /** It settled `failed` because its answer hit the output cap: the pair is the record of a capped turn (#290, ruled 5969297103). */
  readonly capped?: true;
  /** How many outputs of the earlier session, which this page does not show, left the conversation with it: the server refused them (log v58, #1214). */
  readonly earlierOutputs?: number;
  /**
   * The server keeps refusing, and it may be something that came from the earlier session (#1223): the notes that a rebuild
   * which the person asks for now would leave the model, and nothing else of that session. On the last such turn alone,
   * until the server answers or the session is over. The log of a carried session does not tell the notes that came along,
   * so `notes` is not there. `alone`: that rebuild is made, and the server refuses still, so it may be a note.
   */
  readonly refusesEarlier?: { readonly notes?: readonly string[]; readonly alone?: true };
  readonly endedAt: number;
}

/** Where the operator changed the model (#1182): every request after it asks another of the server's models. */
export interface ModelNode extends Provenance {
  readonly kind: 'model';
  readonly id: string;
  readonly to: string;
  /** They took the model in use again, and its window is another now. */
  readonly again?: true;
  /** The context window in force from here, in tokens, and who gave it: under `kept` the server gives none for this model. */
  readonly window: number;
  readonly windowBy: string;
  /** The conversation before it has not gone to this model yet, so the next message is read from the start. */
  readonly unread?: true;
  readonly endedAt: number;
}

/**
 * Where the level of effort changed (#1182): the operator asked for another from here on, or a server refused the one that
 * a request asked for, which then went again at another.
 */
export interface EffortNode extends Provenance {
  readonly kind: 'effort';
  readonly id: string;
  /** The level before, or the one refused, and the one after. None is the server's own default. */
  readonly was?: string;
  readonly to?: string;
  /** The server refused `was`, in these words. */
  readonly refused?: { readonly said?: string; /** The model that did, where the session asks another: the session's own level stands. */ readonly by?: string };
  /** No message has gone at it yet, so what the change can cost is still ahead. */
  readonly unread?: true;
  readonly endedAt: number;
}

/** A command the person ran in the project folder (the log's `shell` line), apart from the model's own calls. */
export interface ShellNode extends Provenance {
  readonly kind: 'shell';
  /** The `seq` of its `shell` line: what a stop names. */
  readonly id: string;
  readonly command: string;
  readonly cwd: string;
  readonly isolation: IsolationWord;
  readonly network: NetworkWord;
  readonly startedAt: number;
  readonly running: boolean;
  /** How it ended; absent while it runs, and `cut` when a log which is over says nothing of its end. */
  readonly outcome?: LineOf<'shell.ended'>['outcome'] | 'cut';
  readonly exit?: number;
  readonly timeoutMs?: number;
  /** What it printed, as the model is told of it. */
  readonly output?: string;
  /** The whole of that, by reference, when it is capped. */
  readonly files?: readonly FileRef[];
  /** The message that told the model of it, by its node's id. */
  readonly told?: string;
  /** The message that would have, and that the server would not take: no later one tells of it. */
  readonly refused?: string;
  /** The message that did, in a tangent that is closed: the model does not have it any more, and no later one tells of it. With none of the three, the next one will. */
  readonly rolledBack?: string;
  readonly ms?: number;
  readonly endedAt?: number;
}

/** Where an MCP server stopped (log v60, #1184): no call reaches it from here on, and the session does not start it again. */
export interface ServerNode extends Provenance {
  readonly kind: 'server';
  readonly id: string;
  readonly name: string;
  readonly exit?: number;
  /** The last lines that it wrote to its standard error. */
  readonly said?: string;
  readonly endedAt: number;
}

/**
 * A turn that the operator took back (#1180), where it stood: the model has nothing of it. It names no turn, since the
 * next one has its number.
 */
export interface UndoneNode extends Provenance {
  readonly kind: 'undone';
  /** Its `turn.undone` line. */
  readonly id: string;
  /** What they had said in it, and the files that they had attached. */
  readonly text: string;
  readonly files?: readonly FileRef[];
  /** The last thing that the model said in it, as far as it came. Empty where it said nothing. */
  readonly answer: string;
  /** Whether a command of the model's or a server's tool ran in it: git's ignored files that it changed are not known. */
  readonly ran: boolean;
  /** The MCP servers whose tools ran in it, by their names. What such a tool did outside the project folder, no undo takes back. */
  readonly servers: readonly string[];
  /** The files that are again as they were before it, and the ones that stay as they are, each with why; and how many more of each. */
  readonly back: readonly string[];
  readonly backMore: number;
  readonly left: NonNullable<LineOf<'turn.undone'>['left']>;
  readonly leftMore: number;
  /** The commit that it left the project at, where that is another than before: a commit of its own, or another branch. It stays there. */
  readonly commit?: string;
  /** The folder that holds what the turn had written, where the undo changed it or took it away. */
  readonly keptIn?: string;
  /** Whether it holds something that the person may have saved, while a command or a server's tool ran. They were told of the folder then. */
  readonly mayBeTheirs: boolean;
  /** Why every file stays as it is, where none went back. */
  readonly allStay?: string;
  /** The commands that it had left running, and that the undo stopped. */
  readonly stopped: readonly string[];
  readonly endedAt: number;
}

export type TrunkNode =
  | Folded<UserNode>
  | Folded<AssistantNode>
  | Folded<ToolNode>
  | Folded<SettledNode>
  | Folded<ModelNode>
  | Folded<EffortNode>
  | Folded<ShellNode>
  | Folded<ServerNode>
  | Folded<UndoneNode>;

export interface PatchNode extends Provenance {
  readonly id: string;
  readonly op: PatchOp;
  readonly entryId: string;
  readonly category?: string;
  readonly text: string;
  readonly supersedes?: string;
  /** How the entry was known (#117 naming 5). */
  readonly authority?: Authority;
}

export interface BranchNode extends Provenance, Partial<Generation> {
  readonly kind: 'branch';
  readonly id: string;
  /** Its answer's `response` line as written (#1021), trailer and all: what the operator keeps a span of. */
  readonly logged?: LoggedText;
  readonly lane: ForkLane;
  readonly slot: number;
  /** The trunk node it branched from: an assistant node, or a tool call. */
  readonly at: string;
  /** The `tool_call` line it was cut at (log v32's `cut`, #1021), when it names one: what a wrap from its answer wraps. */
  readonly cut?: number;
  /** When the operator posted it, on the session's clock, when it waited for the turn (log v46's `queued_at`, N4). */
  readonly queuedAt?: number;
  readonly why: string;
  readonly question: string;
  /** The line it was sent before its question (log v49's `imperative`, audit 9): an operator's fork under v6. */
  readonly imperative?: string;
  /** The model it asked (#1182), when that is not the session's. */
  readonly model?: string;
  /** AHEAD (`slots`): prefix tokens shared with the trunk; `diet`'s fork line does not say. */
  readonly prefixTokens?: number;
  /** What triggered it (#620): `turn_end`, or `call:<class>:<id>`. */
  readonly trigger?: string;
  readonly outcome?: ForkOutcome;
  /** Why it was never sent, when refused (#637): `pool` -- the slots had no room for it. */
  readonly refused?: string;
  /** A hazard it was sent knowing (#637): `may-displace-trunk-cache`. */
  readonly hazard?: string;
  /** A meditation's audit (#646): of the entries live when it opened, those it kept, updated (superseded) and removed (retired). */
  readonly audit?: { readonly kept: readonly string[]; readonly updated: readonly string[]; readonly removed: readonly string[] };
  /** One chunk of an audit run in several at once (#854): which, of how many, and whether it ran while another did. */
  readonly chunk?: { readonly n: number; readonly of: number; readonly overlapped: boolean };
  readonly patches: readonly Folded<PatchNode>[];
}

export interface MeditationNode extends Provenance {
  readonly kind: 'meditation';
  readonly id: string;
  readonly atTurn: number;
  /** Session time of its line: what ran before it, ran before the refill. */
  readonly t: number;
  readonly reason: MeditationReason;
  readonly phase?: { readonly from: string; readonly to: string };
  readonly hashBefore: string;
  readonly hashAfter: string;
  /** The trunk's prefix just before the meditation: what the refill replaced. */
  readonly prefixBefore?: number;
  readonly prefixAfter?: number;
  readonly warm?: Timings;
  /** What the refill carried (log v6): working-memory entries, and turns of the old trunk. */
  readonly carried?: { readonly entries: number; readonly turns: number };
  /** The refill carried a summary of the older turns that the model wrote, in place of working memory (log v16, #936). */
  readonly summary?: true;
  /** An automatic meditation's size (log v7, #633): the prompt it was fired at, and the window that fired it. */
  readonly size?: { readonly promptTokens: number; readonly window: number; /** What it keeps free of the window: the native reserve and, with forks, a fork's room. */ readonly reserve?: number };
  /** What the operator changed in working memory since the last meditation (log v7, #150), and the flags this meditation left open. */
  readonly operatorChanges?: readonly { readonly entry: string; readonly kind: string }[];
  /**
   * Its reconcile, the interstitial (#150, DoD 4): working memory when its audit forked, the operator's changes it
   * carried (an edit's text, a flag's note), the audit's answer, and working memory after the refill. Absent when no
   * audit forked for it.
   */
  readonly reconcile?: Reconcile;
  readonly unaddressed?: readonly string[];
  /** The steps of the running turn that rode after the refill, and how many of them, the oldest, rode with their long outputs cut to a line. */
  readonly steps?: { readonly kept: number; readonly collapsed: number };
  /** A compaction tail that kept no turn (log v7, #693): the newest turn's size, and the tail's budget it was over. */
  readonly zeroTurns?: { readonly newest: number; readonly budget: number };
  /** The operator refilled it anyway over changes the reconcile left unaddressed (log v7, #150's gate). */
  readonly refilledAnyway?: true;
  /** The background commands still running at this meditation (log v7, #614), as the refill listed them after its summary. */
  readonly background?: readonly BackgroundListed[];
  /** The model was left its notes alone, because the server kept refusing what came from the earlier session (log v58, #1223). */
  readonly notesAlone?: true;
}

/** A meditation's reconcile, as the log carries it (#150, DoD 4). */
export interface Reconcile {
  readonly before: readonly { readonly id: string; readonly text: string }[];
  readonly changes: readonly { readonly entry: string; readonly kind: string; readonly detail?: string }[];
  readonly answer?: string;
  readonly after: readonly { readonly id: string; readonly text: string }[];
}

/** One background command a meditation's refill listed as still running. */
export interface BackgroundListed {
  readonly id: string;
  readonly command: string;
  /** Whether it printed since it started, or since the last meditation that listed it. */
  readonly since: string;
  readonly output: string;
}

/** The text diet escaped for the list's elements (`background.rs` `escaped`). */
/** diet's content key (`object.rs` `normalise`): whitespace runs collapsed, the ends trimmed. */
const normalised = (text: string): string => text.split(/\s+/).filter((word) => word !== '').join(' ');

const unescaped = (text: string): string =>
  text.replaceAll('&lt;', '<').replaceAll('&gt;', '>').replaceAll('&quot;', '"').replaceAll('&amp;', '&');

/**
 * A meditation's `background` block (`<background-tasks>`), read back into its rows:
 * `- [running, <since>] <id>: <command>` then `  output file: <path>`, as
 * `running_at_meditation` in diet's `background.rs` writes them.
 */
export function backgroundListed(text: string): BackgroundListed[] {
  const rows: BackgroundListed[] = [];
  for (const m of text.matchAll(/^- \[running, ([^\]]+)\] ([^:\n]+): (.*)\n {2}output file: (.*)$/gm)) {
    rows.push({ id: unescaped(m[2]!), command: unescaped(m[3]!), since: m[1]!, output: unescaped(m[4]!) });
  }
  return rows;
}

export interface Era {
  readonly index: number;
  /** The meditation that opened this era; absent for the first. */
  readonly meditation?: Folded<MeditationNode>;
  readonly system: Folded<SystemNode>;
  readonly nodes: readonly TrunkNode[];
}

/** `parked`: set aside as its tangent's at the tangent's close (#608), out of the render and kept in the archive. */
/** diet's entry states (`diet/src/object.rs` `EntryState`), `voided` spelled `superseded`. Only `live` is live. */
export type EntryState = 'live' | 'superseded' | 'resolved' | 'retired' | 'parked';

export interface MemoryEntry extends Provenance {
  readonly id: string;
  readonly category?: string;
  readonly text: string;
  readonly state: EntryState;
  /** The patch that last changed it. */
  readonly by: string;
  /** Its last op, when that was not one of the three that set `state`. */
  readonly op?: PatchOp;
  /** How it was known, as its last patch said. */
  readonly authority?: Authority;
  /** Log position of the patch that last changed it. */
  readonly landedAt: number;
  /** Landed since the last ask: what the operator has not seen yet. */
  readonly fresh: boolean;
  /** The trunk's lane that wrote it, when no fork did (a patch's `lane`, #627): `self-capture` today. */
  readonly lane?: string;
  /** Where it came from, in a word (the app audit's page walk, F8): the trunk's lane that wrote it, or the lane of the
   * fork that did -- `interview`, say. Absent only where neither is logged. */
  readonly source?: string;
  /** The operator pinned it, in their own words (a patch entry's `pinned`, v52), or edited what they pinned. */
  readonly pinned?: true;
  /** The tangent it was born in (a patch's `tangent`, #608): what that tangent's close rules on. */
  readonly tangent?: string;
  /** The operator's flag on it (log v7's `flag`, #150): their note, kept until a meditation addresses it. Folded, not yet drawn. */
  readonly flag?: string;
  /** The model's writes refused over this operator entry (log v7's `patch.refused`, #150): each op, and who tried it. */
  readonly refusedWrites?: readonly { readonly op: string; readonly by: string }[];
  /** The `patch.refused` line of each correction of it still waiting on the operator (#1050): what its marker links to. */
  readonly waiting?: readonly number[];
}

export type SessionState = 'connecting' | 'awaiting' | 'turn' | 'capture' | 'ratify' | 'ended';

/** Who holds a slot: the request, or the fork it serves, and its lane. */
export interface Holder {
  readonly id: string;
  readonly lane: Lane;
}

/**
 * An idle gap, as the surface measured it and `diet` logged it (Q4): its
 * phases, what ended it, and its residual -- how far the five miss the gap's
 * wall clock on the log's own stamps (the settling to this line). Reported,
 * never refused: the surface's clock and the log's are not the same clock.
 */
export interface GapNode {
  readonly id: string;
  /** The `turn.settled` that opened it. */
  readonly openedBy: string;
  readonly notice: number;
  readonly read: number;
  readonly compose: number;
  readonly away: number;
  readonly blocked: number;
  readonly endedBy: string;
  readonly residual?: number;
}

/** The facts an operator's phase choice is made with (#788), as `phase.proposed` logs them. */
export interface PhaseEvidence {
  /** The phase's length so far, in steps and tokens. */
  readonly steps: number;
  readonly tokens: number;
  /** Tokens since the last meditation. */
  readonly sinceMeditation: number;
  /** Whether the operator meditated by hand with no turn since. */
  readonly manualMeditation: boolean;
}

/** A phase as its document says it (#787): what the page shows of the phase in force (#789). */
export interface PhaseDocument {
  readonly name: string;
  readonly groundRules: string;
  readonly transitions: readonly { readonly to: string; readonly kind: string }[];
}

/**
 * What the operator said that came back unsent, by its line. They said it while a turn ran, and took it back, or the turn
 * was cut short (log v53). Or they said it in the session this one goes on from, whose conversation does not hold it (log
 * v55): `given` then names this session by when it opened, and the pictures attached to it. That is no longer here once
 * they have said something in this session after it came, since what they sent is it, or is what they made of it.
 */
export interface Returned {
  readonly steer: number;
  readonly text: string;
  readonly given?: { readonly session: number; readonly files: readonly FileRef[] };
  /** The pictures attached to what was said here, as its `steer` line names them. */
  readonly files?: readonly FileRef[];
}

export interface Session {
  readonly state: SessionState;
  /** The `seq` of the latest `turn.settled`: the gap a person's next command ends opened there. */
  readonly lastSettled?: number;
  /** The turn that runs, by its number: asked, and not settled. `state` says `turn` until the line after its `turn.settled`. */
  readonly openTurn?: number;
  /**
   * The operator's fork queued while the turn runs (v48, audit 7): its question and its line's `t`, read off the log so
   * a page reloaded, or a second one, shows it. Gone once the fork that names it fires, it is refused at the gap, or the
   * session ends.
   */
  readonly queuedFork?: { readonly question: string; readonly t: number };
  /** The queued fork that was refused at the gap, and why, until the operator asks again: nothing else says what became of it. */
  readonly refusedFork?: { readonly question: string; readonly because: string };
  /** What the operator said while a turn ran that the model has not read yet, oldest first (log v53). */
  readonly waiting: readonly Folded<Waiting>[];
  /** What the operator said that came back unsent. */
  readonly returned: readonly Returned[];
  /** The session that this one goes on from (its start line's `resumed_from`), when there is one: when that opened, and the turns it had. */
  readonly goesOnFrom?: { readonly opened: number; readonly turns: number; /** The model has its notes alone of that one now (#1223). */ readonly notesAlone?: true };
  /** The project folder, as the start line names it. */
  readonly folder?: string;
  /** The MCP servers that the session was started with (log v60, #1184), and which of them have stopped since. */
  readonly servers: readonly (McpServer & { readonly stopped?: true })[];
  /** Every idle gap the log carries. */
  readonly gaps: readonly Folded<GapNode>[];
  /** When the session opened, ms since the Unix epoch: the stream's identity (Q11). 0 before it has. */
  readonly opened: number;
  readonly arm: string;
  /** The model that the next request asks: the start's, or the last one the operator changed to (#1182). */
  readonly model: string;
  /** The context window in force since the operator changed the model, in tokens, and who gave it. Before that, the levers name it. */
  readonly window?: number;
  readonly windowBy?: string;
  /**
   * The level of effort that the next request asks for, on a server that nobody registered (#1182): none is the server's own
   * default. On any other server it is absent, and the levers name what the session keeps.
   */
  readonly effort?: { readonly level?: string };
  /** The lever states the session ran under, as its `session.start` declares them (#573); absent when undeclared. */
  readonly levers: Levers;
  readonly slots: number;
  readonly trunkSlot: number;
  readonly phase: string;
  /** The phases the logged graph allows a meditation to move to from the current one (#563): none without a graph. */
  readonly phaseMoves: readonly string[];
  readonly eras: readonly Era[];
  /** The files that each turn changed, whoever wrote them, by the turn (log v59, #1180): of one with no such line, its calls say what they can. */
  readonly filesChanged: ReadonlyMap<number, LineOf<'files.changed'>>;
  /** Branches keyed by the trunk node they came from. */
  readonly branches: ReadonlyMap<string, readonly Folded<BranchNode>[]>;
  readonly memory: readonly Folded<MemoryEntry>[];
  /** Whether the session keeps working memory: its start line names how a fork's result reaches it exactly when it does. */
  readonly keepsMemory: boolean;
  /** The tangent open now (#608), and the live entries born in it: what its close must rule on, no more and no fewer. */
  readonly tangent?: { readonly id: string; readonly entries: readonly string[] };
  /** How many tangents the session has opened: the next one's id is `t/<this + 1>`. */
  readonly tangentsOpened: number;
  /** The model's phase proposal waiting on the operator's ruling (#124, #651): its call, the move, and its reason. */
  readonly proposal?: { readonly call: string; readonly from?: string; readonly to: string; readonly reason?: string; readonly evidence?: PhaseEvidence };
  /** The operator's proposal waiting on the model's answer (#788): the move, and whether it goes through a meditation. */
  readonly asked?: { readonly to: string; readonly meditate: boolean };
  /** The model's answer to the operator's last proposal (#788), until the next one. */
  readonly answered?: { readonly to: string; readonly accepted: boolean; readonly reason?: string };
  /** The library the session may still start in (#788): `session.start`'s phases, until the first ask. */
  readonly startable?: readonly string[];
  /** The phase document in force (log v8's `phase_document`, #787): the opening one, then the one each move names -- its
   * ground rules as the model was given them, and its moves with their kinds. None before v8. */
  readonly phaseDocument?: PhaseDocument;
  /** A meditation held for the operator (#150's gate, #698): its turn, why it was declared, and the changes left unaddressed. */
  readonly held?: { readonly atTurn: number; readonly reason: string; readonly unaddressed: readonly string[] };
  /** What each slot is serving right now, and for which lane; absent when idle. */
  readonly occupancy: readonly (Holder | undefined)[];
  /** Session time of the last event. */
  readonly now: number;
  readonly events: number;
  /** Events of a kind this surface does not know, by kind: kept and counted, never dropped silently. */
  readonly unknown: ReadonlyMap<string, number>;
  /** The six numbers #31 measures a session on. */
  readonly receipt: Receipt;
}

/** The lever states a session declares on its first line (#573): only what the log says, never a default of the surface's. */
export interface Levers {
  /**
   * `off` (log v7's `approvals_off`, #544), or `ask`: from v61 an absent field is a session that asks before the model
   * does something. From v7 to v60 it is a gate that judged each command, `gate`. `no commands` when the lever table says
   * the approval lever is undeclared -- serve's word for a regimen that runs no commands. Undeclared before v7.
   */
  readonly approvals?: 'off' | 'ask' | 'gate' | 'no commands';
  /** How a fork's result reaches the trunk (`fork_delivery`): `meditation`, `advisory`, `imperative`, or a newer drive's word. */
  readonly forkDelivery?: string;
  /** The reasoning state on the wire (`template_kwargs`): thinking on or off, and the effort where the session keeps it, as sent. */
  readonly reasoning?: string;
  /**
   * Every lever's state, as `session.start`'s `levers` declares it (#623): the record's start row, read from the log.
   * Words, shown as given, `undeclared` among them. Absent from a log written before it.
   */
  readonly table?: Readonly<Record<string, string>>;
}

/** The substrate of a server that nobody registered: its sessions change their model and their effort (#1182). */
const OWN_SERVER = 'own-server';

/** The last version of the log in which a session judged each command, and asked about some. */
const JUDGED_UNTIL = 60;

export function leversOf(start: LineOf<'session.start'>): Levers {
  const kwargs = start.template_kwargs;
  const reasoning = [
    kwargs?.enable_thinking === undefined ? undefined : `thinking ${kwargs.enable_thinking ? 'on' : 'off'}`,
    kwargs?.reasoning_effort === undefined || start.substrate === OWN_SERVER ? undefined : `effort ${kwargs.reasoning_effort}`,
  ].filter((part): part is string => part !== undefined);
  return {
    ...(start.approvals_off === true
      ? { approvals: 'off' as const }
      : start.levers?.['approval'] === 'undeclared'
        ? { approvals: 'no commands' as const }
        : start.version >= 7
          ? { approvals: start.version > JUDGED_UNTIL ? ('ask' as const) : ('gate' as const) }
          : {}),
    ...(start.fork_delivery !== undefined ? { forkDelivery: start.fork_delivery } : {}),
    ...(reasoning.length > 0 ? { reasoning: reasoning.join(' · ') } : {}),
    ...(start.levers !== undefined ? { table: start.levers } : {}),
  };
}

function brand<T>(value: T): Folded<T> {
  return value as Folded<T>;
}

function needsOfAll(events: readonly LogLine[]): Need[] {
  const out = new Set<Need>();
  for (const e of events) for (const n of needsOf(e)) out.add(n);
  return [...out].sort();
}

function provenance(...events: readonly (LogLine | undefined)[]): Provenance {
  const present = events.filter((e): e is LogLine => e !== undefined);
  return { from: present.map((e) => e.seq), needs: needsOfAll(present) };
}

/** How many of FILES are pictures. */
export const picturesIn = (files: readonly FileRef[] = []): number => files.filter(({ media_type }) => media_type.startsWith('image/')).length;

type Mutable<T> = { -readonly [K in keyof T]: T[K] };

interface GenerationBuilder {
  request: LineOf<'request'>;
  deltas: LineOf<'delta'>[];
  frames: LineOf<'progress'>[];
  retried?: LineOf<'request.retried'>;
  response?: LineOf<'response'>;
  cancelled?: LineOf<'cancelled'>;
  failed?: LineOf<'request.failed'>;
}

/**
 * G, drawn; a request that names no slot (v0's never do) is on UNNAMED: the trunk's, or its fork's side slot. In a log
 * that is over at OVER_AT, one without an end went as far as that.
 */
function generation(g: GenerationBuilder, unnamed: number, overAt: number | undefined): Generation {
  const { request, response, cancelled, failed } = g;
  const streamed = (piece: 'text' | 'reasoning') => g.deltas.map((d) => d[piece] ?? '').join('');
  const reasoning = response?.reasoning ?? streamed('reasoning');
  const text = response ? response.text : cancelled ? cancelled.partial : streamed('text');
  const ended = response ?? cancelled ?? failed;
  const cutAt = ended ? undefined : overAt;
  const progress: Progress = response ? 'done' : cancelled || cutAt !== undefined ? 'cancelled' : failed ? 'failed' : g.deltas.length > 0 ? 'streaming' : 'prefill';
  return {
    progress,
    reasoning,
    text,
    slot: request.slot ?? unnamed,
    startedAt: request.t,
    ...(g.deltas[0] ? { writingSince: g.deltas[0].t } : {}),
    lastActivityAt: ended?.t ?? g.deltas.at(-1)?.t ?? request.t,
    ...(ended ? { endedAt: ended.t, wallMs: ended.t - request.t } : cutAt !== undefined ? { endedAt: cutAt } : {}),
    ...(response?.finish_reason !== undefined ? { stop: response.finish_reason } : cancelled ? { stop: 'cancelled' } : cutAt !== undefined ? { stop: 'cut' } : {}),
    ...(response?.capped ? { capped: true as const } : {}),
    // A stopped call's timings are not a measurement, and v0 gives it none: what the frames said stands.
    ...(response?.timings ? { timings: response.timings } : {}),
    ...(response?.usage ? { usage: response.usage } : {}),
    ...(response?.calls_from ? { callsFrom: response.calls_from } : {}),
    ...(failed && !response
      ? {
          failure: {
            reason: failed.reason,
            message: failed.message,
            ...(failed.prompt_tokens !== undefined && failed.window !== undefined && failed.inferred !== undefined
              ? { overflow: { promptTokens: failed.prompt_tokens, window: failed.window, inferred: failed.inferred } }
              : {}),
          },
        }
      : {}),
    ...(!response && !failed && g.frames.length > 0 ? { meter: meterOf(g.frames) } : {}),
    // One sent again at once, without a field that the server refused, waits for nothing.
    ...(progress === 'prefill' && g.frames.length === 0 && g.retried && g.retried.wait_ms > 0
      ? { heldBack: { status: g.retried.status, until: g.retried.t + g.retried.wait_ms, attempt: g.retried.attempt } }
      : {}),
  };
}

/** How a patch's entry was known: on the entry, as diet writes it (log v31), or on the patch, in the surface's older shape (#374). */
function authorityOf(patch: Patch): Authority | undefined {
  return patch.entry.authority ?? patch.authority;
}

/** A response line's text as logged, with its reasoning when it has some: what the operator keeps a span of. */
function loggedOf(response: LineOf<'response'>): LoggedText {
  return { seq: response.seq, text: response.text, ...(response.reasoning ? { reasoning: response.reasoning } : {}) };
}

/**
 * The model's last answer to the operator's proposal, once the phase moves to TO (the app audit's page walk, F16): it
 * stands when it accepted that very move, and is past otherwise -- a decline the operator overrode, or an answer about
 * another move.
 */
function stillSaid<T extends { readonly to: string; readonly accepted: boolean }>(answered: T | undefined, to: string): T | undefined {
  return answered?.accepted && answered.to === to ? answered : undefined;
}

/** A call's arguments read as the object a tool takes; a text that does not read as one (yet) is no arguments. */
export function objectOf(text: string): Readonly<Record<string, unknown>> {
  try {
    const value: unknown = JSON.parse(text);
    return value !== null && typeof value === 'object' && !Array.isArray(value) ? (value as Record<string, unknown>) : {};
  } catch {
    return {};
  }
}

function meterOf(frames: readonly LineOf<'progress'>[]): Meter {
  const last = frames.at(-1)!;
  const top = frames.reduce((best, f) => (f.processed > best.processed ? f : best), frames[0]!);
  // The new part read, over the prefill time the server measured for it.
  const ppRate = top.time_ms > 0 && top.processed > top.cache ? (1000 * (top.processed - top.cache)) / top.time_ms : undefined;
  return {
    at: last.t,
    total: last.total,
    cache: last.cache,
    processed: top.processed,
    ...(ppRate !== undefined ? { ppRate } : {}),
  };
}

function unended(g: Generation): Omit<Generation, 'endedAt'> {
  const { endedAt, ...rest } = g;
  void endedAt;
  return rest;
}

/**
 * Fold a session's log. Pure; the same log always folds the same. A log that is OVER gets no more lines: what it leaves
 * without an end was cut off when its program stopped, and it is drawn so, not as if it still ran.
 */
export function fold(written: readonly LogLine[], { over = false }: { readonly over?: boolean } = {}): Session {
  // A v7 log, or a recording, says `seam` where this vocabulary says `meditation` (#583). A turn that was taken back is
  // not folded (#1180). Where it stood is one node, that says so.
  const { held: lines, takenBack } = heldAndTakenBack(written.map(respelled));
  const overAt = over ? (lines.at(-1)?.t ?? 0) : undefined;
  const start = lines.find((e): e is LineOf<'session.start'> => e.kind === 'session.start');
  if (!start) {
    return {
      state: 'connecting',
      opened: 0,
      arm: '',
      model: '',
      levers: {},
      slots: 0,
      trunkSlot: 0,
      phase: '',
      tangentsOpened: 0,
      phaseMoves: [],
      eras: [],
      servers: [],
      gaps: [],
      filesChanged: new Map(),
      branches: new Map(),
      waiting: [],
      returned: [],
      memory: [],
      keepsMemory: false,
      occupancy: [],
      now: 0,
      events: written.length,
      unknown: new Map(),
      receipt: { ...receiptOf(lines), liveEntries: 0 },
    };
  }
  const trunkSlot = start.trunk_slot ?? 0;
  // Where a fork goes when neither it nor its request names a slot, as `diet`'s never do: the first one beside the trunk's.
  const sideSlot = trunkSlot === 0 ? 1 : 0;
  const id = (seq: number) => String(seq);

  // Builders, keyed by the `seq` later lines name.
  const generations = new Map<number, GenerationBuilder>();
  const asks = new Map<number, LineOf<'ask'>>();
  const deliveries = new Map<number, LineOf<'delivered'>>();
  const recalls = new Map<number, LineOf<'recalled'>>();
  const notices = new Map<number, string[]>();
  // Background jobs' ends, by job (#614).
  const backgroundEnds = new Map<string, LineOf<'background.ended'>>();
  const shadows = new Map<number, Shadowed[]>();
  // The refused changes' chips (#1050), by the trunk request they were made at: a fork's at its cut, a trunk
  // capture's at the request its `capture` line names, else the trunk's latest.
  const corrections = new Map<number, Correction[]>();
  const correctionAt = new Map<number, number>();
  const forkCutAt = new Map<number, number>();
  let captureAt: number | undefined;
  let trunkAt: number | undefined;
  let version = 0;
  // Each shadow's trunk request, by its line (#1031): where its answer is folded.
  const shadowAt = new Map<number, number>();
  const offered = start.levers?.['interview_shadow_offer'] === 'chips';
  // The operator's wraps (#1030), by the `tool_call` line each replaced.
  const wraps = new Map<number, LineOf<'wrapped'>>();
  const wrapsAccepted = new Set<number>();
  const reminders = new Map<number, LineOf<'reminded'>>();
  const phaseNotes = new Map<number, LineOf<'phase.noted'>>();
  // The tools of MCP servers, by the names that the model calls them by, and the servers that have stopped.
  const served = new Map((start.mcp_servers ?? []).flatMap(({ name, tools = [], titles = [] }) => tools.map((tool, i) => [tool as Tool, { server: name, title: titles[i] ?? tool }] as const)));
  const stopped = new Set<string>();
  const asksFirst = leversOf(start).approvals === 'ask';
  // Self-capture's outcomes, by the call they belong to: `<request>/<call id>`.
  const captures = new Map<string, LineOf<'capture'>>();
  const firstRequestOfTurn = new Map<number, number>();
  // Each call, keyed by the `seq` of its first fragment (or of its line, where none streamed); found by its request and
  // index. `near` is the warning that it is near its timeout (#613), and `copying` that it waits for the files (#1180).
  type Call = { request: number; t: number; first?: LineOf<'delta'>; id?: string; name?: Tool; args: string; near?: LineOf<'timeout.near'>; copying?: boolean; line?: LineOf<'tool_call'> };
  const calls = new Map<number, Call>();
  const callAt = new Map<string, number>();
  // The calls of each answer, in order, by its request. To look for each call among all of the session's took a quarter of
  // a long one's fold.
  const callsOf = new Map<number, Call[]>();
  const begin = (seq: number, call: Call) => {
    calls.set(seq, call);
    callsOf.set(call.request, [...(callsOf.get(call.request) ?? []), call]);
  };
  // The call of REQUEST's answer that the drive names by ID, among those with no line yet. Where the server sent no id,
  // or one that another call has, the drive gave the call its own (#431), and it runs an answer's calls in order.
  const callNamed = (request: number, id: string) => {
    const left = (callsOf.get(request) ?? []).filter((c) => !c.line);
    return left.find((c) => c.id === id) ?? left[0];
  };
  const forks = new Map<number, { fork: LineOf<'fork'>; request?: number; settled?: LineOf<'fork.settled'>; patches: LineOf<'patch'>[]; audited?: string[] }>();
  const entries = new Map<string, Mutable<Omit<MemoryEntry, 'fresh' | 'landedAt'>> & { seq: number; carried?: number }>();
  // An id diet aliased to the live entry already holding its content (a restated add), to that entry's id.
  const aliases = new Map<string, string>();
  // The entries that have held each text, by the text, as diet's `by_content`: a restated add is looked up here. To search
  // every entry for each add would be nine tenths of a long session's fold, and the page folds its log again and again.
  const byText = new Map<string, Set<string>>();
  // The tangent open now (#608), the turns asked inside each, and the turns a close rolled the trunk back over. A session
  // that goes on from another's end counts on from its tangents, and holds the one still open there (log v55).
  let openTangent: string | undefined = start.resumed_from?.tangent;
  let tangentsOpened = start.resumed_from?.tangents ?? 0;
  const tangentTurns = new Map<string, number[]>(openTangent !== undefined ? [[openTangent, []]] : []);
  const rolledBack = new Set<number>();

  // What the operator said while a turn ran (v53): every message by its `steer` line, and those still held.
  const steers = new Map<number, LineOf<'steer'>>();
  const waiting = new Map<number, LineOf<'steer'>>();
  let returned: Returned[] = [];
  /** They said something here, so what an earlier session gave back is what they sent, or is what they made of it. */
  const saidHere = () => {
    returned = returned.filter((back) => back.given === undefined);
  };
  // How many outputs of the earlier session the turn that ends takes out of the conversation.
  let earlierOutputs = 0;
  // The server may refuse for good what stands further back in what came from an earlier session (#1223). It may be so as
  // long as it has answered nothing here. The last turn that says so is the second that it refused or a later one, and
  // nothing left with it. A request that was only too long counts once the context was rebuilt here, since that may be all
  // it takes. `diet` tells it the same way (`refuses_the_earlier`), until the model was left its notes alone.
  let mayRefuseEarlier = (start.resumed_from?.turns ?? 0) > 0 || start.resumed_from?.refilled === true || start.carried_from !== undefined;
  let refusedTurns = 0;
  let rebuiltHere = false;
  let earlierLeft = false;
  let refusesEarlierAt: number | undefined;
  // The last turn before the model was left its notes alone: nothing of a turn up to it is in the conversation any more.
  let notesAloneAfter = 0;
  const refusesNoMore = () => {
    mayRefuseEarlier = false;
    refusesEarlierAt = undefined;
  };
  // The operator's last change of model (#1182), and the model that the conversation last went to. A session that goes on
  // from another's end has a conversation before its first request, which goes to its own model unless that is changed.
  let changed: LineOf<'model.changed'> | undefined;
  let readBy: string | undefined = (start.resumed_from?.turns ?? 0) > 0 ? start.model : undefined;
  // The level of effort that the next request asks for, their change of it that no message has gone after, and the level
  // that the conversation last went at.
  let effort = start.template_kwargs?.reasoning_effort;
  let turned: LineOf<'effort.changed'> | undefined;
  let wentAt: { readonly effort: string | undefined } | undefined = readBy !== undefined ? { effort } : undefined;
  // The one that joined last, whose notices follow it, until the request that carries it.
  let joined: number | undefined;
  const joinedNotices = new Map<number, string[]>();
  // The person's own commands, by their `shell` line, and by the message whose notice told the model of each.
  const shells = new Map<number, { readonly line: LineOf<'shell'>; end?: LineOf<'shell.ended'>; told?: { readonly message: number; readonly turn: number; refused?: boolean } }>();
  // What came since the trunk's last answer, which no answered request has carried, each by its line: the ask, the messages
  // that joined a turn, the calls that ran, and the commands that were told of. A turn's end does not empty it: the next
  // turn's request carries it again, but for an ask, which leaves where nothing was answered after it. And whether the
  // turn's last request came back as one that the server would not take, now or again (`not_taken` in
  // `diet/src/formats/log.rs`).
  const nothing = () => ({ ask: undefined as LineOf<'ask'> | undefined, said: [] as number[], calls: [] as LineOf<'tool_call'>[], shells: [] as number[] });
  let since = nothing();
  let notTaken = false;
  let tooLong = false;
  // The messages and the calls that `diet` then leaves out of the conversation, though their turn stays in it.
  const leftOut = new Set<number>();
  const toldWith = new Map<number, number[]>();
  // What the server said as it refused the pictures of a message or of a call, by its line (log v60), and the ones from
  // before a message, by its ask. And the requests that met a refusal of a picture.
  const unseen = new Map<number, string>();
  const olderUnseen = new Map<number, string>();
  const metRefusal = new Set<number>();
  /** The lines that have a picture, of what came since the trunk's last answer. */
  const pictured = () => [since.ask, ...since.said.map((seq) => steers.get(seq)), ...since.calls].flatMap((line) => (line && picturesIn(line.files) > 0 ? [line.seq] : []));
  /** The trunk's REQUEST is answered, so the server took what it held. It held the pictures too, where it met no refusal of one: another request had, and failed after that. */
  const took = (request: number) => {
    if (!metRefusal.has(request)) for (const seq of pictured()) unseen.delete(seq);
    since = nothing();
    refusesNoMore();
  };

  type Slot =
    | { kind: 'user'; turn: number; steer?: number }
    | { kind: 'assistant'; request: number }
    | { kind: 'tool'; call: number }
    | { kind: 'shell'; shell: number }
    | { kind: 'settled'; line: LineOf<'turn.settled'>; earlierOutputs?: number }
    | { kind: 'model'; line: LineOf<'model.changed'> }
    | { kind: 'effort'; line: LineOf<'effort.changed'>; by?: string }
    | { kind: 'server'; line: LineOf<'mcp.ended'> }
    | ({ kind: 'undone' } & TakenBack);
  const system = start.head.find((m) => m.role === 'system');
  const eras: { meditation?: LineOf<'meditation'>; reconcile?: Reconcile; system: SystemNode; slots: Slot[] }[] = [
    {
      system: {
        kind: 'system',
        // Part of a line, not the whole of one: the line's own id is its session start, or its meditation.
        id: `system/${start.seq}`,
        text: system?.content ?? '',
        ...(start.system_tokens !== undefined ? { tokens: start.system_tokens } : {}),
        ...provenance(start),
      },
      slots: [],
    },
  ];
  const era = () => eras[eras.length - 1]!;

  const unknown = new Map<string, number>();
  const settles = new Map<number, LineOf<'turn.settled'>>();
  const offTrunk = new Map<number, OffTrunk>();
  // Each turn's trunk requests, in order: a failed or timed-out turn keeps every step a later request followed (#541).
  const trunkRequestsOfTurn = new Map<number, number[]>();
  /** Turns whose latest trunk response hit the output cap. */
  const cappedTurns = new Set<number>();
  const gaps: Folded<GapNode>[] = [];
  let lastSettled: number | undefined;
  // The phase it opens in: the graph's opening phase (log v7, #563), or a placed recording's own `phase`.
  // `phase` is a placed log's spelling of `opening_phase`: it declares v3 or v4, before the key arrived (v7, #563).
  let phase = start.opening_phase ?? start.phase ?? '';
  let proposal: { call: string; from?: string; to: string; reason?: string; evidence?: PhaseEvidence } | undefined;
  let asked: { to: string; meditate: boolean } | undefined;
  let answered: { to: string; accepted: boolean; reason?: string } | undefined;
  let inForce = start.phase_document;
  let held: { atTurn: number; reason: string; unaddressed: readonly string[] } | undefined;
  // The last meditation's seq: an audit forked after it belongs to the next one.
  let lastMeditation = -1;
  // The rulings on phase proposals, each put on the call that it names once every line is read.
  const ruled: LineOf<'phase.ruled'>[] = [];
  let openTurn: number | undefined;
  let lastAskSeq = -1;
  // The state as the log says it, when it says it (`diet` logs every move; a script logs only the end).
  let settledTo: LineOf<'settlement'>['to'] | undefined;
  let queuedFork: { readonly question: string; readonly t: number } | undefined;
  let refusedFork: { readonly question: string; readonly because: string } | undefined;
  const filesChanged = new Map<number, LineOf<'files.changed'>>();
  // The turns that were taken back and stood before the line SEQ.
  let drawn = 0;
  const undoneBefore = (seq: number) => {
    for (; takenBack[drawn] !== undefined && takenBack[drawn]!.undone.from < seq; drawn += 1) era().slots.push({ kind: 'undone', ...takenBack[drawn]! });
  };

  for (const e of lines) {
    undoneBefore(e.seq);
    switch (e.kind) {
      case 'session.start':
        version = e.version;
        break;
      case 'refused':
        // Refused at the gap, with no trunk answer to cut at. While the session awaits, a fork is refused only once none is queued.
        if (queuedFork !== undefined && e.command === 'fork' && e.during === 'awaiting') {
          refusedFork = { question: queuedFork.question, because: e.because };
          queuedFork = undefined;
        }
        break;
      case 'stop.asked':
        break;
      case 'fork.queued':
        queuedFork = { question: e.question, t: e.t };
        refusedFork = undefined;
        break;
      case 'idle.gap': {
        const opened = settles.get(e.opened_by);
        const measured = e.notice + e.read + e.compose + e.away + e.blocked;
        gaps.push(
          brand<GapNode>({
            id: id(e.seq),
            openedBy: id(e.opened_by),
            notice: e.notice,
            read: e.read,
            compose: e.compose,
            away: e.away,
            blocked: e.blocked,
            endedBy: e.ended_by,
            ...(opened ? { residual: measured - (e.t - opened.t) } : {}),
            ...provenance(e),
          }),
        );
        break;
      }
      case 'settlement':
        settledTo = e.to;
        if (e.to === 'ended') {
          queuedFork = undefined;
          refusedFork = undefined;
          refusesNoMore();
        }
        break;
      case 'steer':
        saidHere();
        refusedFork = undefined;
        steers.set(e.seq, e);
        waiting.set(e.seq, e);
        break;
      case 'steered':
        waiting.delete(e.steer);
        joined = e.steer;
        since.said.push(e.steer);
        era().slots.push({ kind: 'user', turn: e.turn, steer: e.steer });
        break;
      case 'steer.returned': {
        const back = steers.get(e.steer);
        if (back) returned.push({ steer: e.steer, text: back.text, ...(back.files ? { files: back.files } : {}) });
        waiting.delete(e.steer);
        break;
      }
      case 'model.changed':
        changed = e;
        era().slots.push({ kind: 'model', line: e });
        break;
      case 'effort.changed': {
        const { slots } = era();
        const { request } = e;
        if (request === undefined) {
          turned = e;
          effort = e.to;
          slots.push({ kind: 'effort', line: e });
          break;
        }
        const refused = generations.get(request)?.request;
        // A refusal is one model's: where a fork asked another than the session's, the session's level stands.
        const by = refused?.fork !== undefined ? forks.get(refused.fork)?.fork.model : undefined;
        if (by === undefined && effort === e.from) effort = e.to;
        if (refused?.lane === 'trunk') wentAt = { effort: e.to };
        // Before the answer that came of it, when the request was the trunk's.
        const answer = slots.findIndex((slot) => slot.kind === 'assistant' && slot.request === request);
        slots.splice(answer < 0 ? slots.length : answer, 0, { kind: 'effort', line: e, ...(by !== undefined ? { by } : {}) });
        break;
      }
      case 'ask.returned':
        returned.push({ steer: e.seq, text: e.text, given: { session: start.opened, files: e.files ?? [] } });
        break;
      case 'earlier.left_out':
        if (e.said) returned.push({ steer: e.seq, text: e.said.join('\n\n'), given: { session: start.opened, files: e.files ?? [] } });
        earlierOutputs = e.outputs;
        earlierLeft = true;
        break;
      case 'ask':
        // A cut turn that goes on by itself (#1151) is nothing that they said here.
        if (e.resumed_meditation_seq === undefined) saidHere();
        asks.set(e.turn, e);
        // What waited beside the refused fork is asked at once, before the operator could read why.
        if (e.steer !== undefined) waiting.delete(e.steer);
        else refusedFork = undefined;
        joined = undefined;
        if (openTangent !== undefined) tangentTurns.get(openTangent)?.push(e.turn);
        openTurn = e.turn;
        lastAskSeq = e.seq;
        since.ask = e;
        era().slots.push({ kind: 'user', turn: e.turn });
        break;
      case 'request':
        generations.set(e.seq, { request: e, deltas: [], frames: [] });
        if (e.lane === 'trunk') {
          joined = undefined;
          readBy = changed?.to ?? start.model;
          wentAt = { effort };
          turned = undefined;
          notTaken = false;
          trunkAt = e.seq;
          if (!firstRequestOfTurn.has(e.turn)) firstRequestOfTurn.set(e.turn, e.seq);
          trunkRequestsOfTurn.set(e.turn, [...(trunkRequestsOfTurn.get(e.turn) ?? []), e.seq]);
          // A later step on the trunk: the cap that matters is the latest step's.
          cappedTurns.delete(e.turn);
          era().slots.push({ kind: 'assistant', request: e.seq });
        } else if (e.fork !== undefined) {
          const f = forks.get(e.fork);
          if (f) f.request = e.seq;
        }
        break;
      case 'delta': {
        const g = generations.get(e.request);
        if (!('tool_call' in e) || e.tool_call === undefined) {
          g?.deltas.push(e);
          break;
        }
        // A fragment placed after its response (an authored call, `place.ts`) is not the answer being written.
        if (g && !g.response) g.deltas.push(e);
        const piece = e.tool_call;
        const key = `${e.request}/${piece.index}`;
        const at = callAt.get(key);
        const call = at !== undefined ? calls.get(at) : undefined;
        if (call) {
          call.args += piece.arguments;
          if (!call.id && piece.id !== undefined) call.id = piece.id;
          if (call.name === undefined && piece.name !== undefined) call.name = piece.name;
        } else {
          begin(e.seq, { request: e.request, t: e.t, first: e, ...(piece.id !== undefined ? { id: piece.id } : {}), ...(piece.name !== undefined ? { name: piece.name } : {}), args: piece.arguments });
          callAt.set(key, e.seq);
          // Only the trunk's calls are the trunk's rows: a fork's own calls (its `update_record`) belong to its branch.
          if (generations.get(e.request)?.request.lane === 'trunk') era().slots.push({ kind: 'tool', call: e.seq });
        }
        break;
      }
      case 'progress':
        generations.get(e.request)?.frames.push(e);
        break;
      case 'response': {
        const g = generations.get(e.to_request);
        if (g) g.response = e;
        if (g?.request.lane === 'trunk') took(e.to_request);
        if (g && e.capped && g.request.lane === 'trunk' && g.request.turn !== undefined) cappedTurns.add(g.request.turn);
        break;
      }
      case 'cancelled': {
        const g = generations.get(e.request);
        if (g) g.cancelled = e;
        // It had begun its answer, so the server took what the request held.
        if (g?.request.lane === 'trunk' && e.partial !== '') took(e.request);
        break;
      }
      case 'request.failed': {
        const g = generations.get(e.request);
        if (g) g.failed = e;
        if (g?.request.lane === 'trunk') {
          tooLong = e.reason === 'context_overflow';
          notTaken = (tooLong && e.inferred !== true) || e.reason === 'refusal' || [400, 403, 413, 422].includes(e.status ?? 0);
        }
        break;
      }
      case 'tool_call': {
        // A call that the output cap cut off leaves with its answer.
        if (generations.get(e.request)?.response?.capped !== true) since.calls.push(e);
        const streamed = callNamed(e.request, e.id);
        if (streamed) streamed.line = e;
        else {
          // A call whose fragments the log does not carry: drawn from its line alone.
          begin(e.seq, { request: e.request, t: e.t, id: e.id, name: e.name, args: e.arguments, line: e });
          era().slots.push({ kind: 'tool', call: e.seq });
        }
        break;
      }
      case 'turn.settled':
        settles.set(e.seq, e);
        if (endedShort(e.reason)) offTrunk.set(e.turn, e.reason);
        lastSettled = e.seq;
        // A step that the turn failed in is not in the conversation, nor is one past its limit.
        if (['failed', 'timeout', 'api_cap', 'max_steps'].includes(e.reason)) {
          const last = trunkRequestsOfTurn.get(e.turn)?.at(-1);
          since.calls = since.calls.filter((call) => call.request !== last);
        }
        // The server refused what no answer had followed, and the model does not have it.
        if (notTaken) {
          for (const shell of since.shells) shells.get(shell)!.told!.refused = true;
          // Before log v56 a turn kept the rest of it.
          if (start.version >= 56) for (const seq of [...since.said, ...since.calls.map((call) => call.seq)]) leftOut.add(seq);
          since = nothing();
          if (rebuiltHere || !tooLong) {
            refusedTurns += 1;
            if (mayRefuseEarlier && refusedTurns > 1 && !earlierLeft) refusesEarlierAt = e.seq;
          }
        }
        notTaken = false;
        earlierLeft = false;
        if (openTurn === e.turn) openTurn = undefined;
        // A turn that ended on its own, or was cancelled (the message says so), needs no mark.
        if (e.reason !== 'final' && e.reason !== 'cancelled') era().slots.push({ kind: 'settled', line: e, ...(earlierOutputs > 0 ? { earlierOutputs } : {}) });
        earlierOutputs = 0;
        break;
      case 'fork':
        if (e.at !== undefined) forkCutAt.set(e.seq, e.at);
        if (queuedFork !== undefined && e.queued_at === queuedFork.t) queuedFork = undefined;
        if (e.trigger === 'operator') refusedFork = undefined;
        // A meditation's audit (#646) rules on the working memory live when it opens: what it leaves alone, it kept.
        forks.set(e.seq, { fork: e, patches: [], ...(e.lane === 'audit' ? { audited: [...entries.values()].filter((x) => x.state === 'live').map((x) => x.id) } : {}) });
        break;
      case 'fork.settled': {
        const f = forks.get(e.fork);
        if (f) f.settled = e;
        break;
      }
      case 'patch': {
        // A fork's patch is drawn on its branch too; the trunk's own (a `lane`, #627) only in working memory.
        if (e.fork !== undefined) forks.get(e.fork)?.patches.push(e);
        // An id diet aliased to the entry holding its content names that entry (`WorkingObject::add`'s `Deduped`).
        const held = (entry: string) => aliases.get(entry) ?? entry;
        const key = normalised(e.entry.text);
        // A restated add -- its content, whitespace collapsed, already a live entry's -- is diet's alias, not an entry.
        if (e.op === 'add' && !entries.has(e.entry.id)) {
          const holds = (x: Pick<MemoryEntry, 'state' | 'text'> | undefined) => x?.state === 'live' && normalised(x.text) === key;
          const holders = [...(byText.get(key) ?? [])].filter((x) => holds(entries.get(x)));
          // The first entry of them, where several hold it.
          const holder = holders.length > 1 ? [...entries.values()].find(holds)?.id : holders[0];
          if (holder !== undefined) {
            aliases.set(e.entry.id, holder);
            break;
          }
        }
        const target = held(e.entry.id);
        const old = entries.get(target);
        const base = {
          ...(e.entry.category !== undefined ? { category: e.entry.category } : {}),
          // diet writes it on the entry (log v31); a recording in the surface's older shape, on the patch (#374).
          ...((authority) => (authority !== undefined ? { authority } : {}))(authorityOf(e)),
          text: e.entry.text,
          by: id(e.seq),
          seq: e.seq,
          ...provenance(e),
        };
        // A state change (diet's `Resolve`, `Retire`, `Park`): the entry leaves working memory's live set, its text kept.
        const leaves: Partial<Record<string, EntryState>> = { retire: 'retired', resolve: 'resolved', park: 'parked' };
        const left = leaves[e.op];
        if (left !== undefined) {
          if (old) entries.set(target, { ...old, state: left, by: id(e.seq), seq: e.seq, op: e.op, from: [...old.from, e.seq] });
          break;
        }
        if (e.op === 'supersede' && e.supersedes) {
          const replaced = entries.get(held(e.supersedes));
          if (replaced) entries.set(replaced.id, { ...replaced, state: 'superseded', by: id(e.seq), seq: e.seq, from: [...replaced.from, e.seq] });
        }
        const anew = e.op === 'add' || e.op === 'supersede' || !old;
        byText.set(key, (byText.get(key) ?? new Set()).add(anew ? e.entry.id : target));
        if (anew) {
          const source = e.lane ?? (e.fork !== undefined ? forks.get(e.fork)?.fork.lane : undefined);
          entries.set(e.entry.id, {
            id: e.entry.id,
            state: 'live',
            ...base,
            ...(e.op !== 'add' && e.op !== 'supersede' ? { op: e.op } : {}),
            // One made in a tangent that an undo has taken back since is in none.
            ...(e.tangent !== undefined && e.tangent === openTangent ? { tangent: e.tangent } : {}),
            ...(e.lane !== undefined ? { lane: e.lane } : {}),
            ...(source !== undefined ? { source } : {}),
            ...(e.entry.pinned === true ? { pinned: true as const } : {}),
            ...(e.carried === true ? { carried: e.seq } : {}),
          });
          break;
        }
        // Any other op rewrites the entry, keeps its state, and is shown by name.
        entries.set(target, { ...old, ...base, op: e.op, from: [...old.from, e.seq] });
        break;
      }
      // The operator's flag (#150): a note on the entry, its state unchanged.
      case 'flag': {
        const flagged = entries.get(e.entry);
        if (flagged) entries.set(e.entry, { ...flagged, flag: e.note });
        break;
      }
      // A model's patch refused over the operator's entry (#150): nothing in working memory changed.
      case 'patch.refused': {
        const target = entries.get(e.entry);
        // From v41 every refused change is a chip (#1050): its entry waits on the operator until a `correction` answers.
        const chip = version >= 41;
        if (target) {
          entries.set(e.entry, {
            ...target,
            refusedWrites: [...(target.refusedWrites ?? []), { op: e.op, by: e.fork !== undefined ? `fork ${e.fork}` : (e.lane ?? 'the model') }],
            ...(chip ? { waiting: [...(target.waiting ?? []), e.seq] } : {}),
          });
        }
        // With no `capture` line naming its request, the trunk's latest: a chip is never left without a turn to sit by.
        const at = e.fork !== undefined ? forkCutAt.get(e.fork) : (captureAt ?? trunkAt);
        if (chip && at !== undefined) {
          corrections.set(at, [...(corrections.get(at) ?? []), { seq: e.seq, op: e.op, entry: e.entry, ...(e.text !== undefined ? { text: e.text } : {}), ...(e.why !== undefined ? { why: e.why } : {}) }]);
          correctionAt.set(e.seq, at);
        }
        break;
      }
      case 'delivered':
        deliveries.set(e.turn, e);
        break;
      case 'recalled':
        recalls.set(e.turn, e);
        break;
      case 'shell':
        shells.set(e.seq, { line: e });
        era().slots.push({ kind: 'shell', shell: e.seq });
        break;
      case 'shell.ended': {
        const shell = shells.get(e.shell);
        if (shell) shell.end = e;
        break;
      }
      case 'files.changed':
        filesChanged.set(e.turn, e);
        break;
      // It is drawn where its turn stood.
      case 'turn.undone':
        break;
      case 'notice':
        if (e.shell !== undefined) {
          const message = joined ?? asks.get(e.turn)?.seq;
          const shell = shells.get(e.shell);
          if (message === undefined || !shell) break;
          shell.told = { message, turn: e.turn };
          since.shells.push(e.shell);
          toldWith.set(message, [...(toldWith.get(message) ?? []), e.shell]);
        } else if (joined !== undefined) joinedNotices.set(joined, [...(joinedNotices.get(joined) ?? []), e.text]);
        else notices.set(e.turn, [...(notices.get(e.turn) ?? []), e.text]);
        break;
      // A background job's end (#614): onto the call that started it; what it said reaches the model as the next ask's
      // notice.
      case 'background.ended':
        backgroundEnds.set(e.job, e);
        break;
      case 'mcp.ended':
        stopped.add(e.server);
        era().slots.push({ kind: 'server', line: e });
        break;
      // A call near its timeout (#613): the surface's warning, which the model never sees -- onto the running call.
      case 'timeout.near': {
        const warned = callNamed(e.request, e.call);
        if (warned) warned.near = e;
        break;
      }
      // A call that waits for the first copy of the project's files (#1180), and the same call once it waits no more.
      case 'files.awaited': {
        const waits = callNamed(e.request, e.call);
        if (waits) waits.copying = e.wait_ms === undefined;
        break;
      }
      // A fork screened out of its gap (#611): no branch to draw; folded into no node yet.
      case 'fork.skipped':
        break;
      // A fork a shadow warrant would have cut (#1021): never sent; onto the step it would have fired at, quietly.
      case 'fork.shadowed':
        shadowAt.set(e.seq, e.at);
        shadows.set(e.at, [...(shadows.get(e.at) ?? []), { seq: e.seq, why: e.why, trigger: e.trigger, ask: e.ask, ...(e.question !== undefined ? { question: e.question } : {}), offered }]);
        break;
      // The operator's answer to a shadow offered as a suggestion (#1031): onto the shadow it answers.
      case 'suggestion': {
        const at = shadowAt.get(e.shadow);
        if (at !== undefined) shadows.set(at, (shadows.get(at) ?? []).map((shadow) => (shadow.seq === e.shadow ? { ...shadow, answer: e.outcome } : shadow)));
        break;
      }
      // A server's 429 or 529, retried (#555): onto the request that waits.
      case 'request.retried': {
        const g = generations.get(e.request);
        if (g) g.retried = e;
        // A side call's refusal of a picture says nothing here, because the trunk's own request tries it again.
        if (e.image_refused === undefined || g?.request.lane !== 'trunk') break;
        // The server refused each picture that had come since the trunk's last answer, and the model never got one of them.
        // Where none had come, or where the request is refused again without them, the older ones are why.
        const came = pictured();
        const older = came.length === 0 || metRefusal.has(e.request);
        const ask = asks.get(g.request.turn);
        const refused = older ? olderUnseen : unseen;
        for (const seq of older ? (ask ? [ask.seq] : []) : came) if (!refused.has(seq)) refused.set(seq, e.image_refused);
        metRefusal.add(e.request);
        break;
      }
      // A scenario runner's grade of an attempt (#942): the operator's verdict, never the model's, drawn on no node yet.
      case 'grade':
        break;
      // A meditation a session that never meditates did not make (#932): nothing changed, drawn on no node yet.
      case 'meditation.skipped':
        break;
      // A trunk request held for the forks in flight (#782): its wait, drawn on no node yet.
      case 'trunk.waited':
        break;
      // A trunk request's output cap clamped beside the forks in flight (#782): drawn on no node yet.
      case 'trunk.clamped':
        break;
      // A meditation held for the operator (#150's gate): it waits on them until the next meditation line, the refill.
      case 'meditation.held':
        held = { atTurn: e.at_turn, reason: e.reason, unaddressed: e.unaddressed };
        break;
      // The operator's wrap (#1030): onto the call whose result it replaced.
      case 'wrapped':
        wraps.set(e.call, e);
        break;
      // The operator's note on a gesture (#1037): the page draws it later; the API comes first.
      case 'operator.note':
        break;
      // The operator's answer to a correction's chip (#1050): on the chip, and its entry no longer waits.
      case 'correction': {
        // Only a suggestion is withdrawn (v44): the reader refuses the word on a correction.
        const outcome = e.outcome;
        if (outcome === 'withdrawn') break;
        const at = correctionAt.get(e.refused);
        if (at !== undefined) corrections.set(at, (corrections.get(at) ?? []).map((chip) => (chip.seq === e.refused ? { ...chip, answer: outcome } : chip)));
        for (const [id, entry] of entries) {
          if (entry.waiting?.includes(e.refused)) entries.set(id, { ...entry, waiting: entry.waiting.filter((seq) => seq !== e.refused) });
        }
        break;
      }
      // The operator's wrap, accepted (#1030): waiting until its `wrapped` line.
      case 'wrap.accepted':
        wrapsAccepted.add(e.call);
        break;
      case 'reminded':
        reminders.set(e.turn, e);
        break;
      case 'phase.noted':
        phaseNotes.set(e.turn, e);
        break;
      case 'capture':
        captureAt = e.request;
        captures.set(`${e.request}/${e.call}`, e);
        // The model's phase proposal (#651): the latest one waits on the operator until a ruling names its call.
        if (e.tool === 'propose_phase_transition' && e.outcome === 'proposed' && e.to !== undefined) {
          const made = [...calls.values()].find((c) => c.request === e.request && (c.line?.id ?? c.id) === e.call) ?? callNamed(e.request, e.call);
          const args = objectOf(made?.args ?? '');
          proposal = { call: e.call, ...(e.from !== undefined ? { from: e.from } : {}), to: e.to, ...(typeof args['reason'] === 'string' ? { reason: args['reason'] } : {}) };
        }
        break;
      case 'phase.ruled': {
        ruled.push(e);
        if (proposal?.call === e.call) proposal = undefined;
        asked = undefined;
        // "keep" (v7's "continue") moves the phase with no meditation; "meditation" is followed by the meditation line,
        // which moves it -- and only then is the new phase's document in force, its moves and ground rules (the app
        // audit's page walk, F6). A move the phase makes leaves the model's last answer about one behind (F16).
        if (e.choice === 'keep' || e.choice === 'continue') {
          phase = e.to;
          answered = stillSaid(answered, e.to);
          if (e.phase_document) inForce = e.phase_document;
        }
        break;
      }
      // The two keys (#788): the model's proposal waits on the operator's ruling; the operator's, on the model's answer.
      case 'phase.proposed': {
        const evidence = { steps: e.phase_steps, tokens: e.phase_tokens, sinceMeditation: e.tokens_since_meditation, manualMeditation: e.meditated_by_hand };
        if (e.by === 'model' && e.call !== undefined)
          proposal = { call: e.call, ...(e.from !== undefined ? { from: e.from } : {}), to: e.to, ...(e.reason !== undefined ? { reason: e.reason } : {}), evidence };
        else if (e.by === 'operator') {
          asked = { to: e.to, meditate: e.meditate ?? true };
          answered = undefined;
        }
        break;
      }
      case 'phase.answered':
        if (asked) answered = { to: asked.to, accepted: e.accepted, ...(e.reason !== undefined ? { reason: e.reason } : {}) };
        asked = undefined;
        break;
      case 'phase.started':
        phase = e.phase;
        if (e.phase_document) inForce = e.phase_document;
        break;
      case 'meditation': {
        held = undefined;
        rebuiltHere = true;
        if (e.earlier_left_out) {
          refusesEarlierAt = undefined;
          notesAloneAfter = e.at_turn;
        }
        if (e.phase) {
          phase = e.phase.to;
          answered = stillSaid(answered, e.phase.to);
        }
        if (e.phase_document) inForce = e.phase_document;
        // What the model was sent after the meditation -- `diet`'s `meditation::render::refill`, whose output the record's head
        // check verifies: since #597 the head as it was and a user message carrying the render (and the tool outputs
        // the meditation carried, #553, then the operator's asks it compacted away, v45, N3); before, the head's system
        // message, a blank line, then the render.
        const message = 'placement' in e && e.placement === 'message';
        const rendered: SystemNode = {
          kind: 'system',
          id: `system/${e.seq}`,
          text: message
            ? `<summary>\n${e.render}${'outputs' in e && e.outputs !== undefined ? e.outputs : ''}${'asks' in e && e.asks !== undefined ? e.asks : ''}\n</summary>`
            : system
              ? `${system.content}\n\n${e.render}`
              : e.render,
          ...(message ? { placement: 'message' as const } : {}),
          ...(e.render_tokens !== undefined ? { tokens: e.render_tokens } : {}),
          render: e.render_version !== undefined ? `v${e.render_version}` : (e.frame ?? 'frame not recorded'),
          ...provenance(e),
        };
        // Its reconcile (#150, DoD 4): the latest audit forked since the last meditation, and what it was given and gave.
        const audit = [...forks.values()].filter((f) => f.fork.lane === 'audit' && f.fork.seq > lastMeditation).at(-1);
        const live = () => [...entries.values()].filter((x) => x.state === 'live').map((x) => ({ id: x.id, text: x.text }));
        const reconcile: Reconcile | undefined = audit
          ? {
              before: (audit.audited ?? []).map((entry) => ({ id: entry, text: entries.get(entry)?.text ?? entry })),
              changes: (e.operator_changes ?? []).map((change) => {
                const detail = change.kind === 'flag' ? entries.get(change.entry)?.flag : change.kind === 'edit' ? entries.get(change.entry)?.text : undefined;
                return { entry: change.entry, kind: change.kind, ...(detail !== undefined ? { detail } : {}) };
              }),
              ...(() => {
                const answerOf = (f: { request?: number }) => (f.request !== undefined ? generations.get(f.request)?.response?.text?.trim() : undefined);
                // An audit run in chunks (#854) answers in each: every chunk's answer, in chunk order, each under its number.
                if (audit.fork.chunk !== undefined) {
                  const chunks = [...forks.values()]
                    .filter((f) => f.fork.lane === 'audit' && f.fork.at === audit.fork.at && f.fork.chunk !== undefined && f.fork.seq > lastMeditation)
                    .sort((a, b) => a.fork.chunk! - b.fork.chunk!);
                  const answers = chunks.flatMap((f) => (answerOf(f) !== undefined ? [`chunk ${f.fork.chunk} of ${chunks.length}\n${answerOf(f)!}`] : []));
                  return answers.length > 0 ? { answer: answers.join('\n') } : {};
                }
                const text = answerOf(audit);
                return text !== undefined ? { answer: text } : {};
              })(),
              after: live(),
            }
          : undefined;
        lastMeditation = e.seq;
        // A meditation clears the flags its reconcile addressed. One it left unaddressed (the line's `unaddressed`) stays
        // pending to the next meditation, which marks it again (diet's `operator_carried`, #749).
        const pending = new Set(e.unaddressed ?? []);
        for (const [key, entry] of entries) {
          if (entry.flag === undefined || pending.has(key)) continue;
          const addressed = { ...entry };
          delete addressed.flag;
          entries.set(key, addressed);
        }
        eras.push({ meditation: e, ...(reconcile ? { reconcile } : {}), system: rendered, slots: [] });
        break;
      }
      case 'tangent.open':
        openTangent = e.id;
        tangentsOpened += 1;
        tangentTurns.set(e.id, []);
        break;
      case 'tangent.close': {
        // Dropped entries retire and parked ones are set aside -- the archive keeps both; the trunk returns to the open.
        const rule = (ids: readonly string[], state: EntryState) => {
          for (const entry of ids) {
            const old = entries.get(entry);
            if (old) entries.set(entry, { ...old, state, by: id(e.seq), seq: e.seq, from: [...old.from, e.seq] });
          }
        };
        rule(e.dropped, 'retired');
        rule(e.parked, 'parked');
        for (const turn of tangentTurns.get(e.id) ?? []) rolledBack.add(turn);
        if (openTangent === e.id) openTangent = undefined;
        break;
      }
      default: {
        // Every kind the log names is handled above -- `never` keeps the
        // compiler checking that. What reaches here at run time is a kind from a
        // newer drive: the log carries it before the surface draws it.
        const newer: never = e;
        const kind = (newer as { readonly kind: string }).kind;
        unknown.set(kind, (unknown.get(kind) ?? 0) + 1);
      }
    }
  }

  // A ruling names the latest call before it that has its id, since a model may reuse one (#733). A call's own line says
  // which id it has (#431), and that line comes after the ruling on the model's own move.
  const rulings = new Map<number, LineOf<'phase.ruled'>>();
  for (const e of ruled) {
    const named = [...calls.entries()].filter(([at, c]) => (c.line?.id ?? c.id) === e.call && at < e.seq).at(-1)?.[0];
    if (named !== undefined) rulings.set(named, e);
  }

  // When each call began running -- AN INFERENCE, as v3 has no start line (ruled on #300, ruling 3): its response, or
  // the call before it on that response ending, or its own fragment if later. A call whose predecessor has not ended
  // has not begun.
  const callStarts = new Map<number, number>();
  const notBegun = new Set<number>();
  const unanswered = new Set<number>();
  const lastEnded = new Map<number, number | undefined>();
  for (const [key, c] of calls) {
    const answered = generations.get(c.request)?.response?.t;
    if (answered === undefined) unanswered.add(key);
    const before = lastEnded.has(c.request) ? lastEnded.get(c.request) : c.t;
    if (before === undefined) notBegun.add(key);
    callStarts.set(key, Math.max(c.t, answered ?? c.t, before ?? c.t));
    lastEnded.set(c.request, c.line?.t);
  }

  // Trunk nodes, era by era.
  const trunkPrefixAt = (timings: Timings | undefined) => (timings ? timings.prompt_n + timings.cache_n + timings.predicted_n : undefined);
  let previousEraEnd: Timings | undefined;
  const builtEras: Era[] = eras.map((raw, index) => {
    const nodes: TrunkNode[] = raw.slots.map((slot): TrunkNode => {
      /**
       * Whether a turn's ask, or the answer of its request REQUEST, left the model's context (#289). A failed or
       * timed-out one keeps its ask and every step a later request followed, as `diet` does since #541 -- only its last
       * request, the failing step, leaves; one that failed on its first request keeps nothing. A cancelled one keeps its
       * ask, every step, and what it had said when the cancel came, as `diet` does since #575: only a generation the
       * cancel cut before it said anything leaves, and the ask with it when that was the turn's only request. An answer
       * that the output cap ended leaves each of them (#1205): nothing of it ran, and it is no step.
       */
      const outOf = (turn: number | undefined, request?: number): OffTrunk | undefined => {
        // A tangent's close rolled the trunk back over every turn asked inside it (#608): ask and answers alike.
        if (turn !== undefined && rolledBack.has(turn)) return 'rolled-back';
        const why = turn !== undefined ? offTrunk.get(turn) : undefined;
        if (why === undefined) return why;
        const steps = trunkRequestsOfTurn.get(turn!) ?? [];
        const last = steps.at(-1);
        const cutOff = (seq: number | undefined) => seq !== undefined && generations.get(seq)?.response?.capped === true;
        const answered = (seq: number | undefined) => seq !== undefined && generations.get(seq)?.response !== undefined && !cutOff(seq);
        // The steps that a cut turn goes on with ran in another session, and stay since log v58 (#1209), as long as more
        // than the notes does (#1223).
        const rode = start.version >= 58 && turn! > notesAloneAfter && (asks.get(turn!)?.resumed_turn_steps_kept ?? 0) > 0;
        // A request that was refused as too long goes again after a rebuild (#617): that is no step of the turn's (#1200).
        const stepped = rode || steps.slice(0, -1).some(answered);
        // What the last request came to stays too, unless the turn failed in it: a step that nothing followed, or what the
        // model had said when the cancel came.
        const failed = why === 'failed' || why === 'timeout' || why === 'api_cap';
        const stays = !failed && (answered(last) || (generations.get(last ?? -1)?.cancelled?.partial ?? '') !== '');
        if (request === undefined) return stepped || stays ? undefined : why;
        return cutOff(request) || (request === last && !stays) ? why : undefined;
      };
      const ranWith = (message: number) => (toldWith.has(message) ? { ran: toldWith.get(message)!.map((shell) => ({ id: id(shell), command: shells.get(shell)!.line.command })) } : {});
      switch (slot.kind) {
        case 'user': {
          const said = slot.steer !== undefined ? steers.get(slot.steer) : undefined;
          if (said) {
            const out = outOf(slot.turn) ?? (leftOut.has(said.seq) ? 'refused' : undefined);
            return brand<UserNode>({
              kind: 'user',
              id: id(said.seq),
              turn: slot.turn,
              text: said.text,
              logged: { seq: said.seq, text: said.text },
              endedAt: said.t,
              steered: true,
              ...(out ? { outOfContext: out } : {}),
              ...(said.files && said.files.length > 0 ? { files: said.files } : {}),
              ...(unseen.has(said.seq) ? { unseen: unseen.get(said.seq)! } : {}),
              ...(joinedNotices.has(said.seq) ? { noticed: joinedNotices.get(said.seq)!.join('\n\n') } : {}),
              ...ranWith(said.seq),
              ...provenance(said),
            });
          }
          const ask = asks.get(slot.turn)!;
          const firstSeq = firstRequestOfTurn.get(slot.turn);
          const first = firstSeq !== undefined ? generations.get(firstSeq) : undefined;
          const timings = first?.response?.timings;
          return brand<UserNode>({
            kind: 'user',
            id: id(ask.seq),
            turn: slot.turn,
            text: ask.text,
            logged: { seq: ask.seq, text: ask.text },
            endedAt: ask.t,
            ...(timings ? { prefill: { fresh: timings.prompt_n, cached: timings.cache_n } } : {}),
            ...(outOf(slot.turn) ? { outOfContext: outOf(slot.turn)! } : {}),
            ...(ask.files && ask.files.length > 0 ? { files: ask.files } : {}),
            ...(unseen.has(ask.seq) ? { unseen: unseen.get(ask.seq)! } : {}),
            ...(olderUnseen.has(ask.seq) ? { olderUnseen: olderUnseen.get(ask.seq)! } : {}),
            ...(ask.scoping === true ? { scoping: true as const } : {}),
            ...(deliveries.has(slot.turn)
              ? { delivered: { framing: deliveries.get(slot.turn)!.framing, text: deliveries.get(slot.turn)!.text } }
              : {}),
            ...(recalls.has(slot.turn)
              ? { recalled: { recall: recalls.get(slot.turn)!.recall, text: recalls.get(slot.turn)!.text } }
              : {}),
            ...(notices.has(slot.turn) ? { noticed: notices.get(slot.turn)!.join('\n\n') } : {}),
            ...ranWith(ask.seq),
            ...(reminders.has(slot.turn) ? { reminded: reminders.get(slot.turn)!.text } : {}),
            ...(phaseNotes.has(slot.turn) ? { phaseNoted: phaseNotes.get(slot.turn)!.text } : {}),
            ...provenance(ask, first?.response),
          });
        }
        case 'assistant': {
          const g = generations.get(slot.request)!;
          const node: AssistantNode = {
            kind: 'assistant',
            id: id(g.request.seq),
            turn: g.request.turn,
            ...generation(g, trunkSlot, overAt),
            ...(outOf(g.request.turn, g.request.seq) ? { outOfContext: outOf(g.request.turn, g.request.seq)! } : {}),
            ...(g.response ? { logged: loggedOf(g.response) } : {}),
            ...(shadows.has(g.request.seq) ? { shadowed: shadows.get(g.request.seq)! } : {}),
            ...(corrections.has(g.request.seq) ? { corrections: corrections.get(g.request.seq)! } : {}),
            ...provenance(g.request, ...g.deltas.slice(0, 1), g.response, g.cancelled, g.failed),
          };
          return brand(node);
        }
        case 'tool': {
          const c = calls.get(slot.call)!;
          const line = c.line;
          const startedAt = callStarts.get(slot.call)!;
          // The server's output cap ended the answer that made it, so the drive ran no call of that answer (#431). A log
          // that an earlier drive wrote has no line for such a call.
          const answer = generations.get(c.request)?.response;
          const cutOff = answer?.capped === true && (line === undefined || line.outcome === 'cancelled') ? answer : undefined;
          const named = line?.id ?? c.id;
          const text = line?.arguments ?? c.args;
          const confinement = line && (line.confined || line.isolation || line.network) ? { ...(line.confined ? { confined: line.confined } : {}), ...(line.isolation ? { isolation: line.isolation } : {}), ...(line.network ? { network: line.network } : {}) } : undefined;
          return brand<ToolNode>({
            kind: 'tool',
            id: id(slot.call),
            turn: line?.turn ?? generations.get(c.request)?.request.turn ?? 0,
            tool: line?.name ?? c.name ?? '',
            ...(served.has(line?.name ?? c.name ?? '') ? { served: served.get(line?.name ?? c.name ?? '')! } : {}),
            arguments: text,
            args: objectOf(text),
            after: id(c.request),
            ...(c.first?.tool_call ? { index: c.first.tool_call.index } : {}),
            call: named !== undefined ? { request: c.request, id: named } : undefined,
            startedAt,
            running: line === undefined && cutOff === undefined && overAt === undefined && !notBegun.has(slot.call) && !unanswered.has(slot.call),
            ...(line === undefined && c.near ? { nearTimeout: { timeoutMs: c.near.timeout_ms, at: c.near.t } } : {}),
            ...(line === undefined && c.copying === true ? { copying: true as const } : {}),
            ...(line !== undefined ? {} : cutOff ? { outcome: 'capped', endedAt: cutOff.t } : overAt !== undefined ? { outcome: 'cut', endedAt: overAt } : unanswered.has(slot.call) ? { writing: true as const } : notBegun.has(slot.call) ? { waiting: true as const } : {}),
            ...(line
              ? {
                  outcome: cutOff ? 'capped' : line.outcome,
                  ms: Math.max(0, line.t - Math.max(startedAt, line.approval?.decided_at ?? startedAt)),
                  endedAt: line.t,
                  ...(line.argv ? { argv: line.argv } : {}),
                  ...(line.cwd !== undefined ? { cwd: line.cwd } : {}),
                  ...(line.approval ? { approval: line.approval } : {}),
                  ...(asksFirst && !line.approval && line.outcome === 'cancelled' && served.has(line.name) ? { unanswered: true as const } : {}),
                  ...(line.files && line.files.length > 0 ? { files: line.files } : {}),
                  ...(unseen.has(line.seq) ? { unseen: unseen.get(line.seq)! } : {}),
                  ...(() => {
                    const printed = (line.stdout_bytes ?? 0) + (line.stderr_bytes ?? 0);
                    const kept = line.files?.[0]?.bytes ?? 0;
                    return kept >= OUTPUT_FILE_MOST && printed > kept ? { keptInPart: { printed, kept } } : {};
                  })(),
                  ...(confinement ? { confinement } : {}),
                  ...(line.exit !== undefined ? { exit: line.exit } : {}),
                  ...(line.timeout_ms !== undefined ? { timedOutMs: line.timeout_ms } : {}),
                  // A command's output is its stdout; a tool whose line carries none (`read`, `grep`, `glob`) shows what
                  // the model was shown. A refused call's `shown` is its refusal, never an output.
                  ...(line.stdout !== undefined ? { output: line.stdout } : line.outcome === 'ran' && line.shown !== undefined ? { output: line.shown } : {}),
                  ...(line.stderr ? { stderr: line.stderr } : {}),
                  ...(rulings.has(slot.call) ? { ruled: { choice: rulings.get(slot.call)!.choice, to: rulings.get(slot.call)!.to } } : {}),
                  ...(line.reason !== undefined ? { refusal: line.reason } : {}),
                  ...(() => {
                    // What was left out took a wrap's span with it.
                    if (leftOut.has(line.seq)) return { leftOut: true as const };
                    const wrap = wraps.get(line.seq);
                    if (wrap) return { wrapped: { text: wrap.text, turn: wrap.turn, bytesBefore: wrap.bytes_before, bytesAfter: wrap.bytes_after, tailTokens: wrap.tail_tokens } };
                    return wrapsAccepted.has(line.seq) ? { wrapWaiting: true as const } : {};
                  })(),
                  ...(line.background !== undefined
                    ? (() => {
                        const ended = backgroundEnds.get(line.background);
                        const status = ended?.status ?? (overAt !== undefined ? 'cut' : undefined);
                        const outgrown = status === 'cancelled' && (ended?.files?.[0]?.bytes ?? 0) > BACKGROUND_OUTPUT_MOST;
                        return { background: { job: line.background, ...(status !== undefined ? { status } : {}), ...(ended?.exit !== undefined ? { exit: ended.exit } : {}), ...(outgrown ? { outgrown } : {}) } };
                      })()
                    : {}),
                  ...(captures.has(`${c.request}/${line.id}`)
                    ? (() => {
                        const k = captures.get(`${c.request}/${line.id}`)!;
                        return { capture: { outcome: k.outcome, entries: k.entries, ...(k.why !== undefined ? { why: k.why } : {}) } };
                      })()
                    : {}),
                  ...(line.policy !== undefined ? { policy: line.policy } : {}),
                  ...(line.shown !== undefined ? { logged: { seq: line.seq, text: line.shown } } : {}),
                }
              : {}),
            ...provenance(c.first, line),
          });
        }
        case 'shell': {
          const { line, end, told } = shells.get(slot.shell)!;
          // A message that the model never took told it nothing, and one in a closed tangent is not known any more.
          const out = told && (told.refused ? 'refused' : outOf(told.turn));
          return brand<ShellNode>({
            kind: 'shell',
            id: id(line.seq),
            command: line.command,
            cwd: line.cwd,
            isolation: line.isolation,
            network: line.network,
            startedAt: line.t,
            running: end === undefined && !over,
            ...(end === undefined && over ? { outcome: 'cut' as const } : {}),
            ...(end
              ? {
                  outcome: end.outcome,
                  output: end.shown,
                  ms: Math.max(0, end.t - line.t),
                  endedAt: end.t,
                  ...(end.exit !== undefined ? { exit: end.exit } : {}),
                  ...(end.timeout_ms !== undefined ? { timeoutMs: end.timeout_ms } : {}),
                  ...(end.files && end.files.length > 0 ? { files: end.files } : {}),
                }
              : {}),
            ...(told && out === undefined ? { told: id(told.message) } : {}),
            ...(told && out === 'refused' ? { refused: id(told.message) } : {}),
            ...(told && out === 'rolled-back' ? { rolledBack: id(told.message) } : {}),
            ...provenance(line, end),
          });
        }
        case 'settled':
          return brand<SettledNode>({
            kind: 'settled',
            id: id(slot.line.seq),
            turn: slot.line.turn,
            reason: slot.line.reason,
            ...(slot.line.reason === 'failed' && cappedTurns.has(slot.line.turn) ? { capped: true as const } : {}),
            ...(slot.earlierOutputs !== undefined ? { earlierOutputs: slot.earlierOutputs } : {}),
            ...(slot.line.seq === refusesEarlierAt && !over ? { refusesEarlier: { ...(start.carried_from ? {} : { notes: [...entries.values()].filter((entry) => entry.state === 'live').map((entry) => entry.text) }), ...(notesAloneAfter > 0 ? { alone: true as const } : {}) } } : {}),
            endedAt: slot.line.t,
            ...provenance(slot.line),
          });
        case 'model':
          return brand<ModelNode>({
            kind: 'model',
            id: id(slot.line.seq),
            to: slot.line.to,
            ...(slot.line.from === slot.line.to ? { again: true as const } : {}),
            window: slot.line.window,
            windowBy: slot.line.window_by,
            ...(slot.line === changed && readBy !== undefined && readBy !== changed.to ? { unread: true as const } : {}),
            endedAt: slot.line.t,
            ...provenance(slot.line),
          });
        case 'effort': {
          const { from, to, request, said } = slot.line;
          // Another model reads all of it in any case, which its own mark says.
          const ahead = slot.line === turned && wentAt !== undefined && wentAt.effort !== to && readBy === (changed?.to ?? start.model);
          return brand<EffortNode>({
            kind: 'effort',
            id: id(slot.line.seq),
            ...(from !== undefined ? { was: from } : {}),
            ...(to !== undefined ? { to } : {}),
            ...(request !== undefined ? { refused: { ...(said !== undefined ? { said } : {}), ...(slot.by !== undefined ? { by: slot.by } : {}) } } : {}),
            ...(ahead ? { unread: true as const } : {}),
            endedAt: slot.line.t,
            ...provenance(slot.line),
          });
        }
        case 'server': {
          const { server, exit, said } = slot.line;
          return brand<ServerNode>({
            kind: 'server',
            id: id(slot.line.seq),
            name: server,
            ...(exit !== undefined ? { exit } : {}),
            ...(said !== undefined ? { said } : {}),
            endedAt: slot.line.t,
            ...provenance(slot.line),
          });
        }
        case 'undone': {
          const { undone, said, answer, ran, mayBeTheirs } = slot;
          const files = said.flatMap((own) => own.files ?? []);
          return brand<UndoneNode>({
            kind: 'undone',
            id: id(undone.seq),
            text: said.map(({ text }) => text).join('\n\n'),
            ...(files.length > 0 ? { files } : {}),
            answer,
            ran: ran.length > 0,
            servers: [...new Set(ran.flatMap((tool) => served.get(tool)?.server ?? []))],
            mayBeTheirs,
            back: undone.back ?? [],
            backMore: undone.back_more ?? 0,
            left: undone.left ?? [],
            leftMore: undone.left_more ?? 0,
            ...(undone.commit !== undefined ? { commit: undone.commit } : {}),
            ...(undone.kept_in !== undefined ? { keptIn: undone.kept_in } : {}),
            ...(undone.all_stay !== undefined ? { allStay: undone.all_stay } : {}),
            stopped: undone.stopped ?? [],
            endedAt: undone.t,
            ...provenance(undone, ...said),
          });
        }
      }
    });
    const meditationLine = raw.meditation;
    const meditation = meditationLine
      ? brand<MeditationNode>({
          kind: 'meditation',
          id: id(meditationLine.seq),
          atTurn: meditationLine.at_turn,
          t: meditationLine.t,
          reason: meditationLine.reason,
          ...(meditationLine.phase ? { phase: meditationLine.phase } : {}),
          hashBefore: meditationLine.prefix_hash_before,
          hashAfter: meditationLine.prefix_hash_after,
          ...(previousEraEnd ? { prefixBefore: trunkPrefixAt(previousEraEnd)! } : {}),
          ...(meditationLine.render_tokens !== undefined ? { prefixAfter: meditationLine.render_tokens } : {}),
          ...(meditationLine.carried_entries !== undefined && meditationLine.carried_turns !== undefined
            ? { carried: { entries: meditationLine.carried_entries, turns: meditationLine.carried_turns } }
            : {}),
          ...(meditationLine.carry === 'native_summary' ? { summary: true as const } : {}),
          ...(meditationLine.turn_steps_kept !== undefined ? { steps: { kept: meditationLine.turn_steps_kept, collapsed: meditationLine.turn_steps_collapsed ?? 0 } } : {}),
          ...(meditationLine.warm ? { warm: meditationLine.warm } : {}),
          ...(meditationLine.prompt_tokens !== undefined && meditationLine.window !== undefined ? { size: { promptTokens: meditationLine.prompt_tokens, window: meditationLine.window, ...(meditationLine.native_reserve !== undefined ? { reserve: meditationLine.native_reserve + (meditationLine.fork_room ?? 0) } : {}) } } : {}),
          ...(meditationLine.operator_changes !== undefined && meditationLine.operator_changes.length > 0 ? { operatorChanges: meditationLine.operator_changes } : {}),
          ...(meditationLine.unaddressed !== undefined && meditationLine.unaddressed.length > 0 ? { unaddressed: meditationLine.unaddressed } : {}),
          ...(meditationLine.background !== undefined ? { background: backgroundListed(meditationLine.background) } : {}),
          ...(meditationLine.refilled_anyway ? { refilledAnyway: true as const } : {}),
          ...(meditationLine.earlier_left_out ? { notesAlone: true as const } : {}),
          ...(raw.reconcile ? { reconcile: raw.reconcile } : {}),
          ...(meditationLine.newest_turn_tokens !== undefined && meditationLine.tail_tokens !== undefined
            ? { zeroTurns: { newest: meditationLine.newest_turn_tokens, budget: meditationLine.tail_tokens } }
            : {}),
          ...provenance(meditationLine),
        })
      : undefined;
    // The last trunk timings in this era, for the next meditation's "before".
    for (const slot of raw.slots) {
      if (slot.kind === 'assistant') {
        const t = generations.get(slot.request)?.response?.timings;
        if (t && t.predicted_n > 0) previousEraEnd = t;
      }
    }
    return { index, system: brand(raw.system), nodes, ...(meditation ? { meditation } : {}) };
  });

  // An audit's chunks (#854): the forks of one meditation's audit, each with when it ran -- its request to its settling.
  const chunksOf = (fork: LineOf<'fork'>) =>
    [...forks.values()].filter((f) => f.fork.lane === fork.lane && f.fork.at === fork.at && f.fork.chunk !== undefined);
  const ran = (f: { request?: number; settled?: { t: number } }) => ({ from: f.request !== undefined ? generations.get(f.request)?.request.t : undefined, to: f.settled?.t });
  const chunkOf = (fork: LineOf<'fork'>, from: number | undefined, to: number | undefined) => {
    const siblings = chunksOf(fork);
    const overlapped = siblings.some((other) => {
      if (other.fork.seq === fork.seq) return false;
      const them = ran(other);
      return from !== undefined && them.from !== undefined && from < (them.to ?? Infinity) && them.from < (to ?? Infinity);
    });
    return { n: fork.chunk!, of: siblings.length, overlapped };
  };

  // Branches, keyed by the trunk node they came from.
  const branches = new Map<string, Folded<BranchNode>[]>();
  const openForks: LineOf<'fork'>[] = [];
  for (const { fork, request, settled, patches, audited } of forks.values()) {
    const g = request !== undefined ? generations.get(request) : undefined;
    const at = id(fork.at);
    const slot = fork.slot ?? g?.request.slot ?? sideSlot;
    if (!settled) openForks.push(fork);
    const node = brand<BranchNode>({
      kind: 'branch',
      id: id(fork.seq),
      ...(g?.response ? { logged: loggedOf(g.response) } : {}),
      lane: fork.lane,
      slot,
      at,
      ...(fork.cut !== undefined ? { cut: fork.cut } : {}),
      ...(fork.queued_at !== undefined ? { queuedAt: fork.queued_at } : {}),
      why: fork.why,
      question: fork.question,
      ...(fork.imperative !== undefined ? { imperative: fork.imperative } : {}),
      ...(fork.model !== undefined ? { model: fork.model } : {}),
      ...(fork.prefix_tokens !== undefined ? { prefixTokens: fork.prefix_tokens } : {}),
      ...(fork.trigger !== undefined ? { trigger: fork.trigger } : {}),
      // A side call has finished when it settles, after its patches -- not at its response.
      ...(g ? unended(generation(g, slot, overAt)) : {}),
      ...(settled ? { outcome: settled.outcome, endedAt: settled.t } : overAt !== undefined ? { outcome: 'cut', endedAt: overAt } : {}),
      ...(settled?.refused !== undefined ? { refused: settled.refused } : {}),
      ...(fork.hazard !== undefined ? { hazard: fork.hazard } : {}),
      ...(fork.chunk !== undefined ? { chunk: chunkOf(fork, g?.request.t, settled?.t) } : {}),
      ...(audited !== undefined && settled?.outcome === 'value'
        ? (() => {
            const updated = patches.filter((p) => p.op === 'supersede' && p.supersedes !== undefined).map((p) => p.supersedes!);
            const removed = patches.filter((p) => p.op === 'retire').map((p) => p.entry.id);
            return { audit: { kept: audited.filter((x) => !updated.includes(x) && !removed.includes(x)), updated, removed } };
          })()
        : {}),
      patches: patches.map((p) =>
        brand<PatchNode>({
          id: id(p.seq),
          op: p.op,
          entryId: p.entry.id,
          ...(p.entry.category !== undefined ? { category: p.entry.category } : {}),
          text: p.entry.text,
          ...(p.supersedes ? { supersedes: p.supersedes } : {}),
          ...((authority) => (authority !== undefined ? { authority } : {}))(authorityOf(p)),
          ...provenance(p),
        }),
      ),
      ...provenance(fork, g?.request, g?.response, settled),
    });
    const list = branches.get(at) ?? [];
    list.push(node);
    branches.set(at, list);
  }

  // The server's slots: as many as the session declares, or as its branches use -- `diet` declares none.
  const slots = Math.max(start.slots ?? 1, trunkSlot + 1, ...[...branches.values()].flat().map((b) => b.slot + 1));
  // Slot occupancy: whatever request is generating, per slot. A fork's request that names none is on its branch's.
  const occupancy: (Holder | undefined)[] = Array.from({ length: slots }, () => undefined);
  const forkSlot = new Map([...branches.values()].flat().map((b) => [Number(b.id), b.slot]));
  for (const g of generations.values()) {
    const unnamed = g.request.fork !== undefined ? (forkSlot.get(g.request.fork) ?? sideSlot) : trunkSlot;
    if (!over && !g.response && !g.cancelled && !g.failed) occupancy[g.request.slot ?? unnamed] = { id: id(g.request.fork ?? g.request.seq), lane: g.request.lane };
  }

  const ratifying = openForks.some((f) => f.lane === 'ratify');
  const state: SessionState =
    settledTo === 'ended'
      ? 'ended'
      : settledTo !== undefined
        ? settledTo === 'capture' && ratifying
          ? 'ratify'
          : settledTo
        : openTurn !== undefined
          ? 'turn'
          : ratifying
            ? 'ratify'
            : openForks.length > 0
              ? 'capture'
              : 'awaiting';

  // An entry that came along with the conversation is nothing new, until something here changes it.
  const memory = [...entries.values()].map(({ seq, carried, ...entry }) => brand<MemoryEntry>({ ...entry, landedAt: seq, fresh: seq > lastAskSeq && seq !== carried }));

  return {
    state,
    ...(lastSettled !== undefined ? { lastSettled } : {}),
    ...(openTurn !== undefined ? { openTurn } : {}),
    ...(queuedFork !== undefined ? { queuedFork } : {}),
    ...(refusedFork !== undefined ? { refusedFork } : {}),
    waiting: [...waiting.values()].map((e) => brand<Waiting>({ steer: e.seq, text: e.text, ...(e.files && e.files.length > 0 ? { files: e.files } : {}), ...provenance(e) })),
    returned,
    ...(start.resumed_from ? { goesOnFrom: { opened: start.resumed_from.opened, turns: start.resumed_from.turns, ...(notesAloneAfter > 0 ? { notesAlone: true as const } : {}) } } : {}),
    ...(start.cwd !== undefined ? { folder: start.cwd } : {}),
    servers: (start.mcp_servers ?? []).map((server) => (stopped.has(server.name) ? { ...server, stopped: true as const } : server)),
    gaps,
    opened: start.opened,
    arm: start.arm ?? '',
    levers: leversOf(start),
    model: changed?.to ?? start.model,
    ...(changed ? { window: changed.window, windowBy: changed.window_by } : {}),
    ...(start.substrate === OWN_SERVER ? { effort: effort === undefined ? {} : { level: effort } } : {}),
    slots,
    trunkSlot,
    phase,
    tangentsOpened,
    ...(proposal ? { proposal } : {}),
    ...(asked ? { asked } : {}),
    ...(answered ? { answered } : {}),
    ...(asks.size === 0 && start.resumed_from === undefined && start.phases !== undefined && start.phases.length > 0 ? { startable: start.phases } : {}),
    ...(inForce
      ? { phaseDocument: { name: inForce.name, groundRules: inForce.ground_rules, transitions: inForce.transitions.map(({ to, kind }) => ({ to, kind })) } }
      : {}),
    ...(held ? { held } : {}),
    ...(openTangent !== undefined
      ? { tangent: { id: openTangent, entries: [...entries.values()].filter((x) => x.tangent === openTangent && x.state === 'live').map((x) => x.id) } }
      : {}),
    phaseMoves: (start.phase_transitions ?? []).filter((move) => move.from === phase).map((move) => move.to),
    eras: builtEras,
    filesChanged,
    branches,
    memory,
    keepsMemory: start.fork_delivery !== undefined,
    occupancy,
    now: lines.at(-1)?.t ?? 0,
    events: written.length,
    unknown,
    receipt: { ...receiptOf(lines), liveEntries: memory.filter((m) => m.state === 'live').length },
  };
}

/**
 * LOG folded onto SESSION, which is what the first `session.events` lines of LOG fold into. It can be done where every line
 * since then is a piece of an answer, or of a call, that is on the page already, and nearly every line that comes while a
 * model works is one. Only the node that a piece goes into is new. Every other node is the very one that it was. Where a
 * line says more than that there is nothing, and LOG is folded whole. FEW is what LOG was gathered into.
 */
function foldOnto(session: Session, log: readonly LogLine[], few: readonly LogLine[]): Session | undefined {
  const more = log.slice(session.events);
  const last = more.at(-1);
  if (!last) return session;
  const era = session.eras.at(-1);
  if (!era) return undefined;
  const nodes = [...era.nodes];
  const branches = new Map(session.branches);
  let [onTrunk, beside] = [false, false];
  const longer = <G extends Partial<Generation>>(g: G, piece: LineOf<'delta'>) =>
    brand({ ...g, text: (g.text ?? '') + (piece.text ?? ''), reasoning: (g.reasoning ?? '') + (piece.reasoning ?? ''), lastActivityAt: piece.t });
  for (const line of more) {
    if (line.kind !== 'delta') return undefined;
    const answer = nodes.findLast((n) => n.kind === 'assistant' && n.id === String(line.request));
    if (answer?.kind === 'assistant') {
      if (answer.progress !== 'streaming') return undefined;
      const piece = line.tool_call;
      if (piece) {
        const call = nodes.findLast((n): n is Folded<ToolNode> => n.kind === 'tool' && n.after === answer.id && n.index === piece.index);
        // The piece that begins a call, and one that brings its name or its id, say more than its arguments.
        if (!call?.writing || (piece.name !== undefined && call.tool === '') || (piece.id !== undefined && !call.call?.id)) return undefined;
        const text = call.arguments + piece.arguments;
        nodes[nodes.indexOf(call)] = brand<ToolNode>({ ...call, arguments: text, args: objectOf(text) });
      }
      nodes[nodes.indexOf(answer)] = longer<AssistantNode>(answer, line);
      onTrunk = true;
      continue;
    }
    // A side call is folded from its request's line. What it calls itself is no node.
    const [at, off = []] = [...branches].find(([, off]) => off.some((b) => b.from.includes(line.request))) ?? [];
    const side = off.find((b) => b.from.includes(line.request));
    if (at === undefined || side?.progress !== 'streaming') return undefined;
    branches.set(at, off.map((b) => (b === side ? longer<BranchNode>(b, line) : b)));
    beside = true;
  }
  // A side call that runs counts on in the receipt, to the last line there is.
  const counting = last.t < session.now || [...branches.values()].flat().some((b) => b.outcome === undefined);
  return {
    ...session,
    ...(onTrunk ? { eras: [...session.eras.slice(0, -1), { ...era, nodes }] } : {}),
    ...(beside ? { branches } : {}),
    ...(counting ? { receipt: { ...receiptOf(holding(few.map(respelled))), liveEntries: session.receipt.liveEntries } } : {}),
    now: last.t,
    events: log.length,
  };
}

/** Whose answer LINE ends, by the request's line: it came to its end, it was stopped, or it failed. */
const endedBy = (line: LogLine): number | undefined =>
  line.kind === 'response' ? line.to_request : line.kind === 'cancelled' || line.kind === 'request.failed' ? line.request : undefined;

/**
 * LINES, with the pieces of REQUEST's answer put together: of what it thought, of what it said and of each of its calls
 * there is the first piece, and then the rest in one. A piece that brings a call's name or its id later says so in its place.
 */
function gathered(lines: readonly LogLine[], request: number): LogLine[] {
  const kept: LogLine[] = [];
  const begun = new Map<string, LineOf<'delta'>[]>();
  const place = ({ kind, seq, t }: LineOf<'delta'>) => ({ kind, seq, t, request });
  for (const line of lines) {
    if (line.kind !== 'delta' || line.request !== request) {
      kept.push(line);
      continue;
    }
    const call = line.tool_call;
    const of = call ? `call ${call.index}` : line.text !== undefined ? 'text' : 'reasoning';
    const rest = begun.get(of);
    if (!rest) {
      begun.set(of, []);
      kept.push(line);
      continue;
    }
    rest.push(line);
    if (call?.id !== undefined || call?.name !== undefined) kept.push({ ...place(line), tool_call: { ...call, arguments: '' } });
  }
  for (const rest of begun.values()) {
    const [first] = rest;
    if (!first) continue;
    const all = rest.map((piece) => piece.tool_call?.arguments ?? piece.text ?? piece.reasoning).join('');
    kept.push({ ...place(first), ...(first.tool_call ? { tool_call: { index: first.tool_call.index, arguments: all } } : first.text !== undefined ? { text: all } : { reasoning: all }) });
  }
  return kept;
}

/**
 * A log as it comes, with the pieces of each answer that has ended put together. `fold` makes the same session of that as
 * of the log itself, but for how many lines there are. Nearly every line of a long log is such a piece, a few letters of
 * an answer, and a whole fold took most of its time over them.
 */
function gathering(): (log: readonly LogLine[]) => readonly LogLine[] {
  const few: LogLine[] = [];
  let read = 0;
  return (log) => {
    for (; read < log.length; read += 1) {
      const line = log[read]!;
      const ended = endedBy(line);
      // The pieces of an answer all come after its request.
      const from = ended === undefined ? -1 : few.findLastIndex((l) => l.kind === 'request' && l.seq === ended);
      if (from >= 0) for (const kept of gathered(few.splice(from), ended!)) few.push(kept);
      few.push(line);
    }
    return few;
  };
}

/**
 * A fold for a log that grows. Called with the log as it is each time, it gives what `fold` gives, and a piece of an answer
 * costs it the same however long the log is (`folding.test.ts` holds the two to one session). A log that does not go on from
 * the one before is folded whole.
 */
export function folding(): (log: readonly LogLine[]) => Session {
  let before: { readonly session: Session; readonly last: LogLine | undefined } | undefined;
  let gather = gathering();
  return (log) => {
    // A log only grows. Where the line that was its last is still in its place, this is the same log.
    const goesOn = before?.last !== undefined && log[before.session.events - 1] === before.last;
    if (!goesOn) gather = gathering();
    const few = gather(log);
    const session = (goesOn ? foldOnto(before!.session, log, few) : undefined) ?? { ...fold(few), events: log.length };
    before = { session, last: log.at(-1) };
    return session;
  };
}
