import type { Meta, StoryObj } from '@storybook/react-vite';
import { expect, userEvent, within as canvas } from 'storybook/test';

import { contrast } from './contrast.ts';
import { MOMENTS, variantAt } from './moments.ts';
import type { Labelled } from './moments.ts';
import { ToolBlock } from '../ui/ToolCall.tsx';
import type { Folded, ToolNode } from '../session/fold.ts';

/**
 * The model's file tools, drawn as the work they are (`ui/FileWork.tsx`): an `edit` as a diff, a `write` as the file it
 * made, `read`, `grep` and `glob` as one line each. Each call is the specimen's own `bash` call with the tool, its arguments and its result swapped for what
 * `diet` logs for a standard tool: the text the model was shown, and no exit.
 */
const meta = {
  title: 'Session/File work',
  parameters: { layout: 'padded' },
  decorators: [
    (Story) => (
      <div style={{ maxWidth: 'var(--trunk-width)' }}>
        <Story />
      </div>
    ),
  ],
} satisfies Meta;

export default meta;
type Story = StoryObj<typeof meta>;

interface Spec {
  readonly tool: string;
  readonly args: Readonly<Record<string, unknown>>;
  readonly output: string;
}

/** The specimen with some of its calls (by id) made as standard tools' calls. */
function withCalls(specs: Readonly<Record<string, Spec>>): Labelled {
  return variantAt(MOMENTS.done, (e) => {
    const id = e['id'] as string;
    const spec = specs[id];
    if (!spec) return e;
    if (e['kind'] === 'tool.begin') return { ...e, tool: spec.tool, args: spec.args };
    if (e['kind'] === 'tool.end') return { ...e, output: spec.output, standard: true };
    return e;
  });
}

function nodeOf(session: Labelled, label: string): Folded<ToolNode> {
  const node = session.eras.flatMap((era) => era.nodes).find((n) => n.id === session.idOf(label));
  if (node?.kind !== 'tool') throw new Error(`no tool ${label}`);
  return node;
}

function Call({ spec }: { readonly spec: Spec }) {
  return <ToolBlock node={nodeOf(withCalls({ 't/1': spec }), 't/1')} />;
}

const updated = (path: string) => `The file: ${path} has been updated. Here is the updated code:\n...`;
const numbered = (n: number, make: (i: number) => string = (i) => `line ${i}`) => Array.from({ length: n }, (_, i) => make(i + 1)).join('\n');

const CONTEXT_EDIT = {
  tool: 'edit',
  args: {
    file_path: 'src/report.rs',
    old_string: '    let width = columns.len();\n    for row in rows {\n        print_row(row, width);\n    }\n    flush();\n    done()',
    new_string: '    let width = columns.len();\n    for row in rows {\n        if args.json {\n            print_json(row);\n        } else {\n            print_row(row, width);\n        }\n    }\n    flush();\n    done()',
  },
  output: updated('src/report.rs'),
} satisfies Spec;

const lineOf = (root: HTMLElement) => [...root.querySelectorAll<HTMLElement>('.ex-diff__line')].map((el) => `${el.dataset['sign']}:${el.textContent?.replace(/^[+\- ]/, '').replace(/^(added: |removed: )/, '')}`);

/** An `edit` is the lines it took out and put in, and what is unchanged around them in its own strings. */
export const EditAsDiff: Story = {
  name: 'Edit · a diff with its context, the path in the header',
  render: () => <Call spec={CONTEXT_EDIT} />,
  play: async ({ canvasElement }) => {
    const block = canvasElement.querySelector('.ex-block--tool') as HTMLElement;
    await expect(block.querySelector('.ex-block__label')?.textContent).toBe('edit');
    await expect(block.querySelector('.ex-block__head .ex-tool__path')?.textContent).toBe('src/report.rs');
    await expect(block.querySelector('.ex-tool__delta [aria-hidden]')?.textContent).toBe('+5 −1');
    // Its words are text a screen reader has, not a name on a span with no role.
    await expect(block.querySelector('.ex-tool__delta .ex-diff__said')?.textContent).toBe('5 lines added, 1 line taken out');
    await expect(canvasElement.querySelector('[aria-label="5 lines added, 1 line taken out"]')).toBeNull();
    // Two unchanged lines, the one taken out, the five put in, the unchanged lines after.
    await expect(lineOf(canvasElement)).toEqual([
      'same:    let width = columns.len();',
      'same:    for row in rows {',
      'del:        print_row(row, width);',
      'add:        if args.json {',
      'add:            print_json(row);',
      'add:        } else {',
      'add:            print_row(row, width);',
      'add:        }',
      'same:    }',
      'same:    flush();',
      'same:    done()',
    ]);
    // A sign as well as a colour, and a word for a screen reader; none of the raw arguments.
    const signs = [...canvasElement.querySelectorAll('.ex-diff__sign')].map((el) => el.textContent);
    await expect(signs).toContain('+');
    await expect(signs).toContain('-');
    await expect(canvasElement.querySelectorAll('ins.ex-diff__line')).toHaveLength(5);
    await expect(canvasElement.querySelectorAll('del.ex-diff__line')).toHaveLength(1);
    await expect(canvasElement.querySelector('del .ex-diff__said')?.textContent).toBe('removed: ');
    await expect(canvasElement.querySelector('.ex-diff__sign')?.getAttribute('aria-hidden')).toBe('true');
    await expect(canvas(canvasElement).getByRole('group', { name: 'changes to src/report.rs' })).toBeTruthy();
    await expect(canvasElement.textContent).not.toContain('old_string');
    // A change that is a call's own work reads in the footer too: what it came to, not the tool's confirmation.
    await expect(block.querySelector('.ex-block__foot')?.textContent).toMatch(/^5 added, 1 taken out in /);
    await expect(block.querySelector('.ex-tool__output')).toBeNull();
    // Added and removed text each read against the block, with the tint behind them.
    for (const sign of ['add', 'del']) {
      const line = canvasElement.querySelector(`.ex-diff__line[data-sign="${sign}"] .ex-diff__sign`) as HTMLElement;
      await expect(contrast(line)).toBeGreaterThanOrEqual(4.5);
    }
    await expect(contrast(canvasElement.querySelector('.ex-diff__line[data-sign="add"]') as HTMLElement)).toBeGreaterThanOrEqual(4.5);
  },
};

export const EditLight: Story = {
  name: 'Edit · the same diff in the light palette',
  globals: { theme: 'paper', mode: 'light' },
  render: () => <Call spec={CONTEXT_EDIT} />,
  play: async ({ canvasElement }) => {
    for (const sign of ['add', 'del']) {
      const line = canvasElement.querySelector(`.ex-diff__line[data-sign="${sign}"]`) as HTMLElement;
      await expect(contrast(line)).toBeGreaterThanOrEqual(4.5);
      await expect(contrast(line.querySelector('.ex-diff__sign') as HTMLElement)).toBeGreaterThanOrEqual(4.5);
    }
  },
};

export const EditReplaceAll: Story = {
  name: 'Edit · replace all is said',
  render: () => <Call spec={{ tool: 'edit', args: { file_path: 'src/cli.rs', old_string: 'no_header', new_string: 'header_off', replace_all: true }, output: updated('src/cli.rs') }} />,
  play: async ({ canvasElement }) => {
    await expect(canvasElement.querySelector('.ex-block__head')?.textContent).toContain('every occurrence');
    await expect(lineOf(canvasElement)).toEqual(['del:no_header', 'add:header_off']);
  },
};

/** A long diff opens and closes as a long command does: its first lines, and a button for the rest. */
export const EditLong: Story = {
  name: 'Edit · a long diff is closed after its first lines and opens',
  render: () => <Call spec={{ tool: 'edit', args: { file_path: 'src/big.rs', old_string: numbered(40), new_string: numbered(40, (i) => `row ${i}`) }, output: updated('src/big.rs') }} />,
  play: async ({ canvasElement }) => {
    const rows = () => canvasElement.querySelectorAll('.ex-diff__line').length;
    await expect(rows()).toBe(12);
    const more = canvasElement.querySelector('.ex-more') as HTMLElement;
    await expect(more.textContent).toBe('68 more lines');
    await expect(more.getAttribute('aria-expanded')).toBe('false');
    await userEvent.click(more);
    await expect(rows()).toBe(80);
    await expect(more.textContent).toBe('less');
    await expect(more.getAttribute('aria-expanded')).toBe('true');
    await userEvent.click(more);
    await expect(rows()).toBe(12);
  },
};

/** An edit that found nothing to replace: it looks failed, the file is as it was, and the tool's own error is under it. */
export const EditFailed: Story = {
  name: 'Edit · a failed edit looks failed and says why',
  render: () => (
    <Call
      spec={{
        tool: 'edit',
        args: { file_path: 'src/report.rs', old_string: 'let width = cols.len();', new_string: 'let width = columns.len();' },
        output: 'Failed to edit, 0 occurrences found for old_string in src/report.rs. No edits made. The exact text in old_string was not found.',
      }}
    />
  ),
  play: async ({ canvasElement }) => {
    const block = canvasElement.querySelector('.ex-block--tool') as HTMLElement;
    await expect(block.getAttribute('data-alarm')).toBe('bad');
    await expect(block.querySelector('.ex-call-outcome[data-outcome="failed"]')?.textContent).toBe('failed');
    await expect(block.querySelector('.ex-tool__why')?.textContent).toContain('0 occurrences found for old_string');
    await expect(block.querySelector('.ex-block__foot')?.textContent).toMatch(/^no change made in /);
    // What was tried is still drawn.
    await expect(lineOf(canvasElement)).toEqual(['del:let width = cols.len();', 'add:let width = columns.len();']);
    await expect(contrast(block.querySelector('.ex-tool__why') as HTMLElement)).toBeGreaterThanOrEqual(4.5);
  },
};

/** A refused call changed nothing: it is not drawn as a change made, and a failed write is not drawn as the text written. */
export const NotDone: Story = {
  name: 'Edit and write · a refused or failed call is drawn as not done',
  render: () => {
    const session = variantAt(MOMENTS.done, (e) => {
      if (e['id'] === 't/1' && e['kind'] === 'tool.begin') return { ...e, tool: 'edit', args: { file_path: 'a.rs', old_string: 'x', new_string: 'y\nz' } };
      if (e['id'] === 't/1' && e['kind'] === 'tool.end') return { ...e, refused: 'denylist' };
      if (e['id'] === 't/2' && e['kind'] === 'tool.begin') return { ...e, tool: 'write', args: { path: 'b.rs', content: 'one\ntwo' } };
      if (e['id'] === 't/2' && e['kind'] === 'tool.end') return { ...e, standard: true, output: 'Error writing file: read-only' };
      return e;
    });
    return (
      <div style={{ display: 'grid', gap: '0.5rem' }}>
        {['t/1', 't/2'].map((label) => (
          <ToolBlock key={label} node={nodeOf(session, label)} />
        ))}
      </div>
    );
  },
  play: async ({ canvasElement }) => {
    const [edit, write] = [...canvasElement.querySelectorAll<HTMLElement>('.ex-block--tool')];
    await expect(edit!.querySelector('.ex-tool__delta')).toBeNull();
    await expect(edit!.querySelector('.ex-diff')?.getAttribute('aria-label')).toBe('changes to a.rs that were not made');
    await expect(write!.querySelector('.ex-written')?.getAttribute('aria-label')).toBe('the text that was not written to b.rs');
    await expect(write!.querySelector('.ex-written')?.getAttribute('data-applied')).toBe('no');
  },
};

/** A change to the closing newline alone has no line to show, so it is said. */
export const EditNewlineOnly: Story = {
  name: 'Edit · a change to the closing newline alone is said in words',
  render: () => <Call spec={{ tool: 'edit', args: { file_path: 'a.txt', old_string: 'one\ntwo', new_string: 'one\ntwo\n' }, output: updated('a.txt') }} />,
  play: async ({ canvasElement }) => {
    await expect(canvasElement.querySelector('.ex-diff__note')?.textContent).toBe('The only change is a line break added at the end of this text.');
    await expect(canvasElement.querySelector('.ex-diff__line[data-sign="add"]')).toBeNull();
  },
};

const FILE = numbered(30, (i) => `fn part_${i}() {}`);

/** A `write` is the file it made: path, line count and size in the header, the text closed after its first lines. */
export const WriteNewFile: Story = {
  name: 'Write · the file it made, closed after its first lines',
  render: () => <Call spec={{ tool: 'write', args: { path: 'src/parts.rs', content: `${FILE}\n` }, output: 'Successfully created and wrote to new file: src/parts.rs.' }} />,
  play: async ({ canvasElement }) => {
    const block = canvasElement.querySelector('.ex-block--tool') as HTMLElement;
    await expect(block.querySelector('.ex-block__label')?.textContent).toBe('write');
    await expect(block.querySelector('.ex-block__head')?.textContent).toContain('src/parts.rs · 30 lines · 471 B · new file');
    await expect(block.querySelector('.ex-written')?.textContent?.split('\n')).toHaveLength(13);
    await expect(block.querySelector('.ex-written')?.textContent).toContain('fn part_12() {}');
    await expect(block.querySelector('.ex-written')?.textContent).not.toContain('fn part_13() {}');
    await expect(block.querySelector('.ex-block__foot')?.textContent).toMatch(/^created in /);
    const more = block.querySelector('.ex-more') as HTMLElement;
    await expect(more.textContent).toBe('18 more lines');
    await userEvent.click(more);
    await expect(block.querySelector('.ex-written')?.textContent).toContain('fn part_30() {}');
  },
};

export const WriteOverwrite: Story = {
  name: 'Write · a file it replaced',
  render: () => <Call spec={{ tool: 'write', args: { path: 'notes.md', content: 'one line' }, output: 'Successfully overwrote file: notes.md.' }} />,
  play: async ({ canvasElement }) => {
    await expect(canvasElement.querySelector('.ex-block__head')?.textContent).toContain('notes.md · 1 line · 8 B · replaced the file');
    await expect(canvasElement.querySelector('.ex-more')).toBeNull();
  },
};

/** `read`, `grep` and `glob` are one line, and what they printed is closed as `bash`'s output is. */
export const ReadGrepGlob: Story = {
  name: 'Read, grep and glob · one readable line each, their output closed',
  render: () => {
    const session = withCalls({
      't/1': { tool: 'read', args: { path: 'src/report.rs', offset: 40, limit: 50 }, output: numbered(50, (i) => `${i + 39}\tcode`) },
      't/2': { tool: 'grep', args: { pattern: 'print_row', path: 'src', glob: '*.rs' }, output: numbered(9, (i) => `src/report.rs:${i}: print_row(row)`) },
      't/3': { tool: 'glob', args: { pattern: '**/*.rs', path: 'src' }, output: 'src/main.rs\nsrc/report.rs\nsrc/cli.rs\nsrc/lib.rs' },
    });
    return (
      <div style={{ display: 'grid', gap: '0.5rem' }}>
        {['t/1', 't/2', 't/3'].map((label) => (
          <ToolBlock key={label} node={nodeOf(session, label)} />
        ))}
      </div>
    );
  },
  play: async ({ canvasElement }) => {
    const blocks = [...canvasElement.querySelectorAll<HTMLElement>('.ex-block--tool')];
    await expect(blocks.map((b) => b.querySelector('.ex-block__label')?.textContent)).toEqual(['read', 'grep', 'glob']);
    await expect(blocks.map((b) => b.querySelector('.ex-tool__call')?.textContent)).toEqual(['src/report.rs · lines 40–89', 'print_row in src · *.rs', '**/*.rs in src']);
    // None is drawn as its raw arguments, and none has a shell prompt.
    await expect(canvasElement.textContent).not.toContain('offset');
    await expect(canvasElement.querySelector('.ex-tool__prompt')).toBeNull();
    // The output shows its first lines until the block is opened.
    await expect(blocks[0]!.querySelector('.ex-tool__output')?.textContent?.split('\n')).toHaveLength(3);
    await userEvent.click(blocks[0]!.querySelector('.ex-more') as HTMLElement);
    await expect(blocks[0]!.querySelector('.ex-tool__output')?.textContent?.split('\n')).toHaveLength(50);
  },
};

/** A narrow window: the path wraps, a long line scrolls inside the diff, and the block is never wider than its column. */
export const EditNarrow: Story = {
  name: 'Edit · in a narrow window',
  render: () => (
    <div style={{ width: 320 }}>
      <Call spec={{ tool: 'edit', args: { file_path: 'a/very/long/path/to/a/module/that/keeps/going/report_writer.rs', old_string: `let x = ${'a_long_name_'.repeat(12)};`, new_string: `let x = ${'another_long_'.repeat(12)};` }, output: updated('x') }} />
    </div>
  ),
  play: async ({ canvasElement }) => {
    const block = canvasElement.querySelector('.ex-block--tool') as HTMLElement;
    const diff = block.querySelector('.ex-diff') as HTMLElement;
    await expect(block.scrollWidth).toBeLessThanOrEqual(block.clientWidth);
    await expect(diff.scrollWidth).toBeGreaterThan(diff.clientWidth);
    await expect(getComputedStyle(diff).overflowX).toBe('auto');
    await expect(block.querySelector('.ex-tool__path')?.textContent).toContain('report_writer.rs');
  },
};
