/** A sentence of the engine's. What stands between backticks in it, and a piece of JSON, is drawn as what a person types or a program is called by. */
export function Words({ text }: { readonly text: string }) {
  return <>{text.split(/(`[^`]+`|\{.*\})/s).map((part, at) => (at % 2 === 1 ? <code key={at}>{part.replace(/^`|`$/g, '')}</code> : part))}</>;
}
