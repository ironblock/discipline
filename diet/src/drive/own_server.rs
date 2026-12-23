//! The operator's own server: a session against any OpenAI-compatible
//! endpoint, with nothing registered and nothing rebuilt.
//!
//! `serve` given a worktree and no `--regimen` runs under a regimen and a
//! head built into the binary ([`regimen`], [`HEAD`]). The regimen's
//! substrate, `own-server`, is the registry's entry for a server that nobody
//! measured (`server_kind = "own"`), so what a registered session reads from
//! its entry is found out here instead: which models the server lists, and
//! the window it gives each. What its requests may carry is the client's to
//! learn ([`crate::client::compatible`]). Nothing ties the session to the model
//! that it started with, so the operator may change it ([`Own`], #1182).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::client::compatible;
use crate::client::stream::{HttpStream, RetryPolicy};
use crate::client::transport::{Endpoint, TransportFailure, printable};
use crate::drive::session::Refusal;
use crate::formats::log;
use crate::formats::record::{Budget, ReasoningControl, Regime, Weights};

/// What stands where a regimen's path does when `serve` runs under the one
/// built into this binary, and what its refusals call it.
pub const BUILT_IN: &str = "the built-in regimen";

/// The built-in regimen as it is written, for a host whose sandbox is
/// macOS's.
const REGIMEN: &str = include_str!("../../drive/own-server.toml");

/// The line of [`REGIMEN`] that only macOS's sandbox can enforce.
const READS_EVERYTHING: &str = "sandbox_reads = \"all\"\n";

/// The system prompt `serve` gives a session that names none.
pub const HEAD: &str = include_str!("../../drive/heads/own-server.md");

/// The context window, in tokens, of a session whose operator named none and
/// whose server reports none: what current models are commonly served with.
/// Assumed, and called so on the start line.
pub const DEFAULT_CONTEXT_WINDOW: u64 = 128_000;

/// The most of a window that a session takes when its operator names none, in
/// tokens. The context grows until it is nearly full before it is rebuilt, and
/// a server reads all of it again whenever its cache does not hold it. So in
/// a very large window each request gets slow and expensive.
pub const MOST_BY_DEFAULT: u64 = 131_072;

/// Who gave a window of [`MOST_BY_DEFAULT`] tokens where the server offers
/// more: this program.
pub const BY_DEFAULT: &str = "default";

/// The context window of a session whose operator names none, in tokens, and
/// who gave it, where the server `offers` its model one, or none.
#[must_use]
pub fn undeclared(offers: Option<u64>) -> (u64, &'static str) {
    match offers {
        None => (DEFAULT_CONTEXT_WINDOW, "assumed"),
        Some(tokens) if tokens > MOST_BY_DEFAULT => (MOST_BY_DEFAULT, BY_DEFAULT),
        Some(tokens) => (tokens, "reported"),
    }
}

/// Who gave a window that a session goes on with from an earlier one
/// (`serve --resume`): that session.
pub const RESUMED: &str = "resumed";

/// [`undeclared`], in a session that goes on with a conversation that `had` a
/// window: that one, where it is the larger, up to what the server `offers`.
/// The conversation may be longer than the default, and the question before a
/// rebuild would not fit in that.
#[must_use]
pub fn undeclared_after(had: Option<u64>, offers: Option<u64>) -> (u64, &'static str) {
    let new = undeclared(offers);
    had.map(|had| offers.map_or(had, |offers| had.min(offers)))
        .filter(|had| *had > new.0)
        .map_or(new, |had| (had, RESUMED))
}

/// The start line's word for the window that [`undeclared`] or
/// [`undeclared_after`] gave, where the server `offers` one, or none, in the
/// shape of [`super::served::in_force`]'s: what is in force, who gave it, and
/// what the server offers. None where the server's own window is taken whole.
#[must_use]
pub fn undeclared_lever((tokens, by): (u64, &'static str), offers: Option<u64>) -> Option<String> {
    let served = offers.map_or_else(
        || "served:none".to_owned(),
        |tokens| format!("reported:{tokens}"),
    );
    (by != "reported").then(|| format!("none:in_force:{tokens}:{by};{served}"))
}

/// The pad on a prompt that is wholly estimated, in a window of `window`
/// tokens: an eighth of it, and never more than what every other session's
/// is padded by. That is 20,000 tokens, more than a small window holds, so a
/// first question was sent with room for no answer.
#[must_use]
pub fn estimate_pad(window: u64) -> u64 {
    (window / 8).min(crate::drive::session::ESTIMATE_PAD)
}

/// How long the model list is waited for.
const LIST_DEADLINE: Duration = Duration::from_secs(10);

/// The built-in regimen this host can enforce: on macOS as written, and
/// elsewhere without the line that lets a command read everything but the
/// secrets, so a command reads the system's folders and the worktree.
#[must_use]
pub fn regimen() -> String {
    regimen_where(cfg!(target_os = "macos"))
}

/// [`regimen`], where the sandbox is macOS's (`seatbelt`) or is not.
fn regimen_where(seatbelt: bool) -> String {
    if seatbelt {
        REGIMEN.to_owned()
    } else {
        REGIMEN.replace(READS_EVERYTHING, "")
    }
}

/// The text of the regimen at `path`: the built-in one for [`BUILT_IN`],
/// else the file's.
///
/// # Errors
///
/// When the file cannot be read.
pub fn read_regimen(path: &str) -> std::io::Result<String> {
    if path == BUILT_IN {
        Ok(regimen())
    } else {
        std::fs::read_to_string(path)
    }
}

/// How the regimen at `path` has a rate limit ridden out
/// ([`crate::drive::hosted::retries`]).
///
/// # Errors
///
/// When it cannot be read, or its lines for this do not read.
pub fn retries(path: &str) -> Result<Option<RetryPolicy>, String> {
    let text = read_regimen(path).map_err(|why| format!("{path} cannot be read: {why}"))?;
    crate::formats::regimen::parse(&text)
        .map_err(|why| format!("{why:?}"))
        .and_then(|read| crate::drive::hosted::retries(&read))
        .map_err(|why| format!("{path}: {why}"))
}

/// `regime` with the `model` a session asked, or every one it asked
/// ([`models_asked`]), named as its weights' where the registry's entry can
/// name none: a record says which model it was asked of, and every session on
/// the operator's own server names one entry.
#[must_use]
pub fn naming(mut regime: Regime, registry: &str, model: &str) -> Regime {
    for substrate in &mut regime.substrates {
        let own = crate::drive::registry::identity(registry, &substrate.id)
            .is_ok_and(|identity| identity.server_kind.as_deref() == Some("own"));
        if own && let Weights::Hosted { model_id, .. } = &mut substrate.weights {
            model.clone_into(model_id);
        }
    }
    regime
}

/// `regime` as the record of the log `lines` states it: each model that the
/// session asked ([`naming`]), and on the operator's own server the level of
/// effort that it began with, whoever named it. It is what was asked for: no
/// server says whether it obeyed. A later change is a `prefix.changed` row.
#[must_use]
pub fn as_asked(regime: Regime, registry: &str, lines: &[log::Line]) -> Regime {
    let mut regime = naming(regime, registry, &models_asked(lines));
    let level = lines.first().and_then(|line| match &line.event {
        log::Event::SessionStart {
            template_kwargs: Some(kwargs),
            ..
        } => kwargs.reasoning_effort.clone(),
        _ => None,
    });
    for substrate in &mut regime.substrates {
        let own = super::registry::identity(registry, &substrate.id)
            .is_ok_and(|identity| identity.server_kind.as_deref() == Some("own"));
        if let Some(level) = level.as_ref().filter(|_| own) {
            let named = substrate.reasoning_control.take();
            substrate.reasoning_control = Some(ReasoningControl {
                effort: level.clone(),
                budget_tokens: named.map_or(Budget::Uncapped, |named| named.budget_tokens),
            });
        }
    }
    regime
}

/// The models that the session of the log `lines` asked, each once and in the
/// order it first asked them (#1182). A record's rows name the substrate that
/// answered and no model, and a session's substrate is one, so its entry names
/// each. The model of the log's first line, where the session asked none.
#[must_use]
pub fn models_asked(lines: &[log::Line]) -> String {
    let mut in_force = "";
    let mut elsewhere = BTreeMap::new();
    let mut asked: Vec<&str> = Vec::new();
    for line in lines {
        match &line.event {
            log::Event::SessionStart { model, .. } => in_force = model,
            log::Event::ModelChanged { to, .. } => in_force = to,
            log::Event::Fork {
                model: Some(model), ..
            } => {
                elsewhere.insert(line.seq, model.as_str());
            }
            log::Event::Request { fork, .. } => {
                let model = fork
                    .and_then(|fork| elsewhere.get(&fork).copied())
                    .unwrap_or(in_force);
                if !asked.contains(&model) {
                    asked.push(model);
                }
            }
            _ => {}
        }
    }
    if asked.is_empty() {
        asked.push(in_force);
    }
    asked.join(", ")
}

/// What a session on the operator's own server asks that server about its
/// models through, so that the operator can change to another (#1182).
#[derive(Debug, Clone)]
pub struct Own {
    /// The session's own transport: its key, headers, proxy and certificates.
    transport: HttpStream,
    /// The context window that the operator declared, and by what: no model is
    /// asked in a larger one.
    declared: Option<(u64, &'static str)>,
    /// The window that the conversation had in an earlier session, when this
    /// one goes on from that ([`undeclared_after`]).
    had: Option<u64>,
    /// The models of the server's last list that held any.
    known: Arc<Mutex<Vec<Model>>>,
}

impl Own {
    /// What a session asks its server about its models through: the session's
    /// own `transport`, the context window that the operator `declared`, and
    /// the one that the conversation `had` before.
    #[must_use]
    pub fn new(
        transport: HttpStream,
        declared: Option<(u64, &'static str)>,
        had: Option<u64>,
    ) -> Self {
        Self {
            transport,
            declared,
            had,
            known: Arc::default(),
        }
    }

    /// The models that the server lists, as `diet-drive models` prints them.
    #[must_use]
    pub fn listing(&self) -> String {
        listing(self.models()).0
    }

    /// The models that the server lists, kept for when it lists none.
    fn models(&self) -> Result<Vec<Model>, (NoList, String)> {
        let listed = models(&self.transport);
        if let Ok(models) = &listed
            && !models.is_empty()
        {
            let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
            known.clone_from(models);
        }
        listed
    }

    /// The context window to ask `model` in, in tokens, and who gives it: the
    /// server's for it (`reported`), held to the operator's own bound, or to
    /// the default one ([`undeclared_after`]). `None` when the server gives none. Its last list stands where it answers with
    /// none now: a request that failed once does not change what it holds. Where
    /// it never listed any, the operator's word for the name is taken: a server
    /// that answers chat requests need not list its models.
    ///
    /// # Errors
    ///
    /// [`Refusal::NoSuchModel`] when it lists models, and none of that name.
    pub fn window(&self, model: &str) -> Result<Option<(u64, &'static str)>, Refusal> {
        let _ = self.models();
        let listed = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        if listed.is_empty() {
            return Ok(None);
        }
        let named = listed.iter().find(|listed| listed.id == model);
        let Some(tokens) = named.ok_or(Refusal::NoSuchModel)?.context else {
            return Ok(None);
        };
        Ok(match self.declared {
            None => Some(undeclared_after(self.had, Some(tokens))),
            declared => super::served::in_force(declared, Some((tokens, "reported"))).0,
        })
    }
}

/// One model a server lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Model {
    /// Its name, as a request names it.
    pub id: String,
    /// Its context window in tokens, when the list gives one.
    pub context: Option<u64>,
}

/// Why there is no model list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoList {
    /// Nothing answered at the address, or it could not be asked.
    Unreachable,
    /// The server refused the key, or asked for one.
    Refused,
    /// Something answered, and not with a list of models.
    NotAModelServer,
}

impl NoList {
    /// The word `diet-drive models` prints.
    #[must_use]
    pub fn tag(self) -> &'static str {
        match self {
            Self::Unreachable => "unreachable",
            Self::Refused => "refused",
            Self::NotAModelServer => "not-a-model-server",
        }
    }
}

/// What `diet-drive models` prints for `models`, one JSON line, and its
/// exit code: each model's name, the window that the server gives it
/// (`context`), and the one that a session takes when its operator names none
/// (`session`). The desktop shell reads the line, so its shape is fixed.
#[must_use]
pub fn listing(models: Result<Vec<Model>, (NoList, String)>) -> (String, u8) {
    let text = |text: String| Value::String(text).to_string();
    match models {
        Ok(models) => {
            let models: Vec<String> = models
                .into_iter()
                .map(|model| {
                    let (session, _) = undeclared(model.context);
                    format!(
                        "{{\"id\": {}, \"context\": {}, \"session\": {session}}}",
                        text(model.id),
                        model
                            .context
                            .map_or_else(|| "null".to_owned(), |tokens| tokens.to_string())
                    )
                })
                .collect();
            (
                format!("{{\"ok\": true, \"models\": [{}]}}", models.join(", ")),
                0,
            )
        }
        Err((kind, why)) => (
            format!(
                "{{\"ok\": false, \"error\": {}, \"kind\": \"{}\"}}",
                text(why),
                kind.tag()
            ),
            1,
        ),
    }
}

/// The models the server behind `transport` lists, asked at the path beside
/// its chat requests.
///
/// # Errors
///
/// Why it lists none, and one sentence that names the next step.
pub fn models(transport: &HttpStream) -> Result<Vec<Model>, (NoList, String)> {
    let endpoint = transport.endpoint();
    let path = endpoint.models_path();
    let at = format!(
        "{}://{}{}",
        endpoint.scheme(),
        endpoint.authority(),
        printable(&path)
    );
    let reply = transport
        .get(&path, Instant::now() + LIST_DEADLINE)
        .map_err(|why| (NoList::Unreachable, unreachable(endpoint, &why)))?;
    let no_list = |answered: String| {
        (
            NoList::NotAModelServer,
            format!(
                "{at} answered {answered} and not a list of models, so check that the address \
                 is the base URL of an OpenAI-compatible model server, such as \
                 http://localhost:8000/v1."
            ),
        )
    };
    match reply.status {
        200 => listed(&reply.body).ok_or_else(|| no_list("something else".to_owned())),
        status @ (401 | 403) => Err((
            NoList::Refused,
            compatible::refused_key(status, transport.is_keyed()),
        )),
        status => Err(no_list(format!("HTTP {status}"))),
    }
}

/// The sentence for a server that did not answer.
fn unreachable(endpoint: &Endpoint, why: &TransportFailure) -> String {
    let at = format!("{}://{}", endpoint.scheme(), endpoint.authority());
    match why {
        TransportFailure::Connect(said) if said.contains("certificate") => format!(
            "The model server at {at} showed a certificate that this machine does not trust \
             ({why}), so add the authority that signed it to the system's store, or name a file \
             that holds it in SSL_CERT_FILE."
        ),
        TransportFailure::Timeout { .. } => format!(
            "The model server at {at} did not answer in time, so check that the server is \
             running and that this machine can reach it."
        ),
        _ => format!(
            "The model server at {at} did not answer ({why}), so check the address and that \
             the server is running."
        ),
    }
}

/// The models in a `GET /v1/models` body: `data`, each with an `id`. `None`
/// for a body that is not such a list.
fn listed(body: &str) -> Option<Vec<Model>> {
    let value: Value = serde_json::from_str(body).ok()?;
    // Together answers with the list itself.
    let entries = value.get("data").unwrap_or(&value).as_array()?;
    Some(
        entries
            .iter()
            .filter_map(|entry| {
                Some(Model {
                    id: entry.get("id")?.as_str()?.to_owned(),
                    context: context_of(entry),
                })
            })
            .collect(),
    )
}

/// The names servers list a model's context window under, each where its
/// server puts it.
const CONTEXTS: &[&str] = &[
    // vLLM (`vllm/entrypoints/openai/engine/protocol.py`, `ModelCard`) and
    // SGLang (`srt/entrypoints/openai/protocol.py`, the same name).
    "/max_model_len",
    // OpenRouter (https://openrouter.ai/docs/api-reference/list-available-models).
    "/context_length",
    // Groq (https://console.groq.com/docs/api-reference#models-list).
    "/context_window",
    // Mistral (https://docs.mistral.ai/api/endpoint/models).
    "/max_context_length",
    // llama.cpp, the context of one slot (`tools/server/server-context.cpp`,
    // `get_model_info`), and `TabbyAPI` in its shape
    // (`endpoints/core/types/model.py`, `ModelCardMeta`). Its `n_ctx_train`
    // is what the model could hold, not what the server gives it.
    "/meta/n_ctx",
];

/// The context window a listed model gives, in tokens.
fn context_of(entry: &Value) -> Option<u64> {
    CONTEXTS
        .iter()
        .filter_map(|at| entry.pointer(at).and_then(Value::as_u64))
        .find(|tokens| *tokens > 0)
}

/// The window the server reports for `model`, asked at a session's start: the
/// one of that name, or of the only model it lists, since llama.cpp answers
/// with its one model whatever name is asked for. `None` when it lists no
/// such model, gives it no window, or lists nothing: a server that answers
/// chat requests need not list its models.
///
/// # Errors
///
/// When nothing answers at the address, the sentence that says so: no chat
/// request would be answered either.
pub fn reported_window(transport: &HttpStream, model: &str) -> Result<Option<u64>, String> {
    match models(transport) {
        Ok(models) => Ok(models
            .iter()
            .find(|listed| listed.id == model || models.len() == 1)
            .and_then(|listed| listed.context)),
        Err((NoList::Unreachable, why)) => Err(why),
        Err(_) => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::stub::{Act, Stub};
    use crate::drive::registry::{REGISTRY, identity};
    use crate::formats::regimen;

    /// The entry the built-in regimen names backs no claim, as the canned
    /// entries back none: its weights are of the kind that can be observed
    /// and never reproduced, and it declares nothing of the server.
    #[test]
    fn the_operators_own_server_declares_nothing_and_backs_no_claim() {
        let read = regimen::parse(&regimen_where(true)).expect("the built-in regimen parses");
        let regime = crate::drive::regimen::regime_registered(&read, REGISTRY)
            .expect("its substrate is registered, and its fingerprint agrees");
        let id = &regime.substrates[0].id;
        assert_eq!(id, "own-server");
        assert!(!regime.substrates[0].weights.is_reproducible());
        let entry = identity(REGISTRY, id).expect("registered");
        assert_eq!(entry.server_kind.as_deref(), Some("own"));
        assert!(entry.served.is_empty(), "{:?}", entry.served);
        assert_eq!(entry.engine.version_or_digest, "undeclared");
        assert_eq!(crate::drive::registry::serving_context(REGISTRY, id), None);
        // Nothing of the server's is set for it: no sampler setting, no
        // template argument.
        assert!(crate::drive::regimen::pins_nothing(
            &regime.substrates[0].sampler_card
        ));
        assert!(regime.substrates[0].reasoning_control.is_none());
    }

    /// What the built-in regimen turns on, and what it leaves off.
    #[test]
    fn the_built_in_regimen_runs_commands_in_the_sandbox_and_asks_once_before_a_rebuild() {
        let read = regimen::parse(&regimen_where(true)).expect("parses");
        let declared = crate::drive::tool_loop::declared(&read)
            .expect("reads")
            .expect("it runs commands");
        assert!(declared.approvals_off, "no command waits on a prompt");
        assert_eq!(declared.max_steps, None);
        let tools: Vec<String> = declared
            .surface
            .tools_with(true)
            .into_iter()
            .map(|tool| tool.name)
            .collect();
        for tool in ["bash", "read", "write", "edit", "grep", "glob", "task_stop"] {
            assert!(tools.iter().any(|name| name == tool), "{tool}: {tools:?}");
        }
        let policy = crate::isolation::Policy::from_regimen(&read).expect("a policy");
        assert_eq!(policy.isolation, crate::isolation::Isolation::Sandbox);
        assert_eq!(policy.network, crate::isolation::Network::Host);
        assert!(policy.writable.is_empty(), "the worktree and no other");
        let levers = crate::drive::regimen::start_levers(&read, (64_000, "default"), "own-server");
        assert_eq!(levers["meditation_interview"], "on");
        assert_eq!(levers["fork_warrant"], "none");
        assert_eq!(levers["refutation_interview"], "off");
        assert_eq!(levers["meditation_audit"], "off");
        assert_eq!(levers["self_capture"], "off");
        // Five tries from 2 s, doubling, are 62 s: more than a minute's limit.
        let policy = RetryPolicy {
            retries: 5,
            max_wait_seconds: 60,
        };
        assert_eq!(retries(BUILT_IN), Ok(Some(policy)));
    }

    #[test]
    fn a_small_window_is_padded_by_an_eighth_of_it() {
        for (window, pad) in [
            (8_192, 1_024),
            (32_768, 4_096),
            (160_000, 20_000),
            (262_144, 20_000),
        ] {
            assert_eq!(estimate_pad(window), pad, "{window}");
        }
    }

    /// Off macOS the one line the sandbox there cannot enforce is gone, and
    /// nothing else is.
    #[test]
    fn off_macos_the_built_in_regimen_reads_the_listed_paths() {
        assert_eq!(REGIMEN.matches(READS_EVERYTHING).count(), 1);
        let reads = |text: &str| {
            crate::isolation::Policy::from_regimen(&regimen::parse(text).expect("parses"))
                .expect("a policy")
                .reads
        };
        assert_eq!(
            reads(&regimen_where(true)),
            crate::isolation::policy::Reads::All
        );
        assert_eq!(
            reads(&regimen_where(false)),
            crate::isolation::policy::Reads::Listed
        );
    }

    /// The built-in head is T1's without what one task needed: the two lines
    /// about its dev server.
    #[test]
    fn the_built_in_head_is_t1s_without_its_dev_server() {
        let t1 = include_str!("../../drive/heads/t1.md");
        assert!(t1.starts_with(HEAD), "{HEAD}");
        assert!(!HEAD.contains("server"), "{HEAD}");
    }

    #[test]
    fn each_name_a_server_lists_a_window_under_is_read() {
        let models = listed(
            "{\"object\":\"list\",\"data\":[\
             {\"id\":\"vllm\",\"max_model_len\":131072},\
             {\"id\":\"openrouter\",\"context_length\":200000},\
             {\"id\":\"groq\",\"context_window\":8192},\
             {\"id\":\"mistral\",\"max_context_length\":32768},\
             {\"id\":\"llama.cpp\",\"meta\":{\"n_ctx\":16384,\"n_ctx_train\":262144}},\
             {\"id\":\"openai\",\"owned_by\":\"openai\"},\
             {\"id\":\"unset\",\"max_model_len\":null}]}",
        )
        .expect("a list");
        assert_eq!(
            models
                .iter()
                .map(|model| (model.id.as_str(), model.context))
                .collect::<Vec<_>>(),
            [
                ("vllm", Some(131_072)),
                ("openrouter", Some(200_000)),
                ("groq", Some(8_192)),
                ("mistral", Some(32_768)),
                ("llama.cpp", Some(16_384)),
                ("openai", None),
                ("unset", None),
            ]
        );
        assert_eq!(listed("{\"status\":\"ok\"}"), None);
        assert_eq!(listed("<html></html>"), None);
        assert_eq!(listed("{\"data\":[]}"), Some(Vec::new()));
    }

    /// The window of a session whose operator names none: what the server
    /// offers, and no more than the default. The lever says who gave a number
    /// that is not the server's, and what the server offers beside it.
    #[test]
    fn a_session_takes_what_the_server_offers_up_to_the_default() {
        let said = |offers| {
            let window = undeclared(offers);
            (window, undeclared_lever(window, offers))
        };
        assert_eq!(said(Some(65_536)), ((65_536, "reported"), None));
        assert_eq!(said(Some(131_072)), ((131_072, "reported"), None));
        assert_eq!(
            said(Some(262_144)),
            (
                (131_072, "default"),
                Some("none:in_force:131072:default;reported:262144".to_owned())
            )
        );
        assert_eq!(
            said(None),
            (
                (128_000, "assumed"),
                Some("none:in_force:128000:assumed;served:none".to_owned())
            )
        );
    }

    /// A session that goes on with an earlier one takes the window of that
    /// one, where it is more than a new session takes, and never more than the
    /// server offers.
    #[test]
    fn a_session_that_goes_on_takes_the_larger_of_the_earlier_window_and_its_own() {
        let said = |had, offers| undeclared_after(Some(had), offers);
        assert_eq!(said(1_048_576, Some(1_048_576)), (1_048_576, "resumed"));
        assert_eq!(said(1_048_576, Some(262_144)), (262_144, "resumed"));
        assert_eq!(said(200_000, None), (200_000, "resumed"));
        for (had, offers) in [
            (1_048_576, Some(65_536)),
            (32_768, Some(262_144)),
            (131_072, Some(262_144)),
            (100_000, None),
        ] {
            assert_eq!(said(had, offers), undeclared(offers), "{had}");
        }
        assert_eq!(undeclared_after(None, Some(262_144)), (131_072, "default"));
        assert_eq!(
            undeclared_lever((262_144, RESUMED), Some(1_048_576)).as_deref(),
            Some("none:in_force:262144:resumed;reported:1048576")
        );
    }

    /// The window for a model that the operator picks (#1182): the one that the
    /// server reports, held to the operator's own bound, or to the default one.
    /// None where the list gives none, or where there never was a list. A name
    /// that the list does not hold is refused.
    #[test]
    fn a_picked_model_has_the_window_its_server_reports_and_no_more_than_the_operators() {
        const LIST: &str = "{\"data\":[{\"id\":\"large\",\"max_model_len\":65536},\
                            {\"id\":\"small\",\"max_model_len\":16384},{\"id\":\"silent\"},\
                            {\"id\":\"vast\",\"max_model_len\":1048576}]}";
        let own = |acts: Vec<Act>, declared| {
            let stub = Stub::serving(acts).expect("loopback");
            let endpoint = Endpoint::parse(&stub.url()).expect("an endpoint");
            (Own::new(HttpStream::new(endpoint), declared, None), stub)
        };
        let said = |act: Act, declared, model: &str| {
            let (own, _stub) = own(vec![act], declared);
            own.window(model)
        };
        let listed = |declared, model| said(Act::Answer(LIST.to_owned()), declared, model);
        assert_eq!(listed(None, "large"), Ok(Some((65_536, "reported"))));
        assert_eq!(listed(None, "vast"), Ok(Some((131_072, "default"))));
        let more = Some((262_144, "flag"));
        assert_eq!(listed(more, "vast"), Ok(Some((262_144, "flag"))));
        let bound = Some((32_768, "flag"));
        assert_eq!(listed(bound, "large"), Ok(Some((32_768, "flag"))));
        assert_eq!(listed(bound, "small"), Ok(Some((16_384, "reported"))));
        assert_eq!(listed(bound, "silent"), Ok(None));
        assert_eq!(listed(bound, "larg"), Err(Refusal::NoSuchModel));
        for lists_nothing in [
            Act::Status(404, "nf".to_owned()),
            Act::Status(429, "slow down".to_owned()),
            Act::Answer("{\"data\":[]}".to_owned()),
            Act::Hangup,
        ] {
            assert_eq!(said(lists_nothing.clone(), bound, "any"), Ok(None));
            // The list that was good last stands in for the one that failed,
            // and gives way to the next good one.
            let small = "{\"data\":[{\"id\":\"small\",\"max_model_len\":8192}]}";
            let acts = [
                Act::Answer(LIST.to_owned()),
                lists_nothing.clone(),
                lists_nothing,
                Act::Answer(small.to_owned()),
            ];
            let (own, _stub) = own(acts.to_vec(), None);
            assert!(own.listing().contains("\"small\""));
            assert_eq!(own.window("small"), Ok(Some((16_384, "reported"))));
            assert_eq!(own.window("larg"), Err(Refusal::NoSuchModel));
            assert_eq!(own.window("small"), Ok(Some((8_192, "reported"))));
        }
    }

    /// A record on the operator's own server states the level of effort that its
    /// session began with, whether a flag or the regimen named it, and leaves a
    /// registered substrate's as its regimen has it.
    #[test]
    fn a_record_states_the_effort_that_was_asked_for() {
        let log = |level: &str| {
            let start = format!(
                "{{\"head\":[],\"kind\":\"session.start\",\"model\":\"a\",\"opened\":1,\"seq\":0,\
                 \"t\":0{level},\"version\":{}}}",
                log::VERSION
            );
            vec![log::line(&start).expect("a line")]
        };
        let low = log(",\"template_kwargs\":{\"reasoning_effort\":\"low\"}");
        let read = regimen::parse(&regimen_where(true)).expect("the built-in regimen parses");
        let own = crate::drive::regimen::regime_registered(&read, REGISTRY).expect("registered");
        let stated = |regime: &Regime, lines: &[log::Line]| {
            let regime = as_asked(regime.clone(), REGISTRY, lines);
            regime.substrates[0].reasoning_control.clone()
        };
        let control = |effort: &str, budget_tokens| {
            Some(ReasoningControl {
                effort: effort.to_owned(),
                budget_tokens,
            })
        };
        assert_eq!(stated(&own, &log("")), None);
        assert_eq!(stated(&own, &low), control("low", Budget::Uncapped));
        let mut registered = own.clone();
        registered.substrates[0].id = "canned-scenario".to_owned();
        assert_eq!(stated(&registered, &low), None);
    }

    /// A record names each model that the session asked, in order: not one it
    /// changed to and from with no request between, and a side call's own
    /// model before the one that the session changed to.
    #[test]
    fn a_record_names_the_models_that_were_asked() {
        let start = format!(
            "{{\"head\":[],\"kind\":\"session.start\",\"model\":\"a\",\"opened\":1,\"seq\":0,\"t\":0,\
             \"version\":{}}}",
            log::VERSION
        );
        let log = |lines: &str| -> Vec<log::Line> {
            std::iter::once(start.as_str())
                .chain(lines.lines())
                .map(|line| log::line(line).expect("a line"))
                .collect()
        };
        let changed = |seq: u64, from: &str, to: &str| {
            format!(
                "{{\"from\":\"{from}\",\"kind\":\"model.changed\",\"seq\":{seq},\"t\":0,\
                 \"to\":\"{to}\",\"window\":1,\"window_by\":\"kept\"}}\n"
            )
        };
        let asked = |seq: u64, fork: &str| {
            format!(
                "{{{fork}\"kind\":\"request\",\"lane\":\"trunk\",\"seq\":{seq},\"t\":0,\"turn\":1}}\n"
            )
        };
        assert_eq!(models_asked(&log("")), "a");
        assert_eq!(models_asked(&log(&changed(1, "a", "b"))), "b");
        let once = [asked(1, ""), changed(2, "a", "b"), changed(3, "b", "c")].concat();
        assert_eq!(models_asked(&log(&once)), "a");
        assert_eq!(
            models_asked(&log(&[once.clone(), asked(4, ""), asked(5, "")].concat())),
            "a, c"
        );
        let side = "{\"at\":1,\"kind\":\"fork\",\"lane\":\"interview\",\"model\":\"a\",\
                    \"of_turn\":1,\"question\":\"q\",\"seq\":4,\"t\":0,\"why\":\"meditation\"}\n";
        let asked_aside = [once, side.to_owned(), asked(5, "\"fork\":4,")].concat();
        assert_eq!(models_asked(&log(&asked_aside)), "a");
    }

    /// The model list of the server a stub plays, from its one answer.
    fn asked(act: Act) -> Result<Vec<Model>, (NoList, String)> {
        let stub = Stub::serving(vec![act]).expect("loopback");
        let endpoint = Endpoint::parse(&stub.url()).expect("an endpoint");
        models(&HttpStream::new(endpoint))
    }

    #[test]
    fn a_server_with_no_list_says_why_in_a_sentence_and_a_kind() {
        let kind = |act| {
            let (kind, why) = asked(act).expect_err("no list");
            assert!(why.ends_with('.') && !why.contains('{'), "{why}");
            kind
        };
        assert_eq!(
            kind(Act::Status(401, "{\"error\":\"Unauthorized\"}".to_owned())),
            NoList::Refused
        );
        assert_eq!(
            kind(Act::Status(404, "{\"detail\":\"Not Found\"}".to_owned())),
            NoList::NotAModelServer
        );
        assert_eq!(
            kind(Act::Answer("<html></html>".to_owned())),
            NoList::NotAModelServer
        );
        // A port nothing listens on: bound, then let go.
        let gone = Stub::serving(Vec::new()).expect("loopback");
        let url = gone.url();
        drop(gone.received());
        let endpoint = Endpoint::parse(&url).expect("an endpoint");
        let (kind, why) = models(&HttpStream::new(endpoint)).expect_err("no server");
        assert_eq!(kind, NoList::Unreachable, "{why}");
        assert!(why.contains("did not answer"), "{why}");
    }

    /// The two lines the desktop shell reads, byte for byte.
    #[test]
    fn the_listing_is_the_line_the_shell_reads() {
        let models = vec![
            Model {
                id: "my-model".to_owned(),
                context: Some(262_144),
            },
            Model {
                id: "other".to_owned(),
                context: None,
            },
        ];
        assert_eq!(
            listing(Ok(models)),
            (
                "{\"ok\": true, \"models\": [{\"id\": \"my-model\", \"context\": 262144, \
                 \"session\": 131072}, {\"id\": \"other\", \"context\": null, \"session\": 128000}]}"
                    .to_owned(),
                0
            )
        );
        assert_eq!(
            listing(Err((NoList::Refused, "a \"quoted\" why.".to_owned()))),
            (
                "{\"ok\": false, \"error\": \"a \\\"quoted\\\" why.\", \"kind\": \"refused\"}"
                    .to_owned(),
                1
            )
        );
    }

    #[test]
    fn a_session_starts_on_a_server_that_lists_nothing_and_not_on_none() {
        let window = |act| {
            let stub = Stub::serving(vec![act]).expect("loopback");
            let endpoint = Endpoint::parse(&stub.url()).expect("an endpoint");
            reported_window(&HttpStream::new(endpoint), "m")
        };
        assert_eq!(
            window(Act::Answer(
                "{\"data\":[{\"id\":\"n\",\"max_model_len\":1},{\"id\":\"m\",\
                 \"max_model_len\":32768}]}"
                    .to_owned()
            )),
            Ok(Some(32_768))
        );
        // The one model of a server that takes any name.
        assert_eq!(
            window(Act::Answer(
                "{\"data\":[{\"id\":\"n.gguf\",\"meta\":{\"n_ctx\":16384}}]}".to_owned()
            )),
            Ok(Some(16_384))
        );
        for lists_nothing in [
            Act::Status(404, "nf".to_owned()),
            Act::Status(403, "no".to_owned()),
            Act::Answer("{\"data\":[{\"id\":\"m\"}]}".to_owned()),
            Act::Answer(
                "{\"data\":[{\"id\":\"n\",\"max_model_len\":1},{\"id\":\"o\"}]}".to_owned(),
            ),
        ] {
            assert_eq!(window(lists_nothing.clone()), Ok(None), "{lists_nothing:?}");
        }
        assert!(window(Act::Hangup).is_err());
    }
}
