import { describe, expect, it } from 'vitest';

import type { SlashCommand } from '../drive/transport.ts';
import { commandIn, filledIn, foundCommands } from './slash.ts';

const own = (name: string, more: Partial<SlashCommand> = {}): SlashCommand => ({ name, text: `the text of ${name}`, from: 'person', ...more });

describe('a command’s text, filled in', () => {
  // `OpenCode` 2's own cases (`packages/core/test/config/command.test.ts` at v2.0.32), for the places that are read here.
  it.each([
    ['Explain $ARGUMENTS.', '$&', 'Explain $&.'],
    ['Explain $1.', '"$&"', 'Explain $&.'],
    ['Explain.', "$'", "Explain.\n\n$'"],
    ['Explain $ARGUMENTS.', '"alpha beta"', 'Explain "alpha beta".'],
    ['Explain $ARGUMENTS.', '', 'Explain .'],
    ['First $1. Rest $2.', '"alpha beta" gamma delta', 'First alpha beta. Rest gamma delta.'],
    ['$ARGUMENTS / $ARGUMENTS', '$& $$', '$& $$ / $& $$'],
    ['Compare $1 with $2.', 'api stable branch', 'Compare api with stable branch.'],
    ['Compare $1 with $2.', 'api', 'Compare api with .'],
    ['Explain this code clearly.', 'src/cache.ts', 'Explain this code clearly.\n\nsrc/cache.ts'],
    ['Explain this code clearly.', '', 'Explain this code clearly.'],
  ])('%j with %j is %j', (text, words, filled) => {
    expect(filledIn(text, words)).toBe(filled);
  });

  it('fills in what the file says once, and never what was typed', () => {
    expect(filledIn('Say $1 to $ARGUMENTS', '$ARGUMENTS $1')).toBe('Say $ARGUMENTS $1 to $ARGUMENTS $1');
  });

  it('leaves a sum of money, a shell command and a file’s name as they are written', () => {
    const text = 'It costs $100, or $0.\n\n!`git diff`\n\nSee @README.md.';
    expect(filledIn(text, '')).toBe(text);
  });
});

describe('the command a box names', () => {
  const commands = [own('review'), own('review all'), own('team/review')];
  const named = (text: string) => {
    const found = commandIn(text, commands);
    return found && [typeof found.command === 'string' ? found.command : found.command.name, found.words];
  };

  it('is the first word after the slash, with the words after it', () => {
    expect(named('/review')).toEqual(['review', '']);
    expect(named('/review src/a.rs  "error handling"\n')).toEqual(['review', 'src/a.rs  "error handling"']);
    expect(named('/team/review\nthe last commit')).toEqual(['team/review', 'the last commit']);
    expect(named('/refill')).toEqual(['refill', '']);
    expect(named('/pin Use pnpm.\nNever npm.')).toEqual(['pin', 'Use pnpm.\nNever npm.']);
  });

  it('is the longest name that the text begins with, as a file’s name may hold a space', () => {
    expect(named('/review all of it')).toEqual(['review all', 'of it']);
  });

  it('is none where no file has that name: such a text is a message', () => {
    expect(named('/usr/bin/env is missing')).toBeUndefined();
    expect(named('/reviews')).toBeUndefined();
    expect(named(' /review')).toBeUndefined();
    expect(named('review')).toBeUndefined();
  });
});

describe('the list of commands', () => {
  const names = (typed: string, commands: readonly SlashCommand[]) => foundCommands({ commands, left_out: [] }, typed).choices.map(({ name }) => name);

  it('holds the person’s own and those that are built in, the ones that begin as typed first', () => {
    const commands = [own('changelog'), own('commit'), own('team/commit')];
    expect(names('', commands)).toEqual(['/changelog', '/commit', '/team/commit', '/pin', '/undo', '/refill']);
    expect(names('co', commands)).toEqual(['/commit', '/team/commit', '/changelog']);
    expect(names('re', [own('review')])).toEqual(['/review', '/refill']);
    // One that is typed in full comes first, whatever begins with it.
    expect(names('refill', [own('refill-notes')])).toEqual(['/refill', '/refill-notes']);
    expect(names('commit', [own('commit-all'), own('commit')])).toEqual(['/commit', '/commit-all']);
    expect(names('CLG', commands)).toEqual(['/changelog']);
    expect(names('x', commands)).toEqual([]);
  });

  it('says what each is for, and which are the project’s', () => {
    const { choices } = foundCommands({ commands: [own('review', { description: 'Review the diff', from: 'project' }), own('ship', { from: 'project' }), own('note')], left_out: [] }, '');
    expect(choices.slice(0, -3)).toEqual([{ name: '/review', about: 'from the project · Review the diff' }, { name: '/ship', about: 'from the project' }, { name: '/note' }]);
  });

  it('says which files are left out: one that did not read, and one under a name that is built in', () => {
    const found = foundCommands({ commands: [own('refill', { from: 'project' }), own('pin')], left_out: [{ file: '.opencode/commands/x.md', reason: 'it is longer than 64 KB' }] }, '');
    expect(found.choices).toHaveLength(3);
    expect(found.beside).toEqual(['.opencode/commands/x.md is left out: it is longer than 64 KB', 'a file for /refill is left out: that command is built in', 'a file for /pin is left out: that command is built in']);
    const many = Array.from({ length: 9 }, (_, n) => ({ file: `${n}.md`, reason: 'it is not text' }));
    expect(foundCommands({ commands: [], left_out: many }, '').beside).toEqual([...many.slice(0, 5).map(({ file }) => `${file} is left out: it is not text`), 'and 4 more are left out']);
  });
});
