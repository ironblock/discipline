import { useEffect, useRef, useState } from 'react';
import type { KeyboardEvent, RefObject } from 'react';

import { begun, wordAt } from './completion.ts';
import type { Choice, Found, Word } from './completion.ts';
import { composes, sends } from './typing.ts';
import { within } from './within.ts';

/** The list open at the box. */
interface Listing {
  /** The word it is for, as typed so far. */
  readonly typed: string;
  /** What was found, and for which letters: older ones, until the answer to the last is here. */
  readonly found?: Found & { readonly like: string };
  /** The choice that Enter takes. */
  readonly active: number;
}

const NONE: readonly Choice[] = [];

/** How long an answer may take: a drive that is slower offers no list. */
const ANSWERS_WITHIN_MS = 3_000;

/** How long after an answer that is not whole yet it is asked again. */
const ASK_AGAIN_MS = 500;

/** How long an Enter that came before its answer waits for it: no answer holds a message for longer. */
const EARLY_MS = 400;

/**
 * The list that completes a word in the box INPUT: it opens as the word's sign is typed, each letter narrows it, and
 * TAKE is told the choice and the word it stands for. The focus stays in the box, whose keys, changes and caret this
 * reads. FIND answers what is like the word until its signal says that nobody waits, or nothing where there is no list to
 * offer; without FIND there is none.
 */
export function useCompletion({ input, find, take, send, enterTakes }: {
  readonly input: RefObject<HTMLTextAreaElement | null>;
  readonly find: ((word: Word, signal: AbortSignal) => Promise<Found | undefined>) | undefined;
  readonly take: (choice: Choice, word: Word) => void;
  /** What Enter does with no list open. */
  readonly send: () => void;
  /** Whether Enter takes the marked choice, as Tab does. If not, it closes the list and does what it does without one. */
  readonly enterTakes: boolean;
}) {
  const [listing, setListing] = useState<Listing | undefined>();
  const choices = listing?.found?.choices ?? NONE;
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

  /** Ask what is like WORD. */
  const ask = async (word: Word) => {
    if (!find) return;
    question.current?.abort();
    const mine = (question.current = new AbortController());
    const found = await within(ANSWERS_WITHIN_MS, mine, (signal) => find(word, signal));
    if (question.current !== mine) return;
    if (!found) return without();
    setListing((now) => now && { ...now, found: { ...found, like: word.typed }, active: 0 });
    if (found.again) setTimeout(() => question.current === mine && void ask(word), ASK_AGAIN_MS);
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
      if (!word || !input.current || !(listing || begun(input.current.value, input.current.selectionStart, word))) return shut();
      early.current = undefined;
      setListing((now) => ({ active: 0, ...now, typed: word.typed }));
      void ask(word);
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
      const takes = (enterTakes && sends(e)) || (e.key === 'Tab' && !e.shiftKey);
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
          const count = now?.found?.choices.length ?? 0;
          return now && { ...now, active: count === 0 ? 0 : (now.active + by + count) % count };
        });
      } else {
        if (takes || sends(e)) shut();
        return false;
      }
      e.preventDefault();
      return true;
    },
  };
}
