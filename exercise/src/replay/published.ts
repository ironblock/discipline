/**
 * What the replay page publishes (#32): recordings that happened, recorded
 * whole, and migrated where an earlier harness wrote them. The line is "no event
 * whose content was authored after the session" (#32, ruling 2): a fixture may
 * carry authored content as a development stand-in; a publication presents a
 * session, and authored content is not the session.
 */
export const PUBLISHED = ['quake-fps', 'first-drive', 'cancelled-capture', 'step-limit'] as const;

export type PublishedName = (typeof PUBLISHED)[number];

/**
 * What the page says of a recording, beside its name in the list and above its replay. It stands here and not in the
 * recording's own file, since the list is drawn before any recording is loaded.
 */
export const ABOUT: Readonly<Partial<Record<PublishedName, string>>> = {
  'quake-fps':
    'This is a session of this harness from December 2026, with the model Inkling 2 Mini. ' +
    'The model reads the source of a 3D engine, makes a small first-person game out of one of its examples, looks at the game in a browser, and changes it. ' +
    'When its context is nearly full, the harness asks it to write down what it found and what it plans, and rebuilds the context from that and from its latest steps. ' +
    'The five messages came from a script, which sent each one as soon as the turn before it had ended. No person was at the keys. ' +
    'Names, paths, ids and times of day in it were changed. Long waits were cut short, and so was the command line of the sandbox around each shell call. ' +
    'Its pictures are smaller copies, and the page shows each one once a person has declared it clean. ' +
    'A list above the replay says everything that was changed.',
};

/** How many times as fast as it happened a recording plays, when the address does not say. A long session would take a visitor a quarter of an hour. */
const START_SPEED: Readonly<Partial<Record<PublishedName, number>>> = { 'quake-fps': 5 };

/**
 * Authored examples, published apart from the recordings and never as
 * sessions (the maintainer's ruling on #32, 2026-10-02; #272): each is listed
 * under its own heading and replayed under EXAMPLE_LABEL, which stays on the
 * page for the whole replay. Each is committed beside its admission in
 * src/drive/examples/: the kitchen sink written there by scripts/kitchen-sink.mjs from its scenario (#798).
 */
export const EXAMPLES = ['kitchen-sink'] as const;

export type ExampleName = (typeof EXAMPLES)[number];

/** The maintainer's sentence, verbatim: an example's label, and its admission's `Authored:` line. */
export const EXAMPLE_LABEL = 'this is an example of everything working the way we think it should, not a real session';

/** What is not published, and why: said on the page, not left to be wondered at. */
export const NOT_PUBLISHED: Readonly<Record<string, string>> = {
  'voxel-stress':
    'its side calls were written by a model after the session (scripts/stitch-sides.py), and the recording carries no per-event mark the page could draw to say which',
  specimen: 'authored, not recorded: the definition of done walked as a script',
};

export const isPublished = (name: string | null): name is PublishedName => name !== null && (PUBLISHED as readonly string[]).includes(name);

/** How fast NAME plays when the address does not say: as it happened, unless it has a speed of its own. */
export const startSpeed = (name: string | null): number => (isPublished(name) ? START_SPEED[name] : undefined) ?? 1;

export const isExample = (name: string | null): name is ExampleName => name !== null && (EXAMPLES as readonly string[]).includes(name);
