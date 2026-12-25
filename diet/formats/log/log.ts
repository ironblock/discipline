// GENERATED from diet/src/formats/log.rs -- do not edit by hand.
// Regenerate: cargo test -p discipline-diet --lib formats::log::tests::write_the_bindings -- --ignored
// A count here is an integer in the log; the reader refuses one past
// i64, and a JavaScript number is exact only to 2^53. A `timings`
// millisecond may carry a fraction, written as the server wrote it.

export const VERSION = 61;
export const READS = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61] as const;
export const PRESENCE_WINDOW_MS = 2000;
export const OUTPUT_FILE_MOST = 268435456;
export const BACKGROUND_OUTPUT_MOST = 1073741824;

export const KINDS = ["session.start", "ask", "settlement", "request", "refused", "delta", "stop.asked", "response", "cancelled", "request.failed", "turn.settled", "idle.gap", "progress", "tool_call", "fork", "fork.settled", "patch", "meditation", "delivered", "recalled", "flag", "meditation.held", "patch.refused", "wrapped", "wrap.accepted", "operator.note", "fork.queued", "steer", "steered", "steer.returned", "model.changed", "effort.changed", "ask.returned", "earlier.left_out", "shell", "shell.ended", "mcp.ended", "phase.ruled", "phase.proposed", "phase.answered", "phase.started", "tangent.open", "tangent.close", "capture", "reminded", "background.ended", "notice", "timeout.near", "fork.skipped", "fork.shadowed", "suggestion", "correction", "phase.noted", "trunk.clamped", "trunk.waited", "request.retried", "grade", "meditation.skipped", "files.awaited", "files.changed", "turn.undone"] as const;
export const REFUSALS = ["in-flight", "ended", "nothing-in-flight", "meditation-not-built", "nothing-to-meditate", "no-phase-graph", "not-a-phase", "already-in-phase", "no-phase-edge", "stale", "tangent-open", "no-tangent", "bad-tangent", "not-the-scope", "nothing-running", "no-proposal", "unknown-entry", "not-live", "empty", "meditation-held", "nothing-held", "restates", "not-unilateral", "already-asked", "proposal-pending", "no-vision", "api-cap", "not-a-source", "not-in-source", "no-working-memory", "not-on-the-trunk", "not-a-pinned-ask", "not-a-suggestion", "answered-already", "not-the-operators", "wrapped-already", "anchor-not-unique", "model-fixed", "no-such-model", "too-long", "effort-fixed", "no-commands", "nothing-to-undo", "not-rebuilt", "asks-first"] as const;
export const AUTHORITIES = ["observed", "self-stated", "operator", "user-stated"] as const;
export const KEPT_FROM = ["ask", "tool-result", "answer"] as const;
export type Authority = (typeof AUTHORITIES)[number];
export type KeptFrom = (typeof KEPT_FROM)[number];

export type Kind =
  | "session.start"
  | "ask"
  | "settlement"
  | "request"
  | "refused"
  | "delta"
  | "stop.asked"
  | "response"
  | "cancelled"
  | "request.failed"
  | "turn.settled"
  | "idle.gap"
  | "progress"
  | "tool_call"
  | "fork"
  | "fork.settled"
  | "patch"
  | "meditation"
  | "delivered"
  | "recalled"
  | "flag"
  | "meditation.held"
  | "patch.refused"
  | "wrapped"
  | "wrap.accepted"
  | "operator.note"
  | "fork.queued"
  | "steer"
  | "steered"
  | "steer.returned"
  | "model.changed"
  | "effort.changed"
  | "ask.returned"
  | "earlier.left_out"
  | "shell"
  | "shell.ended"
  | "mcp.ended"
  | "phase.ruled"
  | "phase.proposed"
  | "phase.answered"
  | "phase.started"
  | "tangent.open"
  | "tangent.close"
  | "capture"
  | "reminded"
  | "background.ended"
  | "notice"
  | "timeout.near"
  | "fork.skipped"
  | "fork.shadowed"
  | "suggestion"
  | "correction"
  | "phase.noted"
  | "trunk.clamped"
  | "trunk.waited"
  | "request.retried"
  | "grade"
  | "meditation.skipped"
  | "files.awaited"
  | "files.changed"
  | "turn.undone"
;

export type State =
  | "awaiting"
  | "turn"
  | "capture"
  | "ended"
;

export type Lane =
  | "trunk"
  | "interview"
  | "audit"
  | "warm"
  | "summary"
;

export type Command =
  | "ask"
  | "cancel"
  | "declare-meditation"
  | "end"
  | "open-tangent"
  | "close-tangent"
  | "background"
  | "ratify-phase"
  | "edit-entry"
  | "flag-entry"
  | "refill-anyway"
  | "start-phase"
  | "propose-phase"
  | "move-phase"
  | "grade"
  | "keep"
  | "fork"
  | "suggestion"
  | "wrap"
  | "correction"
  | "retire-entry"
  | "pin"
  | "steer"
  | "take-back"
  | "change-model"
  | "change-effort"
  | "shell"
  | "stop-shell"
  | "undo"
;

export type Refusal =
  | "in-flight"
  | "ended"
  | "nothing-in-flight"
  | "meditation-not-built"
  | "nothing-to-meditate"
  | "no-phase-graph"
  | "not-a-phase"
  | "already-in-phase"
  | "no-phase-edge"
  | "stale"
  | "tangent-open"
  | "no-tangent"
  | "bad-tangent"
  | "not-the-scope"
  | "nothing-running"
  | "no-proposal"
  | "unknown-entry"
  | "not-live"
  | "empty"
  | "meditation-held"
  | "nothing-held"
  | "restates"
  | "not-unilateral"
  | "already-asked"
  | "proposal-pending"
  | "no-vision"
  | "api-cap"
  | "not-a-source"
  | "not-in-source"
  | "no-working-memory"
  | "not-on-the-trunk"
  | "not-a-pinned-ask"
  | "not-a-suggestion"
  | "answered-already"
  | "not-the-operators"
  | "wrapped-already"
  | "anchor-not-unique"
  | "model-fixed"
  | "no-such-model"
  | "too-long"
  | "effort-fixed"
  | "no-commands"
  | "nothing-to-undo"
  | "not-rebuilt"
  | "asks-first"
;

export type FailReason =
  | "server"
  | "timeout"
  | "transport"
  | "crashed"
  | "context_overflow"
  | "refusal"
  | "api_cap"
;

export type SettleReason =
  | "final"
  | "cancelled"
  | "max_steps"
  | "timeout"
  | "failed"
  | "capped"
  | "api_cap"
  | "summary_failed"
  | "stopped"
;

export type GapEnd =
  | "ask"
  | "meditation"
  | "cancel"
  | "end"
;

export type Role =
  | "system"
  | "user"
  | "assistant"
;

export type ToolOutcome =
  | "ran"
  | "refused"
  | "command_failed"
  | "cancelled"
;

export type Isolation =
  | "none"
  | "sandbox"
  | "vm"
  | "unrecorded"
;

export type Network =
  | "none"
  | "host"
  | "unrecorded"
;

export type ToolRefusal =
  | "not_allowed"
  | "max_steps"
  | "unparsable"
  | "unknown_tool"
  | "denylist"
  | "declined"
  | "server_gone"
;

export type EngineIdentity =
  | "checked_commit"
  | "literal_matched"
;

export type FieldProvenance =
  | "declared"
  | "corroborated"
;

export type Provenance =
  | "placed"
  | "constructed"
;

export type ApprovalScope =
  | "once"
  | "session"
  | "workspace"
  | "preseeded"
  | "off"
;

export type Warrant =
  | "read"
  | "scoping"
  | "meditation"
  | "evidence"
  | "trouble"
  | "open"
  | "refutation"
  | "operator"
;

export type ForkOutcome =
  | "value"
  | "decline"
  | "unparseable"
  | "truncated"
  | "failed"
  | "cancelled"
  | "refused"
;

export type PatchOp =
  | "add"
  | "supersede"
  | "resolve"
  | "retire"
  | "park"
;

export type MeditationReason =
  | "operator"
  | "phase"
  | "budget"
  | "cadence"
  | "window"
;

export type Framing =
  | "advisory"
  | "imperative"
;

export type RecallState =
  | "literal"
;

export type ForkDelivery =
  | "meditation"
  | "advisory"
  | "imperative"
;

export type ToolOutputState =
  | "capped"
  | "keep"
;

export type MeditationToolOutputs =
  | "evict"
  | "reference"
  | "salient"
  | "keep"
;

export type MeditationCarry =
  | "render"
  | "native_summary"
;

export type RenderPlacement =
  | "system"
  | "message"
;

export type BackgroundStatus =
  | "completed"
  | "failed"
  | "cancelled"
;

export type ShellOutcome =
  | "exited"
  | "killed"
  | "stopped"
  | "timed-out"
  | "not-run"
;

export type SuggestionOutcome =
  | "accepted"
  | "rejected"
  | "unanswered"
  | "withdrawn"
;

export type FileChange =
  | "new"
  | "gone"
;

export type FileStays =
  | "changed-since"
  | "not-the-turns"
  | "changed-meanwhile"
  | "older"
  | "no-copy"
  | "in-the-way"
  | "unwritable"
  | "ignored"
  | "outside"
  | "as-asked"
;

export interface HeadMessage {
  role: Role;
  content: string;
}

export interface Timings {
  prompt_n?: number;
  cache_n?: number;
  prompt_ms?: number;
  predicted_n?: number;
  predicted_ms?: number;
  draft_n?: number;
  draft_n_accepted?: number;
}

export interface Usage {
  prompt_tokens: number;
  completion_tokens: number;
  cached_tokens?: number;
  cache_creation_tokens?: number;
  cache_creation_5m_tokens?: number;
  cache_creation_1h_tokens?: number;
}

export interface Serving {
  dialect: string;
  concurrency?: number;
}

export interface Run {
  script_sha256: string;
  repeat: number;
  of: number;
  arm?: string;
  pair?: string;
  arms?: string;
  batch?: string;
}

export interface CarriedFrom {
  log_sha256: string;
  meditation_seq: number;
  trunk_sha256: string;
  object_sha256?: string;
  worktree_sha256?: string;
  worktree_from?: string;
  variant_sha256?: string;
  rerooted?: number;
  rerooted_trunk_sha256?: string;
  rerooted_object_sha256?: string;
  beside_sha256?: string;
}

export interface ResumedFrom {
  log_sha256: string;
  opened: number;
  last_seq: number;
  turns: number;
  trunk_sha256: string;
  refilled?: boolean;
  object_sha256?: string;
  beside_sha256: string;
  tangent?: string;
  tangent_messages?: number;
  tangents?: number;
}

export interface TemplateKwargs {
  enable_thinking?: boolean;
  reasoning_effort?: string;
  preserve_thinking?: boolean;
}

export interface Unsent {
  budget_tokens: number;
}

export interface PhaseMove {
  from: string;
  to: string;
}

export interface PhaseDocument {
  name: string;
  digest: string;
  transitions: PhaseOption[];
  ground_rules: string;
}

export interface PhaseOption {
  to: string;
  kind: string;
}

export interface InstructionFile {
  path: string;
  sha256: string;
}

export interface McpServer {
  name: string;
  program?: string;
  program_version?: string;
  tools?: string[];
  titles?: string[];
  tools_sha256?: string;
  tools_tokens?: number;
  failed?: string;
  said?: string;
}

export interface NoteLine {
  entry: string;
  op: PatchOp;
  template: string;
}

export interface RecalledItem {
  key: string;
  sha256: string;
  score: number;
}

export interface OperatorChange {
  entry: string;
  kind: string;
}

export interface PassedOverRegion {
  why: string;
  tag?: string;
  text: string;
}

export interface ChangedFile {
  path: string;
  change?: FileChange;
  added?: number;
  removed?: number;
  by_command?: boolean;
}

export interface LeftFile {
  path: string;
  why?: FileStays;
}

export interface ToolCallPiece {
  index: number;
  id?: string;
  name?: string;
  arguments: string;
}

export interface Approval {
  scope: ApprovalScope;
  decided_at?: number;
  why?: string;
}

export interface RecordedFile {
  path: string;
  sha256: string;
  media_type: string;
  bytes: number;
}

export interface ServedField {
  field: string;
  value: string;
  provenance: FieldProvenance;
  reported?: string;
}

export interface PatchEntry {
  id: string;
  text: string;
  category?: string;
  authority?: string;
  kept_from?: string;
  confirms?: string;
  pinned?: boolean;
}

export interface Refuted {
  confidence: number;
  because: string;
  pointer: string;
}

export type SessionStartLine = {
  seq: number;
  t: number;
  kind: "session.start";
  version: 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 | 17 | 18 | 19 | 20 | 21 | 22 | 23 | 24 | 25 | 26 | 27 | 28 | 29 | 30 | 31 | 32 | 33 | 34 | 35 | 36 | 37 | 38 | 39 | 40 | 41 | 42 | 43 | 44 | 45 | 46 | 47 | 48 | 49 | 50 | 51 | 52 | 53 | 54 | 55 | 56 | 57 | 58 | 59 | 60 | 61;
  opened: number;
  model: string;
  head: HeadMessage[];
  serving?: Serving;
  engine_build?: string;
  engine_identity?: EngineIdentity;
  served?: ServedField[];
  provenance?: Provenance;
  tools?: string[];
  template_kwargs?: TemplateKwargs;
  unsent?: Unsent;
  approvals_off?: boolean;
  fork_delivery?: ForkDelivery;
  levers?: Record<string, string>;
  notes_in_the_ask?: boolean;
  compaction_persists?: boolean;
  build_commit?: string;
  build_dirty?: boolean;
  fork_asks?: string;
  fork_asks_digest?: string;
  reasoning_effort_default?: string;
  phases?: string[];
  phase_transitions?: PhaseMove[];
  phase_document?: PhaseDocument;
  opening_phase?: string;
  instruction_files?: InstructionFile[];
  tool_output?: ToolOutputState;
  tool_output_max_lines?: number;
  tool_output_max_bytes?: number;
  bash_timeout_ms?: number;
  shown_roots?: Record<string, string>;
  scenario_fixed?: string[];
  api_unchecked?: string[];
  sampler_pins?: string;
  max_api_requests?: number;
  api_retries?: number;
  api_retry_after_max_seconds?: number;
  run?: Run;
  rehearsing_as?: string;
  head_nonce?: string;
  phase_tool_description_sha256?: string;
  answer_tool_sha256?: string;
  answer_tools_sha256?: string[];
  carried_from?: CarriedFrom;
  carried_source?: string[];
  cwd?: string;
  resumed_from?: ResumedFrom;
  worktree_start_sha256?: string;
  mcp_servers?: McpServer[];
  mcp_results?: string;
} & ({ substrate: string; registry_sha256: string } | { substrate?: never; registry_sha256?: never });

export type AskLine = {
  seq: number;
  t: number;
  kind: "ask";
  turn: number;
  text: string;
  scoping?: boolean;
  files?: RecordedFile[];
  task?: string;
  steer?: number;
} & ({ resumed_meditation_seq: number; resumed_turn_steps_kept: number; resumed_steps_sha256: string } | { resumed_meditation_seq?: never; resumed_turn_steps_kept?: never; resumed_steps_sha256?: never });

export type SettlementLine = {
  seq: number;
  t: number;
  kind: "settlement";
  from: State;
  to: State;
};

export type RequestLine = {
  seq: number;
  t: number;
  kind: "request";
  turn: number;
  lane: Lane;
  head_sha256?: string;
  fork?: number;
  max_tokens?: number;
  beside?: number;
  sized_tokens?: number;
};

export type RefusedLine = {
  seq: number;
  t: number;
  kind: "refused";
  command: Command;
  because: Refusal;
  during: State;
};

export type DeltaLine = {
  seq: number;
  t: number;
  kind: "delta";
  request: number;
} & ({ text: string; reasoning?: never; tool_call?: never } | { reasoning: string; text?: never; tool_call?: never } | { tool_call: ToolCallPiece; text?: never; reasoning?: never });

export type StopAskedLine = {
  seq: number;
  t: number;
  kind: "stop.asked";
  turn: number;
};

export type ResponseLine = {
  seq: number;
  t: number;
  kind: "response";
  to_request: number;
  text: string;
  finish_reason?: string;
  reasoning?: string;
  timings?: Timings;
  usage?: Usage;
  capped?: boolean;
  reasoning_signature?: string;
  redacted?: string[];
};

export type CancelledLine = {
  seq: number;
  t: number;
  kind: "cancelled";
  request: number;
  partial: string;
  reasoning?: string;
};

export type RequestFailedLine = {
  seq: number;
  t: number;
  kind: "request.failed";
  request: number;
  reason: FailReason;
  message: string;
  status?: number;
  partial?: string;
} & ({ prompt_tokens: number; window: number; inferred: boolean } | { prompt_tokens?: never; window?: never; inferred?: never });

export type TurnSettledLine = {
  seq: number;
  t: number;
  kind: "turn.settled";
  turn: number;
  reason: SettleReason;
};

export type IdleGapLine = {
  seq: number;
  t: number;
  kind: "idle.gap";
  opened_by: number;
  notice: number;
  read: number;
  compose: number;
  away: number;
  blocked: number;
  ended_by: GapEnd;
};

export type ProgressLine = {
  seq: number;
  t: number;
  kind: "progress";
  request: number;
  total: number;
  cache: number;
  processed: number;
  time_ms: number;
};

export type ToolCallLine = {
  seq: number;
  t: number;
  kind: "tool_call";
  request: number;
  turn: number;
  id: string;
  name: string;
  arguments: string;
  outcome: ToolOutcome;
  argv?: string[];
  cwd?: string;
  confined?: string[];
  isolation?: Isolation;
  network?: Network;
  exit?: number;
  reason?: ToolRefusal;
  policy?: string;
  stdout?: string;
  stdout_bytes?: number;
  stderr?: string;
  stderr_bytes?: number;
  approval?: Approval;
  files?: RecordedFile[];
  shown?: string;
  recovered_from?: string;
  background?: string;
  timeout_ms?: number;
};

export type ForkLine = {
  seq: number;
  t: number;
  kind: "fork";
  lane: Lane;
  of_turn: number;
  at: number;
  why: Warrant;
  question: string;
  view?: string;
  trigger?: string;
  ask?: string;
  hazard?: string;
  after_meditation?: number;
  cut?: number;
  timing?: string;
  view_overridden?: string;
  reserved?: number;
  prefix_shared?: boolean;
  chunk?: number;
  offered?: string[];
  queued_at?: number;
  imperative?: string;
  model?: string;
};

export type ForkSettledLine = {
  seq: number;
  t: number;
  kind: "fork.settled";
  fork: number;
  outcome: ForkOutcome;
  refused?: string;
  trailer?: string;
  not_run?: number;
  not_run_tools?: string[];
  passed_over?: PassedOverRegion[];
} & ({ window: number; trunk_tokens: number; beside_tokens: number; fork_tokens: number } | { window?: never; trunk_tokens?: never; beside_tokens?: never; fork_tokens?: never });

export type PatchLine = {
  seq: number;
  t: number;
  kind: "patch";
  op: PatchOp;
  entry: PatchEntry;
  supersedes?: string;
  tangent?: string;
  reason?: string;
  refuted?: Refuted;
  carried?: boolean;
} & ({ fork: number; lane?: never } | { lane: string; fork?: never });

export type MeditationLine = {
  seq: number;
  t: number;
  kind: "meditation";
  at_turn: number;
  reason: MeditationReason;
  prefix_hash_before: string;
  prefix_hash_after: string;
  frame: string;
  render: string;
  carried_entries: number;
  carried_turns: number;
  tail_tokens?: number;
  carried_tokens?: number;
  phase?: PhaseMove;
  phase_document?: PhaseDocument;
  tool_outputs?: MeditationToolOutputs;
  outputs?: string;
  asks?: string;
  carried_outputs?: number;
  carried_output_bytes?: number;
  background?: string;
  placement?: RenderPlacement;
  render_budget_tokens?: number;
  render_over_budget?: string;
  render_tokens?: number;
  render_reduced?: number;
  render_fits?: boolean;
  render_window_line?: number;
  prompt_tokens?: number;
  window?: number;
  native_reserve?: number;
  fork_room?: number;
  operator_changes?: OperatorChange[];
  unaddressed?: string[];
  newest_turn_tokens?: number;
  refilled_anyway?: boolean;
  empty?: boolean;
  earlier_left_out?: boolean;
  trunk_sha256?: string;
  object_sha256?: string;
  restored_files?: string[];
  worktree_sha256?: string;
  carry?: MeditationCarry;
  summary_tokens?: number;
  warm?: Timings;
  audit_notes?: number;
  audit_notes_left?: number;
  audit_notes_unreached?: number;
  audit_window_line?: number;
  turn_steps_collapsed?: number;
} & ({ turn_steps_kept: number; turn_steps_compacted: number } | { turn_steps_kept?: never; turn_steps_compacted?: never });

export type DeliveredLine = {
  seq: number;
  t: number;
  kind: "delivered";
  turn: number;
  framing: Framing;
  text: string;
  lines: NoteLine[];
};

export type RecalledLine = {
  seq: number;
  t: number;
  kind: "recalled";
  turn: number;
  recall: RecallState;
  text: string;
  items: RecalledItem[];
};

export type FlagLine = {
  seq: number;
  t: number;
  kind: "flag";
  turn: number;
  entry: string;
  note: string;
};

export type MeditationHeldLine = {
  seq: number;
  t: number;
  kind: "meditation.held";
  at_turn: number;
  reason: MeditationReason;
  unaddressed: string[];
};

export type PatchRefusedLine = {
  seq: number;
  t: number;
  kind: "patch.refused";
  fork?: number;
  lane?: string;
  op: PatchOp;
  entry: string;
  reason: string;
  text?: string;
  why?: string;
};

export type WrappedLine = {
  seq: number;
  t: number;
  kind: "wrapped";
  turn: number;
  call: number;
  from: number;
  entry?: string;
  text: string;
  bytes_before: number;
  bytes_after: number;
  prefix_before: string;
  prefix_after: string;
  tail_tokens: number;
};

export type WrapAcceptedLine = {
  seq: number;
  t: number;
  kind: "wrap.accepted";
  call: number;
  from: number;
  entry?: string;
};

export type OperatorNoteLine = {
  seq: number;
  t: number;
  kind: "operator.note";
  command: Command;
  note: string;
};

export type ForkQueuedLine = {
  seq: number;
  t: number;
  kind: "fork.queued";
  question: string;
};

export type SteerLine = {
  seq: number;
  t: number;
  kind: "steer";
  turn: number;
  text: string;
  files?: RecordedFile[];
};

export type SteeredLine = {
  seq: number;
  t: number;
  kind: "steered";
  turn: number;
  steer: number;
};

export type SteerReturnedLine = {
  seq: number;
  t: number;
  kind: "steer.returned";
  steer: number;
};

export type ModelChangedLine = {
  seq: number;
  t: number;
  kind: "model.changed";
  from: string;
  to: string;
  window: number;
  window_by: string;
};

export type EffortChangedLine = {
  seq: number;
  t: number;
  kind: "effort.changed";
  from?: string;
  to?: string;
  request?: number;
  said?: string;
};

export type AskReturnedLine = {
  seq: number;
  t: number;
  kind: "ask.returned";
  text: string;
  files?: RecordedFile[];
};

export type EarlierLeftOutLine = {
  seq: number;
  t: number;
  kind: "earlier.left_out";
  turn: number;
  outputs: number;
  said?: string[];
  files?: RecordedFile[];
};

export type ShellLine = {
  seq: number;
  t: number;
  kind: "shell";
  command: string;
  cwd: string;
  isolation: Isolation;
  network: Network;
};

export type ShellEndedLine = {
  seq: number;
  t: number;
  kind: "shell.ended";
  shell: number;
  outcome: ShellOutcome;
  exit?: number;
  timeout_ms?: number;
  shown: string;
  files?: RecordedFile[];
};

export type McpEndedLine = {
  seq: number;
  t: number;
  kind: "mcp.ended";
  server: string;
  exit?: number;
  said?: string;
};

export type PhaseRuledLine = {
  seq: number;
  t: number;
  kind: "phase.ruled";
  call?: string;
  by?: string;
  choice: string;
  from?: string;
  to: string;
  phase_document?: PhaseDocument;
};

export type PhaseProposedLine = {
  seq: number;
  t: number;
  kind: "phase.proposed";
  by: string;
  call?: string;
  from?: string;
  to: string;
  reason?: string;
  meditate?: boolean;
  phase_steps: number;
  phase_tokens: number;
  tokens_since_meditation: number;
  meditated_by_hand: boolean;
};

export type PhaseAnsweredLine = {
  seq: number;
  t: number;
  kind: "phase.answered";
  call: string;
  accepted: boolean;
  reason?: string;
};

export type PhaseStartedLine = {
  seq: number;
  t: number;
  kind: "phase.started";
  phase: string;
  phase_document?: PhaseDocument;
};

export type TangentOpenLine = {
  seq: number;
  t: number;
  kind: "tangent.open";
  id: string;
  at_turn: number;
  trunk_messages: number;
};

export type TangentCloseLine = {
  seq: number;
  t: number;
  kind: "tangent.close";
  id: string;
  at_turn: number;
  kept: string[];
  dropped: string[];
  parked: string[];
  prefix_intact: boolean;
  rolled_back: number;
};

export type CaptureLine = {
  seq: number;
  t: number;
  kind: "capture";
  request: number;
  call: string;
  tool: string;
  outcome: string;
  entries: string[];
  why?: string;
  fork?: number;
  from?: string;
  to?: string;
};

export type RemindedLine = {
  seq: number;
  t: number;
  kind: "reminded";
  turn: number;
  text: string;
};

export type BackgroundEndedLine = {
  seq: number;
  t: number;
  kind: "background.ended";
  job: string;
  status: BackgroundStatus;
  exit?: number;
  files?: RecordedFile[];
};

export type NoticeLine = {
  seq: number;
  t: number;
  kind: "notice";
  turn: number;
  text: string;
  shell?: number;
};

export type TimeoutNearLine = {
  seq: number;
  t: number;
  kind: "timeout.near";
  request: number;
  call: string;
  timeout_ms: number;
};

export type ForkSkippedLine = {
  seq: number;
  t: number;
  kind: "fork.skipped";
  of_turn: number;
  trigger: string;
  ask: string;
  call?: string;
  field?: string;
  reason?: string;
  cut?: number;
};

export type ForkShadowedLine = {
  seq: number;
  t: number;
  kind: "fork.shadowed";
  of_turn: number;
  at: number;
  why: Warrant;
  trigger: string;
  ask: string;
  question?: string;
};

export type SuggestionLine = {
  seq: number;
  t: number;
  kind: "suggestion";
  shadow: number;
  outcome: SuggestionOutcome;
  fork?: number;
};

export type CorrectionLine = {
  seq: number;
  t: number;
  kind: "correction";
  refused: number;
  outcome: SuggestionOutcome;
  entry?: string;
};

export type PhaseNotedLine = {
  seq: number;
  t: number;
  kind: "phase.noted";
  turn: number;
  text: string;
};

export type TrunkClampedLine = {
  seq: number;
  t: number;
  kind: "trunk.clamped";
  turn: number;
  window_cap: number;
  cap: number;
  forks: string[];
};

export type TrunkWaitedLine = {
  seq: number;
  t: number;
  kind: "trunk.waited";
  turn: number;
  forks: string[];
  wait_ms: number;
  window_cap: number;
  cap: number;
};

export type RequestRetriedLine = {
  seq: number;
  t: number;
  kind: "request.retried";
  request: number;
  status: number;
  retry_after?: number;
  attempt: number;
  wait_ms: number;
  image_refused?: string;
};

export type GradeLine = {
  seq: number;
  t: number;
  kind: "grade";
  turn: number;
  task: string;
  attempt: number;
  attempts: number;
  right: boolean;
  timed_out?: boolean;
  check_sha256: string;
};

export type MeditationSkippedLine = {
  seq: number;
  t: number;
  kind: "meditation.skipped";
  at_turn: number;
  reason: MeditationReason;
  to?: string;
};

export type FilesAwaitedLine = {
  seq: number;
  t: number;
  kind: "files.awaited";
  request: number;
  call: string;
  wait_ms?: number;
};

export type FilesChangedLine = {
  seq: number;
  t: number;
  kind: "files.changed";
  turn: number;
  changes: ChangedFile[];
  more?: number;
  lines_sha256?: string;
};

export type TurnUndoneLine = {
  seq: number;
  t: number;
  kind: "turn.undone";
  turn: number;
  from: number;
  stays?: number[];
  stopped?: string[];
  back?: string[];
  back_more?: number;
  left?: LeftFile[];
  left_more?: number;
  commit?: string;
  kept_in?: string;
  all_stay?: string;
};

export type LogLine =
  | SessionStartLine
  | AskLine
  | SettlementLine
  | RequestLine
  | RefusedLine
  | DeltaLine
  | StopAskedLine
  | ResponseLine
  | CancelledLine
  | RequestFailedLine
  | TurnSettledLine
  | IdleGapLine
  | ProgressLine
  | ToolCallLine
  | ForkLine
  | ForkSettledLine
  | PatchLine
  | MeditationLine
  | DeliveredLine
  | RecalledLine
  | FlagLine
  | MeditationHeldLine
  | PatchRefusedLine
  | WrappedLine
  | WrapAcceptedLine
  | OperatorNoteLine
  | ForkQueuedLine
  | SteerLine
  | SteeredLine
  | SteerReturnedLine
  | ModelChangedLine
  | EffortChangedLine
  | AskReturnedLine
  | EarlierLeftOutLine
  | ShellLine
  | ShellEndedLine
  | McpEndedLine
  | PhaseRuledLine
  | PhaseProposedLine
  | PhaseAnsweredLine
  | PhaseStartedLine
  | TangentOpenLine
  | TangentCloseLine
  | CaptureLine
  | RemindedLine
  | BackgroundEndedLine
  | NoticeLine
  | TimeoutNearLine
  | ForkSkippedLine
  | ForkShadowedLine
  | SuggestionLine
  | CorrectionLine
  | PhaseNotedLine
  | TrunkClampedLine
  | TrunkWaitedLine
  | RequestRetriedLine
  | GradeLine
  | MeditationSkippedLine
  | FilesAwaitedLine
  | FilesChangedLine
  | TurnUndoneLine
;
