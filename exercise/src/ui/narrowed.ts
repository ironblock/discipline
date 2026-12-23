import type { Model } from '../drive/shell.ts';

/** The models whose name holds every word typed, whatever its case, in the order the server lists them: all when nothing is typed. */
export function narrowed(models: readonly Model[], typed: string): readonly Model[] {
  const words = typed.toLowerCase().split(/\s+/).filter((word) => word !== '');
  return models.filter(({ id }) => words.every((word) => id.toLowerCase().includes(word)));
}
