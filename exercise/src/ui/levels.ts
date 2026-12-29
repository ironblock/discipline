import type { Choice } from './Picker.tsx';

/** What a session with no level of effort says: nothing is sent, and the server decides. */
export const DEFAULT_EFFORT = 'the server’s default';

/** What a level changes, in general. Models differ in what they do at one level, so no level is named, and nothing is chosen for the person. */
export const ADVICE = 'A lower level is quicker and fills the context more slowly, but the model may skip steps.';

/** The levels that most servers and models know. No server lists its own, so a person can type another. */
export const USUAL = ['low', 'medium', 'high'] as const;

/** The levels of effort to take for what is TYPED, the one IN USE among them: `''` is the server's own default. */
export function levels(typed: string, inUse: string | undefined): readonly Choice[] {
  const all = [...USUAL, ...(inUse !== undefined && !USUAL.some((level) => level === inUse) ? [inUse] : [])];
  const word = typed.trim();
  const left: readonly Choice[] = [{ id: '', name: DEFAULT_EFFORT }, ...all.map((id) => ({ id }))].filter(({ id, name }: Choice) => (name ?? id).toLowerCase().includes(word.toLowerCase()));
  return word === '' || all.includes(word) ? left : [...left, { id: word, note: { text: 'as you typed it', title: 'for a level that only this server knows' }, typed: true }];
}
