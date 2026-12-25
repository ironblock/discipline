/**
 * The lines that an `edit` call took out and put in, from its two strings
 * alone: the surface has no file to compare, only `old_string` and
 * `new_string`. Pure, so it is tested without a layout engine.
 *
 * What the two share at their start and end is kept as unchanged lines, so a
 * call that quotes context around its change (as the tool's own description
 * asks) shows that context. The middle goes through Myers' shortest edit
 * script, with a cap: past it the middle is shown as all taken out and all put
 * in, which is always true and is how a page-sized rewrite reads anyway.
 */

export type Sign = '+' | '-' | ' ';

export interface DiffLine {
  readonly sign: Sign;
  readonly text: string;
}

/** Lines that a diff leaves out of view between two changes: how many. */
export interface Skipped {
  readonly sign: '…';
  readonly skipped: number;
}

export type Row = DiffLine | Skipped;

/**
 * The most edits the middle may take before it is shown whole. The search keeps one row of
 * diagonals per edit, so memory grows with the square of this, and 800 is some 2.5 MB.
 */
const MOST_EDITS = 800;

/** A text as lines. One closing newline ends the last line rather than starting an empty one, on each text by itself, as `wc -l` counts. */
function cut(text: string): string[] {
  const body = text.endsWith('\n') ? text.slice(0, -1) : text;
  return text === '' ? [] : body.split('\n');
}

/**
 * What becomes of the line break at the end, in words, where one text has it and the other has not: no line shows it, and
 * a diff of the same lines would read as no change. Absent otherwise.
 */
export function lastBreak(before: string, after: string): string | undefined {
  if (before.endsWith('\n') === after.endsWith('\n') || before === '' || after === '') return undefined;
  const only = cut(before).join('\n') === cut(after).join('\n');
  if (after.endsWith('\n')) return only ? 'The only change is a line break added at the end of this text.' : 'A line break is added at the end of this text too.';
  return only ? 'The only change is that the line break at the end of this text goes.' : 'The line break at the end of this text goes too.';
}

/** What `+3 −1` says to someone who hears the page: 3 lines added, 1 line taken out. */
export function linesSaid(added: number, removed: number): string {
  const lines = (n: number) => `${n} ${n === 1 ? 'line' : 'lines'}`;
  return `${lines(added)} added, ${lines(removed)} taken out`;
}

/** Every line of `before` and `after`, each marked as kept, taken out or put in; a removal comes before the insertion that replaces it. */
export function diffLines(before: string, after: string): DiffLine[] {
  const a = cut(before);
  const b = cut(after);
  let head = 0;
  while (head < a.length && head < b.length && a[head] === b[head]) head++;
  let tail = 0;
  while (tail < a.length - head && tail < b.length - head && a[a.length - 1 - tail] === b[b.length - 1 - tail]) tail++;
  const middle = edits(a.slice(head, a.length - tail), b.slice(head, b.length - tail));
  return [
    ...a.slice(0, head).map((text): DiffLine => ({ sign: ' ', text })),
    ...middle,
    ...a.slice(a.length - tail).map((text): DiffLine => ({ sign: ' ', text })),
  ];
}

function whole(a: readonly string[], b: readonly string[]): DiffLine[] {
  return [...a.map((text): DiffLine => ({ sign: '-', text })), ...b.map((text): DiffLine => ({ sign: '+', text }))];
}

/** Myers' O(ND) shortest edit script between two line lists with nothing in common at either end. */
function edits(a: readonly string[], b: readonly string[]): DiffLine[] {
  const n = a.length;
  const m = b.length;
  if (n === 0 || m === 0) return whole(a, b);
  const limit = Math.min(n + m, MOST_EDITS);
  const offset = limit + 1;
  const v = new Int32Array(2 * limit + 3);
  const trace: Int32Array[] = [];
  let found = -1;
  for (let d = 0; d <= limit && found < 0; d++) {
    trace.push(v.slice());
    for (let k = -d; k <= d; k += 2) {
      let x = k === -d || (k !== d && v[offset + k - 1]! < v[offset + k + 1]!) ? v[offset + k + 1]! : v[offset + k - 1]! + 1;
      let y = x - k;
      while (x < n && y < m && a[x] === b[y]) {
        x++;
        y++;
      }
      v[offset + k] = x;
      if (x >= n && y >= m) {
        found = d;
        break;
      }
    }
  }
  if (found < 0) return whole(a, b);
  // Walk the trace back from the end to the start, collecting the script in reverse.
  const script: DiffLine[] = [];
  let x = n;
  let y = m;
  for (let d = found; d >= 0; d--) {
    const before = trace[d]!;
    const k = x - y;
    const down = k === -d || (k !== d && before[offset + k - 1]! < before[offset + k + 1]!);
    const px = before[offset + (down ? k + 1 : k - 1)]!;
    const py = px - (down ? k + 1 : k - 1);
    while (x > px && y > py) {
      script.push({ sign: ' ', text: a[--x]! });
      y--;
    }
    if (d > 0) script.push(down ? { sign: '+', text: b[--y]! } : { sign: '-', text: a[--x]! });
  }
  script.reverse();
  return grouped(script);
}

/** Within each run of changes, the removals first and then the insertions, as a reader expects them. */
function grouped(lines: readonly DiffLine[]): DiffLine[] {
  const out: DiffLine[] = [];
  let removed: DiffLine[] = [];
  let put: DiffLine[] = [];
  const flush = () => {
    out.push(...removed, ...put);
    removed = [];
    put = [];
  };
  for (const line of lines) {
    if (line.sign === ' ') {
      flush();
      out.push(line);
    } else (line.sign === '-' ? removed : put).push(line);
  }
  flush();
  return out;
}

/** What stands after the last line of a text that has no line break there. */
const NO_BREAK = ' (no line break at the end)';

/**
 * The rows of UNIFIED, a file's changed lines as `diff -u` writes them from the first `@@` on. A row says how many
 * unchanged lines each part of it leaves out before it.
 */
export function rowsOf(unified: string): Row[] {
  const rows: Row[] = [];
  // The first line of the text before that no part has shown yet.
  let next = 1;
  for (const line of cut(unified)) {
    const part = /^@@ -(\d+)(?:,(\d+))? \+/.exec(line);
    if (part) {
      const lines = Number(part[2] ?? 1);
      // A part that takes nothing out names the line that it comes after.
      const from = Number(part[1]) + (lines === 0 ? 1 : 0);
      if (from > next) rows.push({ sign: '…', skipped: from - next });
      next = from + lines;
      continue;
    }
    const sign = line.charAt(0);
    const last = rows.at(-1);
    if (sign === '+' || sign === '-' || sign === ' ') rows.push({ sign, text: line.slice(1) });
    else if (sign === '\\' && last && last.sign !== '…') rows[rows.length - 1] = { sign: last.sign, text: last.text + NO_BREAK };
  }
  return rows;
}

/** How many lines a diff put in and took out. */
export function tally(lines: readonly DiffLine[]): { readonly added: number; readonly removed: number } {
  let added = 0;
  let removed = 0;
  for (const line of lines) {
    if (line.sign === '+') added++;
    else if (line.sign === '-') removed++;
  }
  return { added, removed };
}

/** The diff with `around` unchanged lines kept on each side of a change, and a row that says how many lines the rest were. */
export function withContext(lines: readonly DiffLine[], around: number): Row[] {
  const keep = new Uint8Array(lines.length);
  lines.forEach((line, i) => {
    if (line.sign === ' ') return;
    for (let j = Math.max(0, i - around); j <= Math.min(lines.length - 1, i + around); j++) keep[j] = 1;
  });
  const rows: Row[] = [];
  let skipped = 0;
  lines.forEach((line, i) => {
    if (keep[i]) {
      if (skipped > 0) rows.push({ sign: '…', skipped });
      skipped = 0;
      rows.push(line);
    } else skipped++;
  });
  if (skipped > 0) rows.push({ sign: '…', skipped });
  return rows;
}
