import { expect } from 'storybook/test';

import { contrast } from './contrast.ts';

/** Whether one of SHADOWS is soft: the third length of a shadow is how far it blurs. */
const blurs = (shadows: string) => shadows.split(/,(?![^(]*\))/).some((shadow) => Number([...shadow.matchAll(/(-?[\d.]+)px/g)][2]?.[1] ?? 0) > 1);

/** Whether EL is drawn at all, for someone who looks. */
function seen(el: Element): boolean {
  const { width, height } = el.getBoundingClientRect();
  if (width < 2 || height < 2) return false;
  for (let at: Element | null = el; at; at = at.parentElement) {
    const { visibility, opacity, display } = getComputedStyle(at);
    if (visibility === 'hidden' || display === 'none' || Number(opacity) === 0) return false;
  }
  return true;
}

/**
 * What the plain page keeps to, in each of its states, dark and light: no type is smaller than 13 pixels, each piece of text has a
 * contrast of 4.5 to 1 or more, and nothing blurs, glows, or moves by itself but the caret of an answer that is written.
 */
export async function plainly(canvas: HTMLElement): Promise<void> {
  const page = canvas.querySelector<HTMLElement>('.ex-session[data-plain]');
  await expect(page, 'the plain page').not.toBeNull();
  const root = page!.closest<HTMLElement>('.ex-root')!;
  const mode = root.dataset['mode'];
  for (const look of ['dark', 'light']) {
    root.dataset['mode'] = look;
    await looks(page!, look);
  }
  root.dataset['mode'] = mode;
}

async function looks(page: HTMLElement, look: string): Promise<void> {
  const small: string[] = [];
  const faint: string[] = [];
  const restless: string[] = [];
  for (const el of page.querySelectorAll<HTMLElement>('*')) {
    const style = getComputedStyle(el);
    const where = `${el.tagName.toLowerCase()}.${el.className}`;
    if (style.backdropFilter !== 'none' || style.filter !== 'none') restless.push(`${where}: a filter`);
    if (style.animationName !== 'none' && !el.classList.contains('ex-caret')) restless.push(`${where}: ${style.animationName}`);
    if (blurs(style.boxShadow)) restless.push(`${where}: ${style.boxShadow}`);
    const text = [...el.childNodes].filter((node) => node.nodeType === Node.TEXT_NODE && node.textContent?.trim()).map((node) => node.textContent!.trim());
    if (text.length === 0 || !seen(el)) continue;
    if (Number.parseFloat(style.fontSize) < 13) small.push(`${style.fontSize} ${where}: ${text[0]!.slice(0, 40)}`);
    const ratio = contrast(el);
    if (ratio < 4.5) faint.push(`${ratio.toFixed(2)} ${where}: ${text[0]!.slice(0, 40)}`);
  }
  await expect(small.join('\n'), `${look}: type under 13 pixels`).toBe('');
  await expect(faint.join('\n'), `${look}: contrast under 4.5 to 1`).toBe('');
  await expect(restless.join('\n'), `${look}: what blurs, glows or moves`).toBe('');
}
