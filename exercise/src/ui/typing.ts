import type { KeyboardEvent } from 'react';

/**
 * Whether the key E belongs to an input method that composes a word, as the Enter that picks one does. WebKit ends the
 * composition before it sends that key, so `isComposing` is already false, and only the key's code, 229, still says so.
 */
export function composes(e: globalThis.KeyboardEvent): boolean {
  return e.isComposing || e.keyCode === 229;
}

/** Whether E is the Enter that sends what is typed. Shift+Enter is a new line. */
export function sends(e: KeyboardEvent<HTMLTextAreaElement>): boolean {
  return e.key === 'Enter' && !e.shiftKey && !composes(e.nativeEvent);
}
