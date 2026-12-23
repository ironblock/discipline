import type { LogLine } from './log.ts';
import type { ServedRecording } from './recorded.ts';
import { TEMP_DIR, declarationsKept, imagesOf, scrub } from './scenario-log.ts';
import type { Rule } from './scenario-log.ts';

/**
 * A recording of a real session (#32), made from the log that `diet-drive serve` wrote while it ran. Every line stays,
 * and in its order. What is private is taken out of it, its long waits are cut short, and its pictures are smaller
 * copies. `scripts/record-session.mjs` reads the log, calls `recordingOf` and writes what `laidOut` gives.
 */

/** A stretch in which the log says nothing is cut to this, since the page has nothing to show in it. */
const LONGEST_WAIT_MS = 10_000;
/** What a temporary folder of the run is called. */
const TEMPORARY = '/tmp/session';
/** In place of a digest that would say something of a text which is not here. */
const NO_DIGEST = '0'.repeat(64);
const DAY_MS = 86_400_000;

/** The smaller copy that is published in place of a picture. */
export interface Copy {
  readonly sha256: string;
  readonly bytes: number;
  readonly media_type: string;
}

/** What a log does not say about the recording that is made of it. */
export interface Making {
  readonly title: string;
  /** Folders of the machine that ran the session, each with the name that it gets. */
  readonly folders: Readonly<Record<string, string>>;
  /** The copy that is published in place of each picture, by the picture's digest, and how wide a copy is at most. */
  readonly copies: ReadonlyMap<string, Copy>;
  readonly width: number;
  /** The header of the recording that this one replaces, which holds what a person declared about its pictures. */
  readonly before?: readonly string[] | undefined;
}

/** A file that a line names by its digest. */
type Named = Copy & { readonly path: string };
type Line = Readonly<Record<string, unknown>> & { readonly kind: string; readonly t: number };

const filesOf = (line: Line): readonly Named[] => (Array.isArray(line['files']) ? (line['files'] as readonly Named[]) : []);

/** The recording that a real session's LOG becomes, with a header that says everything that was changed. */
export function recordingOf(log: readonly LogLine[], { title, folders, copies, width, before = [] }: Making): ServedRecording {
  const start = log[0] as unknown as { readonly opened: number; readonly version: number };
  const temporary = [...JSON.stringify(log).matchAll(TEMP_DIR)].map((match) => [match[0], TEMPORARY] as const);
  const noon = noonOf(start.opened);
  const scrubbed = scrub(log, { ...Object.fromEntries(temporary), ...folders }, [saysNoon(start.opened - DAY_MS, start.opened + log.at(-1)!.t, noon)]);
  const waits: number[] = [];
  /** The outputs that the log names as files, by digest, and whether the text of each stands in its call. */
  const outputs = new Map<string, boolean>();
  const named = (file: Named, line: Line, was: Line): Named => {
    const copy = copies.get(file.sha256);
    if (copy) return { ...file, ...copy, path: `files/${copy.sha256}` };
    const here = line['stdout_bytes'] === file.bytes && line['stdout'] === was['stdout'];
    outputs.set(file.sha256, here);
    return here ? file : { ...file, sha256: NO_DIGEST, path: `files/${NO_DIGEST}` };
  };
  let cut = 0;
  const lines = (scrubbed as unknown as readonly Line[]).map((line, i, all): Line => {
    const waited = i === 0 ? 0 : line.t - all[i - 1]!.t;
    if (waited > LONGEST_WAIT_MS) {
      waits.push(waited);
      cut += waited - LONGEST_WAIT_MS;
    }
    return {
      ...line,
      t: line.t - cut,
      ...(line.kind === 'session.start' ? { opened: noon } : {}),
      ...(Array.isArray(line['confined']) ? { confined: withoutFolders(line['confined'] as readonly string[]) } : {}),
      ...('files' in line ? { files: filesOf(line).map((file) => named(file, line, log[i] as unknown as Line)) } : {}),
    };
  }) as unknown as readonly LogLine[];
  const pictures = imagesOf(lines);
  const here = [...outputs.values()].filter((stands) => stands).length;
  const longest = LONGEST_WAIT_MS / 1000;
  const names = [...new Set([...Object.values(folders), ...temporary.map(([, name]) => name)])];
  return {
    title,
    migration: [
      `This is the log that the harness wrote while the session ran (\`diet-drive serve\`, log version ${start.version}). No line was added, left out or moved.`,
      waits.length === 0
        ? 'Its times are those of the run.'
        : `Its times are those of the run, except that a stretch of more than ${longest} seconds in which nothing was written is cut to ${longest} seconds. The number of such stretches is ${waits.length}, and together they were ${Math.round(waits.reduce((sum, wait) => sum + wait, 0) / 1000)} seconds long.`,
      'The session began at another time of its day. The log says 12:00 UTC, and so does every date that a program printed while it ran.',
      `Scrubbed: the folders of the run (now ${names.join(' and ')}), and the ids of its programs, its browser and its background jobs (now counted from 1).`,
      'The command line of the sandbox around a shell call is cut to the command of the call. What was cut names folders of the machine.',
      'Where the log gives the size or the digest of a text, it is that of the text before these changes.',
      ...(pictures.length > 0
        ? [`Its pictures (${pictures.length}) are smaller copies, at most ${width} pixels wide. The log gives the size and the digest of each copy. The page shows a picture once a person has declared it clean.`]
        : []),
      ...(outputs.size > 0
        ? [
            [
              `The log also names outputs that were saved whole as files (${outputs.size}). The files are not published.`,
              ...(here > 0 ? [here === 1 ? 'The text of one stands in its call.' : `The texts of ${here} stand in their calls.`] : []),
              ...(here < outputs.size ? ['The digest of an output whose text is not here is given as zeros.'] : []),
            ].join(' '),
          ]
        : []),
      ...declarationsKept(before, pictures),
    ],
    carried: {},
    timing: 'measured',
    log: lines,
  };
}

/** Noon, in UTC, of the day that holds the moment AT. */
function noonOf(at: number): number {
  return Math.floor(at / DAY_MS) * DAY_MS + DAY_MS / 2;
}

/** A date with a time that a program printed, and that lies between FROM and TO, would tell when the session ran. */
function saysNoon(from: number, to: number, noon: number): Rule {
  return [
    /\b\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d+)?Z/g,
    (match) => {
      const at = Date.parse(match[0]);
      return at >= from && at <= to ? new Date(noon).toISOString() : match[0];
    },
  ];
}

/** The command line of the sandbox around a call, up to where it begins to name folders, and the command of the call. */
function withoutFolders(confined: readonly string[]): readonly string[] {
  const command = confined.indexOf('--');
  return command < 2 ? confined : [confined[0]!, `(${command - 1} words are cut here)`, ...confined.slice(command)];
}

/** A recording as its file holds it: what it says of itself, then the log with one line of the file for each of its own. */
export function laidOut({ log, ...said }: ServedRecording): string {
  return `${JSON.stringify(said, null, 2).slice(0, -2)},\n  "log": [\n${log.map((line) => JSON.stringify(line)).join(',\n')}\n]}\n`;
}
