//! A session carried from another's meditation (#948): what `serve --carry
//! LOG` reads.
//!
//! The first session's last meditation kept, in its recording (the log's
//! directory, `files/<sha256>`), the refilled trunk exactly as sent and the
//! working object's dump, and named both on its line. The new session starts
//! from those, each checked against its digest: nothing is re-derived, so a
//! native refill's restored files, a phase's rules and a background list
//! cross as they were sent, and no archive and no other recording file
//! crosses at all.
//!
//! What stood beside that trunk is read off the lines before the meditation,
//! as it is for a session that goes on from another's end ([`super::resume`],
//! #1209).

use std::borrow::Cow;
use std::path::Path;

use crate::formats::log::{self, CarriedFrom, Event};

use super::session::Carry;
use super::shown_files::Showing;

/// The carry `log`'s last meditation kept, with the files it embedded that
/// lie under one of `sealed` named relative to it.
///
/// # Errors
///
/// When the log does not read or holds no meditation that kept a trunk, or
/// a kept file is missing or is not the bytes its digest names.
pub fn read(log: &Path, sealed: &[String]) -> Result<Carry, String> {
    read_at(log, sealed, None)
}

/// [`read`], from the meditation at `at` when one is named (#1151): that
/// meditation's kept trunk, working memory and worktree, and what rode after
/// its refill when it cut a turn; the last that kept a trunk otherwise.
///
/// # Errors
///
/// As [`read`]; and when the line at `at` is no meditation that kept its
/// trunk.
#[allow(clippy::too_many_lines)]
pub fn read_at(log: &Path, sealed: &[String], at: Option<u64>) -> Result<Carry, String> {
    let bytes = std::fs::read(log).map_err(|why| format!("{}: {why}", log.display()))?;
    let text =
        String::from_utf8(bytes.clone()).map_err(|_| format!("{} is not UTF-8", log.display()))?;
    let lines = lines_for(&text, at).map_err(|why| format!("{}: {why}", log.display()))?;
    let lines = log::holding(&lines).into_owned();
    let kept_trunk = |line: &log::Line| match &line.event {
        Event::Meditation {
            trunk_sha256: Some(trunk),
            object_sha256,
            restored_files,
            worktree_sha256,
            ..
        } => Some((
            line.seq,
            trunk.clone(),
            object_sha256.clone(),
            restored_files.clone(),
            worktree_sha256.clone(),
        )),
        _ => None,
    };
    let chosen = match at {
        None => lines.iter().rev().find_map(kept_trunk),
        Some(at) => Some(
            lines
                .iter()
                .find(|line| line.seq == at)
                .and_then(kept_trunk)
                .ok_or_else(|| {
                    format!(
                        "{}: the line at seq {at} is no meditation that kept its trunk (log v24)",
                        log.display()
                    )
                })?,
        ),
    };
    let Some((seq, trunk_sha256, object_sha256, restored, worktree_sha256)) = chosen else {
        return Err(format!(
            "{} holds no meditation that kept its trunk (log v24): nothing to carry",
            log.display()
        ));
    };
    let recording = log.parent().unwrap_or_else(|| Path::new("."));
    let kept = |sha256: &str| -> Result<String, String> {
        let path = recording.join("files").join(sha256);
        let bytes = std::fs::read(&path).map_err(|why| format!("{}: {why}", path.display()))?;
        if crate::digest::sha256_hex(&bytes) != sha256 {
            return Err(format!("{} is not the bytes its name says", path.display()));
        }
        String::from_utf8(bytes).map_err(|_| format!("{} is not UTF-8", path.display()))
    };
    let mut trunk = crate::client::shape::messages_of_json(&kept(&trunk_sha256)?)
        .map_err(|why| format!("the carried trunk: {why}"))?;
    let object = object_sha256.as_deref().map(kept).transpose()?;
    let source: Vec<String> = restored
        .unwrap_or_default()
        .iter()
        .filter_map(|file| {
            sealed.iter().find_map(|root| {
                file.strip_prefix(root.trim_end_matches('/'))
                    .and_then(|rest| rest.strip_prefix('/'))
                    .map(str::to_owned)
            })
        })
        .collect();
    // What rode after the refill (#1151), only for a meditation named by
    // its seq: the default carry, the last refill's, is as it was.
    let ride = match at {
        Some(_) => crate::drive::projection::riding(&lines, Some(recording), (seq, &trunk))
            .map_err(|why| format!("{}: {why}", log.display()))?,
        None => None,
    };
    let followed = ride
        .as_ref()
        .map(|ride| (ride.joined.clone(), ride.answered));
    let (mut riding, riding_files, riding_prompt, riding_steps) = ride.map_or_else(
        || (Vec::new(), Vec::new(), None, 0),
        |ride| (ride.messages, ride.files, ride.prompt, ride.steps),
    );
    // The tools of the recording's own MCP servers were in it (#1184), and
    // the session that resumes the turn has others, or none.
    let their_tools = match lines.first().map(|line| &line.event) {
        Some(Event::SessionStart {
            mcp_servers: Some(servers),
            ..
        }) => super::mcp_servers::tokens_of(servers),
        _ => 0,
    };
    let riding_prompt = riding_prompt.map(|prompt| prompt.saturating_sub(their_tools));
    // Where the carried log's commands ran (#1151's re-review): its last
    // `tool_call` up to the meditation, as that line names it.
    let recorded_cwd = lines
        .iter()
        .take_while(|line| line.seq <= seq)
        .filter_map(|line| match &line.event {
            Event::ToolCall { cwd: Some(cwd), .. } => Some(cwd.clone()),
            _ => None,
        })
        .last();
    // What stood beside the trunk (#1209). What comes back leaves the trunk, and
    // what the operator had cleared does too.
    let before = &lines[..lines.partition_point(|line| line.seq < seq)];
    let as_kept = trunk.clone();
    let ride = followed.map(|(joined, followed)| (&mut riding, joined, followed));
    let (beside, returned) = super::resume::carried(before, recording, &mut trunk, ride);
    let variant_sha256 = (trunk != as_kept).then(|| {
        let sent = crate::client::shape::messages_json(&trunk);
        crate::digest::sha256_hex(sent.as_bytes())
    });
    // A refill from working memory alone lists nothing that was said before it.
    let alone = lines.iter().any(|line| {
        let left_out = matches!(
            line.event,
            Event::Meditation {
                earlier_left_out: Some(true),
                ..
            }
        );
        line.seq == seq && left_out
    });
    let beside = super::resume::Beside {
        said: if alone { Vec::new() } else { beside.said },
        calls: carried_calls(&lines, seq, (&trunk, &riding)),
        ..beside
    };
    Ok(Carry {
        trunk,
        object,
        from: CarriedFrom {
            log_sha256: crate::digest::sha256_hex(&bytes),
            meditation_seq: seq,
            trunk_sha256,
            object_sha256,
            worktree: worktree_sha256.map(|sha256| (sha256, log::WorktreeFrom::Meditation)),
            variant_sha256,
            rerooted: None,
            beside_sha256: None,
        },
        source: (!source.is_empty()).then_some(source),
        phase: carried_phase(&lines, seq),
        riding,
        riding_files,
        riding_prompt,
        riding_steps,
        recorded_cwd,
        beside,
        returned,
        worktree_at_start: super::resume::worktree_at_start(&lines, recording),
    })
}

/// The first session's calls whose results the carry sends and that show a
/// file (#1149, #1150): each `read`, `write` or `edit` its log holds before
/// the meditation at `seq` that ran and shows one, by the standard surface's
/// reading of its result ([`Showing::of`]) under the roots that session
/// showed its model, with the user's wrap of it, kept
/// when a message of `sent` -- the trunk, and what rides after it -- shows
/// it. What the carried session's shown rule pairs those messages with.
pub(super) fn carried_calls(
    lines: &[log::Line],
    seq: u64,
    (trunk, riding): (
        &[crate::client::shape::Message],
        &[crate::client::shape::Message],
    ),
) -> Vec<Showing> {
    let before = || lines.iter().filter(|line| line.seq < seq);
    let wraps: std::collections::BTreeMap<u64, (bool, String)> = before()
        .filter_map(|line| match &line.event {
            Event::Wrapped {
                call, entry, text, ..
            } => Some((*call, (entry.is_some(), text.clone()))),
            _ => None,
        })
        .collect();
    // The roots the first session showed its model in place of where it
    // ran (v8): its results' words, and its refills' sections, went through
    // them, so its calls are read under them.
    let mut roots = super::shown::ShownRoots::none();
    if let Some(declared) = lines.iter().find_map(|line| match &line.event {
        Event::SessionStart { shown_roots, .. } => shown_roots.as_ref(),
        _ => None,
    }) {
        for (shown, real) in declared {
            let _ = roots.add(&format!("{real}={shown}"));
        }
    }
    let rewrite = |text: &str| roots.text(text);
    before()
        .filter_map(|line| {
            let Event::ToolCall {
                turn,
                id,
                name,
                arguments,
                outcome: log::ToolOutcome::Ran,
                shown: Some(shown),
                ..
            } = &line.event
            else {
                return None;
            };
            let mut showing = Showing::of(id, *turn, (name, arguments), shown, &rewrite)?;
            match wraps.get(&line.seq) {
                Some((true, span)) => showing.span = Some(span.clone()),
                Some((false, _)) => showing.cleared = true,
                None => {}
            }
            trunk
                .iter()
                .chain(riding)
                .any(|message| showing.shown_in(message, &rewrite))
                .then_some(showing)
        })
        .collect()
}

/// The lines of `text` a carry from the meditation at `at` -- the last
/// that kept a trunk when `at` is `None` -- reads (#1151's re-review):
/// through that meditation, then through the requests its ride is checked
/// against (the turn's next trunk request and its outcome, and the next
/// trunk request after it before another refill or tangent), parsed and
/// checked as a log. A line after them is not read, so one this build's
/// checks refuse leaves the carry alone.
///
/// # Errors
///
/// When the lines it reads are not a log; a log in which it finds no such
/// meditation is read whole, and refused as the whole is.
pub fn lines_for(text: &str, at: Option<u64>) -> Result<Vec<log::Line>, String> {
    let raw: Vec<&str> = text.split_inclusive('\n').collect();
    // A torn final line (#230) that would be the last meditation: which
    // refill is the last is not known, so none is carried.
    if at.is_none()
        && raw
            .last()
            .is_some_and(|last| !last.ends_with('\n') && last.contains(r#""kind":"meditation""#))
    {
        return Err(
            "the log's last line is torn, and it may be its last meditation: which refill is the \
             last is not known"
                .to_owned(),
        );
    }
    // Each line read alone, by its place, to choose the lines the carry uses
    // with the one rule `projection::riding` checks them by.
    let read: Vec<(usize, log::Line)> = raw
        .iter()
        .enumerate()
        .filter_map(|(i, line)| {
            log::line(line.trim_end_matches('\n'))
                .ok()
                .map(|line| (i, line))
        })
        .collect();
    let mut lines: Vec<log::Line> = read.iter().map(|(_, line)| line.clone()).collect();
    let mut places: Vec<usize> = read.iter().map(|(place, _)| *place).collect();
    // The last refill is of no turn that was taken back since (#1180). One that
    // is named is taken from the log as it was then.
    let held = match log::holding(&lines) {
        Cow::Owned(held) if at.is_none() => Some(held),
        _ => None,
    };
    if let Some(held) = held {
        let holds = |seq: u64| held.binary_search_by_key(&seq, |line| line.seq).is_ok();
        places = (0..lines.len())
            .filter(|at| holds(lines[*at].seq))
            .map(|at| places[at])
            .collect();
        lines = held;
    }
    let seam = match at {
        Some(at) => lines.iter().position(|line| line.seq == at),
        None => lines.iter().rposition(|line| {
            matches!(
                line.event,
                Event::Meditation {
                    trunk_sha256: Some(_),
                    ..
                }
            )
        }),
    };
    let Some(seam) = seam else {
        return log::parse(text).map_err(|why| why.to_string());
    };
    let (sent, outcome, next) = crate::drive::projection::ride_requests(&lines, seam);
    let end = [Some(seam), sent, outcome, next]
        .into_iter()
        .flatten()
        .max()
        .map_or(seam, |end| end);
    log::parse(&raw[..=places[end]].concat()).map_err(|why| why.to_string())
}

/// The phase a carried session is in after the meditation at `seq` (#1071):
/// that meditation's move's `to`, when it moved; else the last phase the log
/// records up to it -- the start's opening phase, a starting phase the
/// operator chose, a move kept with no meditation, an earlier meditation's
/// move. None when the log records none, and the carry opens in the
/// regimen's starting phase.
#[must_use]
pub fn carried_phase(lines: &[log::Line], seq: u64) -> Option<String> {
    lines
        .iter()
        .take_while(|line| line.seq <= seq)
        .fold(None, |phase, line| match &line.event {
            Event::SessionStart {
                opening_phase: Some(opening),
                ..
            } => Some(opening.clone()),
            Event::PhaseStarted { phase: started, .. } => Some(started.clone()),
            Event::PhaseRuled { choice, to, .. } if choice == "keep" || choice == "continue" => {
                Some(to.clone())
            }
            Event::Meditation {
                phase: Some(moved), ..
            } => Some(moved.to.clone()),
            _ => phase,
        })
}

/// The carry rerooted into this session's worktree (#948, log v28): every
/// occurrence of the first session's worktree root in the carried text
/// replaced with this session's, for each `(from, to)` of `roots` in turn (a
/// worktree's resolved path and the path it was given, which a symlinked
/// temporary directory makes two). The text is the trunk's -- each
/// message's content, reasoning, notes and call arguments, and so of what
/// rode after it (#1151) -- and the working
/// object's dump, so the native summary and the interview notes alike name
/// the worktree the session runs in, and what its first message tells of the
/// operator's own commands. No other byte changes. A root followed
/// by a character a name goes on with (a letter, a digit, `_`, `-`) is another
/// path and is left. Reasoning a server signed is left too: it goes back
/// byte for byte or not at all. Given any root, `carried_from` names how many
/// were replaced, 0 among them (the carry was rerooted and nothing named the
/// old root), and the text's digests as sent. Returns how many.
pub fn reroot(carry: &mut Carry, roots: &[(String, String)]) -> u64 {
    // Each root's `~` spelling too (#1151's re-review): a working directory
    // under the home directory is written `~/...` (`tool_loop::cwd_label`),
    // and so rerooted to the new root's own spelling.
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let label = |path: &str| super::tool_loop::cwd_label(Path::new(path), home.as_deref());
    let spelled: Vec<(String, String)> = roots
        .iter()
        .flat_map(|(from, to)| {
            let tilde = (label(from) != *from).then(|| (label(from), label(to)));
            std::iter::once((from.clone(), to.clone())).chain(tilde)
        })
        .collect();
    let roots: Vec<(&str, &str)> = spelled
        .iter()
        .map(|(from, to)| (from.trim_end_matches('/'), to.trim_end_matches('/')))
        .filter(|(from, to)| !from.is_empty() && from != to)
        .collect();
    let mut replaced = 0;
    let mut swap = |text: &mut String| {
        for (from, to) in &roots {
            let (out, n) = rooted_at(text, from, to);
            if n > 0 {
                *text = out;
                replaced += n;
            }
        }
    };
    for message in carry.trunk.iter_mut().chain(carry.riding.iter_mut()) {
        swap(&mut message.content);
        if message.reasoning_signature.is_none()
            && let Some(reasoning) = message.reasoning.as_mut()
        {
            swap(reasoning);
        }
        for note in &mut message.notes {
            swap(note);
        }
        for call in &mut message.tool_calls {
            swap(&mut call.arguments);
        }
    }
    if let Some(object) = carry.object.as_mut() {
        swap(object);
    }
    carry.beside.notices.iter_mut().for_each(&mut swap);
    // Not text the model is sent, or a second copy of what the trunk holds:
    // rerooted alike, counted apart.
    let said = carry.beside.said.iter_mut().map(|(_, text)| text);
    let returned = carry.returned.iter_mut().map(|back| &mut back.text);
    for text in said.chain(returned).chain(carry.recorded_cwd.as_mut()) {
        for (from, to) in &roots {
            *text = rooted_at(text, from, to).0;
        }
    }
    // The carried calls' texts as the messages they pair with now read
    // (#1149), not counted: no message carries them.
    for call in &mut carry.beside.calls {
        for text in [&mut call.shown, &mut call.arguments, &mut call.file]
            .into_iter()
            .chain(call.span.as_mut())
        {
            for (from, to) in &roots {
                *text = rooted_at(text, from, to).0;
            }
        }
    }
    if !roots.is_empty() {
        let sent = crate::client::shape::messages_json(&carry.trunk);
        carry.from.rerooted = Some(Box::new(log::Rerooted {
            replaced,
            trunk_sha256: crate::digest::sha256_hex(sent.as_bytes()),
            object_sha256: carry
                .object
                .as_deref()
                .map(|object| crate::digest::sha256_hex(object.as_bytes())),
        }));
    }
    replaced
}

/// `text` with each whole occurrence of the root `from` replaced with `to`,
/// and how many: one followed by a letter, a digit, `_` or `-` is a longer
/// name and is left.
fn rooted_at(text: &str, from: &str, to: &str) -> (String, u64) {
    let mut out = String::with_capacity(text.len());
    let mut n = 0;
    let mut rest = text;
    while let Some(at) = rest.find(from) {
        let after = &rest[at + from.len()..];
        let whole = !after
            .chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '-');
        out.push_str(&rest[..at]);
        out.push_str(if whole { to } else { from });
        n += u64::from(whole);
        rest = after;
    }
    out.push_str(rest);
    (out, n)
}

/// The largest file a worktree snapshot keeps; a larger one is named in the
/// manifest as skipped, with its size, and never restored.
pub const SNAPSHOT_MAX_BYTES: u64 = 32 * 1024 * 1024;

/// A worktree's snapshot (#948, log v26): every regular file under it, kept
/// whole in the recording by digest, and a manifest naming each by its path
/// relative to the worktree and its sha256, sorted by path, itself kept by
/// digest. Symlinks and files over [`SNAPSHOT_MAX_BYTES`] are named as
/// skipped, never followed or kept. Returns the manifest's sha256.
///
/// # Errors
///
/// A file that cannot be read or kept.
pub fn snapshot(worktree: &Path, recording: &Path) -> Result<String, String> {
    let mut files = Vec::new();
    let mut skipped = Vec::new();
    let mut stack = vec![worktree.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = std::fs::read_dir(&dir).map_err(|why| format!("{}: {why}", dir.display()))?;
        for entry in entries {
            let entry = entry.map_err(|why| format!("{}: {why}", dir.display()))?;
            let path = entry.path();
            let kind = entry
                .file_type()
                .map_err(|why| format!("{}: {why}", path.display()))?;
            let rel = path
                .strip_prefix(worktree)
                .map_err(|_| format!("{} is outside its worktree", path.display()))?
                .to_string_lossy()
                .into_owned();
            if kind.is_symlink() {
                skipped.push(serde_json::json!({"path": rel, "why": "symlink"}));
            } else if kind.is_dir() {
                stack.push(path);
            } else if kind.is_file() {
                let size = entry
                    .metadata()
                    .map_err(|why| format!("{}: {why}", path.display()))?
                    .len();
                if size > SNAPSHOT_MAX_BYTES {
                    skipped.push(serde_json::json!({"path": rel, "why": "size", "bytes": size}));
                    continue;
                }
                let bytes =
                    std::fs::read(&path).map_err(|why| format!("{}: {why}", path.display()))?;
                let kept = super::attach::kept_whole(recording, &bytes, "application/octet-stream")
                    .map_err(|(_, why)| format!("{}: {why}", path.display()))?;
                files.push((rel, kept.sha256));
            }
        }
    }
    files.sort();
    skipped.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
    let manifest = serde_json::json!({
        "worktree": 1,
        "files": files.iter().map(|(path, sha256)| serde_json::json!({"path": path, "sha256": sha256})).collect::<Vec<_>>(),
        "skipped": skipped,
    });
    let text = serde_json::to_string(&manifest).map_err(|why| why.to_string())?;
    super::attach::kept_whole(recording, text.as_bytes(), "application/json")
        .map(|kept| kept.sha256)
        .map_err(|(_, why)| why)
}

/// A worktree's files by path relative to it, each to what stands for its
/// bytes (N5): a regular file's sha256, a file over [`SNAPSHOT_MAX_BYTES`]
/// its size and modification time, a symlink its target. The files are the
/// ones a call's changes are counted over
/// ([`super::call_changes::listed`]): each git repository's by its own
/// rules, so a path the project ignores stays out, and every file where
/// there is no repository, but those under a `.git` directory.
///
/// # Errors
///
/// A worktree that cannot be listed, or a file that cannot be read.
pub fn digests(worktree: &Path) -> Result<std::collections::BTreeMap<String, String>, String> {
    let mut files = std::collections::BTreeMap::new();
    for rel in super::call_changes::listed(worktree)? {
        let path = worktree.join(&rel);
        // git lists a tracked file that is gone from the worktree.
        let Ok(metadata) = path.symlink_metadata() else {
            continue;
        };
        let stands = if metadata.is_symlink() {
            let target =
                std::fs::read_link(&path).map_err(|why| format!("{}: {why}", path.display()))?;
            format!("link:{}", target.display())
        } else if !metadata.is_file() {
            continue;
        } else if metadata.len() > SNAPSHOT_MAX_BYTES {
            let modified = metadata
                .modified()
                .ok()
                .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |at| at.as_nanos());
            format!("bytes:{}:{modified}", metadata.len())
        } else {
            let bytes = std::fs::read(&path).map_err(|why| format!("{}: {why}", path.display()))?;
            crate::digest::sha256_hex(&bytes)
        };
        files.insert(rel, stands);
    }
    Ok(files)
}

/// A refill's changed-files lines (N5) for `worktree`: what changed since
/// `started`, its [`digests`] when the session started, and what had changed by
/// then since `earlier`, the same of when the conversation began, for a session
/// that goes on from another's end. Each is `None` when nothing changed, and
/// both when the worktree cannot be read. A file that left the listing and is
/// still on disk became ignored, and is not named as deleted.
#[must_use]
pub fn changed_lines(
    worktree: &Path,
    started: &std::collections::BTreeMap<String, String>,
    earlier: Option<&std::collections::BTreeMap<String, String>>,
) -> (Option<String>, Option<String>) {
    use crate::meditation::changed::{EARLIER, SENTENCE, line};
    let Ok(now) = digests(worktree) else {
        return (None, None);
    };
    let still = |files: &std::collections::BTreeMap<String, String>| {
        let named = files.iter().filter(|(path, _)| {
            now.contains_key(*path) || worktree.join(path).symlink_metadata().is_err()
        });
        named
            .map(|(path, stands)| (path.clone(), stands.clone()))
            .collect()
    };
    let started = still(started);
    (
        line(SENTENCE, &started, &now),
        earlier.and_then(|earlier| line(EARLIER, &still(earlier), &started)),
    )
}

/// The worktree snapshot `manifest_sha256` names, restored into `into` from
/// `recording`: each file checked against its digest before it is written.
/// Returns how many files it wrote.
///
/// # Errors
///
/// A manifest or file that is missing, is not the bytes its name says, or
/// names a path outside `into`.
pub fn restore(manifest_sha256: &str, recording: &Path, into: &Path) -> Result<usize, String> {
    let kept = |sha256: &str| -> Result<Vec<u8>, String> {
        let path = recording.join("files").join(sha256);
        let bytes = std::fs::read(&path).map_err(|why| format!("{}: {why}", path.display()))?;
        if crate::digest::sha256_hex(&bytes) != sha256 {
            return Err(format!("{} is not the bytes its name says", path.display()));
        }
        Ok(bytes)
    };
    let manifest: serde_json::Value = serde_json::from_slice(&kept(manifest_sha256)?)
        .map_err(|why| format!("the worktree manifest: {why}"))?;
    let files = manifest["files"]
        .as_array()
        .ok_or("the worktree manifest names no files")?;
    for file in files {
        let (Some(rel), Some(sha256)) = (file["path"].as_str(), file["sha256"].as_str()) else {
            return Err(format!(
                "a manifest entry without its path or digest: {file}"
            ));
        };
        let rel = Path::new(rel);
        if rel.is_absolute()
            || rel
                .components()
                .any(|part| matches!(part, std::path::Component::ParentDir))
        {
            return Err(format!("{} is outside the worktree", rel.display()));
        }
        let to = into.join(rel);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|why| format!("{}: {why}", parent.display()))?;
        }
        std::fs::write(&to, kept(sha256)?).map_err(|why| format!("{}: {why}", to.display()))?;
    }
    Ok(files.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::shape::{Message, Role};
    use crate::drive::resume::Beside;

    /// A log whose meditation kept `trunk` and named `restored`, its kept
    /// files beside it, in a directory of its own.
    fn kept(case: &str, trunk: &[Message], restored: &[&str]) -> std::path::PathBuf {
        kept_at(case, trunk, restored, log::VERSION, None)
    }

    /// [`kept`], the log declaring `version`, each request naming a head:
    /// the one after the meditation `after` (this crate's digest when none
    /// is given: the kept trunk, then turn two's ask, under the log's model
    /// and no tools), every other one any digest.
    fn kept_at(
        case: &str,
        trunk: &[Message],
        restored: &[&str],
        version: i64,
        after: Option<&str>,
    ) -> std::path::PathBuf {
        let mut sent = crate::drive::session::tests::template();
        sent.messages = trunk.to_vec();
        sent.messages.push(Message::new(Role::User, "build it"));
        let head = crate::client::head::Head::of(&sent).digest().to_owned();
        let after = after.unwrap_or(&head).to_owned();
        let dir = std::env::temp_dir().join(format!("diet-carry-{case}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("files")).expect("the recording");
        let json = crate::client::shape::messages_json(trunk);
        let sha256 = crate::digest::sha256_hex(json.as_bytes());
        std::fs::write(dir.join("files").join(&sha256), &json).expect("the trunk");
        let fixture = include_str!(
            "../../formats/log/fixtures/valid/a-v16-meditation-carrying-a-native-summary.jsonl"
        );
        let text: String = fixture
            .lines()
            .map(|line| {
                let mut value: serde_json::Value = serde_json::from_str(line).expect("a line");
                if value["kind"] == "session.start" {
                    value["version"] = serde_json::json!(version);
                }
                if value["kind"] == "request" {
                    value["head_sha256"] = if value["seq"] == 17 {
                        serde_json::json!(after)
                    } else {
                        serde_json::json!("e".repeat(64))
                    };
                }
                // From v43 a fork's settled line names its not-run calls'
                // tools, `[]` when every call ran (#1094).
                if value["kind"] == "fork.settled" && value.get("not_run_tools").is_none() {
                    value["not_run_tools"] = serde_json::json!([]);
                }
                if value["kind"] == "meditation" {
                    value["trunk_sha256"] = serde_json::json!(sha256);
                    value["restored_files"] = serde_json::json!(restored);
                }
                value.to_string() + "\n"
            })
            .collect();
        std::fs::write(dir.join("session.log"), text).expect("the log");
        dir
    }

    /// A refill's changed-files line names what the model changed and leaves
    /// out what the project's own git ignores, so a build's output or a
    /// package manager's log cannot fill it. A file that becomes ignored
    /// was not deleted.
    #[test]
    fn the_changed_files_line_leaves_out_what_the_project_ignores() {
        let tree = std::env::temp_dir().join(format!("diet-carry-changed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tree);
        std::fs::create_dir_all(tree.join("dist")).expect("a scratch dir");
        let init = std::process::Command::new("git")
            .args(["init", "--quiet"])
            .current_dir(&tree)
            .status()
            .expect("git runs");
        assert!(init.success());
        let write =
            |path: &str, text: &str| std::fs::write(tree.join(path), text).expect("written");
        write(".gitignore", "dist/\n*.log\n");
        write("app.py", "one\n");
        write("notes.md", "kept\n");
        write("dist/old.js", "built\n");
        let before = digests(&tree).expect("read");
        write("app.py", "two\n");
        write("dist/out.js", "built again\n");
        write("npm-debug.log", "noise\n");
        assert_eq!(
            changed_lines(&tree, &before, None).0.as_deref(),
            Some("You changed these files since the session started: app.py.")
        );
        write(".gitignore", "dist/\n*.log\nnotes.md\n");
        assert_eq!(
            changed_lines(&tree, &before, None).0.as_deref(),
            Some("You changed these files since the session started: .gitignore, app.py.")
        );
        let _ = std::fs::remove_dir_all(&tree);
    }

    /// #948: a carry is the trunk the meditation kept, exactly; its files
    /// under a sealed root are named relative to it, and the rest are not
    /// named at all.
    #[test]
    fn a_carry_is_the_kept_trunk_and_names_the_sealed_files_it_restored() {
        let trunk = vec![
            Message::new(Role::System, "you are the trunk"),
            Message::new(Role::User, "<state_snapshot>a tracker</state_snapshot>"),
        ];
        let dir = kept(
            "sealed",
            &trunk,
            &["/srv/lite/src/scene-core.ts", "/srv/work/main.ts"],
        );
        let carry = read(&dir.join("session.log"), &["/srv/lite".to_owned()]).expect("it reads");
        assert_eq!(carry.trunk, trunk);
        assert_eq!(carry.source, Some(vec!["src/scene-core.ts".to_owned()]));
        assert_eq!(carry.object, None);
        let log = std::fs::read(dir.join("session.log")).expect("the log");
        assert_eq!(carry.from.log_sha256, crate::digest::sha256_hex(&log));
        let unsealed = read(&dir.join("session.log"), &[]).expect("it reads");
        assert_eq!(unsealed.source, None, "nothing sealed, nothing named");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A carry of `after`, behind a head, and of `object`, made by hand.
    fn carrying(after: Vec<Message>, object: Option<String>) -> Carry {
        Carry {
            trunk: [vec![Message::new(Role::System, "the head")], after].concat(),
            from: log::CarriedFrom {
                log_sha256: "a".repeat(64),
                meditation_seq: 1,
                trunk_sha256: "b".repeat(64),
                object_sha256: object.as_ref().map(|_| "c".repeat(64)),
                worktree: None,
                variant_sha256: None,
                rerooted: None,
                beside_sha256: None,
            },
            object,
            source: None,
            phase: None,
            riding: Vec::new(),
            riding_files: Vec::new(),
            riding_prompt: None,
            riding_steps: 0,
            recorded_cwd: None,
            beside: Beside::default(),
            returned: Vec::new(),
            worktree_at_start: None,
        }
    }

    /// #1149: a rerooted carry's calls read as the messages they pair with
    /// now read, and no replacement is counted for them, since no message
    /// carries them. Nor is one for what the operator had said (#1209), which
    /// the trunk holds already.
    #[test]
    fn a_rerooted_carry_rewrites_the_calls_it_carried() {
        let old = "/tmp/diet-scenario-worktree-1";
        let new = "/tmp/diet-scenario-worktree-2";
        let mut carry = Carry {
            beside: Beside {
                calls: vec![
                    Showing::of(
                        "c2",
                        1,
                        ("read", &format!("{{\"path\":\"{old}/h1/main.ts\"}}")),
                        &format!("// {old}/h1/main.ts\n"),
                        &str::to_owned,
                    )
                    .expect("a read"),
                ],
                said: vec![(0, format!("look in {old}"))],
                ..Beside::default()
            },
            returned: vec![crate::drive::resume::Returned {
                text: format!("and in {old}/h2"),
                files: Vec::new(),
            }],
            ..carrying(Vec::new(), None)
        };
        let replaced = reroot(&mut carry, &[(old.to_owned(), new.to_owned())]);
        assert_eq!(replaced, 0, "no message carries a call");
        assert_eq!(carry.beside.said[0].1, format!("look in {new}"));
        assert_eq!(carry.returned[0].text, format!("and in {new}/h2"));
        let call = &carry.beside.calls[0];
        assert!(
            [&call.file, &call.arguments, &call.shown]
                .iter()
                .all(|text| text.contains(new) && !text.contains(old)),
            "{call:?}"
        );
    }

    /// #948 (smoke 2): the carried text names the first session's worktree;
    /// rerooted, every occurrence names the new one instead, in the trunk's
    /// content, reasoning, notes and call arguments and in the object's dump,
    /// a longer path that only starts with the root is left, and the start
    /// names how many were replaced and the digests of what was sent.
    #[test]
    fn a_rerooted_carry_names_the_new_worktree_and_never_the_old() {
        let old = "/tmp/diet-scenario-worktree-1";
        let new = "/tmp/diet-scenario-worktree-2";
        let mut summary = Message::new(
            Role::User,
            format!(
                "<state_snapshot>main.ts is at {old}/h1/main.ts; {old}-10/x is not mine</state_snapshot>"
            ),
        );
        summary.notes = vec![format!("notes: {old}/t1 and /private{old}/t2")];
        let mut answer = Message::new(Role::Assistant, "");
        answer.reasoning = Some(format!("I will cd {old}"));
        answer.tool_calls = vec![crate::client::shape::ToolCall {
            id: "c1".to_owned(),
            name: "bash".to_owned(),
            arguments: format!("{{\"command\":\"ls {old}/h1\"}}"),
        }];
        // A server's signed reasoning goes back byte for byte: left.
        let mut signed = Message::new(Role::Assistant, "done");
        signed.reasoning = Some(format!("signed: {old}/h1"));
        signed.reasoning_signature = Some("sig".to_owned());
        let dump = format!("{{\"facts\":[\"the stub is {old}/t1/main.ts\"]}}");
        let mut carry = Carry {
            beside: Beside {
                notices: vec![format!("It printed {old}/t3.")],
                ..Beside::default()
            },
            ..carrying(vec![summary, answer, signed], Some(dump))
        };
        let roots = [
            (format!("/private{old}"), format!("/private{new}")),
            (old.to_owned(), new.to_owned()),
        ];
        let replaced = reroot(&mut carry, &roots);
        let sent = crate::client::shape::messages_json(&carry.trunk);
        let object = carry.object.clone().expect("the object");
        assert_eq!(replaced, 7, "{sent}\n{object}");
        assert_eq!(carry.beside.notices, [format!("It printed {new}/t3.")]);
        assert!(
            sent.contains(&format!("/private{new}/t2")),
            "the resolved form, rerooted to its own: {sent}"
        );
        assert_eq!(
            carry.trunk[3].reasoning.as_deref(),
            Some(format!("signed: {old}/h1").as_str()),
            "signed reasoning is left"
        );
        let unsigned: Vec<_> = carry.trunk[..3].to_vec();
        let unsigned = crate::client::shape::messages_json(&unsigned);
        assert!(
            !unsigned.replace(&format!("{old}-10"), "").contains(old),
            "{unsigned}"
        );
        assert!(!object.contains(old), "{object}");
        assert!(
            sent.contains(&format!("{new}/h1/main.ts")) && sent.contains(&format!("{old}-10/x")),
            "{sent}"
        );
        assert!(object.contains(&format!("{new}/t1/main.ts")), "{object}");
        assert_eq!(carry.trunk[0].content, "the head", "no other byte changes");
        assert_eq!(
            carry.from.rerooted,
            Some(Box::new(log::Rerooted {
                replaced: 7,
                trunk_sha256: crate::digest::sha256_hex(sent.as_bytes()),
                object_sha256: Some(crate::digest::sha256_hex(object.as_bytes())),
            }))
        );
        assert_eq!(
            carry.from.trunk_sha256,
            "b".repeat(64),
            "the kept digest stays"
        );
        // Nothing left to replace: still named, with 0.
        let again = reroot(&mut carry, &roots);
        assert_eq!(again, 0);
        assert_eq!(carry.from.rerooted.as_ref().map(|r| r.replaced), Some(0));
        // No root given: no rerooting named at all.
        carry.from.rerooted = None;
        assert_eq!(reroot(&mut carry, &[]), 0);
        assert_eq!(carry.from.rerooted, None);
    }

    /// #948: a worktree snapshot restores every file as it was, a skipped
    /// symlink is not followed, and a kept file altered after the snapshot
    /// is refused rather than restored.
    #[test]
    fn a_worktree_snapshot_restores_what_it_kept_and_refuses_an_altered_file() {
        let dir = std::env::temp_dir().join(format!("diet-snapshot-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (tree, recording, into) = (dir.join("tree"), dir.join("recording"), dir.join("into"));
        std::fs::create_dir_all(tree.join("t1-late-box")).expect("the tree");
        std::fs::write(
            tree.join("t1-late-box").join("main.ts"),
            "const solved = 1;\n",
        )
        .expect("a file");
        std::fs::write(tree.join("notes.txt"), "kept").expect("a file");
        #[cfg(unix)]
        std::os::unix::fs::symlink("/etc/hosts", tree.join("link")).expect("a symlink");
        let manifest = snapshot(&tree, &recording).expect("a snapshot");
        assert_eq!(restore(&manifest, &recording, &into).expect("restored"), 2);
        assert_eq!(
            std::fs::read_to_string(into.join("t1-late-box").join("main.ts")).expect("restored"),
            "const solved = 1;\n"
        );
        assert!(!into.join("link").exists(), "a symlink is never followed");
        let listed =
            std::fs::read_to_string(recording.join("files").join(&manifest)).expect("the manifest");
        assert!(
            listed.contains(r#""path":"link""#) && listed.contains(r#""why":"symlink""#),
            "the manifest names the symlink it skipped: {listed}"
        );
        let sha = crate::digest::sha256_hex(b"const solved = 1;\n");
        std::fs::write(recording.join("files").join(&sha), "altered").expect("altered");
        assert!(restore(&manifest, &recording, &dir.join("again")).is_err());
        // A manifest naming a path outside the worktree is refused, and
        // nothing is written there.
        let escape = serde_json::json!({"worktree": 1, "files": [{"path": "../escaped.txt", "sha256": crate::digest::sha256_hex(b"kept")}], "skipped": []}).to_string();
        let escape_sha =
            super::super::attach::kept_whole(&recording, escape.as_bytes(), "application/json")
                .expect("kept")
                .sha256;
        assert!(restore(&escape_sha, &recording, &dir.join("inside")).is_err());
        assert!(!dir.join("escaped.txt").exists(), "nothing written outside");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #1151: a carry takes the meditation its seq names, from a log of this
    /// version or of v43 and v44, which this build reads. The fixture's
    /// meditation refilled at turn two's first request, so turn two's ask
    /// rode after the kept trunk: the carry holds it, as that request sent
    /// it -- checked against the head the log names for it -- and a carry
    /// with no seq, the default, holds nothing riding. A seq that is no
    /// meditation is refused, never read as the last, and so is a ride the
    /// logged head contradicts.
    #[test]
    fn a_carry_at_a_seq_takes_that_meditation_and_what_rode_after_it() {
        let trunk = vec![
            Message::new(Role::System, "you are the trunk"),
            Message::new(Role::User, "<state_snapshot>a tracker</state_snapshot>"),
        ];
        for version in [43, 44, log::VERSION] {
            let dir = kept_at(&format!("at-v{version}"), &trunk, &[], version, None);
            let path = dir.join("session.log");
            let carry = read_at(&path, &[], Some(16))
                .unwrap_or_else(|why| panic!("v{version} carries at 16: {why}"));
            assert_eq!(carry.from.meditation_seq, 16);
            assert_eq!(carry.trunk, trunk);
            assert_eq!(
                carry.riding,
                vec![Message::new(Role::User, "build it")],
                "v{version}: turn two's ask rode after the refill"
            );
            assert_eq!(
                read(&path, &[]).expect("it reads").riding,
                Vec::new(),
                "the default carries nothing riding, as before"
            );
            let refused = read_at(&path, &[], Some(17)).expect_err("a request, not a meditation");
            assert!(refused.contains("17"), "{refused}");
            let _ = std::fs::remove_dir_all(&dir);
        }
        let dir = kept_at(
            "at-contradicted",
            &trunk,
            &[],
            log::VERSION,
            Some(&"f".repeat(64)),
        );
        let refused = read_at(&dir.join("session.log"), &[], Some(16))
            .expect_err("the logged head contradicts the ride");
        assert!(refused.contains("head"), "{refused}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #1151's review: the head of the request sent after the refill leaves
    /// out its last message, so a ride that is only the ask is not checked by
    /// it. The next trunk request -- turn three's, no refill between -- covers
    /// the ask, and is checked too: a log whose ask was rewritten after it
    /// was sent is refused.
    #[test]
    fn the_rides_last_message_is_checked_against_the_next_request_that_covers_it() {
        let trunk = vec![
            Message::new(Role::System, "you are the trunk"),
            Message::new(Role::User, "<state_snapshot>a tracker</state_snapshot>"),
        ];
        let mut next = crate::drive::session::tests::template();
        next.messages = trunk.clone();
        next.messages.extend([
            Message::new(Role::User, "build it"),
            Message::new(Role::Assistant, "started on the schema"),
            Message::new(Role::User, "and then?"),
        ]);
        let next = crate::client::head::Head::of(&next).digest().to_owned();
        let turn_three = [
            r#"{"kind":"ask","seq":21,"t":95,"text":"and then?","turn":3}"#.to_owned(),
            r#"{"from":"awaiting","kind":"settlement","seq":22,"t":96,"to":"turn"}"#.to_owned(),
            format!(
                r#"{{"head_sha256":"{next}","kind":"request","lane":"trunk","seq":23,"t":97,"turn":3}}"#
            ),
            r#"{"kind":"response","seq":24,"t":98,"text":"the next part","to_request":23}"#
                .to_owned(),
            r#"{"kind":"turn.settled","reason":"final","seq":25,"t":99,"turn":3}"#.to_owned(),
            r#"{"from":"turn","kind":"settlement","seq":26,"t":100,"to":"awaiting"}"#.to_owned(),
        ];
        for (case, asked) in [("as-sent", "build it"), ("rewritten", "delete everything")] {
            let dir = kept_at(&format!("next-{case}"), &trunk, &[], log::VERSION, None);
            let path = dir.join("session.log");
            let written = std::fs::read_to_string(&path).expect("the log");
            let mut text = written.replace(
                r#""text":"build it","turn":2"#,
                &format!(r#""text":"{asked}","turn":2"#),
            );
            for line in &turn_three {
                text.push_str(line);
                text.push('\n');
            }
            std::fs::write(&path, text).expect("the log");
            let read = read_at(&path, &[], Some(16));
            if asked == "build it" {
                assert_eq!(
                    read.expect("checked and carried").riding,
                    vec![Message::new(Role::User, "build it")]
                );
            } else {
                let refused = read.expect_err("the ask was not the one sent");
                assert!(refused.contains("request 23"), "{refused}");
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// #1151's re-review: a carry reads its log through what it uses -- the
    /// meditation, then the requests its ride is checked against -- so a
    /// line after them that this build's checks refuse leaves the carry
    /// alone, and one before them refuses it.
    #[test]
    fn a_line_after_what_the_carry_uses_that_does_not_read_leaves_it_alone() {
        let trunk = vec![
            Message::new(Role::System, "you are the trunk"),
            Message::new(Role::User, "<state_snapshot>a tracker</state_snapshot>"),
        ];
        let dir = kept_at("unread-after", &trunk, &[], log::VERSION, None);
        let path = dir.join("session.log");
        let written = std::fs::read_to_string(&path).expect("the log");
        let never_asked = r#"{"kind":"turn.settled","reason":"final","seq":21,"t":101,"turn":9}"#;
        std::fs::write(&path, format!("{written}{never_asked}\n")).expect("the log");
        assert!(log::parse(&std::fs::read_to_string(&path).expect("the log")).is_err());
        read_at(&path, &[], Some(16)).expect("the line after is not read");
        let before = written.replace(
            r#""reason":"final","seq":5,"t":25,"turn":1"#,
            r#""reason":"final","seq":5,"t":25,"turn":9"#,
        );
        assert_ne!(before, written, "the fixture's turn one settles at seq 5");
        std::fs::write(&path, before).expect("the log");
        assert!(read_at(&path, &[], Some(16)).is_err(), "a line before is");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #1151's third review: a torn final line that would be the last
    /// meditation is refused, never passed over for the refill before it.
    #[test]
    fn a_torn_final_meditation_is_refused_not_passed_over() {
        let trunk = vec![Message::new(Role::System, "you are the trunk")];
        let dir = kept_at("torn", &trunk, &[], log::VERSION, None);
        let path = dir.join("session.log");
        let written = std::fs::read_to_string(&path).expect("the log");
        std::fs::write(
            &path,
            format!(r#"{written}{{"at_turn":2,"kind":"meditation","reason":"operator","se"#),
        )
        .expect("the log");
        let refused = read(&path, &[]).expect_err("the last meditation may be the torn line");
        assert!(refused.contains("torn"), "{refused}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #948: a kept trunk that is not the bytes its name says is refused,
    /// and so is a log whose meditations kept none.
    #[test]
    fn a_carry_whose_trunk_was_altered_or_never_kept_is_refused() {
        let dir = kept("altered", &[Message::new(Role::System, "x")], &[]);
        for entry in std::fs::read_dir(dir.join("files")).expect("the files") {
            let path = entry.expect("an entry").path();
            std::fs::write(&path, "[]").expect("altered");
        }
        assert!(read(&dir.join("session.log"), &[]).is_err());
        let none = std::env::temp_dir().join(format!("diet-carry-none-{}", std::process::id()));
        std::fs::create_dir_all(&none).expect("a directory");
        std::fs::write(
            none.join("session.log"),
            include_str!(
                "../../formats/log/fixtures/valid/a-v16-meditation-carrying-a-native-summary.jsonl"
            ),
        )
        .expect("a log");
        let refused = read(&none.join("session.log"), &[]).expect_err("nothing kept");
        assert!(refused.contains("nothing to carry"), "{refused}");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&none);
    }
}
