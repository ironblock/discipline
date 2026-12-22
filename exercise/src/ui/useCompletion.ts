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

/**
 * The list that completes a word in the box INPUT: it opens as the word's sign is typed, each letter narrows it, and
 * TAKE is told the choice and the word it stands for. The focus stays in the box, whose keys, changes and caret this
 * reads. FIND answers what is like the letters, or nothing where there is no list to offer; without FIND there is none.
 */
export function useCompletion({ input, wordAt, find, take, send }: {
  readonly input: RefObject<HTMLTextAreaElement | null>;
  readonly wordAt: (text: string, caret: number) => Word | undefined;
  readonly find: ((typed: string) => Promise<Paths | undefined>) | undefined;
  readonly take: (choice: string, word: Word) => void;
  /** What Enter does with no list open. */
  readonly send: () => void;
}) {
  const [listing, setListing] = useState<Listing | undefined>();
  const choices = listing?.found && 'paths' in listing.found ? listing.found.paths : NONE;
  /** The letters whose answer is still to come. */
  const wanted = useRef<string | undefined>(undefined);
  const asking = useRef(false);
  /** The Enter or Tab that came before the answer. */
  const early = useRef<string | undefined>(undefined);
  const sendNow = useRef(send);
  sendNow.current = send;

  const shut = () => {
    wanted.current = undefined;
    early.current = undefined;
    setListing(undefined);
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

  /** Ask what is like TYPED: one question at a time, so the letters typed while one is out are the next. */
  const ask = async (typed: string) => {
    wanted.current = typed;
    if (asking.current || !find) return;
    asking.current = true;
    while (wanted.current !== undefined) {
      const like: string = wanted.current;
      const found = await find(like);
      if (wanted.current !== like) continue;
      wanted.current = undefined;
      if (found) setListing((now) => now && { ...now, found: { ...found, like }, active: 0 });
      else {
        const enter = early.current === 'Enter';
        shut();
        if (enter) sendNow.current();
      }
    }
    asking.current = false;
  };

  // A fast hand's Enter comes before the answer to its last letter: it takes the best of that answer, and never of an
  // older one.
  useEffect(() => {
    if (early.current === undefined || !listing?.found || listing.found.like !== listing.typed) return;
    const enter = early.current === 'Enter';
    if (choices.length > 0) return pick(0);
    shut();
    if (enter) sendNow.current();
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
      else if (takes && listing.found?.like !== listing.typed) early.current = e.key;
      else if (takes && choices.length > 0) pick(listing.active);
      else if (moves && choices.length > 0) setListing({ ...listing, active: (listing.active + (e.key === 'ArrowDown' ? 1 : choices.length - 1)) % choices.length });
      else {
        if (takes) shut();
        return false;
      }
      e.preventDefault();
      return true;
    },
  };
}
