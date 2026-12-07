# Removed

The tree holds what the prototype runs. This page lists what left: what it was, what it showed, and where to find it. Every item is in the tree at the tag `before-cleanup-2026-12-07` (commit `d2e26c24`).

| What | What it showed | Where it was |
| --- | --- | --- |
| The five rules files for agents, about 3,900 words | Not a study. The short root `AGENTS.md` replaces them. | `AGENTS.md` at the root and in `diet/`, `docs/`, `exercise/`, `results/` |
| The embedding tier: a small embedding model that scores an entry against new text, and the bakeoff that compared such models | The bakeoff's word is inconclusive, with an erratum (`docs/experiments.md`, row "sense bakeoff"). | `diet/src/capture/sense.rs`, `bakeoff.rs`, `collector/sense.rs`; `diet/capture/sense/`; the command `diet bakeoff` |
| The pairs register: the instrument for the entry-to-turn nomination study | The study's word is refuted under its rule, with errata (`docs/experiments.md`, row "entry-to-turn nomination"). | `diet/src/capture/pairs.rs` |
| The verdict format and its reconciler: the constrained answer of a small judge model | The zero-shot judge scored near chance (`docs/experiments.md`, row "judge seat, zero-shot"). | `diet/src/formats/verdict.rs`, `diet/formats/verdict/`, `diet/src/capture/collector/reconcile.rs`; the command `diet parse-verdict` |
| The wording ablation: which clause of the fork's imperative does the work | No results directory names a run of it. | `diet/src/capture/ablation.rs`, `diet/capture/ablation/` |
| The classifier gate: a small classifier, served by Sidekick, whose scores decided whether a step's `trouble` and `open` forks fired (`warrant_gate = "classifier"`) | No results directory names a run of it, and `docs/experiments.md` has no row for it. Only the kitchen-sink scenario turned it on, against a canned classifier. | `diet/src/drive/warrant_gate.rs`; the `[warrant_classifier]` table; the log's `warrant.gated` line; a scenario's `classify` lines; `diet-drive serve --classifier-endpoint`; the gate's label on a step in `exercise` |

Six results directories call `diet bakeoff` in their `recompute.sh`: the two of 2026-09-17 and the four of 2026-09-19 and 2026-09-20. They recompute only in the tagged tree.

A log that holds a `warrant.gated` line reads only in the tagged tree: the log format here no longer has that kind. The step warrants now fire on their patterns alone.
