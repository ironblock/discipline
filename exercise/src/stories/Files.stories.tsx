import type { Meta, StoryObj } from '@storybook/react-vite';
import { useEffect, useMemo } from 'react';
import { expect, userEvent, waitFor } from 'storybook/test';

import { PHASES } from '../App.tsx';
import { CannedTransport, snapshot } from '../drive/canned.ts';
import { assetModule, importedFiles } from '../drive/files.ts';
import type { FileSource } from '../drive/files.ts';
import { SCENE_PNG, SCENE_REF, SCENE_SHA256, SCREENSHOT } from '../drive/screenshot.ts';
import { fold } from '../session/fold.ts';
import { useSession } from '../session/useSession.ts';
import { SessionView } from '../ui/SessionView.tsx';
import { NO_PICTURES, olderPicturesRefused, picturesRefused } from './day.ts';

/**
 * A tool call whose result is a file (#372): T1's screenshot, carried in the
 * log by reference and drawn from its bytes once they hash to its digest --
 * from `serve` live, from the recording's published asset in a replay -- and
 * what is said instead when they cannot be: withheld, not found, not the
 * bytes the log pins, or no picture at all.
 */
const meta = {
  title: 'Session/Files',
  parameters: { layout: 'fullscreen' },
} satisfies Meta;

export default meta;

const surface = { curtain: true, gaps: false } as const;
const settled = fold(snapshot(SCREENSHOT, { beat: SCREENSHOT.length }));
/** The file in the trunk's block of TONE: the tool call's result, or the operator's ask. */
const fileIn = (root: HTMLElement, tone: 'tool' | 'user') => root.querySelector<HTMLElement>(`.ex-trunk [data-tone="${tone}"] .ex-file`);
const shot = (root: HTMLElement) => fileIn(root, 'tool');
/** What each block calls its files. */
const LISTED = { tool: 'the files it wrote', user: 'what the operator attached' } as const;

/** The session as its log has it, read through SOURCE. */
function Logged({ source }: { readonly source?: FileSource }) {
  return <SessionView session={settled} surface={surface} composer={{ phases: PHASES }} {...(source ? { files: source } : {})} />;
}

/** The canned drive playing the screenshot session, its files served by digest as `serve` would. */
function Driven() {
  const transport = useMemo(() => new CannedTransport(SCREENSHOT, { speed: 40 }), []);
  useEffect(() => () => transport.close(), [transport]);
  const session = useSession(transport);
  return <SessionView session={session} surface={surface} follow files={transport.file} composer={{ phases: PHASES, dispatch: (command) => transport.dispatch(command) }} />;
}

/** The image in the block of TONE, drawn: loaded, at its own size, from a blob of the checked bytes -- never from its path. */
async function drawn(root: HTMLElement, tone: 'tool' | 'user' = 'tool') {
  const image = await waitFor(async () => {
    const found = fileIn(root, tone)?.querySelector<HTMLImageElement>('img.ex-file__image');
    await expect(found).not.toBeNull();
    await expect(found!.complete && found!.naturalWidth).toBe(160);
    return found!;
  });
  await expect(image.src.startsWith('blob:')).toBe(true);
  await expect(image.dataset['sha256']).toBe(SCENE_SHA256);
  await expect(fileIn(root, tone)?.querySelector('.ex-file__ref')?.textContent).toBe(`shots/scene.png · image/png · ${(SCENE_PNG.length / 1024).toFixed(1)} KB · ${SCENE_SHA256.slice(0, 12)}`);
  await expect(root.querySelector(`.ex-trunk [data-tone="${tone}"] .ex-files`)?.getAttribute('aria-label')).toBe(LISTED[tone]);
}

/** What is said in place of an image that is not drawn. */
const unshown = (root: HTMLElement) => shot(root)?.querySelector('.ex-file__unshown')?.textContent;

export const Live: StoryObj = {
  name: 'live: the screenshot, read by digest and drawn',
  render: () => <Driven />,
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(canvasElement.querySelector('.ex-composer__state')?.textContent).toBe('your turn'));
    await userEvent.type(canvasElement.querySelector('textarea') as HTMLTextAreaElement, 'Render the scene and show me a screenshot.{Enter}');
    await drawn(canvasElement);
  },
};

export const Replayed: StoryObj = {
  name: 'replayed: the recording’s published asset, read with import()',
  render: () => <Logged source={importedFiles((sha256) => (sha256 === SCENE_SHA256 ? `data:text/javascript;base64,${btoa(assetModule(SCENE_PNG))}` : 'data:text/javascript,'))} />,
  play: async ({ canvasElement }) => drawn(canvasElement),
};

export const NotTheBytes: StoryObj = {
  name: 'bytes that are not the digest: refused, never drawn',
  render: () => <Logged source={() => Promise.resolve({ kind: 'bytes', bytes: SCENE_PNG.slice(0, -1) })} />,
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(unshown(canvasElement)).toMatch(new RegExp(`^refused: the bytes are not ${SCENE_SHA256} \\(they are [0-9a-f]{64}\\)$`)));
    await expect(shot(canvasElement)?.querySelector('img')).toBeNull();
  },
};

export const NotFound: StoryObj = {
  name: 'a digest the source has no file for: that there was a picture, and the digest',
  render: () => <Logged source={() => Promise.resolve({ kind: 'not-found' })} />,
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(unshown(canvasElement)).toBe(`there was a picture here, and its file is missing: ${SCENE_SHA256}`));
  },
};

export const Withheld: StoryObj = {
  name: 'withheld from the publication: the reference, and the word',
  render: () => <Logged source={() => Promise.resolve({ kind: 'withheld' })} />,
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(unshown(canvasElement)).toBe('withheld: its recording does not declare it clean, so it is not published'));
    await expect(shot(canvasElement)?.querySelector('.ex-file__ref')?.textContent).toContain('shots/scene.png');
  },
};

/** The operator's screenshot on the ask (#372, log v5's `ask.files`, #458): the same session, the scene attached to its ask. */
const attached = fold(snapshot(SCREENSHOT, { beat: SCREENSHOT.length }).map((line) => (line.kind === 'ask' ? { ...line, files: [SCENE_REF] } : line)));
const asked = (root: HTMLElement) => fileIn(root, 'user');

export const AskAttachedLive: StoryObj = {
  name: 'the operator’s screenshot on their ask, live: read by digest and drawn',
  render: () => <SessionView session={attached} surface={surface} composer={{ phases: PHASES }} files={() => Promise.resolve({ kind: 'bytes', bytes: SCENE_PNG })} />,
  play: async ({ canvasElement }) => drawn(canvasElement, 'user'),
};

export const AskAttachedReplayed: StoryObj = {
  name: 'the operator’s screenshot on their ask, replayed from the recording’s asset',
  render: () => (
    <SessionView
      session={attached}
      surface={surface}
      composer={{ phases: PHASES }}
      files={importedFiles((sha256) => (sha256 === SCENE_SHA256 ? `data:text/javascript;base64,${btoa(assetModule(SCENE_PNG))}` : 'data:text/javascript,'))}
    />
  ),
  play: async ({ canvasElement }) => drawn(canvasElement, 'user'),
};

/** The model server refused the pictures (log v60): what the plain page says stands here too, in the same words, with what the server said. What the model has nothing of says only that. */
export const Refused: StoryObj = {
  name: 'pictures that the model server refused: said under each',
  render: () => <SessionView session={picturesRefused(SCENE_REF, { ...SCENE_REF, path: 'shots/before.png' }).session()} surface={surface} composer={{ phases: PHASES }} files={() => Promise.resolve({ kind: 'bytes', bytes: SCENE_PNG })} />,
  play: async ({ canvasElement }) => {
    const one = `The model did not get this picture, because the model server refused it. The server said: ${NO_PICTURES}`;
    await expect([...canvasElement.querySelectorAll('.ex-files__unseen')].map((says) => [says.closest<HTMLElement>('[data-tone]')?.dataset['tone'], says.textContent])).toEqual([
      ['user', `The model did not get these pictures, because the model server refused them. The server said: ${NO_PICTURES}`],
      ['tool', one],
      ['user', one],
    ]);
    await drawn(canvasElement, 'user');
  },
};

export const OlderRefused: StoryObj = {
  name: 'pictures from before that another model does not get: said under the message that found it out',
  render: () => <SessionView session={olderPicturesRefused(SCENE_REF).session()} surface={surface} composer={{ phases: PHASES }} files={() => Promise.resolve({ kind: 'bytes', bytes: SCENE_PNG })} />,
  play: async ({ canvasElement }) => {
    const says = [...canvasElement.querySelectorAll('.ex-files__unseen')];
    await expect(says.map((one) => one.textContent)).toEqual([`The model does not have the older pictures, because the model server refused them. The server said: ${NO_PICTURES}`]);
    await expect(says[0]!.closest('[data-tone]')?.textContent).toContain('And how long is the shadow?');
  },
};

/** The kitchen sink's sketch: twelve bytes that begin as a PNG does, and are none. */
const SKETCH = new Uint8Array([...SCENE_PNG.slice(0, 8), 0x30, 0x30, 0x30, 0x30]);
const SKETCH_REF = { ...SCENE_REF, sha256: '7343d363d427f598455ae5f102d2f7e8c95efa14a6f454b8acc352c9458cac11', bytes: SKETCH.length };
const sketched = fold(snapshot(SCREENSHOT, { beat: SCREENSHOT.length }).map((line) => (line.kind === 'ask' ? { ...line, files: [SKETCH_REF] } : line)));

export const AskAttachedNoPicture: StoryObj = {
  name: 'a file on their ask that does not open as a picture: said in words, and no broken picture',
  render: () => <SessionView session={sketched} surface={surface} composer={{ phases: PHASES }} files={() => Promise.resolve({ kind: 'bytes', bytes: SKETCH })} />,
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(asked(canvasElement)?.querySelector('.ex-file__unshown')?.textContent).toBe('there was a picture here, and its file does not open'));
    await expect(asked(canvasElement)?.querySelector('img')).toBeNull();
  },
};

export const AskAttachedNotTheBytes: StoryObj = {
  name: 'the operator’s screenshot whose bytes are not its digest: refused on the ask, never drawn',
  render: () => <SessionView session={attached} surface={surface} composer={{ phases: PHASES }} files={() => Promise.resolve({ kind: 'bytes', bytes: SCENE_PNG.slice(0, -1) })} />,
  play: async ({ canvasElement }) => {
    await waitFor(async () => expect(asked(canvasElement)?.querySelector('.ex-file__unshown')?.textContent).toMatch(/^refused: the bytes are not /));
    await expect(asked(canvasElement)?.querySelector('img')).toBeNull();
  },
};
