import { useLayoutEffect, useRef } from 'react';
import type { HTMLAttributes } from 'react';

/**
 * What a page holds at its top over a session, from the first line to the last. The page keeps its height clear above
 * the session's own pinned chrome (`--ex-pinned-top`, session.css), so it covers none of it, at any width that its words
 * wrap to.
 */
export function Pinned(props: HTMLAttributes<HTMLDivElement>) {
  const pinned = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = pinned.current;
    const page = el?.parentElement;
    if (!el || !page) return;
    const keep = () => page.style.setProperty('--ex-pinned-top', `${el.getBoundingClientRect().height}px`);
    keep();
    const watch = new ResizeObserver(keep);
    watch.observe(el);
    return () => {
      watch.disconnect();
      page.style.removeProperty('--ex-pinned-top');
    };
  }, []);
  return <div ref={pinned} {...props} />;
}
