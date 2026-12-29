/** How many names stand in a sentence. */
const NAMED = 3;

/**
 * The NAME that a file of the project gives a server. It can be a whole sentence, so it stands in quotes, which the shell
 * lets no name have in it, and in the face of what a machine is called by. It cannot pass for the app's own words then.
 */
export function Name({ name }: { readonly name: string }) {
  return <code className="ex-name">"{name}"</code>;
}

/** NAMES as a sentence lists them, the first few, and how many more there are. */
export function Names({ names }: { readonly names: readonly string[] }) {
  const shown = names.length > NAMED + 1 ? names.slice(0, NAMED) : names;
  const listed = [...shown, ...(shown.length < names.length ? [`${names.length - shown.length} more`] : [])];
  let at = 0;
  return new Intl.ListFormat('en').formatToParts(listed).map(({ type, value }, key) => (type === 'element' && at++ < shown.length ? <Name key={key} name={value} /> : value));
}

/** That the project recommends the MCP servers of these NAMES. */
export function Recommends({ names }: { readonly names: readonly string[] }) {
  return (
    <>
      This project recommends the MCP {names.length === 1 ? 'server' : 'servers'} <Names names={names} />.
    </>
  );
}
