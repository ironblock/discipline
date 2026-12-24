import { describe, expect, it } from 'vitest';

import type { KeptSession } from '../drive/shell.ts';
import { factsOf, goesOnFrom, holds, projectOf, when } from './sessions.ts';

/** A moment of the reader's own clock, as the list reads one: the month counts from 1. */
const at = (year: number, month: number, day: number, hour = 9, minute = 15) => new Date(year, month - 1, day, hour, minute).getTime();
/** A formatter may set the hour's AM or PM off with a narrow space of its own. */
const plain = (text: string) => text.replace(/\s/g, ' ');

const SESSION: KeptSession = {
  id: '2026-01-30_16-02-00_my-app',
  folder: '/projects/my-app',
  began: at(2026, 1, 30, 16, 2),
  model: 'my-model',
  turns: 12,
  ask: 'Make the parser read an empty line',
  from: null,
  whyNot: null,
  running: false,
};
const NOW = at(2026, 1, 31);

describe('when a session began, as a person says it', () => {
  it('is today, yesterday, the day of this week, then the date', () => {
    const said = (then: number) => plain(when(then, NOW));
    expect(said(at(2026, 1, 31, 0, 0))).toBe('today at 12:00 AM');
    expect(said(at(2026, 1, 30, 23, 59))).toBe('yesterday at 11:59 PM');
    // The last of the six days that their names alone tell apart from today.
    expect(said(at(2026, 1, 25, 8, 5))).toBe('Sunday at 8:05 AM');
    expect(said(at(2026, 1, 24, 8, 5))).toBe('January 24 at 8:05 AM');
    expect(said(at(2025, 12, 31, 8, 5))).toBe('December 31, 2025 at 8:05 AM');
  });

  it('counts days by midnights, though a day on which the clocks change is no 24 hours long', () => {
    // The last Sunday in March and the second one: in any zone that changes its clocks, one of the two is near.
    for (const [month, day] of [[3, 8], [3, 29], [10, 25], [11, 1]] as const) {
      expect(plain(when(at(2026, month, day, 0, 30), at(2026, month, day + 1, 23, 30))), `${month}/${day}`).toBe('yesterday at 12:30 AM');
    }
  });

  it('is today for a session that began ahead of a clock that was set back', () => {
    expect(plain(when(at(2026, 2, 1), NOW))).toBe('today at 9:15 AM');
  });
});

describe('what a session says of the one that it goes on from', () => {
  it('is when that began, and that the model has what was said there, when anything was', () => {
    const said = (turns: number) => plain(goesOnFrom({ opened: SESSION.began, turns }, NOW));
    const began = 'This session goes on from an earlier one, which began yesterday at 4:02 PM';
    expect(said(12)).toBe(`${began} and had 12 turns. The model has what was said there. This page shows what came after it.`);
    expect(said(1)).toContain('and had 1 turn. ');
    // It was stopped in its first turn, whose message came back to the box.
    expect(said(0)).toBe(`${began}. This page shows what came after it.`);
    // The server refused something of it, and the person let the model go on from its notes.
    expect(plain(goesOnFrom({ opened: SESSION.began, turns: 12, notesAlone: true }, NOW))).toBe(`${began} and had 12 turns. The model has its notes of that. This page shows what came after it.`);
  });
});

describe('what the list says of a session', () => {
  it('is its project by the folder’s name, its day, its model and its turns', () => {
    expect(factsOf(SESSION, NOW).map(plain)).toEqual(['my-app', 'yesterday at 4:02 PM', 'my-model', '12 turns']);
    // A log may name no folder.
    expect(factsOf({ ...SESSION, folder: null, turns: 1 }, NOW).map(plain)).toEqual(['yesterday at 4:02 PM', 'my-model', '1 turn']);
    expect(projectOf('/projects/my-app/')).toBe('my-app');
    expect(projectOf('/')).toBeUndefined();
  });

  it('holds the words that a person types when each stands in it, in any order and any case', () => {
    for (const find of ['', '  ', 'parser', 'EMPTY my-app', 'model yesterday', '4:02 pm', 'pars']) expect(holds(SESSION, find, NOW), find).toBe(true);
    for (const find of ['parsers', 'parser today', 'your-app']) expect(holds(SESSION, find, NOW), find).toBe(false);
    expect(holds({ ...SESSION, ask: null }, 'parser', NOW)).toBe(false);
  });
});
