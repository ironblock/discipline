# `diet/dogma` — the asks, pinned

Every template this program sends to a model, one file per ask under
`templates/`, and `MANIFEST.tsv` pinning each by FNV-1a-64 digest and byte
length. `diet::dogma` (in `diet/src/dogma/`) embeds them at compile time and is
the only way capture code reads them.

**Changing a template is a dogma version bump, not an edit.** Results before
and after are not comparable. The procedure:

1. Edit the `.txt`.
2. Regenerate `MANIFEST.tsv`: `name`, digest, bytes, tab-separated, one line
   per template. `diet::dogma::digest` is the hash.
3. Bump `diet::dogma::VERSION` and set `diet::dogma::MANIFEST_DIGEST` to the
   new manifest's digest, in the same commit.
4. Say what changed and why in the commit message.

`cargo test` refuses steps 1 through 3 left half-done: a changed byte without
a manifest line, and a changed manifest without the digest beside the version.
Step 4 is a reviewer's to hold. The files are marked `-text` in
`.gitattributes` so a line-ending conversion cannot change the bytes under the
pin.

Steps 3 and 4 hold for every pin, adopted from review as a repository rule: a
diff that touches `MANIFEST_DIGEST`, `OPERATING_POINTS_DIGEST` or the
vocabulary's pins carries a `VERSION` bump with its reason stated, and a
reviewer reads for it by eye. Nothing mechanical can know a bump is due; the
tests hold only that text and pin agree.

Some templates carry holes, written `{tag}`, that the caller fills through
`Template::fill`. The braces are part of the pinned bytes.

## Provenance

These twenty templates are the research program's prompt set at its freeze on
2026-08-26, byte for byte: the manifest here is that program's manifest, same
names, same digests, same lengths, and the hash function is the same one, so
the two can be diffed line for line. They were extracted there from the harness
source with proven byte identity, and every archived drive that program
recorded was asked in these words. They were `VERSION` 0 here, and are
unchanged under 1, which is where the two pieces below joined them.

Beside the templates, two more pieces of the same dogma, pinned the same way:

- `operating-points.toml`: the per-model operating points (sampler, gate and
  no-think settings per model family), transcribed measurements with their
  receipts. The tables are the research program's byte for byte; the receipts
  are restated as content because they pointed at that program's tickets.
  The text is read through `diet::dogma::operating_points()`, which checks
  `OPERATING_POINTS_DIGEST` before returning it. The constant holding the
  text is private, so the compiler refuses a reader of that constant outside
  the module. A second `include_str!` of the file is a reader too, and no
  compiler refuses that one, so a test in the module refuses any other
  mention of the constant's name or of the file's name under `diet/src` and
  `diet/tests`. A name assembled at run time is beyond that scan, which is
  its stated limit.
- the trigger vocabulary, `diet::dogma::vocabulary`: the surprise words and
  the error words, as Rust constants, pinned by the research program's own
  digest values so the port is checkable from either side.

## Fork ask sets (#595)

`fork-asks/<name>/` holds one named set of the asks a served fork sends:
one file per router ask kind, the fork-local imperative, and optionally a
`priming.txt` paragraph the system prompt carries from the session's start
(never added later). Each file is pinned in `MANIFEST.tsv` as
`fork-asks/<name>/<file>`, and a set's digest is `diet::dogma::digest` of its
manifest lines, so it is recomputable from the manifest alone. A regimen picks
a set with `fork_asks = "<name>"` (`v3` when it names none or names no set; the maintainer chose it as the default);
the log's `session.start` names the set and its digest. **A set is never
edited: a change adds a set**, and adding one is a dogma version bump like any
other pin.

- `v3`: the router's asks as they stood before #595, moved here unchanged.
- `v4`: `v3` with the judgment ask showing the working record (`<id>\t<entry>`
  lines, dropped when empty) and asking for SUPERSEDE.

Each set says how its asks have a fork answer (#610): in the capitalized
fields the interview grammar parses (`v3` and `v4`), or through the
self-capture tools. A regimen sets `capture_modality = "fields"` (the
default) or `"tools"`; `tools` needs `self_capture` on, an
`interview_warrant`, and a set whose asks are written for the tools, and serve
refuses it at start otherwise.

- `t1` (#610): `v4`'s asks with each answer instruction asking for the
  self-capture tools (`update_record`, and for judgment `supersedes` and
  `resolve_entry`) instead of fields. Its modality is `tools`. The
  maintainer approved it as drafted.
- `t2` (#598): `t1`'s asks, each wrapped in `<interview>` tags (the
  imperative, filled inside an ask, is not), with `priming.txt`: what the tags
  mean, in the system prompt from the session's start when the regimen
  forks, never added or changed mid-session. The only set that primes; the
  set's digest in `session.start` names the priming the session ran with.

## Self-capture contract sets (#609)

`self-capture/<name>/` holds one named set of what self-capture offers the
model: the contract (`contract.jsonl`, the tools' names, descriptions and
parameters) and the advisory asks (`reminder.txt`, `sweep.txt`). Each file is
pinned in `MANIFEST.tsv` as `self-capture/<name>/<file>`, and a set's digest is
the digest of its manifest lines, as the fork ask sets'. A regimen picks a set
with `self_capture_contract = "<name>"` (`c1` when it names none or names no
set); the `self_capture` lever's word in `session.start` names the set and its
digest (`on:every:<n>:<set>:<digest>`). A set is never edited: a change adds a
set.

- `c1`: the contract and reminder words as #609 shipped them, moved here
  unchanged.
- `c2`: `c1` with a description on every parameter, in Qwen Code's lowercase
  fragments; the tools, their descriptions and the reminder words are `c1`'s.

## Tools-route audit sets (#610)

`audit-tools/<name>/` holds the words a meditation's audit asks in when the
session's forks answer through the record tools (`capture_modality =
"tools"`): one file per pinned audit template, named as the template is. Each
is the template's opening sentence, the notes as `<id>\t<note>` lines, and one
instruction naming `update_record` and `resolve_entry`; the audit's calls are
run as a tools fork's are, their patches on the `audit` lane. Pinned in
`MANIFEST.tsv` as `audit-tools/<name>/<file>`; the `meditation_audit` lever's word
names the set and its digest (`on:<set>:<digest>`). A set is never edited.

- `t1`: the maintainer's wording, approved as drafted.
- `t2`: `t1` with `AUDIT_Q_HUMAN` saying "the user" in place of "the
  operator". An audit asks in `t2`, and nothing selects `t1`.
