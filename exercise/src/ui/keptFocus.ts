import { useEffect, useRef } from 'react';
import type { RefObject } from 'react';

import { CONFIRM_AFTER_MS } from './typing.ts';

/** Whether the keyboard can still be on EL: it is in the page, it is drawn, and it is not switched off. */
const holds = (el: Element): boolean => el.isConnected && !el.matches(':disabled') && el.getClientRects().length > 0;

const nowhere = () => document.activeElement === null || document.activeElement === document.body;

/**
 * While ON, the keyboard stays on the page. A button that was pressed is often gone or switched off a moment later: what it
 * asked for is done. The browser then leaves the focus nowhere, and the keyboard begins again at the top of the page. Here
 * it goes to HOME, the box, which is where a person goes on. Someone who left by themselves is left alone.
 */
export function useKeptFocus(home: RefObject<HTMLElement | null>, on: boolean) {
  const at = useRef<Element | undefined>(undefined);
  const broughtAt = useRef(-Infinity);
  /** Put the keyboard there, after the press of a button that had it. */
  const bring = () => {
    broughtAt.current = performance.now();
    home.current?.focus({ preventScroll: true });
  };
  useEffect(() => {
    if (!on) return;
    at.current = nowhere() ? undefined : document.activeElement!;
    // Whether the last press was meant for nothing that is there: its button is switched off, or gone since the press before.
    let idle = false;
    let pressedAt = -Infinity;
    const pressed = (e: PointerEvent) => {
      const button = (e.target as Element).closest('button');
      idle = button ? button.disabled : performance.now() - pressedAt < CONFIRM_AFTER_MS;
      if (button) pressedAt = performance.now();
    };
    const came = (e: FocusEvent) => {
      at.current = e.target as Element;
    };
    // It is known a moment later whether the person left it, or it left the page.
    const left = (e: FocusEvent) => {
      const el = e.target as Element;
      const kept = idle && el === home.current;
      setTimeout(() => {
        if (at.current !== el || !holds(el)) return;
        // The second half of a double click does nothing, so it does not take the keyboard from the box either.
        if (kept && nowhere()) home.current?.focus({ preventScroll: true });
        else at.current = undefined;
      });
    };
    // Whoever typed since then presses Enter for what they typed.
    const typed = (e: KeyboardEvent) => {
      if (e.key !== 'Enter') broughtAt.current = -Infinity;
    };
    document.addEventListener('keydown', typed);
    document.addEventListener('pointerdown', pressed);
    document.addEventListener('focusin', came);
    document.addEventListener('focusout', left);
    return () => {
      document.removeEventListener('keydown', typed);
      document.removeEventListener('pointerdown', pressed);
      document.removeEventListener('focusin', came);
      document.removeEventListener('focusout', left);
    };
  }, [on]);
  // After each drawing: that is when a button goes.
  useEffect(() => {
    if (on && at.current && !holds(at.current) && (nowhere() || document.activeElement === at.current)) bring();
  });
  /** Whether that was a moment ago. An Enter that comes now was meant for the button that had the keyboard. */
  const justBrought = () => performance.now() - broughtAt.current < CONFIRM_AFTER_MS;
  return { bring, justBrought };
}
