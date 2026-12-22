import { useEffect, useRef, useState } from 'react';
import type { KeyboardEvent, RefObject } from 'react';

import type { Paths } from '../drive/transport.ts';
import type { Word } from './completion.ts';
import { composes, sends } from './typing.ts';

/** The list open at the box. */
interface Listing {
  /** The word it is for, as typed so far. */
  readonly typed: string;
  /** What was found, and for which letters: older ones, until the answer to the last is here. */
  readonly found?: Paths & { readonly like: string };
  /** The choice that Enter takes. */
  readonly active: number;
}

const NONE: readonly string[] = [];

/** What FOUND offers. */
const choicesOf = (found: Paths | undefined) => (found && 'paths' in found ? found.paths : NONE);

/** How long an answer may take: a drive that is slower offers no list. */
const ANSWERS_WITHIN_MS = 3_000;

/** How long after an answer that says the project is still being read it is asked again. */
const ASK_AGAIN_MS = 500;

/** How long an Enter that came before its answer waits for it: no answer holds a message for longer. */
const EARLY_MS = 400;

/**
 * The list that completes a word in the box INPUT: it opens as the word's sign is typed, each letter narrows it, and
 * TAKE is told the choice and the word it stands for. The focus stays in the box, whose keys, changes and caret this
 * reads. FIND answers what is like the letters until its signal says that nobody waits, or nothing where there is no list
 * to offer; without FIND there is none.
 */
export function useCompletion({ input, wordAt, find, take, send }: {
  readonly input: RefObject<HTMLTextAreaElement | null>;
  readonly wordAt: (text: string, caret: number) => Word | undefined;
  readonly find: ((typed: string, signal: AbortSignal) => Promise<Paths | undefined>) | undefined;
  readonly take: (choice: string, word: Word) => void;
  /** What Enter does with no list open. */
  readonly send: () => void;
}) {
  const [listing, setListing] = useState<Listing | undefined>();
  const choices = choicesOf(listing?.found);
  /** The question whose answer is still to come: the last letter's alone, as each one ends the question before it. */
  const question = useRef<AbortController | undefined>(undefined);
  /** The Enter or Tab that came before the answer. */
  const early = useRef<string | undefined>(undefined);
  const sendNow = useRef(send);
  sendNow.current = send;

  const shut = () => {
    question.current?.abort();
    question.current = undefined;
    early.current = undefined;
    setListing(undefined);
  };
  /** Close the list, and do what an early key does where there is none. */
  const without = () => {
    const enter = early.current === 'Enter';
    shut();
    if (enter) sendNow.current();
  };
  const offered = find !== undefined;
  useEffect(() => {
    if (!offered) shut();
  }, [offered]);

  const here = () => (input.current ? wordAt(input.current.value, input.current.selectionStart) : undefined);

  const pick = (index: number) => {
    const choice = choices[index];
    const word = here();
    shut();
    if (choice !== undefined && word) take(choice, word);
  };

  /** Ask what is like TYPED. */
  const ask = async (typed: string) => {
    if (!find) return;
    question.current?.abort();
    const mine = (question.current = new AbortController());
    const late = setTimeout(() => mine.abort(), ANSWERS_WITHIN_MS);
    const over = new Promise<undefined>((nothing) => mine.signal.addEventListener('abort', () => nothing(undefined)));
    const found = await Promise.race([find(typed, mine.signal), over]);
    clearTimeout(late);
    if (question.current !== mine) return;
    if (!found) return without();
    setListing((now) => now && { ...now, found: { ...found, like: typed }, active: 0 });
    if ('paths' in found && found.missing === 'reading') setTimeout(() => question.current === mine && void ask(typed), ASK_AGAIN_MS);
  };

  // A fast hand's Enter comes before the answer to its last letter: it takes the best of that answer, and never of an
  // older one.
  useEffect(() => {
    if (early.current === undefined || !listing?.found || listing.found.like !== listing.typed) return;
    if (choices.length > 0) pick(0);
    else without();
  }, [listing]);

  return {
    /** What to show: the choices or why there are none, once either is known. */
    found: listing?.found,
    choices,
    active: listing?.active ?? 0,
    shut,
    pick,
    /** The text changed under the person's hand. */
    typed: () => {
      const word = find && here();
      // It opens at the sign, and at no word that was pasted, or whose list was closed.
      if (!word || !(listing || input.current?.selectionStart === word.from + 1)) return shut();
      early.current = undefined;
      setListing((now) => ({ active: 0, ...now, typed: word.typed }));
      void ask(word.typed);
    },
    /** The focus left the box: the list closes, and an Enter that waited for its answer does what it does without one. */
    left: () => (early.current === undefined ? shut() : without()),
    /** The caret moved: out of the word, the list closes. */
    moved: () => {
      if (listing && here()?.typed !== listing.typed) shut();
    },
    /** Whether the key E was the list's. */
    key: (e: KeyboardEvent<HTMLTextAreaElement>): boolean => {
      if (!listing || composes(e.nativeEvent)) return false;
      const takes = sends(e) || (e.key === 'Tab' && !e.shiftKey);
      const moves = (e.key === 'ArrowDown' || e.key === 'ArrowUp') && !e.shiftKey && !e.altKey && !e.ctrlKey && !e.metaKey;
      if (e.key === 'Escape') shut();
      else if (takes && listing.found?.like !== listing.typed) {
        const asked = question.current;
        // With a list on the screen Enter is the list's, however late its answer: it never sends the half of a word.
        early.current = choices.length > 0 ? 'Tab' : e.key;
        setTimeout(() => early.current !== undefined && question.current === asked && without(), EARLY_MS);
      } else if (takes && choices.length > 0) pick(listing.active);
      else if (moves && choices.length > 0) {
        const by = e.key === 'ArrowDown' ? 1 : -1;
        // From the list as it stands now: an answer may have come since it was drawn.
        setListing((now) => {
          const count = choicesOf(now?.found).length;
          return now && { ...now, active: count === 0 ? 0 : (now.active + by + count) % count };
        });
      } else {
        if (takes) shut();
        return false;
      }
      e.preventDefault();
      return true;
    },
  };
}
