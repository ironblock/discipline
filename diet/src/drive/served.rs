//! What `serve` confirms of a server at start (#509): the maintainer's
//! four, in his words -- "Up, reachable", "Having the right model loaded",
//! "Warmed up", "Running the settings ... we require (if other than
//! default)" -- and nothing else.
//!
//! The registry declares the served configuration as `served_<field>` keys,
//! by the engine's own name for each field. Per field (the duty-of-care
//! rule): the engine reports it and agrees, and it is *corroborated*; the
//! engine is silent, and the declaration stands, *declared*; the engine
//! reports it and disagrees, and `serve` refuses, naming the field, the
//! declared value and the reported one.
//!
//! What each engine reports, read from its source at the commit #509 pins:
//!
//! * **llama.cpp `448147d`**, `GET /props` (`tools/server/server-context.cpp`,
//!   `get_res_props`): `model_alias` (the first `--alias`, else the model's
//!   name), `default_generation_settings.n_ctx` (per slot), `total_slots`,
//!   `modalities.{vision,audio}`, and `chat_template`, compared by digest
//!   against the entry's `chat_template_sha256`.
//! * **`TabbyAPI` `be74bf0`**, `GET /v1/model` (`endpoints/core/router.py:128`;
//!   `endpoints/core/types/model.py:11-54`): `id` (the model directory's
//!   name) and, under `parameters`, `max_seq_len`, `cache_size`,
//!   `cache_mode`, `max_batch_size`, `chunk_size`, `use_vision`, and the
//!   active chat template -- its name, `prompt_template`, and its text,
//!   compared as `chat_template_sha256` by digest (#509's follow-up: the
//!   template is part of the system under test). Never
//!   `rope_scale` or `rope_alpha`, which always read their defaults, nor
//!   `draft`, which `model_info()` never fills.
//!
//! **Speculative decoding** is reported by neither listing. Both engines put
//! `draft_n` in a response's `timings` when a draft produced tokens, and
//! leave it out otherwise (llama.cpp `server-common.cpp`
//! `server_slot_stats::to_json`; `TabbyAPI` `endpoints/OAI/utils/common_.py:76-81`).
//! So a declared `served_draft` is corroborated by the probe request's
//! timings, and only draft tokens are a report: a probe the draft produced
//! nothing for is silence, and the declaration stands.
//!
//! **Warmed:** unless the entry declares `served_warmup = "true"` -- the
//! engine warms itself, which neither engine reports -- `serve` sends one
//! tiny request before it announces itself; a declared draft is probed the
//! same way. **The sampler** is pinned on every request (#489), so it is
//! confirmed by construction and is not a field here.
//!
//! **The server's kind** is explicit: `local`, a server we run, is the one
//! built. An `api` -- a server we neither control nor see into -- is to
//! come; under it every field stands declared and nothing is probed. `own`
//! is the operator's own server, which no entry describes: nothing of it is
//! declared, and [`super::own_server`] holds what a session on it does.

use std::time::Instant;

use crate::client::shape::{Message, RequestShape, Role};
use crate::client::stream::{Cancel, Ended, Streaming, Timings};
use crate::client::transport::{HttpReply, TransportFailure};
use crate::formats::log::{FieldProvenance, ServedField};

use super::registry::Identity;

/// The engine a substrate's server runs, as far as what it reports goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    /// llama.cpp's server, and anything answering `/props` in its shape.
    LlamaCpp,
    /// `TabbyAPI`.
    TabbyApi,
    /// vLLM.
    Vllm,
}

impl Engine {
    /// The engine the registry's entry names, by its `dialect` (#496).
    #[must_use]
    pub fn of(identity: &Identity) -> Self {
        match identity.dialect.as_deref() {
            Some("tabbyapi") => Self::TabbyApi,
            Some("vllm") => Self::Vllm,
            _ => Self::LlamaCpp,
        }
    }

    /// Where the engine reports its served configuration.
    #[must_use]
    pub fn report_path(self) -> &'static str {
        match self {
            Self::LlamaCpp => "/props",
            Self::TabbyApi => "/v1/model",
            Self::Vllm => "/v1/models",
        }
    }
}

/// What kind of server answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerKind {
    /// One we run and can reason about.
    Local,
    /// One we neither control nor see into: every field declared, nothing
    /// probed. Not built beyond that.
    Api,
    /// The operator's own, which the registry describes nothing of
    /// ([`super::own_server`]).
    Own,
}

impl ServerKind {
    /// The entry's `server_kind`: `local` unless it says otherwise.
    ///
    /// # Errors
    ///
    /// A value other than `local`, `api` or `own`.
    pub fn of(id: &str, identity: &Identity) -> Result<Self, String> {
        match identity.server_kind.as_deref() {
            None | Some("local") => Ok(Self::Local),
            Some("api") => Ok(Self::Api),
            Some("own") => Ok(Self::Own),
            Some(other) => Err(format!(
                "the registry's `server_kind` for `{id}` is \"{other}\"; it takes \"local\", \
                 \"api\" or \"own\": the entry is malformed"
            )),
        }
    }
}

/// The declared key under which the engine warms itself.
const WARMUP: &str = "warmup";

/// The declared key for a draft model.
const DRAFT: &str = "draft";

/// The server's context window per request, in tokens, and where it was
/// read (#588): `reported` from the engine's own report -- llama.cpp's
/// `default_generation_settings.n_ctx` (per slot), `TabbyAPI`'s
/// `parameters.max_seq_len`, vLLM's `max_model_len` -- else `declared`, the
/// registry's `served_n_ctx`, `served_max_seq_len` or `served_max_model_len`,
/// else its `serving_context`. `None`
/// when nothing names one, and then nothing is clamped.
#[must_use]
pub fn window(
    identity: &Identity,
    report: Option<&serde_json::Value>,
    serving_context: Option<u64>,
) -> Option<(u64, &'static str)> {
    let engine = Engine::of(identity);
    let field = match engine {
        Engine::LlamaCpp => "n_ctx",
        Engine::TabbyApi => "max_seq_len",
        Engine::Vllm => "max_model_len",
    };
    let count = |text: &str| text.parse::<u64>().ok().filter(|n| *n > 0);
    report
        .and_then(|report| reported(engine, field, report))
        .and_then(|text| count(&text))
        .map(|n| (n, "reported"))
        .or_else(|| {
            identity
                .served
                .get(field)
                .and_then(|text| count(text))
                .or(serving_context)
                .map(|n| (n, "declared"))
        })
}

levers! {
    /// The regimen key declaring the session's context window, in tokens
    /// (#1008): the harness's budget, never the engine's allocation. Its name and
    /// sense are Pi's `contextWindow` (`models.json`; compaction at
    /// `contextTokens > contextWindow - reserveTokens`): `OpenCode` 2 names it
    /// `limit.context`, and Qwen Code's `contextWindowSize` breaks the tie
    /// toward Pi's. All three trust the declared value; here it never exceeds a
    /// window the server reports ([`in_force`]).
    pub CONTEXT_WINDOW = "context_window";
}

/// The window a regimen declares under [`CONTEXT_WINDOW`], or `None`.
///
/// # Errors
///
/// A value that is not a whole number of tokens above 0.
pub fn declared_window(regimen: &crate::formats::regimen::Regimen) -> Result<Option<u64>, String> {
    use crate::formats::regimen::Value;
    match regimen.get(CONTEXT_WINDOW) {
        None => Ok(None),
        Some(Value::Integer(tokens)) if *tokens > 0 => Ok(Some(tokens.unsigned_abs())),
        Some(_) => Err(format!(
            "`{CONTEXT_WINDOW}` is a whole number of tokens above 0"
        )),
    }
}

/// The window in force (#1008), and the start line's word for how: the
/// smaller of the window declared -- by the regimen, or by serve's
/// `--context-window`, `declared` saying which -- and the one the server's
/// report or its registry entry gives (`served`, from [`window`]); a
/// declared window above it is clamped to it, and the word says so. With no
/// served window the declared one is in force, unclamped, and the word says
/// it was declared. With nothing declared, `served` as it was, and no word.
#[must_use]
pub fn in_force(
    declared: Option<(u64, &'static str)>,
    served: Option<(u64, &'static str)>,
) -> (Option<(u64, &'static str)>, Option<String>) {
    let Some((declared, by)) = declared else {
        return (served, None);
    };
    // The registry's value is `declared` in `window`'s words; here it is
    // the registry's, beside the operator's own declaration.
    let named = |from: &'static str| if from == "declared" { "registry" } else { from };
    match served {
        None => (
            Some((declared, by)),
            Some(format!("{declared}:in_force:{declared}:{by};served:none")),
        ),
        Some((tokens, from)) if declared <= tokens => (
            Some((declared, by)),
            Some(format!(
                "{declared}:in_force:{declared}:{by};{}:{tokens}",
                named(from)
            )),
        ),
        Some((tokens, from)) => (
            Some((tokens, from)),
            Some(format!(
                "{declared}:in_force:{tokens}:{};{}:{tokens}:clamped",
                named(from),
                named(from)
            )),
        ),
    }
}

/// The engine's report on `field`, as text, when it makes one.
fn reported(engine: Engine, field: &str, report: &serde_json::Value) -> Option<String> {
    // The template the engine renders with, by the digest of its text:
    // `TabbyAPI` reports the active template's text and its name (the file's
    // stem, `common/templating.py` at `be74bf0`) at `/v1/model`.
    if (engine, field) == (Engine::TabbyApi, "chat_template_sha256") {
        return report
            .get("parameters")
            .and_then(|parameters| parameters.get("prompt_template_content"))
            .and_then(serde_json::Value::as_str)
            .filter(|template| !template.is_empty())
            .map(|template| crate::digest::sha256_hex(template.as_bytes()));
    }
    let at = match (engine, field) {
        (Engine::LlamaCpp, "model") => report.get("model_alias"),
        (Engine::LlamaCpp, "n_ctx") => report
            .get("default_generation_settings")
            .and_then(|settings| settings.get("n_ctx")),
        (Engine::LlamaCpp, "total_slots") => report.get("total_slots"),
        (Engine::LlamaCpp, "vision" | "audio") => report
            .get("modalities")
            .and_then(|modalities| modalities.get(field)),
        (Engine::TabbyApi, "model") => report.get("id"),
        (
            Engine::TabbyApi,
            "max_seq_len" | "cache_size" | "cache_mode" | "max_batch_size" | "chunk_size"
            | "use_vision" | "prompt_template",
        ) => report
            .get("parameters")
            .and_then(|parameters| parameters.get(field)),
        // vLLM lists what it serves at `/v1/models`: the first entry's `id`
        // is the served name, and `max_model_len` its window per request.
        (Engine::Vllm, "model") => report.pointer("/data/0/id"),
        (Engine::Vllm, "max_model_len") => report.pointer("/data/0/max_model_len"),
        _ => None,
    }?;
    match at {
        serde_json::Value::String(text) => Some(text.clone()),
        serde_json::Value::Number(number) => Some(number.to_string()),
        serde_json::Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

/// One field, compared: corroborated, declared, or the refusal.
fn compared(
    id: &str,
    key: String,
    declared: &str,
    reported: Option<String>,
) -> Result<ServedField, String> {
    match reported {
        None => Ok(ServedField {
            field: key,
            value: declared.to_owned(),
            provenance: FieldProvenance::Declared,
            reported: None,
        }),
        Some(reported) if reported == declared => Ok(ServedField {
            field: key,
            value: declared.to_owned(),
            provenance: FieldProvenance::Corroborated,
            reported: Some(reported),
        }),
        Some(reported) => Err(format!(
            "the server contradicts `{id}`'s `{key}`: the registry declares \"{declared}\", the \
             server reports \"{reported}\". {}",
            super::engine::REGISTERED_SERVER_ONLY
        )),
    }
}

/// Each declared field compared against `report` -- the engine's report on
/// itself, or `None` when it made none -- in the registry's key order; the
/// chat template's digest among them where the engine reports the template.
///
/// # Errors
///
/// The first contradiction, naming the field and both values.
pub fn corroborated(
    id: &str,
    identity: &Identity,
    report: Option<&serde_json::Value>,
) -> Result<Vec<ServedField>, String> {
    let engine = Engine::of(identity);
    let mut fields = Vec::new();
    for (field, declared) in &identity.served {
        if field == WARMUP || field == DRAFT {
            continue;
        }
        let said = report.and_then(|report| reported(engine, field, report));
        fields.push(compared(id, format!("served_{field}"), declared, said)?);
    }
    if let Some(declared) = &identity.chat_template_sha256 {
        let said = report
            .filter(|_| engine == Engine::LlamaCpp)
            .and_then(|report| report.get("chat_template"))
            .and_then(serde_json::Value::as_str)
            .map(|template| crate::digest::sha256_hex(template.as_bytes()));
        fields.push(compared(
            id,
            "chat_template_sha256".to_owned(),
            declared,
            said,
        )?);
    }
    Ok(fields)
}

/// Whether the substrate takes images (#815): its entry declares vision
/// as served -- `TabbyAPI`'s `use_vision`, llama-server's `vision` -- which
/// [`corroborated`] holds the engine's report to at start. One that
/// declares nothing takes none.
#[must_use]
pub fn takes_images(identity: &Identity) -> bool {
    ["use_vision", "vision"]
        .iter()
        .any(|field| identity.served.get(*field).map(String::as_str) == Some("true"))
}

/// Whether the entry declares that the engine warms itself.
#[must_use]
pub fn warms_itself(identity: &Identity) -> bool {
    identity.served.get(WARMUP).map(String::as_str) == Some("true")
}

/// The declared draft, against the probe request's `timings`. Only draft
/// tokens are a report: `draft_n` above zero says a draft ran. A probe with
/// none -- no timings, or a short answer the draft produced nothing for --
/// is silence, and the declaration stands.
///
/// # Errors
///
/// A contradiction: draft tokens reported where the entry declares no draft.
pub fn draft_corroborated(
    id: &str,
    identity: &Identity,
    timings: Option<&Timings>,
) -> Result<Option<ServedField>, String> {
    let Some(declared) = identity.served.get(DRAFT) else {
        return Ok(None);
    };
    let drafted = timings.filter(|timings| timings.draft_n.is_some_and(|drafted| drafted > 0));
    let field = compared(
        id,
        format!("served_{DRAFT}"),
        declared,
        drafted.map(|_| "true".to_owned()),
    )?;
    Ok(Some(ServedField {
        reported: field.reported.as_ref().and(drafted).map(|timings| {
            format!(
                "draft_n {}, draft_n_accepted {}",
                timings.draft_n.unwrap_or(0),
                timings.draft_n_accepted.unwrap_or(0)
            )
        }),
        ..field
    }))
}

/// The probe: one tiny request on the session's own shape -- its head, its
/// sampler -- that warms the server and, where a draft is declared, shows
/// whether one ran.
#[must_use]
pub fn probe_shape(shape: &RequestShape) -> RequestShape {
    let mut probe = shape.clone();
    probe.tools.clear();
    probe.messages.push(Message::new(
        Role::User,
        "Count from one to twenty, in words, one per line.",
    ));
    probe.limits.max_output_tokens = 64;
    probe
}

/// Send the probe through `transport` and return its timings.
///
/// # Errors
///
/// The server did not answer, or refused the request.
pub fn probe(transport: &impl Streaming, shape: &RequestShape) -> Result<Option<Timings>, String> {
    let probe = probe_shape(shape);
    let deadline = Instant::now() + probe.limits.call;
    match transport.stream(&probe, deadline, &Cancel::new(), &mut |_| {}) {
        Ok(Ended::Finished { timings, .. }) => Ok(timings),
        Ok(Ended::Rejected { status, body, .. }) => Err(format!(
            "the warmup request was refused, {status}: {}",
            body.chars().take(200).collect::<String>()
        )),
        Ok(Ended::Cancelled) => Err("the warmup request was cancelled".to_owned()),
        Err(why) => Err(format!("the warmup request had no answer: {why}")),
    }
}

/// The engine's report on itself, parsed, from the reply to its
/// [`Engine::report_path`]: `None` for a reply that is not `200` and JSON,
/// which reports nothing.
///
/// # Errors
///
/// No reply at all: the server is not reachable.
pub fn report_of(
    path: &str,
    reply: Result<HttpReply, TransportFailure>,
) -> Result<Option<serde_json::Value>, String> {
    let reply = reply
        .map_err(|why| format!("the server is not reachable: `GET {path}` had no reply: {why}"))?;
    Ok((reply.status == 200)
        .then(|| serde_json::from_str(&reply.body).ok())
        .flatten())
}

#[cfg(test)]
mod tests {

    /// #1008: a declared window below the served one is in force; one above
    /// it is clamped to it, and the word says so; with no served window the
    /// declared one is in force, unclamped, declared; with none declared,
    /// nothing changes.
    #[test]
    fn the_window_in_force_is_the_smaller_and_says_where_it_came_from() {
        use super::in_force;
        assert_eq!(
            in_force(Some((32_768, "regimen")), Some((163_840, "reported"))),
            (
                Some((32_768, "regimen")),
                Some("32768:in_force:32768:regimen;reported:163840".to_owned())
            )
        );
        assert_eq!(
            in_force(Some((200_000, "regimen")), Some((163_840, "reported"))),
            (
                Some((163_840, "reported")),
                Some("200000:in_force:163840:reported;reported:163840:clamped".to_owned())
            )
        );
        assert_eq!(
            in_force(Some((50_000, "regimen")), Some((37_615, "declared"))),
            (
                Some((37_615, "declared")),
                Some("50000:in_force:37615:registry;registry:37615:clamped".to_owned())
            ),
            "the registry's window clamps as a report does, named as the registry's"
        );
        assert_eq!(
            in_force(Some((131_072, "regimen")), None),
            (
                Some((131_072, "regimen")),
                Some("131072:in_force:131072:regimen;served:none".to_owned())
            ),
            "no served window: the declared one, unclamped, declared"
        );
        assert_eq!(
            in_force(None, Some((163_840, "reported"))),
            (Some((163_840, "reported")), None)
        );
        assert_eq!(in_force(None, None), (None, None));
        // `--context-window` is named as the flag it is.
        assert_eq!(
            in_force(Some((32_768, "flag")), Some((163_840, "reported"))),
            (
                Some((32_768, "flag")),
                Some("32768:in_force:32768:flag;reported:163840".to_owned())
            )
        );
        // Equal: the regimen's, and nothing clamped.
        assert_eq!(
            in_force(Some((4096, "regimen")), Some((4096, "reported"))).0,
            Some((4096, "regimen"))
        );
    }

    /// #1008: the key is a whole number of tokens above 0, or absent.
    #[test]
    fn a_declared_window_is_a_positive_whole_number() {
        let read = |text: &str| {
            super::declared_window(&crate::formats::regimen::parse(text).expect("a regimen"))
        };
        assert_eq!(read("arm = \"a\"\n"), Ok(None));
        assert_eq!(read("context_window = 32768\n"), Ok(Some(32_768)));
        for bad in [
            "context_window = 0\n",
            "context_window = -1\n",
            "context_window = \"32k\"\n",
            "context_window = 1.5\n",
        ] {
            assert!(read(bad).is_err(), "{bad}");
        }
    }

    /// #815: whether a substrate takes images is what its registry entry
    /// declares as served -- `TabbyAPI`'s `use_vision`, llama-server's
    /// `vision` -- and one that declares nothing takes none.
    #[test]
    fn a_substrate_takes_images_only_where_its_entry_declares_vision() {
        let takes = |id: &str| {
            super::takes_images(
                &crate::drive::registry::identity(crate::drive::registry::REGISTRY, id)
                    .expect("a registered substrate"),
            )
        };
        assert!(
            takes("accel24-tabbyapi-exl3-qwen38-27b-3p00"),
            "the floor's T1 run takes images"
        );
        assert!(
            takes("ada48-tabbyapi-exl3-qwen38flashnext-2p05"),
            "Flash-Next serves vision from instance 2026-10-12"
        );
        assert!(
            !super::takes_images(&identity("served_use_vision = \"false\"\n")),
            "served with use_vision false"
        );
        assert!(!takes("canned-scenario"), "declares nothing");
        assert!(
            takes("canned-scenario-windowed"),
            "the kitchen sink attaches a picture"
        );
    }

    use super::*;
    use crate::drive::registry;

    /// A registry holding one substrate `s`, with `extra` lines in its table.
    fn identity(extra: &str) -> Identity {
        let document = format!(
            "[equipment.e]\nhardware_fingerprint = \"{}\"\n\
             [substrate.s]\nequipment = \"e\"\nengine_name = \"n\"\n\
             engine_identity = \"i\"\nweights_main = \"{}\"\n{extra}",
            "a".repeat(64),
            "b".repeat(64)
        );
        registry::identity(&document, "s").expect("registered")
    }

    fn props(template: &str) -> serde_json::Value {
        serde_json::json!({
            "default_generation_settings": {"params": {}, "n_ctx": 32_768},
            "total_slots": 4,
            "model_alias": "qwen38-27b",
            "model_path": "/models/qwen38-27b-iq3s.gguf",
            "modalities": {"vision": true, "video": false, "audio": false},
            "chat_template": template,
            "build_info": "b1-448147d",
        })
    }

    fn provenance(fields: &[ServedField]) -> Vec<(&str, FieldProvenance)> {
        fields
            .iter()
            .map(|field| (field.field.as_str(), field.provenance))
            .collect()
    }

    /// llama.cpp's `/props`, at `448147d`: each declared field it reports is
    /// corroborated, the chat template by digest, and a field it does not
    /// report (the KV cache type) stands declared.
    #[test]
    fn the_window_is_the_engines_report_else_the_declaration_else_none() {
        let llama = identity("served_n_ctx = \"8192\"\n");
        let props = serde_json::json!({"default_generation_settings": {"n_ctx": 32_768}});
        assert_eq!(
            window(&llama, Some(&props), None),
            Some((32_768, "reported"))
        );
        assert_eq!(
            window(&llama, None, Some(160_000)),
            Some((8_192, "declared"))
        );
        let bare = identity("");
        assert_eq!(
            window(&bare, None, Some(160_000)),
            Some((160_000, "declared"))
        );
        assert_eq!(window(&bare, None, None), None);
        let tabby = identity("dialect = \"tabbyapi\"\n");
        let card = serde_json::json!({"parameters": {"max_seq_len": 65_536}});
        assert_eq!(
            window(&tabby, Some(&card), None),
            Some((65_536, "reported"))
        );
        let vllm = identity("dialect = \"vllm\"\n");
        assert_eq!(
            window(&vllm, Some(&vllm_models()), None),
            Some((524_288, "reported"))
        );
    }

    /// vLLM's `GET /v1/models`, as `0.35.0rc1.dev278+ga43558787` answered it
    /// on 2026-12-10, without its `permission` list and with the model's
    /// directory, which it reports as `root`, left out.
    fn vllm_models() -> serde_json::Value {
        serde_json::json!({"object": "list", "data": [{
            "id": "Inkling-2-Mini", "object": "model", "owned_by": "vllm",
            "parent": null, "max_model_len": 524_288,
        }]})
    }

    #[test]
    fn vllm_models_corroborate_the_served_name_and_window_and_refuse_another() {
        let declared = identity(
            "dialect = \"vllm\"\nserved_model = \"Inkling-2-Mini\"\n\
             served_max_model_len = \"524288\"\nserved_max_num_seqs = \"4\"\n",
        );
        let fields = corroborated("s", &declared, Some(&vllm_models())).expect("agrees");
        assert_eq!(
            provenance(&fields),
            [
                ("served_max_model_len", FieldProvenance::Corroborated),
                ("served_max_num_seqs", FieldProvenance::Declared),
                ("served_model", FieldProvenance::Corroborated),
            ]
        );
        let other = identity("dialect = \"vllm\"\nserved_model = \"another\"\n");
        let refused = corroborated("s", &other, Some(&vllm_models())).expect_err("contradicted");
        assert!(
            refused.contains("served_model") && refused.contains("Inkling-2-Mini"),
            "{refused}"
        );
    }

    #[test]
    fn llama_cpp_props_corroborate_the_model_context_slots_modalities_and_template() {
        let template = "{{ messages }}";
        let declared = identity(&format!(
            "served_model = \"qwen38-27b\"\nserved_n_ctx = \"32768\"\nserved_total_slots = \"4\"\n\
             served_vision = \"true\"\nserved_audio = \"false\"\nserved_cache_type_k = \"q8_0\"\n\
             chat_template_sha256 = \"{}\"\n",
            crate::digest::sha256_hex(template.as_bytes())
        ));
        let fields = corroborated("s", &declared, Some(&props(template))).expect("agrees");
        assert_eq!(
            provenance(&fields),
            [
                ("served_audio", FieldProvenance::Corroborated),
                ("served_cache_type_k", FieldProvenance::Declared),
                ("served_model", FieldProvenance::Corroborated),
                ("served_n_ctx", FieldProvenance::Corroborated),
                ("served_total_slots", FieldProvenance::Corroborated),
                ("served_vision", FieldProvenance::Corroborated),
                ("chat_template_sha256", FieldProvenance::Corroborated),
            ]
        );
    }

    /// Each field the engine reports is compared: a contradiction on any of
    /// them refuses, naming the field and both values.
    #[test]
    fn a_llama_cpp_contradiction_on_any_reported_field_refuses_naming_it() {
        for (line, field, reported) in [
            ("served_model = \"another\"", "served_model", "qwen38-27b"),
            ("served_n_ctx = \"65536\"", "served_n_ctx", "32768"),
            ("served_total_slots = \"1\"", "served_total_slots", "4"),
            ("served_vision = \"false\"", "served_vision", "true"),
            (
                "chat_template_sha256 = \"0000000000000000000000000000000000000000000000000000000000000000\"",
                "chat_template_sha256",
                "",
            ),
        ] {
            let refused = corroborated("s", &identity(&format!("{line}\n")), Some(&props("t")))
                .expect_err(line);
            assert!(
                refused.contains(&format!("`{field}`"))
                    && refused.contains(reported)
                    && refused.ends_with(crate::drive::engine::REGISTERED_SERVER_ONLY),
                "{refused}"
            );
        }
    }

    /// `TabbyAPI`'s `/v1/model` never corroborates `rope_scale` or
    /// `rope_alpha`, which always read their defaults; nor does it report a
    /// llama.cpp field.
    #[test]
    fn tabbyapi_never_corroborates_rope_and_reports_only_its_own_fields() {
        let declared = identity(
            "dialect = \"tabbyapi\"\nserved_rope_scale = \"2.0\"\nserved_n_ctx = \"1\"\n\
             served_max_seq_len = \"4096\"\n",
        );
        let card = serde_json::json!({
            "id": "m",
            "parameters": {"max_seq_len": 4096, "rope_scale": 1.0, "rope_alpha": 1.0},
        });
        let fields = corroborated("s", &declared, Some(&card)).expect("no contradiction");
        assert_eq!(
            provenance(&fields),
            [
                ("served_max_seq_len", FieldProvenance::Corroborated),
                ("served_n_ctx", FieldProvenance::Declared),
                ("served_rope_scale", FieldProvenance::Declared),
            ]
        );
    }

    /// `TabbyAPI` reports the template it renders with: its name and, by
    /// digest, its text. Another template -- a community one -- contradicts
    /// the declaration; an empty text reports nothing.
    #[test]
    fn tabbyapi_corroborates_the_template_it_renders_with_and_refuses_another() {
        let stock = "{{ stock }}";
        let declared = identity(&format!(
            "dialect = \"tabbyapi\"\nserved_prompt_template = \"chat_template\"\n\
             served_chat_template_sha256 = \"{}\"\n",
            crate::digest::sha256_hex(stock.as_bytes())
        ));
        let card = |name: &str, text: &str| {
            serde_json::json!({
                "id": "m",
                "parameters": {"prompt_template": name, "prompt_template_content": text},
            })
        };
        let fields = corroborated("s", &declared, Some(&card("chat_template", stock)))
            .expect("the stock template");
        assert_eq!(
            provenance(&fields),
            [
                ("served_chat_template_sha256", FieldProvenance::Corroborated),
                ("served_prompt_template", FieldProvenance::Corroborated),
            ]
        );
        let refused = corroborated(
            "s",
            &declared,
            Some(&card("chat_template", "{{ community }}")),
        )
        .expect_err("another template");
        assert!(
            refused.contains("`served_chat_template_sha256`"),
            "{refused}"
        );
        let refused = corroborated("s", &declared, Some(&card("qwen-sharp", stock)))
            .expect_err("another template, by name");
        assert!(refused.contains("`served_prompt_template`"), "{refused}");
        let fields = corroborated("s", &declared, Some(&card("chat_template", "")))
            .expect("an empty text reports nothing");
        assert_eq!(fields[0].provenance, FieldProvenance::Declared);
    }

    /// An engine that reported nothing leaves every field declared.
    #[test]
    fn a_silent_engine_leaves_every_field_declared() {
        let declared = identity("served_model = \"m\"\nserved_n_ctx = \"8\"\n");
        let fields = corroborated("s", &declared, None).expect("declared");
        assert!(
            fields
                .iter()
                .all(|field| field.provenance == FieldProvenance::Declared
                    && field.reported.is_none()),
            "{fields:?}"
        );
    }

    /// The draft against the probe's timings: `draft_n` corroborates a
    /// declared draft; timings without it, or none, are silence and leave it
    /// declared; a draft declared absent but reported running contradicts.
    #[test]
    fn the_probes_timings_corroborate_or_contradict_a_declared_draft() {
        let ran = Timings {
            draft_n: Some(72),
            draft_n_accepted: Some(44),
            ..Timings::default()
        };
        let none = Timings::default();
        let drafted = identity("served_draft = \"true\"\n");
        let field = draft_corroborated("s", &drafted, Some(&ran))
            .expect("agrees")
            .expect("a draft is declared");
        assert_eq!(field.provenance, FieldProvenance::Corroborated);
        assert_eq!(
            field.reported.as_deref(),
            Some("draft_n 72, draft_n_accepted 44")
        );
        assert_eq!(
            draft_corroborated("s", &drafted, Some(&none))
                .expect("no draft tokens are silence")
                .map(|field| field.provenance),
            Some(FieldProvenance::Declared)
        );
        assert_eq!(
            draft_corroborated("s", &drafted, None)
                .expect("silent")
                .map(|field| field.provenance),
            Some(FieldProvenance::Declared)
        );
        let undrafted = identity("served_draft = \"false\"\n");
        assert!(draft_corroborated("s", &undrafted, Some(&ran)).is_err());
        assert_eq!(draft_corroborated("s", &identity(""), Some(&ran)), Ok(None));
    }

    /// The server's kind is explicit: `local` by default, `api` declared, and
    /// anything else a malformed entry.
    #[test]
    fn the_server_kind_is_local_unless_declared_and_never_a_stray_word() {
        assert_eq!(ServerKind::of("s", &identity("")), Ok(ServerKind::Local));
        assert_eq!(
            ServerKind::of("s", &identity("server_kind = \"api\"\n")),
            Ok(ServerKind::Api)
        );
        assert!(ServerKind::of("s", &identity("server_kind = \"cloud\"\n")).is_err());
        assert!(warms_itself(&identity("served_warmup = \"true\"\n")));
        assert!(!warms_itself(&identity("")));
    }

    /// The probe is the session's own shape, its tools cleared, one short
    /// ask added, and a small cap.
    #[test]
    fn the_probe_is_the_sessions_shape_with_one_short_ask() {
        let shape = crate::drive::session::tests::template();
        let probe = probe_shape(&shape);
        assert_eq!(probe.messages.len(), shape.messages.len() + 1);
        assert_eq!(probe.messages[..shape.messages.len()], shape.messages[..]);
        assert_eq!(probe.sampler, shape.sampler);
        assert_eq!(probe.limits.max_output_tokens, 64);
        assert!(probe.tools.is_empty());
    }
}
