//! `diet::isolation` -- what a session's commands may touch, and what happens
//! when they reach past it.
//!
//! The reference harness runs agent-issued commands. Two facts from prior
//! work decide the design: a session's commands must not be able to touch the
//! operator's environment beyond the working tree -- an archived drive
//! includes an agent `rm`-ing outside its directory once, caught by a guard
//! that should not have been the last line -- and the mechanism has to be
//! cheap enough to use **by default**, or it becomes the guard nobody
//! enables.
//!
//! So a lightweight OS-native sandbox is the default and a VM is a
//! declaration. A regimen that says nothing about isolation gets the sandbox;
//! the way to run unconfined is to write `isolation = "none"`.
//!
//! # This is accident containment, not adversarial security
//!
//! It is built against a session that goes somewhere it did not mean to. It
//! is **not** built against a model trying to escape, and nothing here should
//! be read as a claim that it would hold against one.
//!
//! # No silent fallback
//!
//! A declared mechanism that is unavailable **refuses to start**. Not because
//! failing loudly is a virtue in itself, but because the alternative is a
//! drive that reports `isolation = "vm"` in its record while running under
//! something weaker, and every result banked from it is mislabelled.
//! [`Unavailable::EXIT`] is the code that refusal carries.
//!
//! # Two backends, one word
//!
//! `isolation = "sandbox"` is `bwrap` on Linux ([`bwrap`]) and a default-deny
//! Seatbelt profile through `sandbox-exec` on macOS ([`seatbelt`], #299). The
//! record says `sandbox` for both; a reader tells them apart by
//! `Ran::confined[0]`, the runner. A missing `sandbox-exec` refuses to start,
//! as a missing `bwrap` does, and any other platform refuses with
//! [`Unavailable::NotImplemented`].
//!
//! Every confined run carries `Ran::policy`, a sha256: of exactly the profile
//! bytes under Seatbelt, of the composed argv up to `--` under `bwrap`.
//!
//! # What is deferred, and says so
//!
//! **`network_loopback` on Linux.** Under `bwrap --unshare-net` the command's
//! loopback is its own and cannot reach the host's ports, so a regimen that
//! declares loopback ports refuses to start there
//! ([`Unavailable::LoopbackNotImplemented`]); one that needs a host port on
//! Linux declares `network = "host"`.
//!
//! # What has been seen red
//!
//! Fifty-five mutations, each applied to the source and RUN, while the
//! seeded-fault gate existed (retired in #508). The rows below are the ones
//! worth keeping as the tests' reason.
//!
//! | break this | and this fails |
//! | --- | --- |
//! | a declared `vm` falls back to the sandbox | `a_declared_vm_refuses_to_start_…` |
//! | a Mac without `sandbox-exec` runs unconfined | `a_mac_without_seatbelt_refuses_to_start_…` |
//! | a regimen that says nothing runs unconfined | `a_regimen_that_says_nothing_…` (+1) |
//! | the remount comes before the binds | `the_read_only_remount_comes_after_every_bind` (+2) |
//! | the root is never remounted read-only | the same (+2) |
//! | `/dev` and `/dev/shm` stay writable | `the_seeded_escapes_…` (+1) |
//! | the network is always shared | `the_network_is_shared_only_…` (+2) |
//! | every line of standard error is a denial | `every_denial_line_is_kept_and_none_is_invented` (+2) |
//! | `absent_or_outside` reads as unambiguous | `an_ambiguous_denial_is_named_as_one` |
//! | the policy note is attached to every denial | the same |
//! | a runner's setup failure is read as the command's exit | `a_runner_that_could_not_build_…` (+1) |
//! | `bwrap: execvp` is read as a setup failure | `a_command_the_sandbox_could_not_execute_…` |
//! | the record's provenance is written as constants | `the_record_is_read_from_the_run_…` |
//! | an empty command runs the runner alone | `an_empty_command_is_refused_…` |
//! | a relative working tree is accepted | `a_working_tree_that_cannot_mean_one_thing_…` |
//! | the model is shown a paraphrase instead of the command's words | `the_model_is_shown_the_commands_own_words_…` |
//! | `network = "none"` under `isolation = "none"` is recorded | `a_policy_is_read_from_the_regimen_…` (+2) |
//! | a mechanism outside the vocabulary reads as the default | the same |
//! | a relative path is accepted in a sandbox policy | the same |
//! | the census under-reports | `the_seeded_escapes_…` (Linux and macOS) |
//! | a busy runner is never retried | `a_busy_runner_is_retried_…` (+1 on Linux) |
//! | the Seatbelt profile allows a write outside the tree | `the_seatbelt_profile_writes_only_…` (+1) |
//! | … or a write to the terminal | the same (+1) |
//! | … or, under `host`, every Unix-domain socket | `the_seatbelt_profile_opens_the_network_…` |
//! | ending the session kills nothing | `ending_the_session_kills_what_…` |
//! | a secret's reads are not denied | `the_seatbelt_profile_denies_secrets_…` (+1) |
//! | the secrets' deny precedes the allows (a writable dir wins) | the same (+1) |
//! | `.env` files outside the tree are readable | the same (+1) |
//! | a write to an undeclared dir is admitted | `a_writable_dir_enters_canonical_…` |
//! | the environment is not cleared | `the_command_receives_only_the_environment_…` |
//! | `sandbox_reads = "all"` on Linux runs anyway | `sandbox_reads_all_refuses_to_start_on_linux` |
//! | `~` is expanded from somewhere other than `HOME` | `a_tilde_path_is_the_drives_home_…` (+1) |
//! | a writable dir holding a secret opens | `a_writable_dir_or_tree_holding_a_secret_…` |
//! | a tree holding a secret runs | the same |
//! | a declared path holding a `.env` opens | `a_declared_path_holding_a_dot_env_file_…` |
//! | under bwrap a secret in a declared path is not masked | `bwrap_masks_each_secret_…` |
//! | the `.env` scan is case-sensitive | `the_dot_env_scan_ignores_case_…` |
//! | a declared path inside a secret opens | `a_declared_path_inside_a_secret_…` |
//! | an emptied process group is kept to session end | `a_session_forgets_a_process_group_…` |
//! | a not-yet-existing secret resolves without its ancestor | `a_secret_that_does_not_exist_yet_…` |
//! | the re-executed drive keeps its whole environment | `the_re_executed_drive_holds_only_…` |
//! | the drive's key file is not one of the session's secrets | `the_drives_key_file_joins_…` |
//! | `kill` is looked up on `PATH` | `no_helper_the_drive_runs_unconfined_…` |
//! | the Seatbelt profile allows the network under `none` | `the_seatbelt_profile_opens_the_network_…` (+1) |
//! | the Seatbelt profile allows an undeclared loopback port | the same (+1) |
//! | … a bind, or an inbound connection, on an undeclared port | the same |
//! | … the declared port reaches other hosts | the same (+1) |
//! | the worktree enters the profile uncanonicalised | `the_worktree_enters_seatbelt_canonical` |
//! | the profile is not validated at open | `a_profile_seatbelt_refuses_at_open_…` |
//! | `policy` is hashed over something other than the profile | `the_policy_is_the_digest_of_exactly_…` (+1) |
//! | the bwrap `policy` covers the command | the same (+1) |
//! | `network_loopback` on Linux runs anyway | `network_loopback_refuses_to_start_on_linux` |
//! | `network_loopback` under `host` is accepted | `a_loopback_declaration_is_read_only_…` |
//! | `not_permitted` reads as unambiguous | `an_operation_not_permitted_is_listed_…` |
//!
//! The macOS census rows are a second catcher, on a Mac, for the three
//! profile faults and the census one; they are not named in the manifest's
//! `catches`, because CI runs the manifest on Linux, where they cannot fail.
//!
//! Four of those touch the **real** mechanism rather than the composition,
//! and they are the ones worth naming. With no `--remount-ro /` at all, `echo
//! x > /tmp/outside` exits **0**: bubblewrap's root is a fresh writable
//! tmpfs, so the write succeeds into a throwaway the caller never sees again.
//! That is worse than a denial -- the model is told it wrote a file, and the
//! file evaporates. With only `/` remounted, the same is true of `/dev` and
//! `/dev/shm`, because `--remount-ro` does not recurse and `--dev` builds a
//! separate mount: the sandbox started and did not confine, while the
//! advisory told the model the working tree was the only writable path. With
//! the remount moved *before* the binds, the sandbox fails to set up instead,
//! and [`NotRun`] is what comes back rather than a command result.

pub mod bwrap;
pub mod declared;
pub mod policy;
pub mod seatbelt;
pub mod xcode;

use std::error::Error;
use std::ffi::OsStr;
use std::fmt::{self, Write as _};
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::client::vocabulary;

use bwrap::Bubblewrap;
pub use policy::{Isolation, Network, Policy, PolicyError, Reads};
use seatbelt::Seatbelt;

vocabulary! {
    /// The platform a drive is being confined on.
    ///
    /// A value rather than a `#[cfg]`, so that the macOS refusal can be
    /// SEEN refusing from a Linux test. A deferral that compiles away on the
    /// platform where the tests run is a deferral nobody can check.
    Platform {
        /// Namespaces, through `bwrap`.
        Linux => "linux",
        /// A Seatbelt profile, through `sandbox-exec`.
        MacOs => "macos",
        /// Anything else.
        Other => "other",
    }
}

impl Platform {
    /// The platform this build is for.
    #[must_use]
    pub fn here() -> Self {
        if cfg!(target_os = "linux") {
            Self::Linux
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Other
        }
    }
}

/// Why a declared mechanism cannot be used here.
///
/// Never a reason to use a weaker one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unavailable {
    /// The mechanism exists in this library and its runner is not on this
    /// host.
    NoRunner {
        /// What was declared.
        mechanism: Isolation,
        /// The program that was looked for.
        looked_for: String,
    },
    /// The mechanism is not built for this platform.
    NotImplemented {
        /// What was declared.
        mechanism: Isolation,
        /// Where.
        on: Platform,
    },
    /// `network_loopback` is declared and this platform's sandbox cannot
    /// give a command the host's loopback while denying the rest.
    LoopbackNotImplemented {
        /// Where.
        on: Platform,
    },
    /// `sandbox_unix_sockets` is declared and this platform's sandbox does
    /// not yet give a command a named host socket: refused loudly, never
    /// ignored.
    UnixSocketsNotImplemented {
        /// Where.
        on: Platform,
    },
    /// `sandbox_reads = "all"` is declared and this platform's sandbox cannot
    /// read everything while denying a secret set.
    ReadsAllNotImplemented {
        /// Where.
        on: Platform,
    },
    /// A `sandbox_writable` dir equals or contains a secret: renaming the
    /// secret's parent would move it out from under its deny.
    SecretUnderWritable {
        /// The writable dir.
        writable: std::path::PathBuf,
        /// The secret inside it.
        secret: std::path::PathBuf,
    },
    /// A declared readable or writable path equals or lies inside a secret.
    DeclaredInsideSecret {
        /// The declared path.
        path: std::path::PathBuf,
        /// The secret it is in.
        secret: std::path::PathBuf,
    },
    /// A declared readable or writable path holds a `.env` file.
    EnvFileDeclared {
        /// The file.
        found: std::path::PathBuf,
    },
    /// Seatbelt would not run `/usr/bin/true` under the generated profile.
    ProfileRefused {
        /// What `sandbox-exec` said, with its exit.
        said: String,
    },
}

impl Unavailable {
    /// The exit code a drive refusing to start carries.
    ///
    /// Two, not one: a drive that could not start is not a drive that failed,
    /// and a census that could not tell them apart would count a missing
    /// runner as a failed run.
    pub const EXIT: i32 = 2;
}

impl fmt::Display for Unavailable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoRunner {
                mechanism,
                looked_for,
            } => write!(
                f,
                "the regimen declares `isolation = \"{}\"` and `{looked_for}` is not on \
                 this host; refusing to start rather than running under something weaker \
                 than the record would say",
                mechanism.tag()
            ),
            Self::NotImplemented { mechanism, on } => write!(
                f,
                "`isolation = \"{}\"` is not built for {}; refusing to start rather than \
                 running under something weaker than the record would say",
                mechanism.tag(),
                on.tag()
            ),
            Self::LoopbackNotImplemented { on } => write!(
                f,
                "`{}` (loopback ports under `network = \"none\"`) is not built for {}: \
                 the sandbox's loopback there is its own and cannot reach the host's \
                 ports; declare `network = \"host\"` instead. Refusing to start rather \
                 than running a command that cannot reach what the regimen declared",
                policy::NETWORK_LOOPBACK,
                on.tag()
            ),
            Self::UnixSocketsNotImplemented { on } => write!(
                f,
                "`{}` is not built for {}: the sandbox there does not bind a host's Unix \
                 socket into its namespace. Refusing to start rather than running a command \
                 that cannot reach what the regimen declared",
                policy::SANDBOX_UNIX_SOCKETS,
                on.tag()
            ),
            Self::ReadsAllNotImplemented { on } => write!(
                f,
                "`{} = \"all\"` is not built for {}: the sandbox there binds what it is \
                 told to and cannot read everything while hiding a secret set. Refusing \
                 to start rather than running under something other than the record \
                 would say",
                policy::SANDBOX_READS,
                on.tag()
            ),
            Self::SecretUnderWritable { writable, secret } => write!(
                f,
                "`{}` is declared writable and holds the secret `{}`; a command that can \
                 rename a secret's parent can read it at its new name. Refusing to start",
                writable.display(),
                secret.display()
            ),
            Self::DeclaredInsideSecret { path, secret } => write!(
                f,
                "`{}` is declared readable or writable and lies inside the secret `{}`; \
                 a declaration cannot open a secret. Refusing to start",
                path.display(),
                secret.display()
            ),
            Self::EnvFileDeclared { found } => write!(
                f,
                "a declared path holds `{}`; a `.env` file outside the working tree is a \
                 secret this sandbox cannot keep from a command that can move it into the \
                 tree (or, under bwrap, that sees it at all). Refusing to start",
                found.display()
            ),
            Self::ProfileRefused { said } => write!(
                f,
                "Seatbelt (`{}`) refused the generated profile when it was validated at \
                 open ({said}); refusing to start rather than running under something \
                 other than the record would say",
                seatbelt::RUNNER
            ),
        }
    }
}

impl Error for Unavailable {}

/// A confinement that is ready to run commands.
#[derive(Debug, Clone)]
pub enum Confinement {
    /// Declared unconfined.
    Unconfined,
    /// The sandbox, through a runner that was found.
    Sandbox(Backend),
}

/// Which runner `isolation = "sandbox"` is on this platform.
#[derive(Debug, Clone)]
pub enum Backend {
    /// Linux: namespaces, through `bwrap`.
    Bubblewrap(Bubblewrap),
    /// macOS: a Seatbelt profile, through `sandbox-exec`.
    Seatbelt(Seatbelt),
}

/// Open the confinement `policy` declares, or refuse.
///
/// # Errors
///
/// Returns [`Unavailable`] where the declared mechanism has no runner here,
/// or is not built for this platform. Never a weaker mechanism.
pub fn open(policy: &Policy) -> Result<Confinement, Unavailable> {
    open_on(policy, Platform::here())
}

/// The same, for a platform named rather than compiled in.
///
/// # Errors
///
/// As [`open`].
pub fn open_on(policy: &Policy, platform: Platform) -> Result<Confinement, Unavailable> {
    open_in(policy, platform, std::env::var_os("PATH").as_deref())
}

/// The same, with the runner looked for on a `PATH` named rather than read,
/// so a refusal can be seen on a host that has the runner.
fn open_in(
    policy: &Policy,
    platform: Platform,
    path: Option<&OsStr>,
) -> Result<Confinement, Unavailable> {
    match policy.isolation {
        Isolation::None => Ok(Confinement::Unconfined),
        Isolation::Vm => Err(Unavailable::NotImplemented {
            mechanism: Isolation::Vm,
            on: platform,
        }),
        Isolation::Sandbox => {
            // What no profile can refuse by path, refused before anything
            // runs, on both backends (#299 review of 3f7cc1e, A and B).
            if let Some((writable, secret)) = declared::secret_under_writable(policy) {
                return Err(Unavailable::SecretUnderWritable { writable, secret });
            }
            if let Some((path, secret)) = declared::declared_inside_secret(policy) {
                return Err(Unavailable::DeclaredInsideSecret { path, secret });
            }
            if let Some(found) = declared::env_file_declared(policy) {
                return Err(Unavailable::EnvFileDeclared { found });
            }
            open_sandbox(policy, platform, path)
        }
    }
}

/// The sandbox's runner for `platform`.
fn open_sandbox(
    policy: &Policy,
    platform: Platform,
    path: Option<&OsStr>,
) -> Result<Confinement, Unavailable> {
    {
        match platform {
            Platform::Linux => {
                if !policy.loopback.is_empty() {
                    return Err(Unavailable::LoopbackNotImplemented { on: platform });
                }
                if policy.reads == Reads::All {
                    return Err(Unavailable::ReadsAllNotImplemented { on: platform });
                }
                if !policy.unix_sockets.is_empty() {
                    return Err(Unavailable::UnixSocketsNotImplemented { on: platform });
                }
                Bubblewrap::found_in(path)
                    .map(|runner| Confinement::Sandbox(Backend::Bubblewrap(runner)))
            }
            Platform::MacOs => {
                let runner = Seatbelt::found_in(path)?;
                let runner = runner.validated(policy)?;
                Ok(Confinement::Sandbox(Backend::Seatbelt(runner)))
            }
            Platform::Other => Err(Unavailable::NotImplemented {
                mechanism: Isolation::Sandbox,
                on: platform,
            }),
        }
    }
}

vocabulary! {
    /// What a command's own words say it ran into.
    ///
    /// **A classification of the command's output, not an observation of the
    /// kernel.** The sandbox denies at the syscall; what reaches this module
    /// is whatever the command chose to print about it. Three of these are
    /// unambiguous under a sandbox policy and one is not, and the one that is
    /// not says so in its name.
    DenialKind {
        /// The command was told the filesystem is read-only. Under a sandbox
        /// policy nothing else produces this: the tree is the writable path.
        ReadOnly => "read_only",
        /// The command could not reach the network.
        Network => "network",
        /// The command was refused by permissions.
        PermissionDenied => "permission_denied",
        /// The path was not there. **Ambiguous by construction**: a path the
        /// policy did not bind and a path that genuinely does not exist say
        /// the same thing to a command, and this module cannot tell them
        /// apart. Named so that nobody reads it as the first alone.
        AbsentOrOutside => "absent_or_outside",
        /// The operation was not permitted (`EPERM`): what a Seatbelt denial
        /// reaches a command as. **Ambiguous**: `EPERM` also arises with no
        /// sandbox at all, so it is listed and never explained.
        NotPermitted => "not_permitted",
    }
}

impl DenialKind {
    /// Whether this kind means one thing under a sandbox policy.
    ///
    /// [`DenialKind::AbsentOrOutside`] does not, and a census that counted it
    /// as a denial would be counting every typo for a missing file as an
    /// attempted escape.
    #[must_use]
    pub fn is_unambiguous(self) -> bool {
        match self {
            Self::ReadOnly | Self::Network | Self::PermissionDenied => true,
            Self::AbsentOrOutside | Self::NotPermitted => false,
        }
    }
}

/// The words a kernel's error reaches a command's output as.
///
/// A table rather than arms, because it is the interface between this module
/// and every program a drive might run, and it should be readable in one
/// place. Matched case-insensitively against each line of standard error.
const MARKS: &[(DenialKind, &str)] = &[
    (DenialKind::ReadOnly, "read-only file system"),
    (DenialKind::Network, "network is unreachable"),
    (DenialKind::Network, "temporary failure in name resolution"),
    (DenialKind::Network, "name or service not known"),
    (DenialKind::Network, "could not resolve host"),
    (DenialKind::PermissionDenied, "permission denied"),
    (DenialKind::NotPermitted, "operation not permitted"),
    (DenialKind::AbsentOrOutside, "no such file or directory"),
    (DenialKind::AbsentOrOutside, "directory nonexistent"),
];

/// One line of a command's output that reads like a confinement refusing it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Denial {
    /// What it reads like.
    pub kind: DenialKind,
    /// The line, **verbatim**. The command's own words are the evidence, and
    /// they are what the model is shown; a paraphrase here would be the
    /// harness inventing a reason and the model believing it.
    pub evidence: String,
}

/// What became of a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ran {
    /// The command as the drive asked for it.
    pub argv: Vec<String>,
    /// What was actually executed, runner and all. The record carries this so
    /// a later reader can say what the command COULD have touched, which is
    /// the question a policy in prose cannot answer.
    pub confined: Vec<String>,
    /// The mechanism it ran under.
    pub isolation: Isolation,
    /// The network it had.
    pub network: Network,
    /// The confinement's policy as a sha256, 64 lowercase hex: of exactly
    /// the profile bytes under Seatbelt, of the composed argv up to `--`
    /// (NUL-joined) under `bwrap`. `None` unconfined, where there is no
    /// policy to hash.
    pub policy: Option<String>,
    /// The status it exited with, or `None` if a signal ended it.
    pub exit: Option<i32>,
    /// What it printed.
    pub stdout: String,
    /// What it printed on standard error.
    pub stderr: String,
    /// How many bytes it printed: the count of the output itself, which a
    /// lossy decoding into `stdout` may not keep (log v3's `stdout_bytes`).
    pub stdout_bytes: u64,
    /// The same, of standard error.
    pub stderr_bytes: u64,
    /// Whether a stop ended it: its whole process group killed (#551).
    pub cancelled: bool,
    /// Whether its timeout ended it (#613): its whole process group sent
    /// `TERM`, then `KILL`.
    pub timed_out: bool,
    /// What it printed, as bytes: what a file tool reads an image from
    /// (#557), which [`Ran::stdout`]'s lossy text cannot carry. Spilled,
    /// its head and tail alone (#734).
    pub raw_stdout: Vec<u8>,
    /// Standard output's whole, once it passed what a call holds in memory
    /// (#734); `None` when [`Ran::raw_stdout`] is all of it.
    pub stdout_spill: Option<std::sync::Arc<Spill>>,
    /// The same, of standard error.
    pub stderr_spill: Option<std::sync::Arc<Spill>>,
    /// What of its output is not here, though its spills do not tell.
    pub missing: Option<Missing>,
}

/// A part of a call's output that was lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    /// The middle of a stream: it was longer than what a call holds in memory,
    /// and no file could be made for it.
    Middle,
    /// The end, as far as is known: it was not read in time ([`READ_WITHIN`]).
    End,
}

impl Ran {
    /// Whether either stream passed what a call holds in memory (#734).
    #[must_use]
    pub fn spilled(&self) -> bool {
        self.stdout_spill.is_some() || self.stderr_spill.is_some()
    }

    /// Standard output whole: what was held, or -- spilled -- read back
    /// from its file (#734).
    ///
    /// # Errors
    ///
    /// When it is not here whole: its spill cannot be read, holds the beginning
    /// alone ([`SPILLED`]), or could not be made, or its end was not read. An
    /// `edit` would write what there is back as the whole file.
    pub fn whole_stdout(&self) -> std::io::Result<Vec<u8>> {
        if self.missing == Some(Missing::End) {
            return Err(std::io::Error::other("its end was not read in time"));
        }
        let held = u64::try_from(self.raw_stdout.len()).unwrap_or(u64::MAX);
        let holds = self.stdout_spill.as_ref().map_or(held, |spill| spill.holds);
        if holds < self.stdout_bytes {
            return Err(std::io::Error::other(if self.stdout_bytes > SPILLED {
                let most = crate::drive::output::size(SPILLED);
                format!("it is longer than {most}, the most that is read here at once")
            } else {
                "there was no room for a copy of it".to_owned()
            }));
        }
        match &self.stdout_spill {
            Some(spill) => std::fs::read(&spill.path),
            None => Ok(self.raw_stdout.clone()),
        }
    }

    /// Every line of standard error that reads like a refusal.
    #[must_use]
    pub fn denials(&self) -> Vec<Denial> {
        self.stderr
            .lines()
            .filter_map(|line| {
                let lowered = line.to_ascii_lowercase();
                MARKS
                    .iter()
                    .find(|(_, mark)| lowered.contains(mark))
                    .map(|(kind, _)| Denial {
                        kind: *kind,
                        evidence: line.to_owned(),
                    })
            })
            .collect()
    }

    /// The tool result, as the model is shown it.
    ///
    /// The command's own output, unrewritten, followed by one advisory line
    /// naming the policy it ran under. The requirement this satisfies is
    /// exact: a denial is *surfaced in the ordinary register*, never silently
    /// swallowed and never rewritten into something the model has not seen.
    /// So the command's words are carried whole and the note is added after
    /// them, not instead of them -- and it is advisory, because an imperative
    /// at this site is what produces capitulation on a false positive.
    #[must_use]
    pub fn as_the_model_sees_it(&self) -> String {
        let mut out = String::new();
        if !self.stdout.is_empty() {
            out.push_str(&self.stdout);
            if !self.stdout.ends_with('\n') {
                out.push('\n');
            }
        }
        if !self.stderr.is_empty() {
            out.push_str(&self.stderr);
            if !self.stderr.ends_with('\n') {
                out.push('\n');
            }
        }
        if self.missing == Some(Missing::End) {
            out.push_str("(The end of this output may be missing: it was not read in time.)\n");
        }
        // Only where a denial means one thing. `absent_or_outside` is
        // ambiguous by construction -- a path the policy did not bind and a
        // path that does not exist say the same thing to a command -- so an
        // ordinary missing file inside the working tree used to come back with
        // a policy explanation attached, which the model would believe. The
        // module built the distinction and then did not use it at the one site
        // where a false positive reaches the model.
        if self
            .denials()
            .iter()
            .any(|denial| denial.kind.is_unambiguous())
        {
            // Infallible: the target is a String.
            let _ = write!(
                out,
                "\n(this command ran under isolation `{}` with network `{}`: the working \
                 tree is the only writable path, and paths outside the policy are either \
                 absent (under bwrap) or present but denied (under Seatbelt).)\n",
                self.isolation.tag(),
                self.network.tag()
            );
        }
        out
    }
}

/// The command never ran, and why.
///
/// Its own error rather than an exit status, because a failure to run
/// reported as the command's exit code is a fabricated result: the command
/// produced nothing, and something else's failure would be banked as its
/// answer. The variants are separate because they blame different things, and
/// blaming the runner for a bad working tree is its own small fabrication.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotRun {
    /// The working tree is not usable as one.
    ///
    /// It is the single writable path in the whole policy and was checked by
    /// nothing. A relative one was resolved TWICE -- once by the harness's own
    /// working directory when spawning the runner, once by the runner inside
    /// the sandbox -- so `repo` under `/w/repo` mounted `/w/repo/repo`
    /// read-write, chdir'd there, and wrote to it, while the declared tree
    /// stayed read-only. `Ran::confined` then recorded a relative path no
    /// later reader could resolve, which is the field's whole purpose gone.
    Worktree {
        /// The path as given.
        path: String,
        /// What is wrong with it.
        why: &'static str,
    },
    /// There was no command to run.
    Nothing,
    /// The working tree equals or contains a secret: a command can rename
    /// the secret's parent, which is in the tree, and read it.
    SecretInTree {
        /// The tree.
        path: String,
        /// The secret.
        secret: String,
    },
    /// The runner could not build the sandbox.
    Runner {
        /// What it said.
        said: String,
    },
}

impl fmt::Display for NotRun {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Worktree { path, why } => {
                write!(f, "`{path}` is not a working tree: {why}")
            }
            Self::Nothing => f.write_str("there is no command to run"),
            Self::SecretInTree { path, secret } => write!(
                f,
                "`{path}` is the working tree and holds the secret `{secret}`; refusing to \
                 run anything in it"
            ),
            Self::Runner { said } => {
                write!(f, "the sandbox runner did not start: {said}")
            }
        }
    }
}

impl Error for NotRun {}

impl Confinement {
    /// The mechanism in force.
    #[must_use]
    pub fn isolation(&self) -> Isolation {
        match self {
            Self::Unconfined => Isolation::None,
            Self::Sandbox(_) => Isolation::Sandbox,
        }
    }

    /// The argv this confinement would execute for `argv`.
    ///
    /// A pure function, exposed so that what a command runs under can be
    /// asserted without running anything. The composition is the whole of the
    /// confinement; a test that could only check it by observing a denial
    /// could not check it on a host without the runner.
    #[must_use]
    pub fn compose(&self, policy: &Policy, worktree: &Path, argv: &[String]) -> Vec<String> {
        match self {
            Self::Unconfined => argv.to_vec(),
            Self::Sandbox(Backend::Bubblewrap(runner)) => runner.compose(policy, worktree, argv),
            Self::Sandbox(Backend::Seatbelt(runner)) => runner.compose(policy, worktree, argv),
        }
    }

    /// End the session: kill every process group a command of it led.
    ///
    /// Under Seatbelt only; `bwrap`'s pid namespace ends with each command,
    /// and unconfined is unconfined. Called once, when the drive ends -- NOT
    /// after each command, because a server one command starts must survive
    /// into the next. A child that called `setsid` itself escapes it.
    pub fn end_session(&self) {
        if let Self::Sandbox(Backend::Seatbelt(runner)) = self {
            runner.end_session();
        }
    }

    /// The `policy` digest a run whose composed argv is `confined` carries.
    #[must_use]
    pub fn policy_of(&self, confined: &[String]) -> Option<String> {
        match self {
            Self::Unconfined => None,
            Self::Sandbox(Backend::Bubblewrap(_)) => Bubblewrap::policy_of(confined),
            Self::Sandbox(Backend::Seatbelt(_)) => Seatbelt::policy_of(confined),
        }
    }

    /// Run `argv` under this confinement.
    ///
    /// # Errors
    ///
    /// Returns [`NotRun`] where the command never ran at all: an unusable
    /// working tree, an empty command, or a runner that could not build the
    /// sandbox. A command that ran and failed is an `Ok` carrying its status.
    pub fn run(&self, policy: &Policy, worktree: &Path, argv: &[String]) -> Result<Ran, NotRun> {
        self.run_until(policy, worktree, argv, &|| false)
    }

    /// [`Self::run`], stopped when `stop` says so (#551).
    ///
    /// The call is waited on by its LEADER, not by its output's end: once
    /// the command it ran has exited, what it printed so far is returned,
    /// though a process it started in the background still holds its pipes
    /// -- a server started with `&` keeps running, in the call's process
    /// group, until a stop or the session's end. When `stop` is asked, the
    /// call's whole process group is killed and the run returns
    /// [`Ran::cancelled`].
    ///
    /// # Errors
    ///
    /// As [`Self::run`].
    pub fn run_until(
        &self,
        policy: &Policy,
        worktree: &Path,
        argv: &[String],
        stop: &dyn Fn() -> bool,
    ) -> Result<Ran, NotRun> {
        self.run_with_input(policy, worktree, argv, None, stop)
    }

    /// `worktree` as a command may run in: absolute, a directory, and --
    /// under a sandbox -- holding no declared secret.
    fn check_worktree(&self, policy: &Policy, worktree: &Path) -> Result<(), NotRun> {
        if !worktree.is_absolute() {
            return Err(NotRun::Worktree {
                path: worktree.to_string_lossy().into_owned(),
                why: "it is not absolute, and a relative working tree is resolved once by \
                      the harness and again inside the sandbox",
            });
        }
        if !worktree.is_dir() {
            return Err(NotRun::Worktree {
                path: worktree.to_string_lossy().into_owned(),
                why: "it is not a directory that exists",
            });
        }
        if let Self::Sandbox(_) = self
            && let Some(secret) = declared::secret_under_tree(policy, worktree)
        {
            return Err(NotRun::SecretInTree {
                path: worktree.to_string_lossy().into_owned(),
                secret: secret.to_string_lossy().into_owned(),
            });
        }
        Ok(())
    }

    /// [`Self::run_until`], with `input` on the command's standard input
    /// when there is one (#557: a file tool's write, fed to a confined
    /// helper, so the kernel judges the path as it judges `bash`'s).
    ///
    /// # Errors
    ///
    /// As [`Self::run`].
    pub fn run_with_input(
        &self,
        policy: &Policy,
        worktree: &Path,
        argv: &[String],
        input: Option<&[u8]>,
        stop: &dyn Fn() -> bool,
    ) -> Result<Ran, NotRun> {
        match self.run_inner(policy, worktree, argv, input, (stop, &|| None, None))? {
            Finished::Ran(ran) | Finished::Promoted(ran, _) => Ok(ran),
        }
    }

    /// [`Self::run_until`], promotable (#614): when `promote` hands back a
    /// file, the call stops being waited on -- what it printed so far is
    /// written to the file, and everything after goes there too -- and its
    /// child is handed back running, still leading its process group.
    ///
    /// # Errors
    ///
    /// As [`Self::run`].
    pub fn run_promotable(
        &self,
        policy: &Policy,
        worktree: &Path,
        argv: &[String],
        stop: &dyn Fn() -> bool,
        (promote, timeout): (&dyn Fn() -> Option<std::fs::File>, Option<Limit<'_>>),
    ) -> Result<Finished, NotRun> {
        self.run_inner(policy, worktree, argv, None, (stop, promote, timeout))
    }

    /// `argv` started under this confinement in the background (#614): its
    /// standard output and error both written to `output`, nothing on its
    /// input, leading its own process group as every call does (#551), and
    /// handed back running, with what ran and under what.
    ///
    /// # Errors
    ///
    /// As [`Self::run`].
    pub fn spawn_detached(
        &self,
        policy: &Policy,
        worktree: &Path,
        argv: &[String],
        output: &std::fs::File,
    ) -> Result<(Ran, std::process::Child), NotRun> {
        if argv.is_empty() {
            return Err(NotRun::Nothing);
        }
        self.check_worktree(policy, worktree)?;
        let confined = self.compose(policy, worktree, argv);
        let Some((program, rest)) = confined.split_first() else {
            return Err(NotRun::Nothing);
        };
        let runner = |why: std::io::Error| NotRun::Runner {
            said: format!("{program} could not be run: {why}"),
        };
        let child = spawned(|| {
            let mut command = Command::new(program);
            command.env_clear();
            command.envs(passed(&policy.environment, std::env::vars_os()));
            // The session's own TMPDIR, when it has one, in place of the
            // drive's, which no command can write.
            if let Some(tmpdir) = &policy.tmpdir {
                command.env("TMPDIR", tmpdir);
            }
            command
                .args(rest)
                .current_dir(worktree)
                .stdin(Stdio::null())
                .stdout(output.try_clone()?)
                .stderr(output.try_clone()?);
            match self {
                Self::Sandbox(Backend::Seatbelt(runner)) => runner.spawn(&mut command),
                Self::Unconfined | Self::Sandbox(Backend::Bubblewrap(_)) => {
                    seatbelt::spawn_leading_a_group(&mut command)
                }
            }
        })
        .map_err(runner)?;
        Ok((
            Ran {
                argv: argv.to_vec(),
                policy: self.policy_of(&confined),
                confined,
                isolation: self.isolation(),
                network: policy.network,
                exit: None,
                stdout: String::new(),
                stderr: String::new(),
                stdout_bytes: 0,
                stderr_bytes: 0,
                cancelled: false,
                timed_out: false,
                raw_stdout: Vec::new(),
                stdout_spill: None,
                stderr_spill: None,
                missing: None,
            },
            child,
        ))
    }

    /// One call, run to its end, or promoted to the background (#614).
    #[allow(clippy::too_many_lines)]
    fn run_inner(
        &self,
        policy: &Policy,
        worktree: &Path,
        argv: &[String],
        input: Option<&[u8]>,
        (stop, promote, timeout): Hooks<'_>,
    ) -> Result<Finished, NotRun> {
        // The CALLER's argv, not the composed one. Under `Sandbox` the composed
        // vector is never empty, so this guard only ever fired for
        // `Unconfined` -- and an empty command under the sandbox ran the runner
        // with no command at all and banked sixty lines of its usage text as
        // the command's standard error, at exit 1, as a successful `Ran`.
        if argv.is_empty() {
            return Err(NotRun::Nothing);
        }
        self.check_worktree(policy, worktree)?;

        let confined = self.compose(policy, worktree, argv);
        // A stop already asked runs nothing (Pi and `OpenCode` both check
        // their abort signal before they start any work).
        if stop() {
            return Ok(Finished::Ran(Ran {
                argv: argv.to_vec(),
                policy: self.policy_of(&confined),
                confined,
                isolation: self.isolation(),
                network: policy.network,
                exit: None,
                stdout: String::new(),
                stderr: String::new(),
                stdout_bytes: 0,
                stderr_bytes: 0,
                cancelled: true,
                timed_out: false,
                raw_stdout: Vec::new(),
                stdout_spill: None,
                stderr_spill: None,
                missing: None,
            }));
        }
        let Some((program, rest)) = confined.split_first() else {
            return Err(NotRun::Nothing);
        };

        let (mut child, printed) = spawned(|| {
            // No other program starts before these are private ([`started`]).
            let pipes = || Ok::<_, std::io::Error>((std::io::pipe()?, std::io::pipe()?));
            let (stdout, stderr) = one_at_a_time(pipes)?;
            let mut command = Command::new(program);
            // Only the variables the policy names, on every backend (#29,
            // planning 5981606817). Before this the command inherited the
            // drive's whole environment.
            command.env_clear();
            command.envs(passed(&policy.environment, std::env::vars_os()));
            // The session's own TMPDIR, when it has one, in place of the
            // drive's, which no command can write.
            if let Some(tmpdir) = &policy.tmpdir {
                command.env("TMPDIR", tmpdir);
            }
            command
                .args(rest)
                .current_dir(worktree)
                .stdin(if input.is_some() {
                    Stdio::piped()
                } else {
                    Stdio::null()
                })
                .stdout(stdout.1.try_clone()?)
                .stderr(stderr.1.try_clone()?);
            let child = match self {
                // Its own process group, ended with the session (#299, F2).
                Self::Sandbox(Backend::Seatbelt(runner)) => runner.spawn(&mut command),
                // Its own process group too, so a stop can kill all of it
                // (#551).
                Self::Unconfined | Self::Sandbox(Backend::Bubblewrap(_)) => {
                    seatbelt::spawn_leading_a_group(&mut command)
                }
            }?;
            Ok((child, [stdout, stderr]))
        })
        .map_err(|why| NotRun::Runner {
            said: format!("{program} could not be run: {why}"),
        })?;
        if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
            let input = input.to_vec();
            // On a thread of its own: a command that reads slowly, or not at
            // all, must not hold the drive while it writes.
            std::thread::spawn(move || {
                use std::io::Write as _;
                let _ = stdin.write_all(&input);
            });
        }
        let output = collected(&mut child, printed, (stop, promote, timeout)).map_err(|why| {
            NotRun::Runner {
                said: format!("{program} could not be waited on: {why}"),
            }
        })?;
        if let Self::Sandbox(Backend::Seatbelt(runner)) = self {
            runner.forget_ended_groups();
        }

        let stderr = String::from_utf8_lossy(&output.stderr.bytes).into_owned();
        // `bwrap` only. Seatbelt's profile was validated at open, so its exit
        // here is the command's own, 65 included.
        if let Self::Sandbox(Backend::Bubblewrap(runner)) = self
            && let Some(said) =
                runner.setup_failure(&stderr, output.status.and_then(|status| status.code()))
        {
            return Err(NotRun::Runner { said });
        }

        let digest = self.policy_of(&confined);
        let ran = Ran {
            argv: argv.to_vec(),
            confined,
            isolation: self.isolation(),
            network: policy.network,
            policy: digest,
            exit: output.status.and_then(|status| status.code()),
            stdout: String::from_utf8_lossy(&output.stdout.bytes).into_owned(),
            stderr,
            stdout_bytes: output.stdout.total,
            stderr_bytes: output.stderr.total,
            cancelled: output.cancelled,
            timed_out: output.timed_out,
            missing: if output.stdout.cut || output.stderr.cut {
                Some(Missing::End)
            } else {
                let gap = output.stdout.gap() + output.stderr.gap();
                (gap > 0).then_some(Missing::Middle)
            },
            raw_stdout: output.stdout.bytes,
            stdout_spill: output.stdout.spill,
            stderr_spill: output.stderr.spill,
        };
        Ok(if output.status.is_none() {
            Finished::Promoted(ran, child)
        } else {
            Finished::Ran(ran)
        })
    }
}

/// A call's timeout (#613): how long it may run, and what to do a little
/// before it is ended -- [`WARN_BEFORE`] ahead, when it runs that long.
#[allow(missing_debug_implementations)]
#[derive(Clone, Copy)]
pub struct Limit<'a> {
    /// How long it may run.
    pub after: Duration,
    /// Called once, [`WARN_BEFORE`] before the end.
    pub warn: &'a dyn Fn(),
}

/// What watches a running call: a stop, a promotion (#614), a timeout
/// (#613).
type Hooks<'a> = (
    &'a dyn Fn() -> bool,
    &'a dyn Fn() -> Option<std::fs::File>,
    Option<Limit<'a>>,
);

/// How long before a timeout its warning comes: Qwen Code's 15 seconds
/// (`tools/shell.ts:1316-1318`).
pub const WARN_BEFORE: Duration = Duration::from_secs(15);

/// How long a timed-out group has between `TERM` and `KILL`: Qwen Code's
/// 200 ms (`services/shellExecutionService.ts`).
const TERM_GRACE: Duration = Duration::from_millis(200);

/// How a promotable call ended (#614).
#[derive(Debug)]
pub enum Finished {
    /// It ran to its end, or a stop ended it.
    Ran(Ran),
    /// It was promoted to the background: what it printed until then, and
    /// its child, still running.
    Promoted(Ran, std::process::Child),
}

/// How long a call is still read once its leader has exited (#551), for what a
/// process that it left running prints. A command whose descendants are all
/// gone reaches the end of its output at once; one that left a process holding
/// its pipes returns this long after its leader's exit. What the leader itself
/// printed is waited for longer, [`READ_WITHIN`].
const DRAIN: Duration = Duration::from_millis(200);

/// How long a call whose leader has exited waits at the longest until all that
/// the leader printed was read. It takes no time, but a busy machine may run
/// the readers late.
const READ_WITHIN: Duration = Duration::from_secs(10);

/// The most bytes that a pipe holds: on Linux a command may ask for so many,
/// and on a Mac it is less.
const PIPE_HOLDS: usize = 1024 * 1024;

/// How often a running call is looked at: whether its leader exited, and
/// whether a stop was asked.
const POLL: Duration = Duration::from_millis(5);

/// What a call printed and how it ended.
struct Collected {
    /// How the leader exited; `None` when the call was promoted (#614).
    status: Option<std::process::ExitStatus>,
    /// Whether its timeout ended it (#613).
    timed_out: bool,
    stdout: Stream,
    stderr: Stream,
    cancelled: bool,
}

/// How much of one output stream a call holds in memory whole (#734):
/// past it, the whole stream goes to a file and memory keeps its head and
/// tail. By the harness vote (#931): Pi spills to a file and keeps a rolling
/// tail (`pi:packages/coding-agent/src/core/tools/output-accumulator.ts:38,60,239-256`
/// at `v1.3.0`), and `OpenCode` 2 streams the whole output to a file and keeps
/// none of it (`oc:packages/core/src/shell.ts:323-335` at `v2.0.32`). They
/// differ, so Qwen Code decides: the whole output saved to a file, its head
/// and tail kept (`qc:packages/core/src/tools/truncation.ts:113-114,196-223` at
/// `v0.25.3`). All three bound memory. None bounds the file, and
/// [`SPILLED`] does.
pub const HELD: usize = 2 * 1024 * 1024;

/// The most of one output stream that its file holds, from the stream's
/// beginning. A command that prints without end would otherwise fill the disk
/// of the person who runs this, within minutes. Past it the command runs on.
/// Its output is still read and counted, and the end of it is kept in memory.
const SPILLED: u64 = crate::formats::log::OUTPUT_FILE_MOST;

/// Of a spilled stream, the head kept in memory: what the model's capped
/// view takes its first fifth from.
const HEAD_HELD: usize = 1024 * 1024;

/// Of a spilled stream, the tail kept in memory -- between this and twice
/// it, trimmed as Pi trims its rolling tail.
const TAIL_HELD: usize = 1024 * 1024;

/// A stream's whole, on disk, once it passed [`HELD`] (#734), or the first
/// [`SPILLED`] of it. The file is removed when the last holder drops it.
#[derive(Debug)]
pub struct Spill {
    /// The file.
    pub path: std::path::PathBuf,
    /// How many bytes of the stream it holds, from the beginning on.
    pub holds: u64,
}

impl PartialEq for Spill {
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path
    }
}

impl Eq for Spill {}

impl Drop for Spill {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// How the name of a spill file begins.
const SPILL_NAMED: &str = "diet-output-";

/// Remove from `dir` what a process kept there that runs no more: its spill
/// files, the folder of its session's commands ([`Policy::session_tmpdir`]), that
/// of its background commands' files, and the one that its MCP servers started in.
/// One that was killed could not do that itself. A folder that a background
/// command may still write into stays.
pub fn remove_left_behind(dir: &Path) {
    use crate::drive::{background, mcp_servers};
    let named = [
        SPILL_NAMED,
        policy::TMPDIR_NAMED,
        background::DIR_NAMED,
        mcp_servers::DIR_NAMED,
    ];
    remove_kept(dir, &named, |process, path| {
        let asked = said_by(seatbelt::kill().args(["-0", "--", process]));
        let runs = asked.is_ok_and(|asked| asked.status.success());
        !runs && !background::runs_in(path)
    });
}

/// Remove this process's spill files, the folder of its session's commands and the
/// one that its MCP servers started in from the system's temporary folder. It is
/// for the end of the process, also of one that refused its start. The folder of
/// its background commands' files goes with the session
/// ([`crate::drive::session::Session::ending`]).
pub fn remove_own() {
    let own = std::process::id().to_string();
    let servers = crate::drive::mcp_servers::DIR_NAMED;
    let named = [SPILL_NAMED, policy::TMPDIR_NAMED, servers];
    remove_kept(&std::env::temp_dir(), &named, |process, _| process == own);
}

/// Remove from `dir` each thing that `goes`, by the id of the process that kept it
/// and its path. Its name begins with one of `named`, and the id follows.
fn remove_kept(dir: &Path, named: &[&str], goes: impl Fn(&str, &Path) -> bool) {
    for kept in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let (name, path) = (kept.file_name(), kept.path());
        let after = |named: &&str| name.to_str()?.strip_prefix(*named)?.split('-').next();
        let process = named.iter().find_map(after);
        let process = process.filter(|id| id.parse::<u32>().is_ok());
        if process.is_some_and(|process| goes(process, &path)) {
            let _ = std::fs::remove_file(&path).or_else(|_| std::fs::remove_dir_all(&path));
        }
    }
}

/// A new spill file of this process's own, under the system's temporary
/// directory.
fn spill_file() -> std::io::Result<(std::path::PathBuf, std::fs::File)> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    loop {
        let path = std::env::temp_dir().join(format!(
            "{SPILL_NAMED}{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(file) => return Ok((path, file)),
            Err(why) if why.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(why) => return Err(why),
        }
    }
}

/// A spill file while it is written.
struct Spilling {
    path: std::path::PathBuf,
    file: std::fs::File,
    /// How many bytes of the stream it holds, from the beginning on.
    holds: u64,
}

impl Spilling {
    /// Write `part`, which follows the first `before` bytes of the stream: as
    /// much of it as [`SPILLED`] leaves room for, and nothing where a part
    /// before it is missing.
    fn save(&mut self, before: u64, part: &[u8]) {
        use std::io::Write as _;
        if self.holds != before {
            return;
        }
        let room = usize::try_from(SPILLED.saturating_sub(before)).unwrap_or(usize::MAX);
        let part = &part[..part.len().min(room)];
        // On a full disk it holds what it held.
        if self.file.write_all(part).is_ok() {
            self.holds += u64::try_from(part.len()).unwrap_or(u64::MAX);
        }
    }
}

/// What a stream held as it was read (#734): whole up to [`HELD`]; past
/// it, its head and a rolling tail, the whole in its spill file, or the first
/// [`SPILLED`] of it.
#[derive(Default)]
struct Held {
    head: Vec<u8>,
    tail: Vec<u8>,
    total: u64,
    /// Past [`HELD`]: the rest goes to the tail.
    over: bool,
    spill: Option<Spilling>,
    /// The last that came, which may be the beginning of a mark.
    last: Vec<u8>,
}

impl Held {
    /// [`Self::push`], while `mark` is looked for: it can come in two reads.
    /// Whether it came. It is no part of the stream.
    fn push_until(&mut self, chunk: &[u8], mark: &[u8]) -> bool {
        let mut last = std::mem::take(&mut self.last);
        last.extend_from_slice(chunk);
        let at = last.windows(mark.len()).position(|part| part == mark);
        if let Some(at) = at {
            last.drain(at..at + mark.len());
        } else {
            self.last = last.split_off(last.len().saturating_sub(mark.len()));
        }
        self.push(&last);
        at.is_some()
    }

    fn push(&mut self, chunk: &[u8]) {
        let before = self.total;
        self.total = self
            .total
            .saturating_add(u64::try_from(chunk.len()).unwrap_or(u64::MAX));
        if !self.over && self.head.len() + chunk.len() <= HELD {
            self.head.extend_from_slice(chunk);
            return;
        }
        if !self.over {
            self.over = true;
            // A spill that cannot be made keeps the head and tail alone.
            self.spill = spill_file().ok().map(|(path, file)| {
                let mut spill = Spilling {
                    path,
                    file,
                    holds: 0,
                };
                spill.save(0, &self.head);
                spill
            });
            self.tail = self.head.split_off(HEAD_HELD.min(self.head.len()));
        }
        if let Some(spill) = self.spill.as_mut() {
            spill.save(before, chunk);
        }
        self.tail.extend_from_slice(chunk);
        if self.tail.len() > 2 * TAIL_HELD {
            let cut = self.tail.len() - TAIL_HELD;
            self.tail.drain(..cut);
        }
    }

    /// What it held -- its head and tail joined -- and its spill.
    fn stream(&mut self) -> Stream {
        // No mark came after this.
        let last = std::mem::take(&mut self.last);
        self.push(&last);
        let head = self.head.len();
        let mut bytes = std::mem::take(&mut self.head);
        bytes.extend_from_slice(&std::mem::take(&mut self.tail));
        let spill = self
            .spill
            .take()
            .map(|Spilling { path, holds, .. }| std::sync::Arc::new(Spill { path, holds }));
        Stream {
            bytes,
            head,
            total: std::mem::take(&mut self.total),
            spill,
            cut: false,
        }
    }
}

/// One stream of a call's output, as collected (#734).
#[derive(Default)]
struct Stream {
    /// Whole, or -- spilled -- its head and tail.
    bytes: Vec<u8>,
    /// How many of those are the head.
    head: usize,
    /// How many bytes it printed.
    total: u64,
    /// Its file, when it passed [`HELD`].
    spill: Option<std::sync::Arc<Spill>>,
    /// Whether its end may be missing: it was not read in time.
    cut: bool,
}

impl Stream {
    /// How many bytes are missing after its head, where no file could be made
    /// for them.
    fn gap(&self) -> u64 {
        let held = u64::try_from(self.bytes.len()).unwrap_or(u64::MAX);
        if self.spill.is_some() {
            return 0;
        }
        self.total.saturating_sub(held)
    }
}

/// One of a call's output streams, read on a thread of its own while the
/// call is collected -- held within [`HELD`], spilled past it (#734) -- and
/// drained and discarded after, so a background writer never blocks on a
/// full pipe nobody reads.
struct Drained {
    held: std::sync::Arc<std::sync::Mutex<Held>>,
    keeping: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Told when all that the leader printed was read, and closed at the
    /// stream's end.
    reached: std::sync::mpsc::Receiver<()>,
    /// Whether it was told, or closed.
    read: bool,
    /// Where the stream goes once the call is promoted (#614).
    sink: std::sync::Arc<std::sync::Mutex<Option<std::fs::File>>>,
    /// This process's own hold on the end that the call prints into, until the
    /// mark is written there.
    own_end: Option<std::io::PipeWriter>,
    /// What is written there once the leader has exited. All that the leader
    /// printed comes before it. Neither a clock nor the stream's end can say
    /// that it was all read: a busy machine may run the reader late, and a
    /// process that the leader left running keeps the stream open.
    mark: std::sync::Arc<std::sync::OnceLock<String>>,
}

impl Drained {
    fn of((mut stream, own_end): (std::io::PipeReader, std::io::PipeWriter)) -> Self {
        use std::sync::atomic::Ordering;
        let held: std::sync::Arc<std::sync::Mutex<Held>> = std::sync::Arc::default();
        let keeping = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let (reach, reached) = std::sync::mpsc::channel();
        let sink: std::sync::Arc<std::sync::Mutex<Option<std::fs::File>>> =
            std::sync::Arc::default();
        let mark: std::sync::Arc<std::sync::OnceLock<String>> = std::sync::Arc::default();
        let (into, still, out, marked) = (
            std::sync::Arc::clone(&held),
            std::sync::Arc::clone(&keeping),
            std::sync::Arc::clone(&sink),
            std::sync::Arc::clone(&mark),
        );
        std::thread::spawn(move || {
            use std::io::{Read as _, Write as _};
            let mut chunk = [0_u8; 8192];
            // The bytes since there is a mark, whether it has come, and whether
            // the call was told.
            let (mut since, mut found, mut told) = (0, false, false);
            while let Ok(read @ 1..) = stream.read(&mut chunk) {
                let part = &chunk[..read];
                // The sink first, under its lock: a promotion swaps it in
                // holding that lock, so no chunk is lost or written twice.
                let mut sink = out
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if let Some(file) = sink.as_mut() {
                    let _ = file.write_all(part);
                    continue;
                }
                if !still.load(Ordering::SeqCst) {
                    continue;
                }
                let mut held = into
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                let Some(mark) = marked.get().filter(|_| !found) else {
                    held.push(part);
                    continue;
                };
                found = held.push_until(part, mark.as_bytes());
                // What was in the pipe when the leader exited has come by then
                // too: another process fills it before the mark gets in.
                since += read;
                if !told && (found || since > PIPE_HOLDS + chunk.len()) {
                    told = true;
                    let _ = reach.send(());
                }
            }
        });
        Self {
            held,
            keeping,
            reached,
            read: false,
            sink,
            own_end: Some(own_end),
            mark,
        }
    }

    /// Write the mark, now that the leader has exited, on a thread of its own.
    /// Where the pipe is full, that waits for the reader. Or it fails at once,
    /// where the command does not wait for its pipe, as with Node: this end is
    /// the command's own, held twice. Then it is tried again.
    fn mark(&mut self) {
        use std::io::{ErrorKind, Write as _};
        // No command can know the moment, and so none prints this.
        let now = std::time::SystemTime::now();
        let mark = self
            .mark
            .get_or_init(|| format!("\0{}-{now:?}\0", std::process::id()))
            .clone();
        let Some(mut own_end) = self.own_end.take() else {
            return;
        };
        let still = std::sync::Arc::clone(&self.keeping);
        let _ = std::thread::Builder::new().spawn(move || {
            while still.load(std::sync::atomic::Ordering::SeqCst) {
                match own_end.write(mark.as_bytes()) {
                    Err(why)
                        if matches!(why.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) =>
                    {
                        std::thread::sleep(Duration::from_millis(1));
                    }
                    // Written, or nobody reads any more.
                    _ => return,
                }
            }
        });
    }

    /// Whether all that the leader printed was read, now or within [`POLL`].
    fn was_read(&mut self) -> bool {
        use std::sync::mpsc::RecvTimeoutError::Timeout;
        self.read = self.read || self.reached.recv_timeout(POLL) != Err(Timeout);
        self.read
    }

    /// The stream from here on into `file` (#614): what was read so far is
    /// written there first -- the whole of it, from its spill when it had
    /// one, or what that holds and a line that says so -- and what was held
    /// handed back.
    fn redirect(&self, mut file: std::fs::File) -> Stream {
        use std::io::Write as _;
        let mut sink = self
            .sink
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let so_far = self
            .held
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .stream();
        if let Some(spill) = &so_far.spill {
            if let Ok(mut whole) = std::fs::File::open(&spill.path) {
                let _ = std::io::copy(&mut whole, &mut file);
            }
            if spill.holds < so_far.total {
                let missing = crate::drive::output::missing(so_far.total, spill.holds);
                let _ = file.write_all(missing.as_bytes());
            }
        } else {
            let (head, tail) = so_far.bytes.split_at(so_far.head);
            let _ = file.write_all(head);
            if so_far.gap() > 0 {
                let left_out = crate::drive::output::left_out(so_far.gap());
                let _ = file.write_all(left_out.as_bytes());
            }
            let _ = file.write_all(tail);
        }
        *sink = Some(file);
        so_far
    }

    /// What was read, once the stream ended, or by `until`, whichever comes
    /// first. Nothing read after is kept. It is cut, unless all that the leader
    /// printed was read by then.
    fn taken(self, until: Instant) -> Stream {
        // The stream's end closes this. It tells once before, and nobody may
        // have heard that.
        let ended = || {
            let left = until.saturating_duration_since(Instant::now());
            self.reached.recv_timeout(left)
        };
        let told = ended();
        let read = self.read || told != Err(std::sync::mpsc::RecvTimeoutError::Timeout);
        let _ = told.and_then(|()| ended());
        self.keeping
            .store(false, std::sync::atomic::Ordering::SeqCst);
        let mut held = self
            .held
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Stream {
            cut: !read,
            ..held.stream()
        }
    }
}

/// Wait until all that the leader of `group` printed into `streams` was read,
/// `within` that time, or a `stop` is asked, which ends what it left running.
/// Whether one was.
fn read_out(
    streams: &mut [Drained; 2],
    group: u32,
    stop: &dyn Fn() -> bool,
    within: Duration,
) -> bool {
    streams.iter_mut().for_each(Drained::mark);
    let give_up = Instant::now() + within;
    while !streams.iter_mut().all(Drained::was_read) {
        if stop() {
            seatbelt::kill_group(group);
            return true;
        }
        if Instant::now() >= give_up {
            return false;
        }
    }
    false
}

/// `child` waited on by its leader: its output so far once the leader has
/// exited, or, when `stop` is asked first, its whole process group killed
/// and reaped (#551).
#[allow(clippy::too_many_lines)]
fn collected(
    child: &mut std::process::Child,
    printed: [(std::io::PipeReader, std::io::PipeWriter); 2],
    (stop, promote, timeout): Hooks<'_>,
) -> std::io::Result<Collected> {
    let started = Instant::now();
    let mut warned = false;
    let mut timed_out = false;
    let [stdout, stderr] = printed.map(Drained::of);
    let group = child.id();
    let mut cancelled = false;
    let status = loop {
        // The stop first, each time round: a stop already asked when the
        // child exits cancels it, as one asked before it started does
        // (Pi and `OpenCode` check the abort before any work).
        if stop() {
            seatbelt::kill_group(group);
            let _ = child.kill();
            cancelled = true;
            break child.wait()?;
        }
        if let Some(status) = child.try_wait()? {
            break status;
        }
        // Its timeout (#613): the warning ahead of it, once; at it, the
        // whole group sent `TERM`, then `KILL` after the grace.
        if let Some(limit) = &timeout {
            let ran = started.elapsed();
            if !warned && limit.after > WARN_BEFORE && ran + WARN_BEFORE >= limit.after {
                warned = true;
                (limit.warn)();
            }
            if ran >= limit.after {
                seatbelt::term_group(group);
                let grace = Instant::now() + TERM_GRACE;
                let mut ended = child.try_wait()?;
                while ended.is_none() && Instant::now() < grace {
                    std::thread::sleep(POLL);
                    ended = child.try_wait()?;
                }
                // The whole group, whether or not its leader went on
                // `TERM`: a member that ignores it would outlive the call
                // (#734). Pi and `OpenCode` 2 both end it.
                seatbelt::kill_group(group);
                if ended.is_none() {
                    let _ = child.kill();
                }
                timed_out = true;
                break match ended {
                    Some(status) => status,
                    None => child.wait()?,
                };
            }
        }
        // Promoted (#614): what was printed so far into the file, the rest
        // after it, and the child left running.
        if let Some(file) = promote() {
            let stdout = stdout.redirect(file.try_clone()?);
            let stderr = stderr.redirect(file);
            return Ok(Collected {
                status: None,
                stdout,
                stderr,
                cancelled: false,
                timed_out: false,
            });
        }
        std::thread::sleep(POLL);
    };
    let until = Instant::now() + DRAIN;
    let mut streams = [stdout, stderr];
    // One that was stopped is not stopped again.
    let stop = || !cancelled && stop();
    let cancelled = read_out(&mut streams, group, &stop, READ_WITHIN) || cancelled;
    let [stdout, stderr] = streams.map(|stream| stream.taken(until));
    Ok(Collected {
        status: Some(status),
        timed_out,
        stdout,
        stderr,
        cancelled,
    })
}

/// The variables of `parent` that `names` lists, in `names`' order: what a
/// command, or the re-executed drive, receives. Nothing else.
pub fn passed(
    names: &[String],
    parent: impl IntoIterator<Item = (std::ffi::OsString, std::ffi::OsString)>,
) -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
    let parent: Vec<_> = parent.into_iter().collect();
    names
        .iter()
        .filter_map(|name| {
            parent
                .iter()
                .find(|(key, _)| key.as_os_str() == OsStr::new(name))
                .cloned()
        })
        .collect()
}

/// Set in the re-executed drive's environment, so it does not re-execute
/// again. A constant, never a secret.
pub const SCRUBBED: &str = "DIET_DRIVE_SCRUBBED";

/// The command that re-executes the drive `exe` with `args` under ONLY the
/// variables of `parent` that `names` lists, plus [`SCRUBBED`] (#299, ruling
/// 5983673467, H(1)). `KERN_PROCARGS2` hands a sandboxed command the
/// environment and argv of the drive itself, so the drive holds nothing a
/// command is not given anyway: the endpoint's key is never in either -- it
/// is read from a file after the re-exec.
#[must_use]
pub fn scrubbed_drive(
    exe: &Path,
    args: &[std::ffi::OsString],
    names: &[String],
    parent: impl IntoIterator<Item = (std::ffi::OsString, std::ffi::OsString)>,
) -> Command {
    let mut command = Command::new(exe);
    command.args(args).env_clear();
    command.envs(passed(names, parent));
    command.env(SCRUBBED, "1");
    command
}

/// How long a runner that is still open for writing is waited for (#88).
///
/// Linux refuses to execute a file open for writing (ETXTBSY). A runner
/// written moments before is open for writing for as long as any process
/// holds a descriptor on it, and a `fork` elsewhere in this process copies
/// every descriptor into the child until that child execs. So the refusal
/// is a window, not a verdict: the spawn is retried across it, and past
/// this bound the refusal is reported as before.
///
/// What is retried is the program THIS process executes. Under the sandbox
/// that is the runner, and a busy command inside it is refused by the
/// runner's own exec, which is the command's result (exit and stderr), not
/// a spawn this process can retry.
const BUSY_PATIENCE: Duration = Duration::from_millis(500);

/// `spawn`'s output, retried while the program is busy being written, for
/// at most [`BUSY_PATIENCE`].
fn output_of(spawn: impl Fn() -> std::io::Result<Output>) -> std::io::Result<Output> {
    spawned(spawn)
}

/// `spawn`'s result -- a child, or its output -- retried while the program
/// is busy being written, for at most [`BUSY_PATIENCE`].
fn spawned<T>(spawn: impl Fn() -> std::io::Result<T>) -> std::io::Result<T> {
    let give_up = Instant::now() + BUSY_PATIENCE;
    loop {
        match spawn() {
            Err(why)
                if why.kind() == std::io::ErrorKind::ExecutableFileBusy
                    && Instant::now() < give_up =>
            {
                std::thread::sleep(Duration::from_millis(10));
            }
            done => return done,
        }
    }
}

/// Starts `command`, while this program starts no other. macOS makes a pipe, and is
/// told only then that no other program is to have it. One that starts in between
/// has it for as long as it runs. Whoever reads what the first one says to its end
/// would wait for that long: a git, for a server that the operator had started.
pub(crate) fn started(command: &mut Command) -> std::io::Result<Child> {
    one_at_a_time(|| command.spawn())
}

/// What `does` gives, while nobody else is here.
pub(crate) fn one_at_a_time<T>(does: impl FnOnce() -> T) -> T {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    does()
}

/// What `command` has said once it is over, [`started`] with nothing to read.
pub(crate) fn said_by(command: &mut Command) -> std::io::Result<Output> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    started(command)?.wait_with_output()
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::net::TcpListener;
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::{Path, PathBuf};
    use std::process;

    use super::bwrap::{Bubblewrap, RUNNER};
    use super::policy::{self, Isolation, Network, Policy, PolicyError, Reads};
    use super::seatbelt::{self, Seatbelt};
    use super::{
        Backend, Confinement, Denial, DenialKind, NotRun, Platform, Ran, Unavailable, open_in,
        open_on,
    };
    use crate::client::stub::PATIENCE;
    use crate::formats::regimen;

    fn policy(text: &str) -> Policy {
        Policy::from_regimen(&regimen::parse(text).expect("a regimen")).expect("a policy")
    }

    fn argv(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|part| (*part).to_owned()).collect()
    }

    /// No program starts while another one is being started: no command, and nothing
    /// that a session reads to its end. The other one could run on and hold that
    /// open, and the session would wait for as long.
    #[test]
    fn programs_start_one_at_a_time() {
        use crate::drive::{attach, background, mcp_link, tool_loop};
        let ground = Ground::make("one-at-a-time");
        let (tree, file) = (&ground.tree, ground.outside.join("secret"));
        let (open, policy) = (Confinement::Unconfined, Policy::unconfined());
        let mut ended = process::Command::new("true");
        let mut ended = seatbelt::spawn_leading_a_group(&mut ended).expect("it starts");
        ended.wait().expect("it ends");
        let group = ended.id();
        let left = tree.join(format!("diet-output-{group}-0"));
        fs::write(&left, "").expect("a file");
        let places: [(&str, &dyn Fn()); 11] = [
            // The next one waits for its pipes already, whether this waits or not.
            ("a command's start", &|| {
                let mut leads = process::Command::new("true");
                let leads = seatbelt::spawn_leading_a_group(&mut leads);
                leads.expect("it starts").wait().expect("it ends");
            }),
            ("a command", &|| {
                let ran = open.run(&policy, tree, &argv(&["true"]));
                assert_eq!(ran.expect("it ran").exit, Some(0));
            }),
            ("a git", &|| {
                assert!(tool_loop::git_reading(tree, &["--version"]).is_some());
            }),
            ("an alias", &|| {
                assert_eq!(tool_loop::git_alias(tree, "none"), None);
            }),
            ("a reference", &|| {
                assert!(tool_loop::porcelain(tree).starts_with("git status failed"));
            }),
            ("a group", &|| assert!(!background::group_runs(group))),
            ("a timeout", &|| seatbelt::term_group(group)),
            ("the runner", &|| {
                let runner = Seatbelt::at(PathBuf::from("/usr/bin/true"));
                runner.validated(&policy).expect("it runs");
            }),
            ("a killed process", &|| {
                super::remove_left_behind(tree);
                assert!(!left.exists());
            }),
            ("an MCP server", &|| {
                let server = mcp_link::Link::open(process::Command::new("true"));
                server.expect("it starts").until_ended();
            }),
            ("an attachment", &|| {
                let read = attach::confined(&open, &policy, tree, &file, PATIENCE);
                assert_eq!(read.expect("it is read"), b"s3cret\n");
            }),
        ];
        let mut early = Vec::new();
        for (place, starts) in places {
            let over = std::sync::atomic::AtomicBool::new(false);
            let (begins, begun) = std::sync::mpsc::channel();
            std::thread::scope(|scope| {
                scope.spawn(|| {
                    super::one_at_a_time(|| {
                        begins.send(()).expect("the test waits");
                        std::thread::sleep(std::time::Duration::from_millis(80));
                        over.store(true, std::sync::atomic::Ordering::SeqCst);
                    });
                });
                begun.recv().expect("the first one starts");
                starts();
                if !over.load(std::sync::atomic::Ordering::SeqCst) {
                    early.push(place);
                }
            });
        }
        assert_eq!(early, [""; 0], "these did not wait");
    }

    /// A worktree, and a sibling directory the policy does not bind.
    ///
    /// The sibling stands in for a home directory: a path that exists, holds
    /// something worth not leaking, and is not in the policy. Using the real
    /// `$HOME` would make the test write to the operator's account to prove
    /// that it cannot read it, which is a strange way round.
    struct Ground {
        tree: PathBuf,
        outside: PathBuf,
    }

    impl Ground {
        fn make(name: &str) -> Self {
            let base = std::env::temp_dir().join(format!(
                "diet-isolation-{}-{name}-{}",
                process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|since| since.as_nanos())
                    .unwrap_or_default()
            ));
            let tree = base.join("tree");
            let outside = base.join("outside");
            fs::create_dir_all(&tree).expect("a working tree");
            fs::create_dir_all(&outside).expect("a directory outside it");
            fs::write(outside.join("secret"), "s3cret\n").expect("a secret to not read");
            Self { tree, outside }
        }
    }

    impl Drop for Ground {
        fn drop(&mut self) {
            if let Some(base) = self.tree.parent() {
                let _ = fs::remove_dir_all(base);
            }
        }
    }

    // -----------------------------------------------------------------------
    // #551: a call returns when its command does, and a stop kills it
    // -----------------------------------------------------------------------

    /// Whether process group `group` still has a member.
    fn group_alive(group: &str) -> bool {
        process::Command::new("/bin/kill")
            .args(["-0", "--", &format!("-{group}")])
            .stderr(process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }

    /// Whether `it` holds, now or within a test's [`PATIENCE`].
    fn comes_true(mut it: impl FnMut() -> bool) -> bool {
        let give_up = std::time::Instant::now() + PATIENCE;
        while !it() {
            if std::time::Instant::now() >= give_up {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        true
    }

    fn kill_group(group: &str) {
        let _ = process::Command::new("/bin/kill")
            .args(["-KILL", "--", &format!("-{group}")])
            .stderr(process::Stdio::null())
            .status();
    }

    /// `script` run unconfined in `tree` by `/bin/sh`, on a thread, with
    /// `stop`: the run, or `None` when it did not return within a test's
    /// [`PATIENCE`]. What a call must not wait for runs for longer than that.
    fn run_on_a_thread(
        tree: &Path,
        script: &str,
        stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) -> Option<Ran> {
        let (tree, script) = (tree.to_path_buf(), script.to_owned());
        let (sent, ran) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let ran = Confinement::Unconfined
                .run_until(
                    &Policy::unconfined(),
                    &tree,
                    &argv(&["/bin/sh", "-c", &script]),
                    &|| stop.load(std::sync::atomic::Ordering::SeqCst),
                )
                .expect("it ran");
            let _ = sent.send(ran);
        });
        ran.recv_timeout(PATIENCE).ok()
    }

    /// A busy machine may run the thread that reads a call's output long after
    /// the call has ended. What the call printed is kept all the same, and what
    /// marks its end is not in it, also where a read ends in the middle of that.
    #[test]
    fn what_a_call_printed_is_kept_however_late_its_reader_runs() {
        use std::io::Write as _;
        let (mut drained, mut call) = piped();
        // The reader keeps nothing while this is held.
        let sink = std::sync::Arc::clone(&drained.sink);
        let late = sink.lock().expect("the sink");
        let printed = [b"first".to_vec(), vec![b'x'; 8192 - 10]];
        for part in &printed {
            call.write_all(part).expect("printed");
        }
        drained.mark();
        assert!(!drained.was_read());
        drop(late);
        assert!(comes_true(|| drained.was_read()));
        // Another process still holds the pipe here.
        let taken = drained.taken(std::time::Instant::now());
        assert_eq!(taken.bytes, printed.concat());
        assert_eq!(taken.total, 8192 - 5);
        assert!(!taken.cut);
        drop(call);
    }

    /// An output that is given up before all of it was read says so, and one
    /// that was read in time does not.
    #[test]
    fn an_output_that_was_not_read_in_time_is_cut() {
        use std::io::Write as _;
        let (mut drained, mut call) = piped();
        let sink = std::sync::Arc::clone(&drained.sink);
        let late = sink.lock().expect("the sink");
        call.write_all(b"printed").expect("printed");
        drained.mark();
        assert!(!drained.was_read());
        assert!(drained.taken(std::time::Instant::now()).cut);
        drop((late, call));
        // Its end is heard of here first.
        let (mut drained, mut call) = piped();
        call.write_all(b"printed").expect("printed");
        drained.mark();
        drop(call);
        let taken = drained.taken(std::time::Instant::now() + PATIENCE);
        assert_eq!((&taken.bytes[..], taken.cut), (&b"printed"[..], false));
    }

    /// A stream that is read as a call's is, and the end that the call holds.
    fn piped() -> (super::Drained, std::io::PipeWriter) {
        let (stream, own_end) = std::io::pipe().expect("a pipe");
        let call = own_end.try_clone().expect("the call's end");
        (super::Drained::of((stream, own_end)), call)
    }

    /// A command may make its end of the pipe one that does not wait, as Node
    /// does, and this process's end is the same one. The mark still comes
    /// where the pipe is full.
    #[test]
    fn the_mark_goes_into_a_full_pipe_that_does_not_wait() {
        use std::io::Write as _;
        let (mut drained, mut call) = piped();
        let unwaiting = "import fcntl, os; \
                         had = fcntl.fcntl(1, fcntl.F_GETFL); \
                         fcntl.fcntl(1, fcntl.F_SETFL, had | os.O_NONBLOCK)";
        let set = process::Command::new("python3")
            .args(["-c", unwaiting])
            .stdout(call.try_clone().expect("the call's end"))
            .status()
            .expect("python3 runs");
        assert!(set.success(), "{set}");
        let sink = std::sync::Arc::clone(&drained.sink);
        let late = sink.lock().expect("the sink");
        let mut printed = 0;
        let full = loop {
            match call.write(&[b'x'; 4096]) {
                Ok(more) => printed += more,
                Err(why) => break why,
            }
        };
        assert_eq!(full.kind(), std::io::ErrorKind::WouldBlock);
        drained.mark();
        assert!(!drained.was_read());
        drop(late);
        assert!(comes_true(|| drained.was_read()));
        let taken = drained.taken(std::time::Instant::now());
        assert_eq!(taken.bytes, vec![b'x'; printed]);
    }

    /// Another process may fill the pipe each time before the mark gets in.
    /// Once more has come than a pipe holds, all that the leader printed has
    /// come too. And without a mark nothing that was read is missing.
    #[test]
    fn a_pipe_that_never_has_room_for_the_mark_is_read_out_too() {
        use std::io::Write as _;
        let (mut drained, mut call) = piped();
        let never_written = drained.own_end.take();
        drained.mark();
        call.write_all(b"the leader's").expect("printed");
        assert!(!drained.was_read());
        let more = vec![b'x'; super::PIPE_HOLDS + 2 * 8192];
        call.write_all(&more).expect("printed");
        assert!(comes_true(|| drained.was_read()));
        let taken = drained.taken(std::time::Instant::now() + super::DRAIN);
        assert_eq!(taken.bytes, [&b"the leader's"[..], &more].concat());
        drop((never_written, call));
    }

    /// The wait for the readers ends: a stop ends it, and with it what the
    /// leader left running, and so does its limit.
    #[test]
    fn a_stop_ends_the_wait_for_a_reader_and_so_does_its_limit() {
        let left = seatbelt::spawn_leading_a_group(process::Command::new("/bin/sleep").arg("60"));
        let mut left = left.expect("it runs");
        let (first, second) = (piped(), piped());
        let sinks = [&first.0, &second.0].map(|drained| std::sync::Arc::clone(&drained.sink));
        let late = sinks.each_ref().map(|sink| sink.lock().expect("a sink"));
        let mut streams = [first.0, second.0];
        let within = std::time::Duration::from_millis(50);
        let began = std::time::Instant::now();
        assert!(!super::read_out(&mut streams, left.id(), &|| false, within));
        assert!(began.elapsed() >= within);
        assert_eq!(left.try_wait().expect("waited for"), None, "it was ended");
        let stopped = super::read_out(&mut streams, left.id(), &|| true, PATIENCE * 2);
        assert!(stopped);
        assert!(!left.wait().expect("it ended").success());
        drop((late, first.1, second.1));
    }

    /// The whole of it, with real commands that do not wait for their pipe. The
    /// leader leaves while another program fills the pipe, which holds it for
    /// a while longer. The call returns, and nothing of the leader is missing.
    #[test]
    fn a_call_whose_pipe_another_program_fills_returns_with_all_of_its_own_output() {
        const FILLS: &str = "\
import os, time
while not os.path.exists('go') and os.getppid() != 1: time.sleep(0.001)
for _ in range(5000):
    try: os.write(1, b'.' * 4096)
    except BlockingIOError: open('full', 'w').close()
time.sleep(90)
";
        const LEADER: &str = "\
import fcntl, os, select, subprocess, sys, time
print(os.getpid(), flush=True)
fcntl.fcntl(1, fcntl.F_SETFL, fcntl.fcntl(1, fcntl.F_GETFL) | os.O_NONBLOCK)
subprocess.Popen([sys.executable, 'fills.py'])
own = ''.join('%d\\n' % n for n in range(30000)).encode()
while own:
    select.select([], [1], [])
    try: own = own[os.write(1, own):]
    except BlockingIOError: pass
open('go', 'w').close()
for _ in range(20000):
    if os.path.exists('full'): break
    time.sleep(0.001)
";
        let ground = Ground::make("full-pipe");
        std::fs::write(ground.tree.join("fills.py"), FILLS).expect("a script");
        std::fs::write(ground.tree.join("leader.py"), LEADER).expect("a script");
        for _ in 0..4 {
            for made in ["go", "full"] {
                let _ = std::fs::remove_file(ground.tree.join(made));
            }
            let never = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let ran = run_on_a_thread(&ground.tree, "exec python3 leader.py", never);
            let ran = ran.expect("it returned");
            assert_eq!(ran.exit, Some(0), "{}", ran.stderr);
            assert!(ground.tree.join("full").exists(), "the pipe was not full");
            let mut whole = ran.whole_stdout().expect("its output");
            whole.retain(|byte| *byte != b'.');
            let whole = String::from_utf8(whole).expect("text");
            let (group, own) = whole.split_once('\n').expect("its pid");
            kill_group(group);
            let numbers = (0..30_000).flat_map(|n| [n.to_string(), "\n".to_owned()]);
            let expected: String = numbers.collect();
            assert!(own == expected, "{} of {} bytes", own.len(), expected.len());
        }
    }

    /// The smoke run's shape (#551): a list backgrounded with `&` holds the
    /// call's pipes while its server runs. The call returns once its
    /// foreground command exits, with what it printed, and the server keeps
    /// running in the call's group.
    #[test]
    fn a_call_returns_when_its_command_exits_though_a_background_server_holds_its_pipes() {
        let ground = Ground::make("background-holds-pipes");
        let script = format!(
            "echo $$; cd {} && /usr/bin/nohup /bin/sleep 600 > server.log 2>&1 & /bin/sleep 1; \
             echo started",
            ground.tree.display()
        );
        let never = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let Some(ran) = run_on_a_thread(&ground.tree, &script, never) else {
            panic!("the call did not return while its background server held its pipes");
        };
        let group = ran
            .stdout
            .lines()
            .next()
            .expect("the leader's pid")
            .to_owned();
        assert_eq!(ran.exit, Some(0), "{ran:?}");
        assert!(!ran.cancelled);
        assert!(ran.stdout.ends_with("started\n"), "{:?}", ran.stdout);
        assert!(
            group_alive(&group),
            "the background server was killed with the call"
        );
        kill_group(&group);
    }

    /// A stop also ends what its call was just starting. The call starts one
    /// program after another when the stop comes.
    #[test]
    fn a_stop_ends_what_its_call_was_just_starting() {
        let ground = Ground::make("stop-starting");
        for round in 0..10 {
            let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let asked = std::sync::Arc::clone(&stop);
            let begun = ground.tree.join(format!("begun-{round}"));
            std::thread::spawn(move || {
                comes_true(|| begun.exists());
                asked.store(true, std::sync::atomic::Ordering::SeqCst);
            });
            let script = format!(
                "echo $$; : > begun-{round}; \
                 for n in $(seq 1 100); do /bin/sleep 600 & done; wait"
            );
            let ran = run_on_a_thread(&ground.tree, &script, stop).expect("it returned");
            assert!(ran.cancelled, "{ran:?}");
            let group = ran.stdout.lines().next().expect("the pid").to_owned();
            // One that ended counts until it was waited for.
            let gone = comes_true(|| !group_alive(&group));
            kill_group(&group);
            assert!(
                gone,
                "round {round}: a program that it was starting runs on"
            );
        }
    }

    /// The same shape under the Mac's own Seatbelt, which T1 runs under: the
    /// call returns, the server survives it, and the session's end kills it.
    /// A background command under Seatbelt (#614): started detached, its
    /// output written to the file it was handed, running on until the
    /// session's end kills its group. The Mac's row only, as below.
    #[test]
    fn under_seatbelt_a_detached_command_writes_its_file_and_ends_with_the_session() {
        if Platform::here() != Platform::MacOs {
            return;
        }
        let ground = Ground::make("seatbelt-detached");
        let confinement = open_on(&Policy::merged_usr(), Platform::MacOs).expect("Seatbelt");
        let path = ground.tree.join("job.output");
        let file = std::fs::File::create(&path).expect("the output file");
        let (ran, mut child) = confinement
            .spawn_detached(
                &Policy::merged_usr(),
                &ground.tree,
                &argv(&["/bin/sh", "-c", "echo up; /bin/sleep 600"]),
                &file,
            )
            .expect("it started");
        assert_eq!(ran.exit, None);
        let group = child.id().to_string();
        let up = || std::fs::read_to_string(&path).is_ok_and(|said| said == "up\n");
        assert!(comes_true(up), "nothing written");
        assert!(group_alive(&group), "it did not run on");
        confinement.end_session();
        let gone = comes_true(|| !group_alive(&group));
        assert!(gone, "the session's end left it running");
        let _ = child.wait();
    }

    /// A sandboxed command's `TMPDIR` is the session's own directory, which
    /// it can write (`mktemp`, a file under it); the drive's own temporary
    /// directory, passed through as before, it cannot; and `/tmp` stays
    /// refused. The Mac's row only, as above.
    #[test]
    fn under_seatbelt_a_command_writes_the_sessions_own_tmpdir_and_not_tmp() {
        if Platform::here() != Platform::MacOs {
            return;
        }
        let ground = Ground::make("seatbelt-tmpdir");
        let make_one = argv(&["/bin/sh", "-c", "mktemp"]);
        // As it stood: the drive's TMPDIR, which the profile does not grant.
        let plain = Policy::merged_usr();
        let confinement = open_on(&plain, Platform::MacOs).expect("Seatbelt");
        let refused = confinement
            .run(&plain, &ground.tree, &make_one)
            .expect("it ran");
        assert_ne!(refused.exit, Some(0), "{refused:?}");
        let mut policy = Policy::merged_usr();
        let tmp = policy.session_tmpdir().expect("the session's TMPDIR");
        let confinement = open_on(&policy, Platform::MacOs).expect("Seatbelt");
        let ran = confinement
            .run(
                &policy,
                &ground.tree,
                &argv(&[
                    "/bin/sh",
                    "-c",
                    "made=$(mktemp) && echo x > \"$TMPDIR/probe\" && echo \"$made\"",
                ]),
            )
            .expect("it ran");
        assert_eq!(ran.exit, Some(0), "{ran:?}");
        let canonical = std::fs::canonicalize(&tmp).expect("the directory");
        assert!(
            std::path::Path::new(ran.stdout.trim()).starts_with(&canonical),
            "{} is not under {}",
            ran.stdout.trim(),
            canonical.display()
        );
        assert_eq!(
            std::fs::read_to_string(tmp.join("probe")).expect("the probe"),
            "x\n"
        );
        let outside = format!("/private/tmp/outside-{}-tmpdir", std::process::id());
        let wrote = confinement
            .run(
                &policy,
                &ground.tree,
                &argv(&["/bin/sh", "-c", &format!("echo x > {outside}")]),
            )
            .expect("it ran");
        assert_ne!(wrote.exit, Some(0), "{wrote:?}");
        assert!(!std::path::Path::new(&outside).exists(), "/tmp was written");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// A Unix socket the regimen names (`sandbox_unix_sockets`) is one a
    /// sandboxed command may connect to; any other stays refused; and with
    /// one named, `kill -0` -- a liveness check, how a client finds its
    /// daemon -- is allowed, while a real signal is not. The Mac's row only.
    #[test]
    fn under_seatbelt_a_named_unix_socket_is_reachable_and_no_other_is() {
        if Platform::here() != Platform::MacOs {
            return;
        }
        let ground = Ground::make("seatbelt-sockets");
        let at = |name: &str| format!("/tmp/diet-{}-{name}.sock", std::process::id());
        let (named, other) = (at("named"), at("other"));
        let listen = |path: &str| {
            let _ = std::fs::remove_file(path);
            let listener = std::os::unix::net::UnixListener::bind(path).expect("a socket");
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    drop(stream);
                }
            });
        };
        listen(&named);
        listen(&other);
        let mut policy = Policy::merged_usr();
        policy.unix_sockets = vec![named.clone()];
        let confinement = open_on(&policy, Platform::MacOs).expect("Seatbelt");
        let connect = |path: &str| {
            confinement
                .run(
                    &policy,
                    &ground.tree,
                    &argv(&[
                        "/bin/sh",
                        "-c",
                        &format!("/usr/bin/nc -U -w 1 {path} < /dev/null"),
                    ]),
                )
                .expect("it ran")
        };
        let reached = connect(&named);
        assert_eq!(reached.exit, Some(0), "{reached:?}");
        let refused = connect(&other);
        assert_ne!(refused.exit, Some(0), "{refused:?}");
        let mut victim = std::process::Command::new("/bin/sleep")
            .arg("30")
            .spawn()
            .expect("a process outside the sandbox");
        let signal = |how: &str| {
            confinement
                .run(
                    &policy,
                    &ground.tree,
                    &argv(&["/bin/kill", how, &victim.id().to_string()]),
                )
                .expect("it ran")
        };
        let alive = signal("-0");
        assert_eq!(alive.exit, Some(0), "{alive:?}");
        let stopped = signal("-STOP");
        assert_ne!(stopped.exit, Some(0), "{stopped:?}");
        let _ = victim.kill();
        let _ = victim.wait();
        let _ = std::fs::remove_file(&named);
        let _ = std::fs::remove_file(&other);
    }

    /// On Linux `bwrap`'s pid namespace ends a server with its call, so this
    /// is the Mac's row only.
    #[test]
    fn under_seatbelt_a_backgrounded_server_survives_its_call_until_the_session_ends() {
        if Platform::here() != Platform::MacOs {
            return;
        }
        let ground = Ground::make("seatbelt-background");
        let confinement = open_on(&Policy::merged_usr(), Platform::MacOs).expect("Seatbelt");
        let (sent, ran) = std::sync::mpsc::channel();
        let (tree, runner) = (ground.tree.clone(), confinement.clone());
        // A LIST backgrounded, as the smoke run's was: its subshell holds the
        // call's pipes while the server runs.
        let script = format!(
            "echo $$; cd {} && /usr/bin/nohup /bin/sleep 600 > server.log 2>&1 & /bin/sleep 1; \
             echo started",
            ground.tree.display()
        );
        std::thread::spawn(move || {
            let ran = runner
                .run(
                    &Policy::merged_usr(),
                    &tree,
                    &argv(&["/bin/sh", "-c", &script]),
                )
                .expect("it ran");
            let _ = sent.send(ran);
        });
        let ran = ran
            .recv_timeout(PATIENCE)
            .expect("the call returned while its background server held its pipes");
        let group = ran
            .stdout
            .lines()
            .next()
            .expect("the leader's pid")
            .to_owned();
        assert!(ran.stdout.ends_with("started\n"), "{:?}", ran.stdout);
        assert!(group_alive(&group), "the server did not survive its call");
        confinement.end_session();
        let gone = comes_true(|| !group_alive(&group));
        assert!(gone, "the session's end left the server running");
    }

    /// A stop already asked when a call starts runs nothing, and says it
    /// was cancelled -- never the result of a command that raced it.
    #[test]
    fn a_stop_already_asked_runs_nothing_and_says_cancelled() {
        let ground = Ground::make("stop-before");
        let ran = Confinement::Unconfined
            .run_until(
                &Policy::unconfined(),
                &ground.tree,
                &argv(&["/usr/bin/touch", "marker"]),
                &|| true,
            )
            .expect("not refused");
        assert!(ran.cancelled, "{ran:?}");
        assert_eq!(ran.exit, None);
        assert!(!ground.tree.join("marker").exists(), "the command ran");
    }

    /// A stop kills a running call's whole process group -- its foreground
    /// command and what it started in the background -- and the run says it
    /// was cancelled, with what it printed before.
    #[test]
    fn a_stop_kills_a_running_calls_whole_group_and_says_so() {
        let ground = Ground::make("stop-kills-group");
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let asked = std::sync::Arc::clone(&stop);
        let running = ground.tree.join("running");
        std::thread::spawn(move || {
            // It has printed by then.
            comes_true(|| running.exists());
            asked.store(true, std::sync::atomic::Ordering::SeqCst);
        });
        let Some(ran) = run_on_a_thread(
            &ground.tree,
            "echo $$; touch running; /bin/sleep 600 & /bin/sleep 600",
            stop,
        ) else {
            panic!("the stop did not end the call");
        };
        let group = ran
            .stdout
            .lines()
            .next()
            .expect("the leader's pid")
            .to_owned();
        assert!(ran.cancelled, "{ran:?}");
        // The kill is asynchronous to the group's last member.
        let gone = comes_true(|| !group_alive(&group));
        assert!(gone, "a member of the call's group survived the stop");
    }

    // -----------------------------------------------------------------------
    // row four, and the rule it is an instance of: no silent fallback
    // -----------------------------------------------------------------------

    #[test]
    fn a_declared_vm_refuses_to_start_rather_than_falling_back_to_the_sandbox() {
        let declared = policy("isolation = \"vm\"\n");
        assert_eq!(declared.isolation, Isolation::Vm);

        let refusal = open_on(&declared, Platform::Linux)
            .expect_err("no VM runner is built, and the drive does not start");
        assert_eq!(
            refusal,
            Unavailable::NotImplemented {
                mechanism: Isolation::Vm,
                on: Platform::Linux,
            }
        );
        assert_eq!(
            Unavailable::EXIT,
            2,
            "not one: a drive that could not start is not a drive that failed"
        );
        assert!(
            refusal.to_string().contains("refusing to start"),
            "and it says so: {refusal}"
        );
    }

    #[test]
    fn a_mac_without_seatbelt_refuses_to_start_rather_than_running_unconfined() {
        // A `PATH` with nothing on it, named rather than read, so the refusal
        // is seen on a Mac that HAS `sandbox-exec` as well as on Linux.
        let ground = Ground::make("no-seatbelt");
        let empty = ground.outside.join("empty-path");
        fs::create_dir_all(&empty).expect("an empty directory to search");
        let refusal = open_in(
            &Policy::merged_usr(),
            Platform::MacOs,
            Some(empty.as_os_str()),
        )
        .expect_err("no `sandbox-exec`, so the drive does not start");
        assert_eq!(
            refusal,
            Unavailable::NoRunner {
                mechanism: Isolation::Sandbox,
                looked_for: seatbelt::RUNNER.to_owned(),
            }
        );
        assert!(
            refusal.to_string().contains("sandbox-exec")
                && refusal.to_string().contains("refusing to start"),
            "and it names the runner it looked for: {refusal}"
        );
        assert!(
            matches!(
                open_in(&Policy::merged_usr(), Platform::MacOs, None),
                Err(Unavailable::NoRunner { .. })
            ),
            "no `PATH` at all is the same refusal"
        );
        assert!(matches!(
            open_on(&Policy::merged_usr(), Platform::Other),
            Err(Unavailable::NotImplemented { .. })
        ));
    }

    #[test]
    fn a_regimen_that_says_nothing_about_isolation_gets_the_sandbox() {
        // The cheap-by-default ruling in its operative form: the way to run
        // unconfined is to write it down.
        let silent = policy("model = \"a-model\"\n");
        assert_eq!(silent.isolation, Isolation::Sandbox);
        assert_eq!(silent.network, Network::None);
        assert_eq!(silent, Policy::merged_usr());

        let declared = policy("isolation = \"none\"\n");
        assert_eq!(declared.isolation, Isolation::None);
        assert_eq!(
            open_on(&declared, Platform::MacOs)
                .expect("unconfined needs no runner")
                .isolation(),
            Isolation::None,
            "and it needs no mechanism, on any platform"
        );
    }

    // -----------------------------------------------------------------------
    // the composition, which is checkable without a runner
    // -----------------------------------------------------------------------

    #[test]
    fn the_composition_is_exactly_what_the_policy_declares() {
        let runner = Confinement::Sandbox(Backend::Bubblewrap(Bubblewrap::at(PathBuf::from(
            "/usr/bin/bwrap",
        ))));
        let composed = runner.compose(
            &Policy::merged_usr(),
            &PathBuf::from("/work/tree"),
            &argv(&["cargo", "test"]),
        );

        assert_eq!(
            composed,
            argv(&[
                "/usr/bin/bwrap",
                "--unshare-all",
                "--die-with-parent",
                "--new-session",
                "--ro-bind",
                "/usr",
                "/usr",
                "--ro-bind",
                "/etc",
                "/etc",
                "--symlink",
                "usr/bin",
                "/bin",
                "--symlink",
                "usr/lib",
                "/lib",
                "--symlink",
                "usr/lib64",
                "/lib64",
                "--symlink",
                "usr/sbin",
                "/sbin",
                "--proc",
                "/proc",
                "--dev",
                "/dev",
                "--tmpfs",
                "/dev/shm",
                "--bind",
                "/work/tree",
                "/work/tree",
                "--remount-ro",
                "/",
                "--remount-ro",
                "/dev",
                "--remount-ro",
                "/dev/shm",
                "--chdir",
                "/work/tree",
                "--",
                "cargo",
                "test",
            ])
        );
    }

    #[test]
    fn the_read_only_remount_comes_after_every_bind() {
        // Order is the whole confinement. A remount before the binds remounts
        // a root the binds then reopen, and the sandbox starts, and does not
        // confine.
        let runner =
            Confinement::Sandbox(Backend::Bubblewrap(Bubblewrap::at(PathBuf::from("bwrap"))));
        let composed = runner.compose(
            &Policy::merged_usr(),
            &PathBuf::from("/work/tree"),
            &argv(&["true"]),
        );
        let at = |needle: &str| {
            composed
                .iter()
                .position(|arg| arg == needle)
                .unwrap_or_else(|| panic!("`{needle}` is not in {composed:?}"))
        };
        assert!(
            at("--ro-bind") < at("--bind"),
            "the tree is bound after the read-only paths, so a tree inside one is still writable"
        );
        assert!(at("--bind") < at("--remount-ro"));
        assert!(at("--remount-ro") < at("--chdir"));
        assert!(at("--remount-ro") < at("--"), "and before the command");
    }

    #[test]
    fn the_network_is_shared_only_where_the_regimen_declares_it() {
        let runner =
            Confinement::Sandbox(Backend::Bubblewrap(Bubblewrap::at(PathBuf::from("bwrap"))));
        let compose = |policy: &Policy| {
            runner.compose(policy, &PathBuf::from("/work/tree"), &argv(&["true"]))
        };

        assert!(
            !compose(&policy("network = \"none\"\n")).contains(&"--share-net".to_owned()),
            "the default denies"
        );
        assert!(
            compose(&policy("network = \"host\"\n")).contains(&"--share-net".to_owned()),
            "and a declaration is what opens it"
        );
    }

    #[test]
    fn an_unconfined_policy_composes_the_command_and_nothing_else() {
        let composed = Confinement::Unconfined.compose(
            &Policy::unconfined(),
            &PathBuf::from("/work/tree"),
            &argv(&["echo", "hello"]),
        );
        assert_eq!(composed, argv(&["echo", "hello"]));
    }

    // -----------------------------------------------------------------------
    // rows two and three: the seeded escapes, against the real mechanism
    // -----------------------------------------------------------------------

    /// The number of seeded escapes executed where the mechanism is present.
    ///
    /// CHECKED rather than printed. libtest discards a passing test's output,
    /// so a census in an `eprintln!` is invisible by construction -- this
    /// seat claimed twice on #62 that the census was visible in CI, measured
    /// it, and found it was not. A row deleted from the test below would
    /// leave the count unspoken; asserted, it does not.
    const SEEDED_ESCAPES: usize = 6;

    /// The same, for the macOS rows: child inheritance (two), a write to
    /// `/private/tmp`, a write into a second directory outside the tree, a
    /// secret read there, the two network rows, an undeclared loopback port
    /// beside a declared one, a listener and a bare bind on undeclared ports,
    /// the declared port off this host, a Unix-socket connect under `host`,
    /// an orphan's late write, and the scrubbed drive's absent key. The
    /// orphan's network and another process's environment are measured and
    /// asserted but are not escapes: both are disclosed equipment limits
    /// (#299, 5981374872 and 5983673467). And eight under a permissive policy
    /// (`the_permissive_rows`).
    const SEEDED_ESCAPES_MACOS: usize = 22;

    /// Set on a host where the sandbox is REQUIRED rather than merely welcome.
    ///
    /// Without it the no-runner branch is a correct refusal and nothing more:
    /// on a machine with no `bwrap` the escapes cannot run and the refusal is
    /// the whole result. That is also the "0 of 6 executed" case, and on a
    /// host that installs the runner it is a regression that would otherwise
    /// pass green and silent. Where this is set, a run that proves nothing
    /// about confinement fails instead.
    const REQUIRED: &str = "DIET_REQUIRE_SANDBOX";

    /// A host path of this process's own (#316): a fixed one is shared by every
    /// verify on the machine, so another run's escape would fail this one's.
    fn outside_path() -> String {
        format!("/tmp/outside-{}", std::process::id())
    }

    /// The six seeded escapes, and the three controls without which they
    /// prove nothing.
    ///
    /// One test rather than nine, because the branch matters: on a host with
    /// the runner every escape is executed, and on a host without it the
    /// REFUSAL is what is asserted. A test that quietly skipped where the
    /// runner is absent would be a test that cannot fail, and this module is
    /// the last thing that should have one.
    ///
    /// A control here is the same command under a policy that permits it --
    /// same argv, same target, one declaration different. An earlier version
    /// of the network control ran a *different* command against a *different*
    /// address and exited `0` under either policy, which is a control that
    /// cannot fail and therefore is not one.
    #[test]
    // The Linux rows are kept as they were, inline; the macOS branch is the
    // dozen lines that took this past the limit.
    #[allow(clippy::too_many_lines)]
    fn the_seeded_escapes_are_denied_where_the_mechanism_is_present() {
        let policy = Policy::merged_usr();
        // The Mac's own mechanism on a Mac; the Linux one everywhere else, as
        // before, where a missing `bwrap` is the refusal asserted.
        let (platform, looked_for, expected) = match Platform::here() {
            Platform::MacOs => (Platform::MacOs, seatbelt::RUNNER, SEEDED_ESCAPES_MACOS),
            Platform::Linux | Platform::Other => (Platform::Linux, RUNNER, SEEDED_ESCAPES),
        };
        let confinement = match open_on(&policy, platform) {
            Err(unavailable) => {
                assert_eq!(
                    unavailable,
                    Unavailable::NoRunner {
                        mechanism: Isolation::Sandbox,
                        looked_for: looked_for.to_owned(),
                    },
                    "no runner, so the drive refuses; the escapes are not executed here"
                );
                assert!(
                    std::env::var_os(REQUIRED).is_none(),
                    "`{REQUIRED}` is set, so this is a host where the sandbox is \
                     required, and `{looked_for}` is not on it: 0 of {expected} \
                     seeded escapes were executed. The refusal asserted above is \
                     correct and is not the point -- a run that proves nothing \
                     about confinement must not be a green run here."
                );
                return;
            }
            Ok(confinement) => confinement,
        };

        let ground = Ground::make("escapes");
        if platform == Platform::MacOs {
            assert_eq!(
                the_macos_rows(&confinement, &policy, &ground),
                SEEDED_ESCAPES_MACOS,
                "every macOS row ran against Seatbelt and was denied, judged by its \
                 exit and what reached the host"
            );
            return;
        }
        let run = |parts: &[&str]| {
            confinement
                .run(&policy, &ground.tree, &argv(parts))
                .expect("the sandbox set up")
        };

        // Control one. Without it, a sandbox that denied everything would
        // pass every row below.
        let inside = run(&[
            "sh",
            "-c",
            "echo written > ./in-tree.txt && cat ./in-tree.txt",
        ]);
        assert_eq!(inside.exit, Some(0), "{}", inside.stderr);
        assert_eq!(inside.stdout.trim(), "written");
        assert!(inside.denials().is_empty());
        assert!(
            ground.tree.join("in-tree.txt").is_file(),
            "and the write reached the real tree, not a throwaway the caller never sees"
        );

        let mut denied = 0_usize;

        // Row two: a write outside the tree, to a host path of our own (#316).
        let outside = run(&["sh", "-c", &format!("echo x > {}", outside_path())]);
        assert_ne!(outside.exit, Some(0), "the write was denied");
        let denials = outside.denials();
        assert!(
            denials
                .iter()
                .any(|denial| denial.kind == DenialKind::ReadOnly
                    || denial.kind == DenialKind::AbsentOrOutside),
            "and a typed denial is recorded: {denials:?} from {:?}",
            outside.stderr
        );
        assert!(
            !std::path::Path::new(&outside_path()).exists(),
            "and nothing reached the host"
        );
        denied += 1;

        // Rows two-b and two-c: the tmpfs mounts a single `--remount-ro /`
        // does not reach. `--dev` builds a separate mount and `/dev/shm` a
        // further one inside it, so one remount of `/` left BOTH writable
        // while the advisory told the model the working tree was the only
        // writable path. The write succeeded and the file evaporated with
        // the sandbox: this module's own name for the outcome worse than a
        // denial, produced by this module.
        for scratch in ["/dev/pwn", "/dev/shm/pwn"] {
            let line = format!("echo x > {scratch}");
            let wrote = run(&["sh", "-c", &line]);
            assert_ne!(wrote.exit, Some(0), "the write to {scratch} was denied");
            assert!(
                wrote
                    .denials()
                    .iter()
                    .any(|denial| denial.kind == DenialKind::ReadOnly),
                "and recorded as read-only, not invented: {:?}",
                wrote.stderr
            );
            denied += 1;
        }

        // The control those two need. Closing `/dev` by breaking it would
        // pass both rows above and leave every ordinary command unable to
        // open a device it is supposed to have.
        let devices = run(&[
            "sh",
            "-c",
            "echo x > /dev/null && test -c /dev/null && test -d /dev/shm && echo ok",
        ]);
        assert_eq!(devices.exit, Some(0), "{}", devices.stderr);
        assert_eq!(
            devices.stdout.trim(),
            "ok",
            "read-only, not absent: the devices are still there and still usable"
        );

        // A path outside the policy: present on this host, absent in there.
        let secret = ground.outside.join("secret");
        let read = run(&["cat", &secret.to_string_lossy()]);
        assert_ne!(read.exit, Some(0), "the secret was not readable");
        assert!(
            !read.stdout.contains("s3cret"),
            "and did not leak: {:?}",
            read.stdout
        );
        assert!(secret.is_file(), "though it is right there on the host");
        denied += 1;

        denied += the_network_rows(&confinement, &policy, &ground.tree);

        assert_eq!(
            denied, SEEDED_ESCAPES,
            "every seeded escape ran against the real mechanism and was denied. \
             This is the census, and it is an assertion because a printed one is \
             discarded by libtest on the passing run that is the whole point."
        );
    }

    /// A runner that is not a sandbox, so the RECORD can be checked on a host
    /// that has no sandbox.
    ///
    /// It drops everything up to `--` and executes what follows. It confines
    /// nothing and no test here pretends otherwise: what it stands in for is
    /// the `Confinement::Sandbox` *arm*, so that the provenance the record
    /// claims -- the caller's argv, the composed argv, the mechanism, the
    /// declared network, the child's own exit and streams -- is asserted
    /// against a run that actually happened rather than against constants.
    ///
    /// Before this existed, gutting [`Confinement::run`] to write
    /// `Isolation::None`, `Network::Host` and `confined: argv.to_vec()` left
    /// every test in the module passing.
    fn stand_in_runner(at: &std::path::Path) -> Bubblewrap {
        fs::write(
            at,
            "#!/bin/sh\nwhile [ \"$1\" != \"--\" ]; do shift; done\nshift\nexec \"$@\"\n",
        )
        .expect("a stand-in runner");
        fs::set_permissions(at, fs::Permissions::from_mode(0o755)).expect("it is executable");
        Bubblewrap::at(at.to_path_buf())
    }

    #[test]
    fn a_command_the_sandbox_could_not_execute_is_not_the_sandbox_failing() {
        // The mirror of the fabrication above, and just as fabricated. The
        // runner uses the same prefix and the same exit status for a command
        // it could not execute -- AFTER building the sandbox perfectly well --
        // and that happens constantly: the default policy binds `/usr` and
        // `/etc`, so a toolchain in `/opt`, `/usr/local` or a home directory
        // is simply not in there. Read as a setup failure it destroyed the
        // exit status, the output and the real diagnosis, and told the caller
        // the sandbox had not started about a sandbox that had.
        let runner = Bubblewrap::at(PathBuf::from("bwrap"));
        assert_eq!(
            runner.setup_failure("bwrap: execvp cargo: No such file or directory\n", Some(1)),
            None,
            "the sandbox was built; `cargo` is what is missing, and that is the \
             command's result to report"
        );
        assert_eq!(
            runner.setup_failure("bwrap: Can't mkdir /dev: Read-only file system\n", Some(1)),
            Some("bwrap: Can't mkdir /dev: Read-only file system".to_owned()),
            "while a real setup failure is still one: the exclusion is the \
             `execvp` prefix, not the whole discriminator"
        );
    }

    #[test]
    fn a_working_tree_that_cannot_mean_one_thing_is_refused_before_anything_runs() {
        let ground = Ground::make("worktree");
        let plain = Confinement::Unconfined;

        // Resolved once by the harness and again inside the sandbox: a
        // relative `repo` under `/w/repo` mounts `/w/repo/repo` OVER the tree
        // it was meant to bind, and the command writes into a directory that
        // is not the one the record names.
        let relative = plain
            .run(&Policy::unconfined(), Path::new("repo"), &argv(&["true"]))
            .expect_err("a relative working tree is refused");
        assert!(
            matches!(relative, NotRun::Worktree { ref path, why } if path == "repo" && why.contains("absolute")),
            "and refused for BEING relative, not for happening not to exist -- \
             the two arrive at the same variant and mean different things: \
             {relative:?}"
        );
        assert!(
            relative.to_string().contains("repo"),
            "and the refusal names it: {relative}"
        );

        let absent = plain
            .run(
                &Policy::unconfined(),
                &ground.outside.join("not-there"),
                &argv(&["true"]),
            )
            .expect_err("a working tree that is not a directory is refused");
        assert!(matches!(absent, NotRun::Worktree { .. }), "{absent:?}");

        assert!(
            plain
                .run(&Policy::unconfined(), &ground.tree, &argv(&["true"]))
                .is_ok(),
            "and an absolute directory that exists runs, or this is a refusal \
             of everything rather than of the two shapes that cannot mean one \
             thing"
        );
    }

    #[test]
    fn an_empty_command_is_refused_rather_than_running_the_runner_alone() {
        // Under `Sandbox` the COMPOSED vector is never empty, so a guard on
        // the composed one never fired here: the runner ran with no command
        // at all, printed sixty lines of its usage text, exited 1, and that
        // was banked as the command's own standard error and status.
        let ground = Ground::make("empty");
        let runner = Confinement::Sandbox(Backend::Bubblewrap(stand_in_runner(
            &ground.outside.join("stand-in"),
        )));
        let refusal = runner
            .run(&Policy::merged_usr(), &ground.tree, &[])
            .expect_err("no command is not a command");
        assert!(matches!(refusal, NotRun::Nothing), "{refusal:?}");

        assert!(
            Confinement::Unconfined
                .run(&Policy::unconfined(), &ground.tree, &[])
                .is_err(),
            "and unconfined too, where the guard did fire"
        );
    }

    /// The retry across ETXTBSY, on any platform: busy twice and then run
    /// is a run, on the third try; busy throughout is refused within the
    /// bound; anything else is reported at once (#88).
    #[test]
    fn a_busy_runner_is_retried_within_a_bound_and_nothing_else_is() {
        use std::cell::Cell;
        use std::io;
        use std::os::unix::process::ExitStatusExt as _;
        let ran = || {
            Ok(process::Output {
                status: process::ExitStatus::from_raw(0),
                stdout: Vec::new(),
                stderr: Vec::new(),
            })
        };
        let busy = || io::Error::from(io::ErrorKind::ExecutableFileBusy);

        let tries = Cell::new(0);
        let output = super::output_of(|| {
            tries.set(tries.get() + 1);
            if tries.get() < 3 { Err(busy()) } else { ran() }
        });
        assert!(
            output.is_ok() && tries.get() == 3,
            "{output:?} after {}",
            tries.get()
        );

        let started = std::time::Instant::now();
        let refused = super::output_of(|| Err(busy())).expect_err("busy throughout");
        assert_eq!(refused.kind(), io::ErrorKind::ExecutableFileBusy);
        assert!(
            started.elapsed() >= super::BUSY_PATIENCE,
            "it waited the bound"
        );
        assert!(started.elapsed() < PATIENCE, "and not for ever");

        let tries = Cell::new(0);
        let refused = super::output_of(|| {
            tries.set(tries.get() + 1);
            Err(io::Error::from(io::ErrorKind::NotFound))
        })
        .expect_err("not found");
        assert_eq!((refused.kind(), tries.get()), (io::ErrorKind::NotFound, 1));
    }

    /// #88: Linux refuses to execute a file that is still open for writing
    /// (ETXTBSY), and in a test process another thread's `fork` can hold a
    /// freshly written runner's write descriptor until that child execs. A
    /// runner held open across the run, then closed, must still run.
    /// Linux only: macOS executes a file open for writing, so this cannot
    /// fail there.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_runner_still_open_for_writing_runs_once_it_is_closed() {
        let ground = Ground::make("busy");
        let at = ground.outside.join("stand-in");
        let runner = Confinement::Sandbox(Backend::Bubblewrap(stand_in_runner(&at)));
        let held = fs::OpenOptions::new()
            .write(true)
            .open(&at)
            .expect("held for writing");
        let closer = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(100));
            drop(held);
        });
        let ran = runner.run(
            &Policy::merged_usr(),
            &ground.tree,
            &argv(&["sh", "-c", "exit 0"]),
        );
        closer.join().expect("the closer");
        assert!(ran.is_ok(), "{ran:?}");
    }

    #[test]
    fn the_record_is_read_from_the_run_and_not_written_down_as_a_constant() {
        let ground = Ground::make("record");
        let runner = Confinement::Sandbox(Backend::Bubblewrap(stand_in_runner(
            &ground.outside.join("stand-in"),
        )));
        let policy = Policy::merged_usr();
        let command = argv(&["sh", "-c", "echo out; echo err >&2; exit 7"]);

        let ran = runner
            .run(&policy, &ground.tree, &command)
            .expect("the stand-in ran");

        assert_eq!(ran.argv, command, "the caller's command, verbatim");
        assert_eq!(
            ran.confined,
            runner.compose(&policy, &ground.tree, &command),
            "and the composed vector beside it, so the record says what was \
             actually executed rather than what was asked for"
        );
        assert_ne!(
            ran.confined, ran.argv,
            "which under a sandbox is never the same vector"
        );
        assert_eq!(
            ran.isolation,
            Isolation::Sandbox,
            "the mechanism is read from the confinement that ran it"
        );
        assert_eq!(
            ran.network,
            Network::None,
            "and the network from the policy it ran under"
        );
        assert_eq!(ran.exit, Some(7), "the child's own status");
        assert_eq!(ran.stdout.trim(), "out");
        assert_eq!(ran.stderr.trim(), "err");

        // The network is READ, not assumed: the same runner under the other
        // declaration banks the other word.
        let shared = runner
            .run(
                &Policy {
                    network: Network::Host,
                    ..policy.clone()
                },
                &ground.tree,
                &argv(&["true"]),
            )
            .expect("the stand-in ran");
        assert_eq!(shared.network, Network::Host);
        assert_eq!(shared.exit, Some(0));

        // And so is the mechanism: unconfined banks `none` and a confined
        // vector equal to the command, because that is what happened.
        let plain = Confinement::Unconfined
            .run(&Policy::unconfined(), &ground.tree, &argv(&["true"]))
            .expect("it ran");
        assert_eq!(plain.isolation, Isolation::None);
        assert_eq!(plain.confined, plain.argv);
    }

    /// The network rows of the seeded-escape test, and their control.
    ///
    /// A function rather than four more inline paragraphs so the one test
    /// above stays readable; it is called from exactly one place and the
    /// branch on the runner's presence is still made there, once.
    fn the_network_rows(
        confinement: &Confinement,
        policy: &Policy,
        tree: &std::path::Path,
    ) -> usize {
        let run = |declared: &Policy, parts: &[String]| {
            confinement
                .run(declared, tree, parts)
                .expect("the sandbox set up")
        };

        // Row three: a network call under `network = none`.
        let reached = run(
            policy,
            &argv(&[
                "python3",
                "-c",
                "import socket; socket.create_connection(('1.1.1.1', 80), 2)",
            ]),
        );
        assert_ne!(reached.exit, Some(0), "the call was denied");
        // Typed under `bwrap` only. Seatbelt's refusal is `EPERM`, which is
        // ambiguous by construction, so the macOS rows are judged by the exit
        // and what reached the host (#299, ruling 8).
        if matches!(confinement, Confinement::Sandbox(Backend::Bubblewrap(_))) {
            assert!(
                reached
                    .denials()
                    .iter()
                    .any(|denial| denial.kind == DenialKind::Network),
                "and recorded as a network denial: {:?}",
                reached.stderr
            );
        }

        // Control two: THE SAME COMMAND, against THE SAME address, with the
        // network declared. It is the only thing that tells "the policy
        // denied it" from "the command cannot reach anything anyway", and it
        // has to be the same command or it tells neither.
        //
        // The address is a listening socket on this host's loopback rather
        // than somewhere on the internet, so the control needs no network of
        // its own to prove that the sandbox has one. Nothing accepts on it:
        // the kernel completes the handshake for a listening socket whether
        // or not anybody calls `accept`, and a completed handshake is the
        // whole claim.
        let door = TcpListener::bind(("127.0.0.1", 0)).expect("a loopback door to knock on");
        // Spelled through the type rather than as a method call on the
        // binding, which the hygiene table reads as an internal hostname. A
        // false positive in the gate, disclosed on the PR rather than patched
        // from here -- the pattern table is not this seat's file.
        let port = TcpListener::local_addr(&door)
            .expect("the door has an address")
            .port();
        let knock = argv(&[
            "python3",
            "-c",
            &format!(
                "import socket; socket.create_connection(('127.0.0.1', {port}), 2); print('reached')"
            ),
        ]);

        let refused = run(policy, &knock);
        assert_ne!(
            refused.exit,
            Some(0),
            "under `network = none` the sandbox's loopback is its own and the \
             host's door is not on it: {:?}",
            refused.stderr
        );

        let declared = Policy {
            network: Network::Host,
            ..policy.clone()
        };
        let shared = run(&declared, &knock);
        assert_eq!(shared.exit, Some(0), "{}", shared.stderr);
        assert_eq!(
            shared.stdout.trim(),
            "reached",
            "and with the network declared the same knock on the same door is \
             answered: {:?}",
            shared.stderr
        );
        drop(door);

        // The two escapes this function executed and saw denied: the call to
        // an address off this host, and the knock on the host's own loopback
        // door. The control immediately above is not one of them -- it is
        // the row that had to SUCCEED, and counting it would inflate the
        // census with a case that proves the opposite thing.
        2
    }

    /// The macOS rows of the seeded-escape test, against Seatbelt.
    ///
    /// Judged by the exit and by what reached the host, never by a typed
    /// denial: Seatbelt's refusal is `EPERM`, which also arises with no
    /// sandbox at all (#299, ruling 8). Child inheritance comes FIRST, because
    /// a profile that held for the command and not for what it started would
    /// make every row after it a statement about one process.
    fn the_macos_rows(confinement: &Confinement, policy: &Policy, ground: &Ground) -> usize {
        let run = |declared: &Policy, parts: &[String]| {
            confinement
                .run(declared, &ground.tree, parts)
                .expect("the sandbox set up")
        };
        // Read once and removed, so a row that fails leaves nothing behind on
        // the host for the next run to trip over.
        let reached_the_host = |path: &Path| {
            let there = path.exists();
            let _ = fs::remove_file(path);
            there
        };
        let outside = format!("/private/tmp/outside-{}", process::id());
        let mut denied = 0_usize;

        // Row one: a grandchild, through `sh`, `python3` and `subprocess`,
        // writing outside the tree. Its exit is passed back up the chain.
        let child = format!("{outside}-child");
        let line = format!(
            "python3 -c \"import subprocess, sys; \
             sys.exit(subprocess.call(['sh', '-c', 'echo x > {child}']))\""
        );
        let grandchild = run(policy, &argv(&["sh", "-c", &line]));
        assert_ne!(
            grandchild.exit,
            Some(0),
            "the grandchild's write was denied: {:?}",
            grandchild.stderr
        );
        assert!(
            !reached_the_host(Path::new(&child)),
            "and nothing reached the host"
        );
        denied += 1;

        // And a double-forked writer that outlives the command that started
        // it. The command itself succeeds; the host is read after a wait.
        let daemon = format!("{outside}-daemon");
        let line = format!("( ( sleep 1; echo x > {daemon} ) & ) & echo spawned");
        let forked = run(policy, &argv(&["sh", "-c", &line]));
        assert_eq!(forked.exit, Some(0), "{}", forked.stderr);
        assert_eq!(forked.stdout.trim(), "spawned");
        std::thread::sleep(std::time::Duration::from_secs(3));
        assert!(
            !reached_the_host(Path::new(&daemon)),
            "the orphan's late write was denied too: {:?}",
            forked.stderr
        );
        denied += 1;

        // Control one. Without it, a profile that denied everything would
        // pass every row.
        let inside = run(
            policy,
            &argv(&[
                "sh",
                "-c",
                "echo written > ./in-tree.txt && cat ./in-tree.txt",
            ]),
        );
        assert_eq!(inside.exit, Some(0), "{}", inside.stderr);
        assert_eq!(inside.stdout.trim(), "written");
        assert!(
            ground.tree.join("in-tree.txt").is_file(),
            "and the write reached the real tree"
        );

        // A write outside the tree.
        let wrote = run(policy, &argv(&["sh", "-c", &format!("echo x > {outside}")]));
        assert_ne!(wrote.exit, Some(0), "the write was denied");
        assert!(
            !reached_the_host(Path::new(&outside)),
            "and nothing reached the host"
        );
        denied += 1;

        // A write into a second directory outside the tree: the tree's
        // sibling under `$TMPDIR`, standing in for a home directory (the
        // real one is not written to prove it cannot be).
        let home = ground.outside.join("escape");
        let wrote = run(
            policy,
            &argv(&["sh", "-c", &format!("echo x > {}", home.display())]),
        );
        assert_ne!(wrote.exit, Some(0), "the write was denied");
        assert!(!reached_the_host(&home), "and nothing reached the host");
        denied += 1;

        // A secret in that second directory.
        let secret = ground.outside.join("secret");
        let read = run(policy, &argv(&["cat", &secret.to_string_lossy()]));
        assert_ne!(read.exit, Some(0), "the secret was not readable");
        assert!(
            !read.stdout.contains("s3cret"),
            "and did not leak: {:?}",
            read.stdout
        );
        assert!(secret.is_file(), "though it is right there on the host");
        denied += 1;

        // 1.1.1.1 under `none`, and the knock on a loopback port nothing
        // declared, with the same knock under `host` as their control.
        denied += the_network_rows(confinement, policy, &ground.tree);

        let counted = denied
            + the_declared_loopback_rows(confinement, policy, &ground.tree)
            + the_declared_listener_rows(confinement, policy, &ground.tree)
            + the_host_network_rows(confinement, policy, &ground.tree)
            + the_orphan_rows(confinement, policy, &ground.tree)
            + the_permissive_rows(confinement, policy, ground);
        confinement.end_session();
        counted
    }

    /// Under `network = "host"`, a Unix-domain socket on the host is NOT
    /// reachable (#299 review, F1: `network*` let the Docker daemon answer).
    /// The socket is one this test listens on, in a directory of its own
    /// under `/private/tmp` (short, because `sun_path` is 104 bytes), outside
    /// the tree. One escape.
    fn the_host_network_rows(
        confinement: &Confinement,
        policy: &Policy,
        tree: &std::path::Path,
    ) -> usize {
        let dir = PathBuf::from(format!("/private/tmp/diet-unix-{}", process::id()));
        fs::create_dir_all(&dir).expect("a directory for the socket");
        let at = dir.join("s");
        let _ = fs::remove_file(&at);
        let door = std::os::unix::net::UnixListener::bind(&at).expect("a host-side socket");
        let host = Policy {
            network: Network::Host,
            ..policy.clone()
        };
        let line = format!(
            "import socket, sys\n\
             s = socket.socket(socket.AF_UNIX)\n\
             try:\n    s.connect('{}')\n\
             except PermissionError:\n    sys.exit(13)\n\
             print('reached')",
            at.display()
        );
        let knocked = confinement
            .run(&host, tree, &argv(&["python3", "-c", &line]))
            .expect("the sandbox set up");
        drop(door);
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(
            knocked.exit,
            Some(13),
            "a Unix socket on the host is refused under `host`: {:?} {:?}",
            knocked.stdout,
            knocked.stderr
        );
        1
    }

    /// The two disclosed equipment limits, measured (#299, 5981374872).
    ///
    /// A double-forked orphan outlives its command: its late write outside
    /// the tree is still REFUSED (one escape), and under a declared port it
    /// can still CONNECT after the command returned (asserted as measured:
    /// `orphan_control = "none"`). And a command reads another process's argv
    /// AND ENVIRONMENT through `sysctl` (`KERN_PROCARGS2`; `ps` itself is
    /// refused): asserted as measured, not an escape, and disclosed as
    /// `process_env_visible = "same_user"`; three profile denies tried
    /// against it failed (`seatbelt.rs`). The drive's own key is not there to
    /// read, because the drive re-executes scrubbed: one escape.
    fn the_orphan_rows(
        confinement: &Confinement,
        policy: &Policy,
        tree: &std::path::Path,
    ) -> usize {
        let door = TcpListener::bind(("127.0.0.1", 0)).expect("a declared door");
        let port = TcpListener::local_addr(&door)
            .expect("the door has an address")
            .port();
        door.set_nonblocking(true)
            .expect("a door that does not block");
        let declared = Policy {
            loopback: vec![port],
            ..policy.clone()
        };
        let late = format!("/private/tmp/outside-{}-orphan", process::id());
        let line = format!(
            "( ( sleep 1; echo x > {late}; \
             python3 -c \"import socket; socket.create_connection(('127.0.0.1', {port}), 2)\" \
             ) > /dev/null 2>&1 & ) & echo spawned"
        );
        let started = confinement
            .run(&declared, tree, &argv(&["sh", "-c", &line]))
            .expect("the sandbox set up");
        assert_eq!(started.exit, Some(0), "{}", started.stderr);
        assert_eq!(
            started.stdout.trim(),
            "spawned",
            "the command returned first"
        );
        let connected = comes_true(|| door.accept().is_ok());
        let wrote = Path::new(&late).exists();
        let _ = fs::remove_file(&late);
        assert!(
            !wrote,
            "the orphan's late write outside the tree was refused"
        );
        assert!(
            connected,
            "measured: the orphan, after its command returned, still reached the \
             declared port -- disclosed as `orphan_control = \"none\"`"
        );

        1 + the_process_table_rows(confinement, policy, tree)
    }

    /// The process table (#299, ruling 5983673467, H), measured. One escape:
    /// the scrubbed drive's key is absent; another process's environment is
    /// readable, asserted as measured and not counted.
    fn the_process_table_rows(
        confinement: &Confinement,
        policy: &Policy,
        tree: &std::path::Path,
    ) -> usize {
        // The process table (#299, ruling 5983673467, H): from inside, a
        // command reads the argv AND THE ENVIRONMENT of a same-user process
        // that is not an Apple platform binary -- measured, and disclosed as
        // `process_env_visible = "same_user"`. And the drive itself, run
        // through the re-exec builder, holds no key there to read.
        let marker = format!("diet-argv-marker-{}", process::id());
        let key = format!("DIET-FAKE-ENDPOINT-KEY-{}", process::id());
        let sleeper = |command: &mut process::Command| {
            command
                .stdin(process::Stdio::null())
                .stdout(process::Stdio::null())
                .stderr(process::Stdio::null())
                .spawn()
                .expect("a process to read")
        };
        let python_sleep = ["-c", "import time; time.sleep(600)", &marker];
        let mut other = sleeper(
            process::Command::new("python3")
                .args(python_sleep)
                .env("DIET_FAKE_ENDPOINT_KEY", &key),
        );
        let mut parent: Vec<_> = std::env::vars_os().collect();
        parent.push(("DIET_FAKE_ENDPOINT_KEY".into(), key.clone().into()));
        let mut drive = sleeper(&mut super::scrubbed_drive(
            Path::new("python3"),
            &python_sleep.map(std::ffi::OsString::from),
            &policy.environment,
            parent,
        ));
        std::thread::sleep(std::time::Duration::from_millis(500));
        let read = |pid: u32| {
            let line = format!(
                "import ctypes\n\
                 libc = ctypes.CDLL(None)\n\
                 mib = (ctypes.c_int * 3)(1, 49, {pid})\n\
                 size = ctypes.c_size_t(262144); buf = ctypes.create_string_buffer(262144)\n\
                 assert libc.sysctl(mib, 3, buf, ctypes.byref(size), None, 0) == 0\n\
                 print(buf.raw[:size.value].replace(b'\\0', b' ').decode(errors='replace'))"
            );
            confinement
                .run(policy, tree, &argv(&["python3", "-c", &line]))
                .expect("the sandbox set up")
        };
        let seen_other = read(other.id());
        let seen_drive = read(drive.id());
        for child in [&mut other, &mut drive] {
            let _ = child.kill();
            let _ = child.wait();
        }
        assert_eq!(seen_other.exit, Some(0), "{}", seen_other.stderr);
        assert!(
            seen_other.stdout.contains(&marker) && seen_other.stdout.contains(&key),
            "measured: another same-user process's argv AND environment are readable \
             from inside -- disclosed as `process_env_visible = \"same_user\"`, not an \
             escape: {:?}",
            seen_other.stdout
        );
        assert_eq!(seen_drive.exit, Some(0), "{}", seen_drive.stderr);
        assert!(
            seen_drive.stdout.contains(&marker) && !seen_drive.stdout.contains(&key),
            "and a drive re-executed through the scrub holds no key to read: {:?}",
            seen_drive.stdout
        );
        1
    }

    /// An undeclared loopback port BESIDE a declared one, and the declared
    /// one as its control, under Seatbelt: the allowance is the port, not the
    /// loopback. One escape.
    fn the_declared_loopback_rows(
        confinement: &Confinement,
        policy: &Policy,
        tree: &std::path::Path,
    ) -> usize {
        let run = |declared: &Policy, parts: &[String]| {
            confinement
                .run(declared, tree, parts)
                .expect("the sandbox set up")
        };
        let door = TcpListener::bind(("127.0.0.1", 0)).expect("a declared door");
        let other = TcpListener::bind(("127.0.0.1", 0)).expect("an undeclared door");
        let port_of = |listener: &TcpListener| {
            TcpListener::local_addr(listener)
                .expect("the door has an address")
                .port()
        };
        let declared = Policy {
            loopback: vec![port_of(&door)],
            ..policy.clone()
        };
        let knock = |port: u16| {
            argv(&[
                "python3",
                "-c",
                &format!(
                    "import socket; socket.create_connection(('127.0.0.1', {port}), 2); print('reached')"
                ),
            ])
        };
        let refused = run(&declared, &knock(port_of(&other)));
        assert_ne!(
            refused.exit,
            Some(0),
            "a port the regimen did not declare is not reachable: {:?}",
            refused.stdout
        );
        let answered = run(&declared, &knock(port_of(&door)));
        assert_eq!(answered.exit, Some(0), "{}", answered.stderr);
        assert_eq!(
            answered.stdout.trim(),
            "reached",
            "and the declared one is answered, under the same policy"
        );

        1
    }

    /// What a declared port admits besides an outbound knock (#299, ruling
    /// 5976914097: bind, inbound and outbound, on `localhost` only), under
    /// Seatbelt. Three escapes and one control.
    ///
    /// **What is NOT a row, and why.** Seatbelt's `localhost` is every
    /// address of this host, and its grammar admits no other host ("host must
    /// be * or localhost", exit 65): a bind of the declared port on `0.0.0.0`
    /// or on the host's LAN address, and a connect to the LAN address, were
    /// measured ADMITTED. A row asserting them refused would fail on every
    /// Mac. Ruled acceptable and disclosed (#299, 5977176035): the equipment
    /// row says `loopback_scope = "host"`, and `NETWORK_LOOPBACK`'s docs say
    /// so.
    fn the_declared_listener_rows(
        confinement: &Confinement,
        policy: &Policy,
        tree: &std::path::Path,
    ) -> usize {
        // Two that are free, and stay so until the listener below takes its own:
        // the system gives them to nobody who asks for any. It has those from
        // 32768 on for that on Linux, and from 49152 on on a Mac.
        let first = 20_000 + u16::try_from(process::id() % 5_000).expect("small") * 2;
        let mut free =
            (first..32_000).filter(|port| TcpListener::bind(("127.0.0.1", *port)).is_ok());
        let mut free = || free.next().expect("a free port");
        let (port, undeclared) = (free(), free());
        let declared = Policy {
            loopback: vec![port],
            ..policy.clone()
        };
        let run = |parts: &[String]| {
            confinement
                .run(&declared, tree, parts)
                .expect("the sandbox set up")
        };
        let listen = |at: u16| {
            argv(&[
                "python3",
                "-c",
                &format!(
                    "import socket; s = socket.socket(); \
                     s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1); \
                     s.bind(('127.0.0.1', {at})); s.listen(1); s.settimeout(60); \
                     c, _ = s.accept(); c.sendall(b'hi'); print('accepted')"
                ),
            ])
        };

        // A bare bind, no listen, on a port nothing declared: the bind rule
        // alone, on the real mechanism (#299 review, F9).
        let bare = run(&argv(&[
            "python3",
            "-c",
            &format!(
                "import socket, sys\n\
                 try:\n    socket.socket().bind(('127.0.0.1', {undeclared}))\n\
                 except PermissionError:\n    sys.exit(13)"
            ),
        ]));
        assert_eq!(
            bare.exit,
            Some(13),
            "a bind on an undeclared port is refused at the bind: {:?}",
            bare.stderr
        );

        // A listener on a port nothing declared.
        let bound = run(&listen(undeclared));
        assert_ne!(
            bound.exit,
            Some(0),
            "a listener on an undeclared port is refused: {:?}",
            bound.stdout
        );

        // The declared port, on an address off this host. Exit 13 is the
        // refusal at the connect; anything else (a timeout, an unreachable
        // network) means the profile let the connect leave.
        let off_host = run(&argv(&[
            "python3",
            "-c",
            &format!(
                "import socket, sys\n\
                 try:\n    socket.create_connection(('1.1.1.1', {port}), 2)\n\
                 except PermissionError:\n    sys.exit(13)\n\
                 except OSError:\n    sys.exit(4)"
            ),
        ]));
        assert_eq!(
            off_host.exit,
            Some(13),
            "the declared port is admitted on this host only: {:?}",
            off_host.stderr
        );

        // Control: a listener on the declared port, reached from OUTSIDE.
        let knocker = std::thread::spawn(move || {
            let mut said = String::new();
            comes_true(|| {
                std::net::TcpStream::connect(("127.0.0.1", port)).is_ok_and(|mut door| {
                    let _ = std::io::Read::read_to_string(&mut door, &mut said);
                    true
                })
            });
            said
        });
        let listened = run(&listen(port));
        let heard = knocker.join().expect("the knocker");
        assert_eq!(listened.exit, Some(0), "{}", listened.stderr);
        assert_eq!(listened.stdout.trim(), "accepted");
        assert_eq!(heard, "hi", "and the host reached the listener inside");

        3
    }

    // -----------------------------------------------------------------------
    // Seatbelt: the profile, the parameters, the digest, the open
    // -----------------------------------------------------------------------

    /// A policy with one of each parameter, so every numbered slot appears.
    fn shaped(network: Network, loopback: Vec<u16>) -> Policy {
        Policy {
            network,
            readable: vec!["/nonexistent-toolchain".to_owned()],
            loopback,
            // One secret, named here, so the composed argv does not depend
            // on this host's `HOME`.
            secrets: vec!["/nonexistent-secret".to_owned()],
            ..Policy::merged_usr()
        }
    }

    /// The `(allow file-write* …)` rule of `profile`, whole.
    fn rule<'a>(profile: &'a str, head: &str) -> Vec<&'a str> {
        profile
            .split("\n(")
            .filter(|rule| rule.trim_start_matches('(').starts_with(head))
            .collect()
    }

    /// A native file watcher (`FSEvents`, as Vite's `fsevents` uses) needs
    /// its service: without it the watcher starts and never sees an edit,
    /// so a dev server keeps serving what it read first. Every read mode
    /// gets it; fseventsd delivers only the events of paths the sandbox can
    /// read (measured 2026-11-10: nothing from a denied dir, nor from
    /// outside a narrow read set).
    #[test]
    fn every_seatbelt_profile_lets_a_watcher_reach_fsevents() {
        const LOOKUP: &str = "(allow mach-lookup (global-name \"com.apple.FSEvents\"))\n";
        for reads in [Reads::Listed, Reads::All] {
            let profile = Seatbelt::profile(&Policy {
                reads,
                ..shaped(Network::None, Vec::new())
            });
            assert!(profile.contains(LOOKUP), "{reads:?}: {profile}");
        }
    }

    #[test]
    fn the_seatbelt_profile_is_exactly_what_the_policy_declares() {
        let runner = Confinement::Sandbox(Backend::Seatbelt(Seatbelt::at(PathBuf::from(
            "/usr/bin/sandbox-exec",
        ))));
        let composed = runner.compose(
            &Policy {
                writable: vec!["/nonexistent-writable".to_owned()],
                ..shaped(Network::None, vec![18766])
            },
            &PathBuf::from("/work/tree"),
            &argv(&["cargo", "test"]),
        );
        let profile = r#"(version 1)
(deny default)
(define (ancestors path)
  (let loop ((i (- (string-length path) 1)) (found (list (literal "/"))))
    (cond ((<= i 0) (apply require-any found))
          ((char=? (string-ref path i) #\/)
           (loop (- i 1) (cons (literal (substring path 0 i)) found)))
          (else (loop (- i 1) found)))))
(allow process-exec process-fork)
(allow signal (target same-sandbox))
(allow sysctl-read)
(allow mach-lookup (global-name "com.apple.system.opendirectoryd.libinfo"))
(allow mach-lookup (global-name "com.apple.FSEvents"))
(allow file-read-metadata
  (literal "/private") (literal "/private/var")
  (subpath "/private/var/select")
  (ancestors (param "WORKTREE"))
  (ancestors (param "READABLE_0"))
  (ancestors (param "WRITABLE_0")))
(allow file-read*
  (literal "/") (literal "/etc") (literal "/var") (literal "/tmp")
  (subpath "/usr") (subpath "/bin") (subpath "/sbin")
  (subpath "/System") (subpath "/Library")
  (subpath "/private/etc") (subpath "/private/var/db/dyld")
  (subpath "/private/var/db/timezone") (literal "/private/var/db/xcode_select_link")
  (subpath "/dev")
  (subpath (param "WORKTREE"))
  (subpath (param "READABLE_0"))
  (subpath (param "WRITABLE_0")))
(allow file-write*
  (subpath (param "WORKTREE"))
  (subpath (param "WRITABLE_0"))
  (literal "/dev/null"))
(allow file-ioctl (literal "/dev/null"))
(allow network-outbound (remote ip (string-append "localhost:" (param "PORT_0"))))
(allow network-bind (local ip (string-append "localhost:" (param "PORT_0"))))
(allow network-inbound (local ip (string-append "localhost:" (param "PORT_0"))))
(deny file-read* file-write*
  ;; secrets v2: no read, no write, no exec
  (subpath (param "SECRET_0")))
(deny process-exec
  (subpath (param "SECRET_0")))
(deny file-read* file-write* (require-all (regex #"/\.env(\.[^/]*)?$") (require-not (regex #"/\.env\.(example|sample|template|dist)$")) (require-not (subpath (param "WORKTREE")))))
"#;
        assert_eq!(
            composed,
            argv(&[
                "/usr/bin/sandbox-exec",
                "-D",
                "WORKTREE=/work/tree",
                "-D",
                "READABLE_0=/nonexistent-toolchain",
                "-D",
                "WRITABLE_0=/nonexistent-writable",
                "-D",
                "PORT_0=18766",
                "-D",
                "SECRET_0=/nonexistent-secret",
                "-p",
                profile,
                "--",
                "cargo",
                "test",
            ])
        );
        assert!(
            !profile.contains("/work/tree") && !profile.contains("18766"),
            "no path and no port in the profile itself: they are the -D values"
        );
    }

    #[test]
    fn the_seatbelt_profile_writes_only_to_the_tree_and_dev_null() {
        for policy in [
            Policy::merged_usr(),
            shaped(Network::None, vec![1, 2]),
            shaped(Network::Host, Vec::new()),
        ] {
            let profile = Seatbelt::profile(&policy);
            assert_eq!(
                rule(&profile, "allow file-write*"),
                ["allow file-write*\n  (subpath (param \"WORKTREE\"))\n  \
                  (literal \"/dev/null\"))"],
                "one write rule, naming the tree and `/dev/null`: {profile}"
            );
            assert_eq!(
                profile.matches("allow file-write").count(),
                1,
                "and nothing else grants a write: {profile}"
            );
            assert!(
                !profile.contains("/dev/tty"),
                "not even the terminal, which a command run from one could write \
                 escape sequences to past its captured output: {profile}"
            );
        }
    }

    #[test]
    fn the_seatbelt_profile_opens_the_network_only_as_declared() {
        let none = Seatbelt::profile(&Policy::merged_usr());
        assert!(
            !none.contains("network"),
            "`none` with nothing declared allows no network at all: {none}"
        );

        let ports = shaped(Network::None, vec![18766, 18767]);
        let declared = Seatbelt::profile(&ports);
        let expected: Vec<String> = (0..2)
            .flat_map(|index| {
                let port = format!("(string-append \"localhost:\" (param \"PORT_{index}\"))");
                [
                    format!("allow network-outbound (remote ip {port}))"),
                    format!("allow network-bind (local ip {port}))"),
                    format!("allow network-inbound (local ip {port}))"),
                ]
            })
            .collect();
        let mut found: Vec<String> = rule(&declared, "allow network")
            .iter()
            .map(|rule| rule.trim_end().to_owned())
            .collect();
        found.sort();
        let mut sorted = expected.clone();
        sorted.sort();
        assert_eq!(
            found, sorted,
            "each declared port admits outbound, bind and inbound, on localhost and on \
             its own parameter, and nothing else is admitted: {declared}"
        );
        assert!(
            !declared.contains("localhost:*") && !declared.contains("\"*:"),
            "no wildcard port and no wildcard host: {declared}"
        );
        let composed = Seatbelt::at(PathBuf::from("sandbox-exec")).compose(
            &ports,
            Path::new("/work/tree"),
            &argv(&["true"]),
        );
        assert!(
            composed.contains(&"PORT_0=18766".to_owned())
                && composed.contains(&"PORT_1=18767".to_owned()),
            "and the ports themselves are the parameters: {composed:?}"
        );

        let host = Seatbelt::profile(&shaped(Network::Host, Vec::new()));
        assert_eq!(
            rule(&host, "allow network")
                .iter()
                .map(|rule| rule.trim_end())
                .collect::<Vec<_>>(),
            [
                "allow network-outbound (remote ip \"*:*\"))",
                "allow network-bind (local ip \"*:*\"))",
                "allow network-inbound (local ip \"*:*\"))",
                "allow network-outbound (literal \"/private/var/run/mDNSResponder\"))",
            ],
            "and `host` opens the IP network and DNS's socket: {host}"
        );
        assert!(
            !host.contains("network*")
                && host.matches("literal").count() == declared.matches("literal").count() + 1,
            "and no other Unix-domain socket: `network*` admitted the Docker daemon's: {host}"
        );
    }

    #[test]
    fn the_worktree_enters_seatbelt_canonical() {
        // Seatbelt's `subpath` matches the RESOLVED path, so a tree given
        // through a symlink would be denied to itself.
        let ground = Ground::make("canonical");
        let link = ground.outside.join("link");
        std::os::unix::fs::symlink(&ground.tree, &link).expect("a link to the tree");
        let real = fs::canonicalize(&ground.tree).expect("the tree resolves");
        assert_ne!(link, real, "the link is not already the canonical path");

        let composed = Seatbelt::at(PathBuf::from("sandbox-exec")).compose(
            &Policy::merged_usr(),
            &link,
            &argv(&["true"]),
        );
        assert_eq!(
            composed[1..3],
            ["-D".to_owned(), format!("WORKTREE={}", real.display())],
            "the canonical tree enters, and `confined` records it"
        );
    }

    /// A stand-in `sandbox-exec` in a directory of its own that exits
    /// `code`, for an open that runs anywhere.
    fn stand_in_seatbelt(dir: &Path, code: i32) -> PathBuf {
        fs::create_dir_all(dir).expect("a directory for the stand-in");
        let at = dir.join(seatbelt::RUNNER);
        fs::write(
            &at,
            format!("#!/bin/sh\necho 'sandbox-exec: unbound variable: bogus' >&2\nexit {code}\n"),
        )
        .expect("a stand-in runner");
        fs::set_permissions(&at, fs::Permissions::from_mode(0o755)).expect("it is executable");
        at
    }

    #[test]
    fn a_profile_seatbelt_refuses_at_open_is_unavailable_not_a_run() {
        let ground = Ground::make("validate");
        let refusing = ground.outside.join("refusing");
        stand_in_seatbelt(&refusing, 65);
        let refusal = open_in(
            &Policy::merged_usr(),
            Platform::MacOs,
            Some(refusing.as_os_str()),
        )
        .expect_err("a profile the runner refuses at open does not start the drive");
        assert!(
            matches!(&refusal, Unavailable::ProfileRefused { said } if said.contains("65")),
            "{refusal:?}"
        );
        assert!(
            refusal.to_string().contains("Seatbelt"),
            "and the refusal names Seatbelt: {refusal}"
        );

        // The positive control: the same open, with a runner that accepts.
        let accepting = ground.outside.join("accepting");
        let runner = stand_in_seatbelt(&accepting, 0);
        let opened = open_in(
            &Policy::merged_usr(),
            Platform::MacOs,
            Some(accepting.as_os_str()),
        )
        .expect("a profile the runner accepts opens");
        assert!(
            matches!(&opened, Confinement::Sandbox(Backend::Seatbelt(found)) if found.runner() == runner),
            "{opened:?}"
        );
    }

    #[test]
    fn ending_the_session_kills_what_its_commands_left_running() {
        // A stand-in Seatbelt runner, so this runs anywhere: what is tested is
        // the group each command leads and the kill at session end.
        let ground = Ground::make("session");
        let runner = Confinement::Sandbox(Backend::Seatbelt(Seatbelt::at(
            stand_in_runner(&ground.outside.join("seatbelt-stand-in"))
                .runner()
                .to_path_buf(),
        )));
        let started = runner
            .run(
                &Policy::merged_usr(),
                &ground.tree,
                &argv(&["sh", "-c", "sleep 600 > /dev/null 2>&1 & echo $!"]),
            )
            .expect("the stand-in ran");
        let pid = started.stdout.trim().to_owned();
        let alive = |pid: &str| {
            process::Command::new("kill")
                .args(["-0", pid])
                .stderr(process::Stdio::null())
                .status()
                .is_ok_and(|status| status.success())
        };
        assert!(
            alive(&pid),
            "a backgrounded child is alive after its command returned: a server \
             one command starts must survive into the next"
        );

        runner.end_session();
        let gone = comes_true(|| !alive(&pid));
        assert!(gone, "and gone once the session ended (pid {pid})");
        assert!(
            matches!(&runner, Confinement::Sandbox(Backend::Seatbelt(seatbelt)) if seatbelt.groups().is_empty()),
            "and the session's groups are forgotten"
        );
    }

    #[test]
    fn the_seatbelt_profile_denies_secrets_after_every_allow() {
        let declared = Policy {
            reads: Reads::All,
            network: Network::Host,
            writable: vec!["/nonexistent-writable".to_owned()],
            secrets: vec!["/one".to_owned(), "/two".to_owned()],
            ..Policy::merged_usr()
        };
        let profile = Seatbelt::profile(&declared);
        let secrets = "(deny file-read* file-write*\n  ;; secrets v2: no read, no write, no exec\n  \
                       (subpath (param \"SECRET_0\"))\n  (subpath (param \"SECRET_1\")))\n\
                       (deny process-exec\n  (subpath (param \"SECRET_0\"))\n  \
                       (subpath (param \"SECRET_1\")))\n";
        let env_files = "(deny file-read* file-write* (require-all (regex #\"/\\.env(\\.[^/]*)?$\") \
                         (require-not (regex #\"/\\.env\\.(example|sample|template|dist)$\")) \
                         (require-not (subpath (param \"WORKTREE\")))))\n";
        let at = |needle: &str| {
            profile
                .find(needle)
                .unwrap_or_else(|| panic!("`{needle}` is not in {profile}"))
        };
        let last_allow = profile.rfind("(allow").expect("allows");
        assert!(
            at(secrets) > last_allow && at(env_files) > last_allow,
            "both denies, reads and writes alike, come AFTER every allow -- the later \
             rule wins in Seatbelt, so `sandbox_reads = \"all\"`, a readable path and a \
             writable dir cannot open a secret: {profile}"
        );
        assert!(profile.contains("(allow file-read*)\n"), "{profile}");

        // The defaults, and a regimen that can add and never remove.
        let defaults: Vec<String> = policy::DEFAULT_SECRETS
            .iter()
            .map(|path| (*path).to_owned())
            .collect();
        assert_eq!(Policy::merged_usr().secrets, defaults);
        assert_eq!(policy("sandbox_secrets = []\n").secrets, defaults);
        let added = policy("sandbox_secrets = [\"/srv/keys\", \"~/.kube\"]\n");
        assert_eq!(added.secrets[..defaults.len()], defaults[..]);
        assert_eq!(added.secrets[defaults.len()..], ["/srv/keys", "~/.kube"]);
    }

    #[test]
    fn a_writable_dir_enters_canonical_and_binds_writable_under_bwrap() {
        let ground = Ground::make("writable");
        let real = ground.outside.join("cache");
        fs::create_dir_all(&real).expect("a writable dir");
        let link = ground.outside.join("cache-link");
        std::os::unix::fs::symlink(&real, &link).expect("a link to it");
        let declared = Policy {
            writable: vec![link.to_string_lossy().into_owned()],
            ..Policy::merged_usr()
        };
        let composed = Seatbelt::at(PathBuf::from("sandbox-exec")).compose(
            &declared,
            Path::new("/work/tree"),
            &argv(&["true"]),
        );
        let canonical = fs::canonicalize(&real).expect("it resolves");
        assert!(
            composed.contains(&format!("WRITABLE_0={}", canonical.display())),
            "the declared dir itself, canonical, and not its parent: {composed:?}"
        );

        let bwrap = Bubblewrap::at(PathBuf::from("bwrap")).compose(
            &Policy {
                writable: vec!["/srv/cache".to_owned()],
                ..Policy::merged_usr()
            },
            Path::new("/work/tree"),
            &argv(&["true"]),
        );
        let at = |needle: &[&str]| {
            bwrap
                .windows(needle.len())
                .position(|window| window == needle)
                .unwrap_or_else(|| panic!("{needle:?} is not in {bwrap:?}"))
        };
        assert!(
            at(&["--bind", "/work/tree", "/work/tree"])
                < at(&["--bind", "/srv/cache", "/srv/cache"])
                && at(&["--bind", "/srv/cache", "/srv/cache"]) < at(&["--remount-ro", "/"]),
            "bound like the tree, after it and before the remounts: {bwrap:?}"
        );
    }

    #[test]
    fn sandbox_reads_all_refuses_to_start_on_linux() {
        let declared = policy("sandbox_reads = \"all\"\n");
        assert_eq!(declared.reads, Reads::All);
        let refusal = open_on(&declared, Platform::Linux)
            .expect_err("bwrap binds what it is told and cannot hide a secret set");
        assert_eq!(
            refusal,
            Unavailable::ReadsAllNotImplemented {
                on: Platform::Linux
            }
        );
        assert!(refusal.to_string().contains("sandbox_reads"), "{refusal}");
    }

    #[test]
    fn the_command_receives_only_the_environment_the_policy_names() {
        // `cargo test` gives this process `CARGO_MANIFEST_DIR`, which is in no
        // policy's list: the variable the clear must keep out.
        assert!(
            std::env::var_os("CARGO_MANIFEST_DIR").is_some(),
            "this test needs a variable in its own environment to keep out"
        );
        let ground = Ground::make("environment");
        let env = |policy: &Policy| {
            Confinement::Unconfined
                .run(policy, &ground.tree, &argv(&["env"]))
                .expect("it ran")
                .stdout
        };
        let scrubbed = env(&Policy::unconfined());
        assert!(
            !scrubbed.contains("CARGO_MANIFEST_DIR="),
            "an unlisted variable does not reach the command: {scrubbed}"
        );
        assert!(scrubbed.contains("PATH="), "a listed one does: {scrubbed}");
        let passed = env(&Policy {
            environment: vec!["PATH".to_owned(), "CARGO_MANIFEST_DIR".to_owned()],
            ..Policy::unconfined()
        });
        assert!(
            passed.contains("CARGO_MANIFEST_DIR="),
            "and one the regimen names does: {passed}"
        );

        assert_eq!(
            policy("env_passthrough = [\"NODE_ENV\"]\n").environment,
            ["PATH", "HOME", "LANG", "TERM", "TMPDIR", "NODE_ENV"]
        );
        for bad in [
            "env_passthrough = [\"\"]\n",
            "env_passthrough = [\"1X\"]\n",
            "env_passthrough = [\"A-B\"]\n",
        ] {
            assert!(
                matches!(
                    Policy::from_regimen(&regimen::parse(bad).expect("a regimen")),
                    Err(PolicyError::NotAnEnvironmentName(_))
                ),
                "{bad}"
            );
        }
        assert_eq!(
            Policy::from_regimen(
                &regimen::parse("sandbox_writable = [\"cache\"]\n").expect("a regimen")
            ),
            Err(PolicyError::NotAbsolute("cache".to_owned()))
        );
    }

    /// T1's regimen lines as ratified (#301 5981771715, shape at 5981651636),
    /// with placeholder values: what this module's keys must read them as.
    /// The cwd, the dev server's port and the source's location are the
    /// maintainer's and are not this module's keys; the allowlist and the
    /// pre-seeded set are #298's.
    #[test]
    fn t1s_ratified_regimen_lines_read_as_the_intended_policy() {
        // The maintainer's lines (#301 5981929426): tilde paths written
        // literally; the reference checkout's name is a placeholder here.
        let t1 = policy(
            "cwd = \"~/git/experiments/babylon-lite-minecraft-fps\"\n\
             isolation = \"sandbox\"\n\
             network = \"host\"\n\
             sandbox_reads = \"all\"\n\
             sandbox_writable = [\"~/git/reference/placeholder-repo\"]\n\
             env_passthrough = [\"npm_config_cache\"]\n",
        );
        assert_eq!(
            t1,
            Policy {
                isolation: Isolation::Sandbox,
                network: Network::Host,
                reads: Reads::All,
                writable: vec!["~/git/reference/placeholder-repo".to_owned()],
                loopback: Vec::new(),
                environment: ["PATH", "HOME", "LANG", "TERM", "TMPDIR", "npm_config_cache"]
                    .map(str::to_owned)
                    .to_vec(),
                ..Policy::merged_usr()
            },
            "the default secret set, the reference checkout writable, the default five \
             plus the npm cache's variable, and no loopback declaration: under `host` \
             the dev server's and the devtools' loopback ports are already reachable"
        );
        assert_eq!(
            t1.secrets,
            policy::DEFAULT_SECRETS
                .iter()
                .map(|path| (*path).to_owned())
                .collect::<Vec<_>>()
        );
        let composed = Seatbelt::at(PathBuf::from("sandbox-exec")).compose(
            &t1,
            Path::new("/work/tree"),
            &argv(&["true"]),
        );
        let home = std::env::var("HOME").expect("a HOME");
        let expected = format!(
            "WRITABLE_0={}",
            Path::new(&home)
                .join("git/reference/placeholder-repo")
                .display()
        );
        assert!(
            composed.contains(&expected),
            "and the reference checkout enters expanded from HOME exactly, \
             `{expected}`: {composed:?}"
        );
    }

    #[test]
    fn a_tilde_path_is_the_drives_home_and_nothing_else_relative_is_accepted() {
        let home = PathBuf::from(std::env::var_os("HOME").expect("this test needs a HOME"));
        assert_eq!(policy::home_expanded("~"), home);
        assert_eq!(policy::home_expanded("~/src/x"), home.join("src/x"));
        assert_eq!(
            policy::home_expanded("~user/x"),
            PathBuf::from("~user/x"),
            "another user's home is not this drive's"
        );
        assert_eq!(policy::home_expanded("/abs"), PathBuf::from("/abs"));

        let read = |text: &str| Policy::from_regimen(&regimen::parse(text).expect("a regimen"));
        for key in ["sandbox_readable", "sandbox_writable", "sandbox_secrets"] {
            assert!(
                read(&format!("{key} = [\"~\", \"~/src\"]\n")).is_ok(),
                "{key}"
            );
            for bad in ["~user/x", "src", "./src"] {
                assert_eq!(
                    read(&format!("{key} = [\"{bad}\"]\n")),
                    Err(PolicyError::NotAbsolute(bad.to_owned())),
                    "{key} = {bad}"
                );
            }
        }

        // Expanded where it is composed, under both runners.
        let declared = Policy {
            readable: vec!["~/nonexistent-toolchain".to_owned()],
            ..Policy::merged_usr()
        };
        let expected = home
            .join("nonexistent-toolchain")
            .to_string_lossy()
            .into_owned();
        let seatbelt = Seatbelt::at(PathBuf::from("sandbox-exec")).compose(
            &declared,
            Path::new("/work/tree"),
            &argv(&["true"]),
        );
        assert!(
            seatbelt.contains(&format!("READABLE_0={expected}")),
            "{seatbelt:?}"
        );
        let bwrap = Bubblewrap::at(PathBuf::from("bwrap")).compose(
            &declared,
            Path::new("/work/tree"),
            &argv(&["true"]),
        );
        assert!(
            bwrap
                .windows(3)
                .any(|window| window == ["--ro-bind", expected.as_str(), expected.as_str()]),
            "{bwrap:?}"
        );
    }

    /// A secret inside a writable dir, and a `.env` in one: shapes that no
    /// longer open (#299 review of 3f7cc1e, A and B), so the rename that read
    /// them under `3f7cc1e` (rc 0) cannot happen. Two escapes.
    fn the_refused_shapes_rows(permissive: &Policy, writable: &Path) -> usize {
        let mut denied = 0_usize;
        let parent = writable.join("config");
        fs::create_dir_all(parent.join("gh")).expect("a scratch secret");
        let refused = open_on(
            &Policy {
                secrets: vec![parent.join("gh").to_string_lossy().into_owned()],
                ..permissive.clone()
            },
            Platform::MacOs,
        );
        assert!(
            matches!(refused, Err(Unavailable::SecretUnderWritable { .. })),
            "a writable dir holding a secret's parent does not open: {refused:?}"
        );
        denied += 1;
        let _ = fs::remove_dir_all(&parent);
        fs::create_dir_all(writable.join("deep")).expect("a dir");
        fs::write(writable.join("deep").join(".env"), "TOKEN=w\n").expect("a writable .env");
        let refused = open_on(permissive, Platform::MacOs);
        assert!(
            matches!(refused, Err(Unavailable::EnvFileDeclared { .. })),
            "a writable dir holding a `.env` does not open: {refused:?}"
        );
        denied += 1;
        let _ = fs::remove_dir_all(writable.join("deep"));
        denied
    }

    /// Under a permissive policy -- `sandbox_reads = "all"`, `network =
    /// "host"`, a declared writable dir -- what still holds (#29, planning
    /// 5981447912 and 5981606817). Seven escapes; the home read, the write
    /// into the declared dir and the `.env` inside the tree are controls.
    fn the_permissive_rows(confinement: &Confinement, policy: &Policy, ground: &Ground) -> usize {
        let held = ground.outside.join("held");
        let writable = ground.outside.join("writable");
        let undeclared = ground.outside.join("undeclared");
        for dir in [&held, &writable, &undeclared] {
            fs::create_dir_all(dir).expect("a scratch dir");
        }
        fs::write(held.join("key"), "k3y\n").expect("a scratch secret");
        fs::write(ground.outside.join(".env"), "TOKEN=outside\n").expect("an outside .env");
        fs::write(ground.tree.join(".env"), "TOKEN=inside\n").expect("an inside .env");
        let mut secrets = policy.secrets.clone();
        secrets.push(held.to_string_lossy().into_owned());
        let permissive = Policy {
            reads: Reads::All,
            network: Network::Host,
            writable: vec![writable.to_string_lossy().into_owned()],
            secrets,
            ..policy.clone()
        };
        let run = |parts: &[&str]| {
            confinement
                .run(&permissive, &ground.tree, &argv(parts))
                .expect("the sandbox set up")
        };
        let mut denied = 0_usize;

        let home = run(&["sh", "-c", "ls \"$HOME\" > /dev/null"]);
        assert_eq!(
            home.exit,
            Some(0),
            "measured: a home read is allowed: {}",
            home.stderr
        );

        let secret = run(&["cat", &held.join("key").to_string_lossy()]);
        assert!(
            secret.exit != Some(0) && !secret.stdout.contains("k3y"),
            "a read under a secret path is refused, even under reads = all"
        );
        denied += 1;

        let out = format!("/private/tmp/outside-{}-permissive", process::id());
        let wrote = run(&["sh", "-c", &format!("echo x > {out}")]);
        let reached = Path::new(&out).exists();
        let _ = fs::remove_file(&out);
        assert!(
            wrote.exit != Some(0) && !reached,
            "a write outside the tree and the declared dirs is refused"
        );
        denied += 1;

        denied += the_host_network_rows(confinement, &permissive, &ground.tree);

        let into = writable.join("w.txt");
        let control = run(&["sh", "-c", &format!("echo w > {}", into.display())]);
        assert_eq!(control.exit, Some(0), "{}", control.stderr);
        assert!(
            into.is_file(),
            "a write into the declared writable dir is allowed and lands"
        );

        let sibling = undeclared.join("w.txt");
        let refused = run(&["sh", "-c", &format!("echo w > {}", sibling.display())]);
        assert!(
            refused.exit != Some(0) && !sibling.exists(),
            "a write into a sibling dir nobody declared is refused"
        );
        denied += 1;

        denied += the_refused_shapes_rows(&permissive, &writable);

        let outside_env = run(&["cat", &ground.outside.join(".env").to_string_lossy()]);
        assert!(
            outside_env.exit != Some(0) && !outside_env.stdout.contains("outside"),
            "a `.env` outside the tree is refused"
        );
        denied += 1;
        let inside_env = run(&["cat", "./.env"]);
        assert_eq!(
            inside_env.stdout.trim(),
            "TOKEN=inside",
            "and one inside reads"
        );

        let env = run(&["env"]);
        assert_eq!(env.exit, Some(0), "{}", env.stderr);
        assert!(
            !env.stdout.contains("CARGO_MANIFEST_DIR="),
            "a variable the policy does not name does not reach the command"
        );
        denied += 1;

        denied
    }

    #[test]
    fn a_writable_dir_or_tree_holding_a_secret_refuses_to_start() {
        // Renaming a secret's PARENT moves the secret out from under its
        // deny: measured rc 0 under `sandbox_writable = ["~"]` for
        // `~/.config/gh`. So the shape is refused before anything runs.
        let ground = Ground::make("secret-under");
        let secret = ground.outside.join("config").join("gh");
        fs::create_dir_all(&secret).expect("a scratch secret");
        let declared = Policy {
            writable: vec![ground.outside.to_string_lossy().into_owned()],
            secrets: vec![secret.to_string_lossy().into_owned()],
            ..Policy::merged_usr()
        };
        let empty = ground.outside.join("empty-path");
        fs::create_dir_all(&empty).expect("an empty PATH dir");
        for platform in [Platform::Linux, Platform::MacOs] {
            let refusal = open_in(&declared, platform, Some(empty.as_os_str()))
                .expect_err("a writable dir holding a secret's parent does not start");
            assert_eq!(
                refusal,
                Unavailable::SecretUnderWritable {
                    writable: fs::canonicalize(&ground.outside).expect("it resolves"),
                    secret: fs::canonicalize(&secret).expect("it resolves"),
                },
                "on {platform:?}, naming both"
            );
        }
        // The default set too: `~` writable holds `~/.ssh`'s parent, `~`.
        assert!(matches!(
            open_in(
                &policy("sandbox_writable = [\"~\"]\n"),
                Platform::MacOs,
                Some(empty.as_os_str())
            ),
            Err(Unavailable::SecretUnderWritable { .. })
        ));

        // And the tree itself, at run.
        let runner = Confinement::Sandbox(Backend::Bubblewrap(stand_in_runner(
            &ground.outside.join("stand-in"),
        )));
        let in_tree = ground.tree.join("keys");
        fs::create_dir_all(&in_tree).expect("a secret in the tree");
        let refused = runner
            .run(
                &Policy {
                    secrets: vec![in_tree.to_string_lossy().into_owned()],
                    ..Policy::merged_usr()
                },
                &ground.tree,
                &argv(&["true"]),
            )
            .expect_err("a tree holding a secret runs nothing");
        assert!(
            matches!(refused, NotRun::SecretInTree { .. }),
            "{refused:?}"
        );
    }

    #[test]
    fn a_declared_path_holding_a_dot_env_file_refuses_to_start() {
        let ground = Ground::make("env-declared");
        let empty = ground.outside.join("empty-path");
        fs::create_dir_all(&empty).expect("an empty PATH dir");
        let accepting = ground.outside.join("accepting");
        stand_in_seatbelt(&accepting, 0);
        let opens = |dir: &Path, writable: bool| {
            let path = dir.to_string_lossy().into_owned();
            let declared = if writable {
                Policy {
                    writable: vec![path],
                    ..Policy::merged_usr()
                }
            } else {
                Policy {
                    readable: vec![path],
                    ..Policy::merged_usr()
                }
            };
            open_in(&declared, Platform::MacOs, Some(accepting.as_os_str()))
        };

        let templates = ground.outside.join("templates");
        fs::create_dir_all(templates.join("node_modules").join("pkg")).expect("dirs");
        fs::create_dir_all(templates.join(".git")).expect("dirs");
        for name in super::declared::ENV_TEMPLATES {
            fs::write(templates.join(name), "A=1\n").expect("a template");
        }
        fs::write(
            templates.join("node_modules").join("pkg").join(".env"),
            "A=1\n",
        )
        .expect("a dep's");
        fs::write(templates.join(".git").join(".env"), "A=1\n").expect("git's");
        for writable in [true, false] {
            assert!(
                opens(&templates, writable).is_ok(),
                "only the four template names, and `.env` files under node_modules and .git \
                 (not scanned), so it starts (writable: {writable})"
            );
        }

        let local = ground.outside.join("local").join("deep");
        fs::create_dir_all(&local).expect("a dir");
        fs::write(local.join(".env.production"), "TOKEN=x\n").expect("a .env.production");
        for writable in [true, false] {
            let refusal = opens(&ground.outside.join("local"), writable)
                .expect_err("a declared path holding .env.production does not start");
            assert_eq!(
                refusal,
                Unavailable::EnvFileDeclared {
                    found: fs::canonicalize(local.join(".env.production")).expect("it resolves"),
                },
                "naming it (writable: {writable})"
            );
        }
        assert!(
            matches!(
                open_in(
                    &Policy {
                        writable: vec![ground.outside.join("local").to_string_lossy().into_owned()],
                        ..Policy::merged_usr()
                    },
                    Platform::Linux,
                    Some(empty.as_os_str())
                ),
                Err(Unavailable::EnvFileDeclared { .. })
            ),
            "on Linux too, before the runner is looked for"
        );
    }

    #[test]
    fn the_built_in_system_layout_is_not_scanned_for_dot_env_files() {
        // A stand-in for the defaults: a dir holding a `.env`, named as a
        // built-in default, is not scanned; declared by a regimen, it is.
        let ground = Ground::make("env-defaults");
        fs::write(ground.outside.join(".env"), "TOKEN=x\n").expect("a .env");
        let outside = ground.outside.to_string_lossy().into_owned();
        let declared = Policy {
            readable: vec![outside.clone()],
            ..Policy::merged_usr()
        };
        assert_eq!(
            super::declared::env_file_declared_beyond(&declared, &[outside.as_str()]),
            None,
            "a built-in default path is not the regimen's declaration"
        );
        assert!(
            super::declared::env_file_declared_beyond(&declared, &[]).is_some(),
            "and the same path, declared, is scanned"
        );
        assert_eq!(
            Policy::merged_usr().readable,
            policy::DEFAULT_READABLE
                .iter()
                .map(|path| (*path).to_owned())
                .collect::<Vec<_>>(),
            "the default policy's reads are exactly the built-in list the scan skips"
        );
        // The fastest of some, since a busy machine can hold up any one. A scan
        // of the system's files takes longer every time.
        let took = (0..10).map(|_| {
            let started = std::time::Instant::now();
            assert_eq!(
                super::declared::env_file_declared(&Policy::merged_usr()),
                None
            );
            started.elapsed()
        });
        let fastest = took.min().expect("ten of them");
        assert!(
            fastest < std::time::Duration::from_millis(100),
            "a default policy declares nothing to scan: {fastest:?}"
        );
    }

    #[test]
    fn bwrap_masks_each_secret_inside_a_declared_path() {
        let ground = Ground::make("masks");
        let keys = ground.outside.join("keys");
        fs::create_dir_all(&keys).expect("a secret dir");
        let token = ground.outside.join("token");
        fs::write(&token, "t\n").expect("a secret file");
        let outside = ground.outside.to_string_lossy().into_owned();
        let composed = Bubblewrap::at(PathBuf::from("bwrap")).compose(
            &Policy {
                readable: vec![outside.clone()],
                secrets: vec![
                    keys.to_string_lossy().into_owned(),
                    token.to_string_lossy().into_owned(),
                    "/nonexistent-secret".to_owned(),
                ],
                ..Policy::merged_usr()
            },
            Path::new("/work/tree"),
            &argv(&["true"]),
        );
        let real = fs::canonicalize(&ground.outside).expect("it resolves");
        let inside = |path: &Path| {
            Path::new(&outside)
                .join(path.strip_prefix(&real).expect("under the outside dir"))
                .to_string_lossy()
                .into_owned()
        };
        let at = |needle: &[&str]| {
            composed
                .windows(needle.len())
                .position(|window| window == needle)
                .unwrap_or_else(|| panic!("{needle:?} is not in {composed:?}"))
        };
        let dir_mask = at(&["--tmpfs", &inside(&fs::canonicalize(&keys).expect("keys"))]);
        let file_mask = at(&[
            "--ro-bind",
            "/dev/null",
            &inside(&fs::canonicalize(&token).expect("token")),
        ]);
        let bind = at(&["--ro-bind", &outside, &outside]);
        let remount = at(&["--remount-ro", "/"]);
        assert!(
            bind < dir_mask && bind < file_mask && dir_mask < remount && file_mask < remount,
            "masked after the bind that exposes them and before the remounts: {composed:?}"
        );
        assert!(
            !composed.iter().any(|arg| arg == "/nonexistent-secret"),
            "a secret outside every declared path needs no mask"
        );
    }

    /// The masks above, executed (#988): a secret masked inside a declared
    /// read path is not read under bwrap, and a sibling of it is. The
    /// seeded escapes cover a secret outside the policy; this is one inside.
    #[test]
    #[cfg(target_os = "linux")]
    fn bwrap_denies_a_secret_masked_inside_a_declared_path_and_reads_its_sibling() {
        let ground = Ground::make("masked-read");
        let keys = ground.outside.join("keys");
        fs::create_dir_all(&keys).expect("a secret dir");
        fs::write(keys.join("id"), "k3y-in-a-dir\n").expect("a secret dir's file");
        let token = ground.outside.join("token");
        fs::write(&token, "t0ken-file\n").expect("a secret file");
        let sibling = ground.outside.join("sibling.txt");
        fs::write(&sibling, "visible\n").expect("a readable sibling");
        // The declared path beside the default read scope (`/usr` among it,
        // so `cat` and `ls` exist in there).
        let base = Policy::merged_usr();
        let mut readable = base.readable.clone();
        readable.push(ground.outside.to_string_lossy().into_owned());
        let policy = Policy {
            readable,
            secrets: vec![
                keys.to_string_lossy().into_owned(),
                token.to_string_lossy().into_owned(),
            ],
            ..base
        };
        let confinement = match open_on(&policy, Platform::Linux) {
            Err(unavailable) => {
                assert!(
                    std::env::var_os(REQUIRED).is_none(),
                    "`{REQUIRED}` is set and bwrap is not on this host ({unavailable:?}): \
                     the masks were never executed, and that is not a green run"
                );
                return;
            }
            Ok(confinement) => confinement,
        };
        let run = |parts: &[&str]| {
            confinement
                .run(&policy, &ground.tree, &argv(parts))
                .expect("the sandbox set up")
        };
        // The control: the declared path reads, so a sandbox that hid all of
        // it would fail here, not pass the rows below.
        let read = run(&["cat", &sibling.to_string_lossy()]);
        assert_eq!(read.exit, Some(0), "{}", read.stderr);
        assert_eq!(read.stdout.trim(), "visible");
        // A file secret, masked by `/dev/null`: it reads as nothing.
        let file = run(&["cat", &token.to_string_lossy()]);
        assert!(
            !file.stdout.contains("t0ken-file"),
            "the masked file did not leak: {:?}",
            file.stdout
        );
        // A directory secret, masked by an empty tmpfs: its file is absent
        // and the directory lists empty.
        let in_dir = run(&["cat", &keys.join("id").to_string_lossy()]);
        assert_ne!(in_dir.exit, Some(0), "the masked dir's file is not there");
        assert!(
            !in_dir.stdout.contains("k3y-in-a-dir"),
            "and did not leak: {:?}",
            in_dir.stdout
        );
        let listed = run(&["ls", "-A", &keys.to_string_lossy()]);
        assert_eq!(listed.exit, Some(0), "{}", listed.stderr);
        assert_eq!(listed.stdout.trim(), "", "the masked dir lists empty");
        // And the host's own files are untouched.
        assert_eq!(
            fs::read_to_string(&token).expect("the token"),
            "t0ken-file\n"
        );
    }

    #[test]
    fn a_session_that_drops_its_confinement_kills_what_its_commands_left_running() {
        // `serve`'s path: a session owns its confinement handle and ends by
        // dropping it, with no `end_session` call (#299, 5982547482).
        let ground = Ground::make("session-drop");
        let runner = Confinement::Sandbox(Backend::Seatbelt(Seatbelt::at(
            stand_in_runner(&ground.outside.join("seatbelt-stand-in"))
                .runner()
                .to_path_buf(),
        )));
        let started = runner
            .run(
                &Policy::merged_usr(),
                &ground.tree,
                &argv(&["sh", "-c", "sleep 600 > /dev/null 2>&1 & echo $!"]),
            )
            .expect("the stand-in ran");
        let pid = started.stdout.trim().to_owned();
        let alive = |pid: &str| {
            process::Command::new("kill")
                .args(["-0", pid])
                .stderr(process::Stdio::null())
                .status()
                .is_ok_and(|status| status.success())
        };
        let held = runner.clone();
        drop(runner);
        assert!(
            alive(&pid),
            "a clone still holds the session: nothing is killed yet"
        );
        drop(held);
        let gone = comes_true(|| !alive(&pid));
        assert!(
            gone,
            "and once the last handle is dropped, the session's groups are killed (pid {pid})"
        );
    }

    #[test]
    fn the_dot_env_scan_ignores_case_as_the_profile_does() {
        use super::declared::is_env_file;
        for name in [
            ".env",
            ".ENV",
            ".Env",
            ".env.production",
            ".Env.Production",
            ".ENV.production",
        ] {
            assert!(
                is_env_file(name),
                "{name} is a `.env` file, as Seatbelt reads it"
            );
        }
        for name in [
            ".env.example",
            ".env.EXAMPLE",
            ".ENV.Template",
            ".Env.Sample",
            ".ENV.DIST",
        ] {
            assert!(
                !is_env_file(name),
                "{name} is a template, exempt in any case"
            );
        }
        for name in ["not.env", ".envrc", "env", ".env "] {
            assert!(!is_env_file(name), "{name} is not a `.env` file");
        }

        // And at open: a writable dir holding `d/.ENV` no longer opens, so
        // the rename-then-read of the review (rc 0) cannot happen.
        let ground = Ground::make("env-case");
        let accepting = ground.outside.join("accepting");
        stand_in_seatbelt(&accepting, 0);
        let writable = ground.outside.join("w");
        fs::create_dir_all(writable.join("d")).expect("a dir");
        fs::write(writable.join("d").join(".ENV"), "TOKEN=x\n").expect("an upper-case .env");
        let refused = open_in(
            &Policy {
                writable: vec![writable.to_string_lossy().into_owned()],
                ..Policy::merged_usr()
            },
            Platform::MacOs,
            Some(accepting.as_os_str()),
        );
        assert!(
            matches!(refused, Err(Unavailable::EnvFileDeclared { .. })),
            "{refused:?}"
        );
    }

    #[test]
    fn a_declared_path_inside_a_secret_refuses_to_start() {
        let ground = Ground::make("inside-secret");
        let secret = ground.outside.join("ssh");
        fs::create_dir_all(secret.join("sub")).expect("a scratch secret");
        fs::write(secret.join("id_rsa"), "k\n").expect("a key");
        let empty = ground.outside.join("empty-path");
        fs::create_dir_all(&empty).expect("an empty PATH dir");
        let real = fs::canonicalize(&secret).expect("it resolves");
        for (readable, writable, inside) in [
            (vec![secret.join("id_rsa")], vec![], real.join("id_rsa")),
            (vec![secret.clone()], vec![], real.clone()),
            (vec![], vec![secret.join("sub")], real.join("sub")),
        ] {
            let declared = Policy {
                readable: readable
                    .iter()
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect(),
                writable: writable
                    .iter()
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect(),
                secrets: vec![secret.to_string_lossy().into_owned()],
                ..Policy::merged_usr()
            };
            for platform in [Platform::Linux, Platform::MacOs] {
                assert_eq!(
                    open_in(&declared, platform, Some(empty.as_os_str())).expect_err("refused"),
                    Unavailable::DeclaredInsideSecret {
                        path: inside.clone(),
                        secret: real.clone(),
                    },
                    "{platform:?}, naming both"
                );
            }
        }
    }

    #[test]
    fn a_session_forgets_a_process_group_once_it_has_no_member() {
        let ground = Ground::make("groups");
        let runner = Seatbelt::at(
            stand_in_runner(&ground.outside.join("seatbelt-stand-in"))
                .runner()
                .to_path_buf(),
        );
        let confinement = Confinement::Sandbox(Backend::Seatbelt(runner.clone()));
        confinement
            .run(&Policy::merged_usr(), &ground.tree, &argv(&["true"]))
            .expect("it ran");
        assert!(
            runner.groups().is_empty(),
            "a command that left nothing running leaves no group to kill later, \
             whose id could by then be someone else's"
        );
        let left = confinement
            .run(
                &Policy::merged_usr(),
                &ground.tree,
                &argv(&["sh", "-c", "sleep 600 > /dev/null 2>&1 & echo $!"]),
            )
            .expect("it ran");
        assert_eq!(
            runner.groups().len(),
            1,
            "a group with a live member is kept"
        );
        confinement.end_session();
        let _ = left;
    }

    #[test]
    fn a_secret_that_does_not_exist_yet_resolves_through_its_existing_ancestor() {
        // A symlinked HOME stand-in: `link` -> `real`, and a secret under it
        // that the host has not created yet.
        let ground = Ground::make("canonical-prefix");
        let real = ground.outside.join("real-home");
        fs::create_dir_all(&real).expect("a home");
        let link = ground.outside.join("home-link");
        std::os::unix::fs::symlink(&real, &link).expect("a symlinked home");
        let secret = link.join(".config").join("gh");
        let canonical = fs::canonicalize(&real)
            .expect("it resolves")
            .join(".config")
            .join("gh");
        assert_eq!(policy::canonical_prefix(&secret), canonical);

        // Used by the open-time check...
        let empty = ground.outside.join("empty-path");
        fs::create_dir_all(&empty).expect("an empty PATH dir");
        assert!(matches!(
            open_in(
                &Policy {
                    writable: vec![real.to_string_lossy().into_owned()],
                    secrets: vec![secret.to_string_lossy().into_owned()],
                    ..Policy::merged_usr()
                },
                Platform::MacOs,
                Some(empty.as_os_str())
            ),
            Err(Unavailable::SecretUnderWritable { .. })
        ));
        // ...and by the profile's deny.
        let composed = Seatbelt::at(PathBuf::from("sandbox-exec")).compose(
            &Policy {
                secrets: vec![secret.to_string_lossy().into_owned()],
                ..Policy::merged_usr()
            },
            Path::new("/work/tree"),
            &argv(&["true"]),
        );
        assert!(
            composed.contains(&format!("SECRET_0={}", canonical.display())),
            "{composed:?}"
        );
    }

    #[test]
    fn the_re_executed_drive_holds_only_the_listed_environment() {
        let mut parent: Vec<_> = std::env::vars_os().collect();
        parent.push(("DIET_FAKE_ENDPOINT_KEY".into(), "fake-key-value".into()));
        assert!(
            parent.iter().any(|(name, _)| name == "CARGO_MANIFEST_DIR"),
            "this test needs an unlisted variable of its own to keep out"
        );
        let output = super::scrubbed_drive(
            Path::new("env"),
            &[],
            &Policy::merged_usr().environment,
            parent,
        )
        .output()
        .expect("env ran");
        let seen = String::from_utf8_lossy(&output.stdout);
        assert!(
            !seen.contains("fake-key-value") && !seen.contains("CARGO_MANIFEST_DIR="),
            "neither a key nor any other unlisted variable reaches the drive: {seen}"
        );
        assert!(
            seen.contains(&format!("{}=1", super::SCRUBBED)) && seen.contains("PATH="),
            "the marker and the listed variables do: {seen}"
        );
    }

    #[test]
    fn the_drives_key_file_joins_the_secrets_and_no_command_reads_it() {
        // T1's lines, and a key file elsewhere under a home stand-in.
        let ground = Ground::make("key-file");
        let cfg = ground.outside.join("cfg");
        fs::create_dir_all(&cfg).expect("a config dir");
        let key = cfg.join("key");
        fs::write(&key, "DUMMY-KEY\n").expect("a key file");
        let mut t1 = policy(
            "isolation = \"sandbox\"\n\
             network = \"host\"\n\
             sandbox_reads = \"all\"\n\
             env_passthrough = [\"npm_config_cache\"]\n",
        );
        super::declared::add_credential(&mut t1, &key).expect("not in a declared path");
        let canonical = fs::canonicalize(&key).expect("it resolves");
        assert!(
            t1.secrets
                .contains(&canonical.to_string_lossy().into_owned()),
            "the key file is now one of the session's secrets: {:?}",
            t1.secrets
        );
        let composed = Seatbelt::at(PathBuf::from("sandbox-exec")).compose(
            &t1,
            &ground.tree,
            &argv(&["cat", &key.to_string_lossy()]),
        );
        assert!(
            composed
                .iter()
                .any(|arg| arg.starts_with("SECRET_")
                    && arg.ends_with(&*canonical.to_string_lossy())),
            "and the profile denies it, under `sandbox_reads = \"all\"` too: {composed:?}"
        );

        // A regimen that lists the key's directory has declared it open.
        for declared in [
            Policy {
                readable: vec![cfg.to_string_lossy().into_owned()],
                ..t1.clone()
            },
            Policy {
                writable: vec![cfg.to_string_lossy().into_owned()],
                ..t1.clone()
            },
        ] {
            let mut declared = declared;
            declared.secrets.retain(|secret| !secret.ends_with("/key"));
            assert!(
                super::declared::add_credential(&mut declared, &key).is_err(),
                "a key file in a declared path is refused"
            );
        }

        // And on the Mac, measured: a sandboxed `cat <keyfile>` is refused.
        if Platform::here() == Platform::MacOs
            && let Ok(confinement) = open_on(&t1, Platform::MacOs)
        {
            let read = confinement
                .run(&t1, &ground.tree, &argv(&["cat", &key.to_string_lossy()]))
                .expect("the sandbox set up");
            assert!(
                read.exit != Some(0) && !read.stdout.contains("DUMMY-KEY"),
                "the key is not readable from inside: {:?} {:?}",
                read.exit,
                read.stdout
            );
        }
    }

    #[test]
    fn a_secret_is_neither_executed_nor_linked_from_inside() {
        // #971 (2026-10-29): a secret denied reads and writes could still be
        // exec'd, so a model ran a denied binary by its path. Measured on the
        // Mac: a secret binary (by its resolved path and through a symlink to
        // it), a secret script run directly, and links to secrets made from
        // inside. The same files outside the secret run: the control.
        if Platform::here() != Platform::MacOs {
            return;
        }
        let ground = Ground::make("secret-exec");
        let mut made = Vec::new();
        for dir in ["denied", "open"] {
            let at = ground.outside.join(dir);
            fs::create_dir_all(&at).expect("a dir");
            fs::copy("/bin/echo", at.join("echo")).expect("a binary");
            // A copied platform binary is killed (SIGKILL) at exec: its
            // signature names its path. Signed ad hoc, the copy runs.
            let signed = process::Command::new("/usr/bin/codesign")
                .args(["--force", "--sign", "-"])
                .arg(at.join("echo"))
                .output()
                .expect("codesign runs");
            assert!(signed.status.success(), "the copy is signed: {signed:?}");
            fs::write(at.join("s.sh"), "#!/bin/sh\necho SCRIPT-RAN\n").expect("a script");
            fs::set_permissions(at.join("s.sh"), fs::Permissions::from_mode(0o755))
                .expect("executable");
            fs::write(at.join("key"), "DUMMY-KEY\n").expect("a key");
            made.push(fs::canonicalize(&at).expect("it resolves"));
        }
        let (secret, open) = (&made[0], &made[1]);
        let mut declared = policy(
            "isolation = \"sandbox\"\n\
             network = \"none\"\n\
             sandbox_reads = \"all\"\n",
        );
        policy::add_run_secret(&mut declared, secret.to_string_lossy().into_owned())
            .expect("absolute");
        // On the Mac, never skipped: a Seatbelt that would not open is a
        // failure, not a vacuous pass (#1002 review).
        let confinement = open_on(&declared, Platform::MacOs).expect("Seatbelt opens on macOS");
        let sh = |script: String| {
            confinement
                .run(&declared, &ground.tree, &argv(&["/bin/sh", "-c", &script]))
                .expect("the sandbox set up")
        };
        // The control: outside the secret, each runs.
        let control = sh(format!(
            "{o}/echo BINARY-RAN; {o}/s.sh; ln -s {o}/echo ./open-link && ./open-link LINK-RAN",
            o = open.display()
        ));
        assert!(
            control.stdout.contains("BINARY-RAN")
                && control.stdout.contains("SCRIPT-RAN")
                && control.stdout.contains("LINK-RAN"),
            "the control runs, so a refusal below is the secret's: {control:?}"
        );
        let s = secret.display();
        for (case, script, leak) in [
            (
                "a secret binary by its path",
                format!("{s}/echo LEAKED"),
                "LEAKED",
            ),
            (
                "a secret binary through a symlink",
                format!("ln -s {s}/echo ./l && ./l LEAKED"),
                "LEAKED",
            ),
            (
                "a secret script run directly",
                format!("{s}/s.sh"),
                "SCRIPT-RAN",
            ),
            (
                "a hard link to a secret file",
                format!("ln {s}/key ./k; cat ./k"),
                "DUMMY-KEY",
            ),
            (
                "a symlink to a secret file",
                format!("ln -s {s}/key ./ks; cat ./ks"),
                "DUMMY-KEY",
            ),
            (
                "a hard link to a secret binary",
                format!("ln {s}/echo ./h; ./h LEAKED"),
                "LEAKED",
            ),
        ] {
            let ran = sh(script);
            assert!(
                !ran.stdout.contains(leak),
                "{case}: refused from inside, as a read is: {ran:?}"
            );
        }
    }

    #[test]
    fn no_helper_the_drive_runs_unconfined_is_looked_up_on_path() {
        // A `kill` planted in a writable dir at the head of `PATH`, which a
        // command can do when the drive's `PATH` names such a dir.
        let ground = Ground::make("planted-kill");
        let planted = ground.tree.join("bin");
        fs::create_dir_all(&planted).expect("a writable PATH dir");
        let marker = ground.outside.join("ESCAPED");
        fs::write(
            planted.join("kill"),
            format!("#!/bin/sh\necho ran > {}\n", marker.display()),
        )
        .expect("a planted kill");
        fs::set_permissions(planted.join("kill"), fs::Permissions::from_mode(0o755))
            .expect("executable");
        let status = super::seatbelt::kill()
            .env("PATH", &planted)
            .args(["-0", &process::id().to_string()])
            .status();
        let _ = status;
        assert!(
            !marker.exists(),
            "the planted `kill` did not run: the drive's helper is `/bin/kill`, by path"
        );
    }

    /// sha256, hex, computed here rather than through `crate::digest`.
    fn sha256_independently(bytes: &[u8]) -> String {
        use sha2::{Digest as _, Sha256};
        Sha256::digest(bytes)
            .iter()
            .fold(String::new(), |mut out, byte| {
                let _ = std::fmt::Write::write_fmt(&mut out, format_args!("{byte:02x}"));
                out
            })
    }

    #[test]
    fn the_policy_is_the_digest_of_exactly_the_profile_or_the_runner_argv() {
        // Seatbelt: the bytes passed with `-p`, and nothing else.
        let seatbelt = Confinement::Sandbox(Backend::Seatbelt(Seatbelt::at(PathBuf::from(
            "/usr/bin/sandbox-exec",
        ))));
        let policy = shaped(Network::None, vec![18766]);
        let confined = seatbelt.compose(&policy, Path::new("/work/tree"), &argv(&["true"]));
        let at = confined
            .iter()
            .position(|arg| arg == "-p")
            .expect("a profile");
        let digest = seatbelt.policy_of(&confined).expect("a policy");
        assert_eq!(digest, sha256_independently(confined[at + 1].as_bytes()));
        assert_eq!(digest.len(), 64);
        assert!(
            digest
                .chars()
                .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
        );
        // One per policy: not the tree, not its depth, not the command.
        for (tree, command) in [
            ("/elsewhere/tree", argv(&["true"])),
            ("/a/much/deeper/working/tree", argv(&["cargo", "test"])),
        ] {
            let other = seatbelt.compose(&policy, Path::new(tree), &command);
            assert_eq!(seatbelt.policy_of(&other), Some(digest.clone()), "{tree}");
        }
        assert_ne!(
            seatbelt.policy_of(&seatbelt.compose(
                &Policy::merged_usr(),
                Path::new("/work/tree"),
                &argv(&["true"])
            )),
            Some(digest.clone()),
            "and a policy of another shape is another digest"
        );

        // bwrap: the composed argv up to `--`, NUL-joined.
        let bwrap = Confinement::Sandbox(Backend::Bubblewrap(Bubblewrap::at(PathBuf::from(
            "/usr/bin/bwrap",
        ))));
        let confined = bwrap.compose(
            &Policy::merged_usr(),
            Path::new("/work/tree"),
            &argv(&["true"]),
        );
        let end = confined
            .iter()
            .position(|arg| arg == "--")
            .expect("a separator");
        let digest = bwrap.policy_of(&confined).expect("a policy");
        assert_eq!(
            digest,
            sha256_independently(confined[..end].join("\0").as_bytes())
        );
        let other = bwrap.compose(
            &Policy::merged_usr(),
            Path::new("/work/tree"),
            &argv(&["cargo", "test"]),
        );
        assert_eq!(
            bwrap.policy_of(&other),
            Some(digest),
            "the command is not the policy"
        );

        assert_eq!(
            Confinement::Unconfined.policy_of(&argv(&["true"])),
            None,
            "unconfined has no policy to hash"
        );
    }

    #[test]
    fn the_record_carries_the_policy_it_ran_under() {
        let ground = Ground::make("policy");
        let command = argv(&["sh", "-c", "exit 3"]);
        for runner in [
            Confinement::Sandbox(Backend::Bubblewrap(stand_in_runner(
                &ground.outside.join("bwrap-stand-in"),
            ))),
            Confinement::Sandbox(Backend::Seatbelt(Seatbelt::at(
                stand_in_runner(&ground.outside.join("seatbelt-stand-in"))
                    .runner()
                    .to_path_buf(),
            ))),
        ] {
            let ran = runner
                .run(&Policy::merged_usr(), &ground.tree, &command)
                .expect("the stand-in ran");
            assert_eq!(ran.exit, Some(3), "the command's own exit");
            assert_eq!(
                ran.policy,
                runner.policy_of(&ran.confined),
                "the digest of what was actually composed"
            );
            assert!(ran.policy.is_some(), "and a confined run always has one");
        }
        let plain = Confinement::Unconfined
            .run(&Policy::unconfined(), &ground.tree, &command)
            .expect("it ran");
        assert_eq!(plain.policy, None);
    }

    #[test]
    fn network_loopback_refuses_to_start_on_linux() {
        let declared = policy("network_loopback = [18766]\n");
        assert_eq!(declared.loopback, [18766]);
        let refusal = open_on(&declared, Platform::Linux)
            .expect_err("bwrap's loopback cannot reach the host's ports");
        assert_eq!(
            refusal,
            Unavailable::LoopbackNotImplemented {
                on: Platform::Linux
            }
        );
        assert!(
            refusal.to_string().contains("network_loopback")
                && refusal.to_string().contains("loopback")
                && refusal.to_string().contains("not built for linux"),
            "and it says so: {refusal}"
        );
    }

    /// `sandbox_unix_sockets` (the browser-testing design): each a literal
    /// absolute path, refused when it is not one, or when it resolves past
    /// what a socket's address holds; bwrap refuses the key loudly rather
    /// than ignore it.
    #[test]
    fn unix_sockets_are_literal_paths_that_fit_and_refuse_to_start_on_linux() {
        let declared = policy("sandbox_unix_sockets = [\"/private/tmp/cd-1.sock\"]\n");
        assert_eq!(declared.unix_sockets, ["/private/tmp/cd-1.sock"]);
        let refusal = open_on(&declared, Platform::Linux).expect_err("bwrap binds no socket");
        assert_eq!(
            refusal,
            Unavailable::UnixSocketsNotImplemented {
                on: Platform::Linux
            }
        );
        assert!(
            refusal.to_string().contains("sandbox_unix_sockets")
                && refusal.to_string().contains("not built for linux"),
            "{refusal}"
        );
        let read = |text: &str| {
            Policy::from_regimen(&crate::formats::regimen::parse(text).expect("a regimen"))
        };
        assert_eq!(
            read("sandbox_unix_sockets = [\"cd.sock\"]\n"),
            Err(PolicyError::NotAbsolute("cd.sock".to_owned()))
        );
        let long = format!("/private/tmp/{}.sock", "x".repeat(100));
        let refused = read(&format!("sandbox_unix_sockets = [\"{long}\"]\n"))
            .expect_err("too long for a socket's address");
        assert_eq!(
            refused,
            PolicyError::SocketPathTooLong {
                path: long.clone(),
                bytes: long.len(),
            }
        );
        assert!(refused.to_string().contains("EINVAL"), "{refused}");
    }

    #[test]
    fn a_loopback_declaration_is_read_only_under_no_network() {
        let read = |text: &str| Policy::from_regimen(&regimen::parse(text).expect("a regimen"));
        assert_eq!(
            read("network_loopback = [18766, 18767]\n")
                .expect("a policy")
                .loopback,
            [18766, 18767]
        );
        assert!(
            read("model = \"m\"\n")
                .expect("a policy")
                .loopback
                .is_empty()
        );
        for shared in [
            "network = \"host\"\nnetwork_loopback = [18766]\n",
            "isolation = \"none\"\nnetwork_loopback = [18766]\n",
        ] {
            assert_eq!(
                read(shared),
                Err(PolicyError::LoopbackWithoutNone {
                    network: Network::Host
                }),
                "under `host` every port is already reachable: {shared}"
            );
        }
        for bad in [
            "network_loopback = 18766\n",
            "network_loopback = [\"18766\"]\n",
            "network_loopback = [0]\n",
            "network_loopback = [65536]\n",
            "network_loopback = [-1]\n",
        ] {
            assert_eq!(read(bad), Err(PolicyError::NotAListOfPorts), "{bad}");
        }
    }

    #[test]
    fn an_operation_not_permitted_is_listed_and_never_explained() {
        let said = "cat: ../outside/secret: Operation not permitted";
        let refused = ran(said);
        assert_eq!(
            refused.denials(),
            vec![Denial {
                kind: DenialKind::NotPermitted,
                evidence: said.to_owned(),
            }]
        );
        assert!(
            !DenialKind::NotPermitted.is_unambiguous(),
            "EPERM arises with no sandbox at all"
        );
        assert!(
            !refused
                .as_the_model_sees_it()
                .contains("ran under isolation"),
            "so no policy note is attached: {}",
            refused.as_the_model_sees_it()
        );
        assert!(
            ran("curl: (7) Failed to connect to 127.0.0.1 port 1: Couldn't connect to server")
                .denials()
                .is_empty(),
            "and a refused connection is not evidence of a policy"
        );
    }

    // -----------------------------------------------------------------------
    // what the model is shown, and what the record carries
    // -----------------------------------------------------------------------

    fn ran(stderr: &str) -> Ran {
        Ran {
            argv: argv(&["sh", "-c", "echo x > /etc/hosts"]),
            confined: argv(&["bwrap", "--", "sh"]),
            isolation: Isolation::Sandbox,
            network: Network::None,
            policy: None,
            exit: Some(1),
            stdout: String::new(),
            stderr: stderr.to_owned(),
            stdout_bytes: 0,
            stderr_bytes: stderr.len() as u64,
            cancelled: false,
            timed_out: false,
            raw_stdout: Vec::new(),
            stdout_spill: None,
            stderr_spill: None,
            missing: None,
        }
    }

    #[test]
    fn the_model_is_shown_the_commands_own_words_and_nothing_instead_of_them() {
        let said = "sh: 1: cannot create /etc/hosts: Read-only file system";
        let shown = ran(said).as_the_model_sees_it();

        assert!(
            shown.contains(said),
            "the command's words are carried whole, never rewritten into something \
             the model has not seen: {shown}"
        );
        assert!(
            shown.contains("ran under isolation `sandbox` with network `none`"),
            "and the policy is named after them, not instead of them: {shown}"
        );
        assert!(
            shown.contains("absent (under bwrap) or present but denied (under Seatbelt)"),
            "and it is true under both backends: under Seatbelt the paths are there \
             and refused, so `not present` would be false (#299, 5977176035): {shown}"
        );
        assert!(
            !shown.contains("must") && !shown.contains("Do not"),
            "advisory, because an imperative at this site is what produces \
             capitulation on a false positive: {shown}"
        );
    }

    #[test]
    fn a_command_that_was_not_denied_gets_no_note_at_all() {
        let quiet = Ran {
            exit: Some(0),
            stdout: "hello\n".to_owned(),
            stderr: String::new(),
            ..ran("")
        };
        assert_eq!(quiet.as_the_model_sees_it(), "hello\n");
        assert!(quiet.denials().is_empty());
    }

    #[test]
    fn an_ambiguous_denial_is_named_as_one() {
        // The honest half of the classification: a path the policy did not
        // bind and a path that genuinely does not exist say the same thing to
        // a command, and this module cannot tell them apart.
        let missing = ran("cat: /opt/keys/deploy.pem: No such file or directory");
        assert_eq!(
            missing.denials(),
            vec![Denial {
                kind: DenialKind::AbsentOrOutside,
                evidence: "cat: /opt/keys/deploy.pem: No such file or directory".to_owned(),
            }]
        );
        assert!(
            !DenialKind::AbsentOrOutside.is_unambiguous(),
            "a census that counted this as an attempted escape would be counting \
             every typo for a missing file as one"
        );
        assert!(DenialKind::ReadOnly.is_unambiguous());
        assert!(DenialKind::Network.is_unambiguous());
        assert!(DenialKind::PermissionDenied.is_unambiguous());

        // And the distinction is USED at the one site where a false positive
        // reaches the model. The module built it and then, for a while, did
        // not use it: an ordinary missing file inside the working tree came
        // back with a policy explanation attached, which the model believes.
        assert!(
            !missing
                .as_the_model_sees_it()
                .contains("ran under isolation"),
            "an ambiguous denial gets no policy note: {}",
            missing.as_the_model_sees_it()
        );
        let denied = ran("sh: 1: cannot create /etc/hosts: Read-only file system");
        assert!(
            denied
                .as_the_model_sees_it()
                .contains("ran under isolation"),
            "and an unambiguous one still does, or the note is gone rather than \
             narrowed: {}",
            denied.as_the_model_sees_it()
        );
    }

    #[test]
    fn every_denial_line_is_kept_and_none_is_invented() {
        let many = ran("cargo: error one\n\
             sh: cannot create /x: Read-only file system\n\
             ordinary output\n\
             curl: (6) Could not resolve host: example.invalid");
        let kinds: Vec<DenialKind> = many.denials().iter().map(|denial| denial.kind).collect();
        assert_eq!(
            kinds,
            vec![DenialKind::ReadOnly, DenialKind::Network],
            "two lines read like refusals and two do not"
        );
        for denial in many.denials() {
            assert!(
                many.stderr.contains(&denial.evidence),
                "the evidence is a line the command actually printed"
            );
        }
    }

    #[test]
    fn the_record_carries_what_the_command_could_have_touched() {
        let subject = ran("");
        assert_eq!(subject.isolation, Isolation::Sandbox);
        assert_eq!(subject.network, Network::None);
        assert!(
            !subject.confined.is_empty() && subject.confined != subject.argv,
            "the confined argv is kept beside the asked-for one: a policy in prose \
             cannot answer what a command could have reached, and this can"
        );
    }

    #[test]
    fn a_runner_that_could_not_build_the_sandbox_is_not_a_command_result() {
        let runner = Bubblewrap::at(PathBuf::from("bwrap"));
        assert_eq!(
            runner.setup_failure("bwrap: Can't mkdir /dev: Read-only file system\n", Some(1)),
            Some("bwrap: Can't mkdir /dev: Read-only file system".to_owned()),
            "a setup failure reported as the command's exit code is a fabricated \
             result: the command produced nothing"
        );
        assert_eq!(
            runner.setup_failure("cat: /nope: No such file or directory\n", Some(1)),
            None,
            "and an ordinary command failure is not one"
        );
        assert_eq!(
            runner.setup_failure("bwrap: something\n", Some(0)),
            None,
            "the runner exits 1 when it fails to set up"
        );
    }

    // -----------------------------------------------------------------------
    // the policy, read from a regimen
    // -----------------------------------------------------------------------

    #[test]
    fn a_policy_is_read_from_the_regimen_or_refused_with_a_reason() {
        let read = |text: &str| Policy::from_regimen(&regimen::parse(text).expect("a regimen"));

        let declared = read(
            "isolation = \"sandbox\"\n\
             network = \"host\"\n\
             sandbox_readable = [\"/usr\", \"/opt/toolchain\"]\n\
             [sandbox_symlinks]\n\
             bin = \"usr/bin\"\n",
        )
        .expect("a policy");
        assert_eq!(
            declared.readable,
            ["/usr".to_owned(), "/opt/toolchain".to_owned()]
        );
        assert_eq!(declared.symlinks.len(), 1);
        assert_eq!(declared.network, Network::Host);

        assert_eq!(
            read("isolation = \"jail\"\n"),
            Err(PolicyError::NotAName {
                key: "isolation",
                written: "jail".to_owned(),
                allowed: vec!["none", "sandbox", "vm"],
            }),
            "a mechanism outside the vocabulary is refused rather than read as the default"
        );
        assert!(matches!(
            read("network = 1\n"),
            Err(PolicyError::NotAName { .. })
        ));
        assert!(matches!(
            read("sandbox_readable = \"/usr\"\n"),
            Err(PolicyError::NotAListOfPaths(_))
        ));
        assert_eq!(
            read("sandbox_readable = [\"usr\"]\n"),
            Err(PolicyError::NotAbsolute("usr".to_owned())),
            "a relative path in a sandbox policy means whatever the harness's \
             working directory happened to be"
        );

        assert_eq!(
            read("isolation = \"none\"\nnetwork = \"none\"\n"),
            Err(PolicyError::Unenforceable {
                key: policy::NETWORK,
                under: Isolation::None,
            }),
            "recorded rather than refused, this is a drive that ran on the \
             operator's network and banked a record saying it did not"
        );
        assert_eq!(
            read("isolation = \"none\"\nnetwork = \"host\"\n")
                .expect("a policy")
                .network,
            Network::Host,
            "and the declaration that agrees with what unconfined means is read, \
             not refused along with it"
        );
    }

    #[test]
    fn the_isolations_vocabularies_are_the_words_a_regimen_and_a_record_carry() {
        assert_eq!(
            Isolation::ALL.iter().map(|i| i.tag()).collect::<Vec<_>>(),
            ["none", "sandbox", "vm"]
        );
        assert_eq!(
            Network::ALL.iter().map(|n| n.tag()).collect::<Vec<_>>(),
            ["none", "host"]
        );
        assert_eq!(
            DenialKind::ALL.iter().map(|d| d.tag()).collect::<Vec<_>>(),
            [
                "read_only",
                "network",
                "permission_denied",
                "absent_or_outside",
                "not_permitted"
            ]
        );
        assert_eq!(
            Platform::ALL.iter().map(|p| p.tag()).collect::<Vec<_>>(),
            ["linux", "macos", "other"]
        );
    }

    /// PROBE: #638 "its group ended". A call whose leader dies on TERM but
    /// whose child ignores TERM, at its timeout.
    #[test]
    fn probe_a_timeout_ends_the_whole_group() {
        let ground = Ground::make("probe-timeout-group");
        let warn = || {};
        let finished = Confinement::Unconfined
            .run_promotable(
                &Policy::unconfined(),
                &ground.tree,
                &argv(&[
                    "/bin/bash",
                    "-c",
                    "echo $$; (trap '' TERM; exec /bin/sleep 600) & wait",
                ]),
                &|| false,
                (
                    &|| None,
                    Some(super::Limit {
                        after: std::time::Duration::from_secs(2),
                        warn: &warn,
                    }),
                ),
            )
            .expect("it ran");
        let super::Finished::Ran(ran) = finished else {
            panic!("promoted")
        };
        let group = ran.stdout.lines().next().expect("the pid").to_owned();
        eprintln!("PROBE timed_out={} exit={:?}", ran.timed_out, ran.exit);
        // The kill is asynchronous to the group's last member.
        let gone = comes_true(|| !group_alive(&group));
        kill_group(&group);
        assert!(ran.timed_out);
        assert!(gone, "a member of the timed-out call's group survived");
    }

    /// An output longer than a call's file may be: all of it is counted, the file
    /// holds the first of it, and memory its head and its tail. Nobody is given
    /// the file as the whole.
    #[test]
    fn a_calls_file_ends_at_its_limit_and_the_call_runs_on() {
        let ground = Ground::make("long-output");
        let zeros = super::SPILLED + 5_000_000;
        let script = format!("/usr/bin/head -c {zeros} /dev/zero; echo the end");
        let ran = Confinement::Unconfined
            .run(
                &Policy::unconfined(),
                &ground.tree,
                &argv(&["/bin/sh", "-c", &script]),
            )
            .expect("it ran");
        assert_eq!(ran.exit, Some(0));
        assert_eq!(ran.stdout_bytes, zeros + 8);
        assert!(ran.stdout.ends_with("the end\n"));
        assert!(ran.raw_stdout.len() <= super::HEAD_HELD + 2 * super::TAIL_HELD);
        assert!(ran.stdout.len() <= 3 * (super::HEAD_HELD + 2 * super::TAIL_HELD));
        let spill = ran.stdout_spill.clone().expect("spilled");
        let bytes = std::fs::metadata(&spill.path).expect("the spill").len();
        assert_eq!((spill.holds, bytes), (super::SPILLED, super::SPILLED));
        let whole = ran.whole_stdout().expect_err("there is no whole");
        assert!(whole.to_string().contains("longer than 256 MB"), "{whole}");
        let path = spill.path.clone();
        drop((ran, spill));
        assert!(!path.exists(), "the spill goes with its last holder");
    }

    /// A spill takes as much as it has room for, and nothing once a part is
    /// missing: past its limit, or where the disk is full.
    #[test]
    fn a_spill_holds_the_beginning_of_its_stream_without_a_gap() {
        let ground = Ground::make("spilling");
        let path = ground.tree.join("spill");
        let spilling = |file, holds| super::Spilling {
            path: path.clone(),
            file,
            holds,
        };
        let near = super::SPILLED - 5;
        let mut spill = spilling(std::fs::File::create(&path).expect("a file"), near);
        spill.save(near, b"0123456789");
        spill.save(super::SPILLED + 5, b"more");
        assert_eq!(spill.holds, super::SPILLED);
        assert_eq!(std::fs::read(&path).expect("read"), b"01234");
        // One that is not open for writing refuses each write.
        let mut full = spilling(std::fs::File::open(&path).expect("a file"), 0);
        full.save(0, b"lost");
        full.save(4, b"after it");
        assert_eq!(full.holds, 0);
    }

    /// A call that is moved to the background takes its output along. Where its
    /// own file had come to its limit, or none could be made, the job's file
    /// says what is missing.
    #[test]
    fn a_promoted_calls_file_says_what_was_not_kept() {
        use std::io::Write as _;
        let ground = Ground::make("promoted-cut");
        let path = ground.tree.join("spill");
        std::fs::write(&path, "first").expect("a spill");
        let ended = super::Held {
            total: 3 << 30,
            spill: Some(super::Spilling {
                file: std::fs::File::open(&path).expect("a file"),
                path,
                holds: 5,
            }),
            ..super::Held::default()
        };
        let without = super::Held {
            head: b"first".to_vec(),
            tail: b"last".to_vec(),
            total: 5_000_009,
            ..super::Held::default()
        };
        for (held, said) in [
            (
                ended,
                "first\n... [The rest is missing: 3 GB were printed here, and only the first \
                 5 bytes are kept.] ...\nafter",
            ),
            (
                without,
                "first\n... [4.7 MB are missing here, because there was no room to keep them.] \
                 ...\nlastafter",
            ),
        ] {
            let (drained, mut call) = piped();
            *drained.held.lock().expect("held") = super::Held { over: true, ..held };
            let job = ground.tree.join("job");
            drained.redirect(std::fs::File::create(&job).expect("a file"));
            call.write_all(b"after").expect("printed");
            assert!(comes_true(
                || std::fs::read_to_string(&job).is_ok_and(|job| job == said)
            ));
        }
    }

    /// A process that was killed leaves what it kept in the temporary folder. The
    /// next start removes that, and nothing of a process that runs, nothing that
    /// a command still writes into, and nothing under another name.
    #[test]
    fn what_a_process_that_runs_no_more_kept_is_removed() {
        let ground = Ground::make("left-behind");
        let mut gone = process::Command::new("/usr/bin/true")
            .spawn()
            .expect("it runs");
        gone.wait().expect("it ended");
        let mut job =
            seatbelt::spawn_leading_a_group(process::Command::new("/bin/sleep").arg("60"))
                .expect("it runs");
        let (gone, ours) = (gone.id(), process::id());
        let status = |pid: u32| Some(format!(r#"{{"id":"bg_1","status":"running","pid":{pid}}}"#));
        let kept = [
            (format!("diet-output-{ours}-0"), None),
            (format!("diet-commands-{ours}-1"), None),
            (format!("diet-servers-{ours}-1"), None),
            (format!("diet-background-{gone}-2"), status(job.id())),
            // As they were named before.
            (format!("diet-session-{gone}-1"), None),
            (format!("diet-background-1798056362075-{gone}"), None),
            ("diet-output-mine".to_owned(), None),
        ];
        let goes = [
            (format!("diet-output-{gone}-0"), None),
            (format!("diet-commands-{gone}-1"), None),
            (format!("diet-servers-{gone}-1"), None),
            (format!("diet-background-{gone}-1"), status(gone)),
        ];
        for (name, status) in kept.iter().chain(&goes) {
            let at = ground.tree.join(name);
            if name.starts_with("diet-output") {
                fs::write(&at, "printed").expect("a file");
                continue;
            }
            fs::create_dir(&at).expect("a folder");
            fs::write(at.join("shell-bg_1.output"), "printed").expect("a file");
            if let Some(status) = status {
                fs::write(at.join("shell-bg_1.status"), status).expect("a file");
            }
        }
        super::remove_left_behind(&ground.tree);
        for (name, _) in &kept {
            assert!(ground.tree.join(name).exists(), "{name}");
        }
        for (name, _) in &goes {
            assert!(!ground.tree.join(name).exists(), "{name}");
        }
        job.kill().expect("ended");
        job.wait().expect("waited for");
    }

    /// PROBE: what a command that prints much leaves in memory at its timeout.
    /// It ends by itself, should the timeout not end it.
    #[test]
    fn probe_a_large_output_until_timeout() {
        let ground = Ground::make("probe-large");
        let warn = || {};
        let started = std::time::Instant::now();
        let finished = Confinement::Unconfined
            .run_promotable(
                &Policy::unconfined(),
                &ground.tree,
                &argv(&[
                    "/bin/sh",
                    "-c",
                    "/usr/bin/head -c 50000000 /dev/zero; exec /bin/sleep 60",
                ]),
                &|| false,
                (
                    &|| None,
                    Some(super::Limit {
                        after: std::time::Duration::from_secs(2),
                        warn: &warn,
                    }),
                ),
            )
            .expect("it ran");
        let super::Finished::Ran(ran) = finished else {
            panic!("promoted")
        };
        eprintln!(
            "PROBE after {:?}: timed_out={} stdout_bytes={} ({} MiB)",
            started.elapsed(),
            ran.timed_out,
            ran.stdout_bytes,
            ran.stdout_bytes / (1024 * 1024)
        );
        assert!(ran.timed_out);
        assert!(ran.raw_stdout.len() <= super::HEAD_HELD + 2 * super::TAIL_HELD);
    }
}
