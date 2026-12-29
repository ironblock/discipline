import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import { App } from './App.tsx';
import { driveBase } from './drive/base.ts';
import { credentialedWeb, shellCredential } from './drive/credential.ts';
import type { Recording } from './drive/recorded.ts';
import type { SessionName } from './drive/sessions.ts';
import { nativeShell, toSessions } from './drive/shell.ts';
import { shellPage } from './drive/shellPage.ts';
import type { ShellPage } from './drive/shellPage.ts';
import './theme/tokens.css';
import './theme/themes/index.ts';
import { visitOf } from './ui/prefs.ts';
import { Preferred } from './ui/Prefs.tsx';
import { ShellPages } from './ui/ShellPages.tsx';
import { Titlebar, titlebarInset } from './ui/titlebar.ts';

// `?speed=4` plays the session four times as fast; `?session=first-drive`
// replays a recorded session instead of the canned one (`kitchen-sink`, an
// authored one at a working drive's cadence). Any preference may be
// set for one visit by name (`?theme=paper&mode=light&connectors=sweep`,
// prefs.ts), over what the settings remember.
const params = new URLSearchParams(window.location.search);
const speed = Number(params.get('speed') ?? '1') || 1;
const session = params.get('session');
// `?drive`: `diet`'s session (`diet-drive serve`). Same-origin by default: the page served by serve itself (`--ui`,
// built by `build:drive`), or by Vite's dev server through its proxy (`DIET_DRIVE`). `<meta name="diet-drive">`
// (Tauri's, or anyone serving the page apart from serve) or `?drive=<url>` names another drive (#716).
const { drive, base } = driveBase(document, window.location.search);
const overrides = visitOf(params);

const root = document.getElementById('root');
if (!root) throw new Error('index.html has no #root');

/** One of the shell's own pages in place of the app: the setup, the start, why it has no drive (the app audit, finding 6), or the kept sessions. */
function mountShellPage(page: ShellPage): void {
  createRoot(root!).render(
    <StrictMode>
      {/* What moves on a session's page is what happens now, and in an old session nothing does. */}
      <Preferred overrides={overrides} still={page.kind === 'old'}>
        <Titlebar.Provider value={titlebarInset(window.location.search)}>
          <ShellPages page={page} shell={nativeShell()} />
        </Titlebar.Provider>
      </Preferred>
    </StrictMode>,
  );
}

/** The session to replay by NAME, if there is one. The recordings are three quarters of the app, and are loaded only here. */
async function recordingOf(name: string): Promise<Recording | undefined> {
  const { SESSIONS } = await import('./drive/sessions.ts');
  return Object.hasOwn(SESSIONS, name) ? SESSIONS[name as SessionName] : undefined;
}

const shell = shellPage(window.location.search);
if (shell) mountShellPage(shell);
else await mount();

/** The app, on its drive; or, when the shell will not hand over the credential, why. */
async function mount(): Promise<void> {
  // The native shell holds the drive's credential and hands it over here, never in a URL (#719, `drive/credential.ts`);
  // in a browser there is none, and Vite's proxy presents it. A shell that will not hand it over is said so (the app audit).
  const credential = drive ? await shellCredential() : {};
  if ('why' in credential) return mountShellPage({ kind: 'failed', why: credential.why, again: false, earlier: false });
  const web = credential.authorization ? credentialedWeb(credential.authorization) : undefined;
  let recording: Recording | undefined;
  try {
    recording = session === null ? undefined : await recordingOf(session);
  } catch (err) {
    root!.setAttribute('data-failed', '');
    root!.textContent = `could not load the recording ${session}: ${(err as Error).message}`;
    return;
  }

  const onSessions = toSessions(window.location.search);
  // The page says so from its first moment or not at all, since nothing on it moves by itself. A slow disk holds it up for a second at most.
  const late = new Promise<readonly string[]>((resolve) => setTimeout(resolve, 1000, []));
  const recommended = web ? await Promise.race([nativeShell().recommendedNames().catch(() => []), late]) : [];
  createRoot(root!).render(
    <StrictMode>
      <Preferred overrides={overrides}>
        {/* The macOS shell's overlay title bar: the traffic lights' edge it measured (`?titlebar=`); none in a browser. */}
        <Titlebar.Provider value={titlebarInset(window.location.search)}>
          {/* A shell that holds the credential keeps the session, and the one that it goes on from. */}
          <App speed={speed} drive={drive} base={base} {...(web ? { web, onReadEarlier: () => nativeShell().readEarlier() } : {})} {...(onSessions ? { onSessions } : {})} recommended={recommended} {...(recording ? { recording } : {})} />
        </Titlebar.Provider>
      </Preferred>
    </StrictMode>,
  );
}
