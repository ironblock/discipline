import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { build } from 'vite';
import type { Rolldown } from 'vite';
import { expect, it } from 'vitest';

import { SESSIONS } from './drive/sessions.ts';

/** The app as `pnpm build:drive` makes it, written nowhere. */
it('starts without its recordings, and has each of them for the page that plays it', async () => {
  const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
  const { output } = (await build({ root, configFile: path.join(root, 'vite.config.ts'), mode: 'app', logLevel: 'error', build: { write: false } })) as Rolldown.RolldownOutput;
  const chunks = new Map(output.flatMap((file) => (file.type === 'chunk' ? [[file.fileName, file] as const] : [])));
  // What runs before the page does: the file that it names, and each file that one imports.
  const started = new Set([...chunks.values()].filter((chunk) => chunk.isEntry).map((chunk) => chunk.fileName));
  for (const name of started) for (const imported of chunks.get(name)?.imports ?? []) started.add(imported);
  expect(started.size).toBeGreaterThan(0);
  for (const [name, { title }] of Object.entries(SESSIONS)) {
    const files = [...chunks.values()].filter((chunk) => chunk.code.includes(title)).map((chunk) => chunk.fileName);
    expect(files, `${name}: the files that hold it`).toHaveLength(1);
    expect(files.filter((file) => started.has(file)), `${name}: loaded at the start`).toEqual([]);
  }
}, 60_000);
