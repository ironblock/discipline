import { load, served } from './recorded.ts';
import quakeFps from './recorded/quake-fps.json?raw';

/**
 * The recordings that only the replay page plays. The tests, the stories and the check of their logs
 * (`projections.ts`) read them here. They are apart from `recordings.ts`, since the app carries every recording that is
 * there, in one file, and the log of one real session is larger than all of those together.
 */
export const REPLAY_ONLY = {
  /** A log of this harness's own: a game made from an engine's example, with the context rebuilt once on the way. */
  'quake-fps': served('quake-fps', load('quake-fps', quakeFps)),
} as const;
