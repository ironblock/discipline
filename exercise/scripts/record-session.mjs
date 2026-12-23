#!/usr/bin/env node
// A recording for the replay page (#32), made from the log of a real session: what `diet-drive serve` wrote while it
// ran, with everything private taken out, its long waits cut short, and its pictures as smaller copies
// (src/drive/real-session.ts). It can be made again from a later session.
//
//   node exercise/scripts/record-session.mjs NAME LOG_DIR --folder FROM=NAME [--folder FROM=NAME ...] [--title TITLE]
//
// NAME      the recording's name: it writes src/drive/recorded/NAME.json, and NAME/files/ with its pictures.
// LOG_DIR   the session's own folder: `session.log`, and `files/` with what its lines name by digest.
// --folder  a folder of the machine that ran it, and the name that it gets, such as the run's home as /work and the
//           folder that the run kept beside it as /tmp/session.
// --title   the title above the replay. A recording that is there already keeps its own.
//
// It writes nothing while a home folder that has no new name, a temporary folder of the machine, or this machine's user
// or host name is left. It then names what no pattern can judge: read those, and the whole text of a log that is new,
// before you publish it. A picture is withheld from the site until a person has looked at it and says so in the
// recording's header (`Declared-clean:`, scripts/admission.py). This script keeps such a line and never writes one.
//
// After it: python3 exercise/scripts/admission.py admit NAME
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { hostname, userInfo } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';

import { chromium } from 'playwright';

import { laidOut, recordingOf } from '../src/drive/real-session.ts';
import { imagesOf, residue } from '../src/drive/scenario-log.ts';

/** A copy is as wide as a page is on a screen of ordinary size. The pictures that a browser takes are often twice that. */
const WIDTH = 1200;
const RECORDED = path.join(path.dirname(fileURLToPath(import.meta.url)), '../src/drive/recorded');

const { values, positionals } = parseArgs({ allowPositionals: true, options: { folder: { type: 'string', multiple: true, default: [] }, title: { type: 'string' } } });
const [name, dir] = positionals;
const folders = Object.fromEntries(values.folder.map((given) => given.split('=')));
if (positionals.length !== 2 || !/^[a-z0-9-]+$/.test(name) || !Object.entries(folders).every(([from, as]) => from.startsWith('/') && as?.startsWith('/'))) {
  console.error('usage: record-session.mjs NAME LOG_DIR --folder FROM=NAME [--folder FROM=NAME ...] [--title TITLE]');
  process.exit(2);
}
const fail = (why) => {
  console.error(`record-session: ${why}`);
  process.exit(1);
};
const digest = (bytes) => createHash('sha256').update(bytes).digest('hex');

const file = path.join(RECORDED, `${name}.json`);
const before = existsSync(file) ? JSON.parse(readFileSync(file, 'utf8')) : undefined;
const title = values.title ?? before?.title;
if (!title) fail(`${name} is new, and has no title: give one with --title`);

const log = readFileSync(path.join(dir, 'session.log'), 'utf8').trimEnd().split('\n').map((line) => JSON.parse(line));
const pictures = imagesOf(log).map((sha256) => {
  const bytes = readFileSync(path.join(dir, 'files', sha256));
  if (digest(bytes) !== sha256) fail(`files/${sha256} is not what its name says`);
  return [sha256, bytes];
});
const copies = new Map();
const files = new Map();
if (pictures.length > 0) {
  const browser = await chromium.launch();
  try {
    const page = await browser.newPage();
    for (const [sha256, bytes] of pictures) {
      const base64 = await page.evaluate(smaller, [bytes.toString('base64'), WIDTH]);
      const copy = Buffer.from(base64, 'base64');
      copies.set(sha256, { sha256: digest(copy), bytes: copy.length, media_type: 'image/webp' });
      files.set(digest(copy), copy);
    }
  } finally {
    await browser.close();
  }
}

/** A picture's copy, at most WIDTH pixels wide, as base64. It runs in the browser, which can read and write pictures. */
async function smaller([base64, width]) {
  const picture = await createImageBitmap(new Blob([Uint8Array.from(atob(base64), (c) => c.charCodeAt(0))]));
  const scale = Math.min(1, width / picture.width);
  const canvas = new OffscreenCanvas(Math.round(picture.width * scale), Math.round(picture.height * scale));
  const context = canvas.getContext('2d');
  context.imageSmoothingQuality = 'high';
  context.drawImage(picture, 0, 0, canvas.width, canvas.height);
  const copy = new Uint8Array(await (await canvas.convertToBlob({ type: 'image/webp', quality: 0.85 })).arrayBuffer());
  let text = '';
  for (const byte of copy) text += String.fromCharCode(byte);
  return btoa(text);
}

const text = laidOut(recordingOf(log, { title, folders, copies, width: WIDTH, before: before?.migration }));
const left = residue(text, [userInfo().username, hostname()].filter((word) => word.length > 2));
// A name under /tmp/ says nothing of the machine: the model or a program chose it.
const isPrivate = (found) => !found.startsWith('/tmp/');
if (left.some(isPrivate)) fail(`nothing is written, since this is left of the machine:\n  ${left.filter(isPrivate).join('\n  ')}`);
// The scrub calls a home folder that has no name of its own /work/user.
const unnamed = [...new Set([...text.matchAll(/\/work\/user[^\s"'\\]*/g)].map((match) => match[0]))];
if (unnamed.length > 0) fail(`nothing is written, since the log names a home folder that no --folder gives a name (/work/user stands for it here):\n  ${unnamed.slice(0, 5).join('\n  ')}`);

writeFileSync(file, text);
const beside = path.join(RECORDED, name, 'files');
if (files.size > 0 || existsSync(beside)) {
  mkdirSync(beside, { recursive: true });
  // Exactly the pictures that it names: one that an earlier recording left is refused at admission.
  for (const stale of readdirSync(beside)) if (!files.has(stale)) rmSync(path.join(beside, stale));
  for (const [sha256, bytes] of files) writeFileSync(path.join(beside, sha256), bytes);
}
console.log(`record-session: wrote ${path.relative(process.cwd(), file)}: ${log.length} lines, ${Buffer.byteLength(text)} bytes, ${files.size} pictures of ${[...files.values()].reduce((sum, bytes) => sum + bytes.length, 0)} bytes`);
// What is left is as JSON writes it, so a name may end in the punctuation of its sentence or in an escaped line end.
const own = left.map((found) => found.split('\\')[0].replace(/[).,:]+$/, '')).filter((found) => !Object.values(folders).some((as) => found === as || found.startsWith(`${as}/`)));
const clocks = [...text.matchAll(/\b\d{1,2}:\d{2}:\d{2}\b[^\s"\\]*/g)].map((match) => match[0]);
for (const [what, found] of [['names under /tmp/', own], ['times of day', clocks]]) if (found.length > 0) console.log(`record-session: read these ${what}, which it left: ${[...new Set(found)].join(', ')}`);
console.log(`record-session: now admit it: python3 exercise/scripts/admission.py admit ${name}`);
