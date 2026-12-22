import { useLayoutEffect, useRef } from 'react';

import type { Found } from './completion.ts';
import './choices.css';

/** The space between the box and the list, in px (`choices.css`). */
const GAP = 6;

/**
 * Put the list LIST above the box, or below it where there is more room: a session begins with the box at the top of the
 * page, and goes on with it at the bottom. It is as tall as that room, at most.
 */
function place(list: HTMLElement | null) {
  const box = list?.offsetParent?.getBoundingClientRect();
  if (!list || !box) return;
  const below = window.innerHeight - box.bottom;
  list.toggleAttribute('data-below', below > box.top);
  list.style.setProperty('--room', `${Math.max(below, box.top) - 2 * GAP}px`);
}

/**
 * The list at the ask box (`useCompletion.ts`): what is like the word being typed, and the one that Enter takes; or,
 * with none, the line that says so. The focus stays in the box, which names this list and the marked choice to a screen
 * reader (`aria-activedescendant`).
 */
export function Choices({ id, found, active, onPick }: {
  readonly id: string;
  readonly found: Found;
  readonly active: number;
  readonly onPick: (index: number) => void;
}) {
  const marked = useRef<HTMLLIElement>(null);
  useLayoutEffect(() => {
    // Its answer is no clean-up: a newer browser gives a promise.
    void marked.current?.scrollIntoView({ block: 'nearest' });
  }, [active, found]);
  return (
    // A press on the list leaves the focus in the box.
    <div ref={place} className="ex-choices" onMouseDown={(e) => e.preventDefault()}>
      {found.choices.length === 0 ? (
        <p role="status">{found.none}</p>
      ) : (
        <ul id={id} role="listbox" aria-label={found.label}>
          {found.choices.map(({ folder = '', name, about }, index) => (
            <li key={folder + name} id={`${id}-${index}`} ref={index === active ? marked : undefined} className="ex-choices__choice" role="option" aria-selected={index === active} onClick={() => onPick(index)}>
              <span className="ex-choices__folder">{folder}</span>
              {name}
              {about === undefined ? null : <span className="ex-choices__about"> {about}</span>}
            </li>
          ))}
        </ul>
      )}
      {found.beside?.map((line) => (
        <p key={line} className="ex-choices__beside">
          {line}
        </p>
      ))}
    </div>
  );
}
