//! The `regimen` format, v1.
//!
//! The grammar at `diet/formats/regimen/grammar.pest` is normative. This
//! module implements it and adds the three rules a PEG cannot state: a key
//! may appear at most once in its own table, a table header may appear at
//! most once in a document, and an integer literal must fit in an `i64`.
//!
//! A float is held as the record's [`Decimal`] -- the digits as written --
//! and is built through [`Decimal::new`], which checks the text against the
//! record's own rule. That is the anti-drift device: the regimen grammar and
//! the record grammar both spell a decimal, and only one of them enforces it.
//!
//! # The one table this reader knows the meaning of
//!
//! Everything above is about SHAPE: any bare key may be bound to any value,
//! and what the keys mean is the consumer's business. `[reasoning]` is the
//! exception, and it is one deliberately. An effort level is an INSTRUCTION
//! the chat template renders as system-message text -- it bounds nothing --
//! so a document naming a level and no budget declares a reasoning state no
//! claim can be fixed in, and the one place able to refuse that before it
//! reaches anybody is here. See [`reasoning_of`], which is both the rule
//! [`parse`] applies and the reader the drive's regime crossing uses; and see
//! [`ReasoningControl`], which is the RECORD's type, held for the same
//! anti-drift reason [`Decimal`] is. Ruled on #94, design point 1.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::error::Error;
use std::fmt;

use pest::Parser as _;
use pest::iterators::Pair;
use pest_derive::Parser;

use crate::formats::record::json::Decimal;
use crate::formats::record::{Budget, Count, ReasoningControl};

levers! {
    /// The table a regimen declares its reasoning controls under.
    REASONING = "reasoning";
}
/// The instruction level, inside [`REASONING`].
const EFFORT: &str = "effort";
/// The hard cap, inside [`REASONING`].
const BUDGET: &str = "budget_tokens";
/// The one spelling of "there is no cap, and I am saying so".
const NO_BUDGET: &str = "none";

#[derive(Parser)]
#[grammar = "../formats/regimen/grammar.pest"]
#[grammar = "../formats/number.pest"]
struct RegimenParser;

/// A value a regimen may hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// A double-quoted string. There are no escapes, so the bytes between
    /// the quotes are the value.
    String(String),
    /// A signed 64-bit integer.
    Integer(i64),
    /// A float, kept as the exact decimal it was written as. A temperature
    /// through an `f64` is a different temperature, and a regime is
    /// identified by its settings.
    Float(Decimal),
    /// `true` or `false`.
    Boolean(bool),
    /// An array of scalars, on one line. Never an array of arrays or of
    /// tables: nothing has asked, and a form nobody writes is a form nobody
    /// reads correctly.
    Array(Vec<Value>),
    /// A `[header]` and the bindings under it. Two levels: a table may hold
    /// one table, which holds scalars. `[serving.flags]` is where a sweep
    /// puts the binding that makes each of its cells what it is.
    Table(BTreeMap<String, Value>),
}

/// A parsed regimen document.
///
/// Keys are held in sorted order so that two documents differing only in
/// key order are the same regimen. A regimen names a fixed combination of
/// variables; the order they were typed in is not one of them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Regimen {
    entries: BTreeMap<String, Value>,
    /// The bindings as read under their current names (#583): an old
    /// spelling's key under its new name, an old word in a value respelled.
    /// [`Regimen::get`] reads these first; [`Regimen::iter`] never does.
    aliased: BTreeMap<String, Value>,
}

/// The top-level keys renamed when the boundary was respelled `meditation`
/// (#583), old and new: a regimen written before still reads under the new
/// name, and one binding both is refused.
pub const RENAMED_KEYS: &[(&str, &str)] = &[
    ("seam_every_turns", "meditation_every_turns"),
    (
        "seam_at_working_set_bytes",
        "meditation_at_working_set_bytes",
    ),
    ("seam_at_context_fraction", "meditation_at_context_fraction"),
    ("seam_tail_tokens", "meditation_tail_tokens"),
    ("seam_tool_outputs", "meditation_tool_outputs"),
    ("seam_window", "meditation_window"),
    ("seam_audit", "meditation_audit"),
    ("seam_warm", "meditation_warm"),
    ("prune_seam", "prune_meditation"),
];

/// The keys whose value may hold the old word, read as the new one (#583).
const RESPELLED_VALUES: &[&str] = &["fork_delivery", "interview_warrant"];

/// `value` with each `seam` word respelled `meditation`, if it held one.
fn respelled(value: &Value) -> Option<Value> {
    let word = |item: &Value| match item {
        Value::String(word) if word == "seam" => Value::String("meditation".to_owned()),
        other => other.clone(),
    };
    match value {
        Value::String(word) if word == "seam" => Some(word_of("meditation")),
        Value::Array(items)
            if items
                .iter()
                .any(|item| matches!(item, Value::String(w) if w == "seam")) =>
        {
            Some(Value::Array(items.iter().map(word).collect()))
        }
        _ => None,
    }
}

fn word_of(text: &str) -> Value {
    Value::String(text.to_owned())
}

/// The aliased bindings of `entries` (#583).
fn aliased(entries: &BTreeMap<String, Value>) -> Result<BTreeMap<String, Value>, ParseError> {
    let mut aliased = BTreeMap::new();
    for (old, new) in RENAMED_KEYS {
        if let Some(value) = entries.get(*old) {
            if entries.contains_key(*new) {
                return Err(ParseError::BothSpellings {
                    old: (*old).to_owned(),
                    new: (*new).to_owned(),
                });
            }
            aliased.insert((*new).to_owned(), value.clone());
        }
    }
    for key in RESPELLED_VALUES {
        if let Some(value) = entries.get(*key).and_then(respelled) {
            aliased.insert((*key).to_owned(), value);
        }
    }
    Ok(aliased)
}

impl Regimen {
    /// The value bound to `key`, if the document binds it.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.aliased.get(key).or_else(|| self.entries.get(key))
    }

    /// Every binding, in sorted key order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.entries.iter().map(|(k, v)| (k.as_str(), v))
    }

    /// How many keys the document binds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the document binds no keys at all. An empty regimen is
    /// syntactically valid: a file of nothing but comments parses to one.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// This regimen with the top-level `key` bound to `value`, or unbound
    /// when `value` is `None` (#912): what a pair's other regimen would be
    /// with only that key changed.
    ///
    /// # Errors
    ///
    /// When the result binds a key under both its spellings (#583).
    pub fn with(&self, key: &str, value: Option<Value>) -> Result<Self, ParseError> {
        let mut entries = self.entries.clone();
        match value {
            Some(value) => entries.insert(key.to_owned(), value),
            None => entries.remove(key),
        };
        let aliased = aliased(&entries)?;
        Ok(Self { entries, aliased })
    }
}

impl<'a> IntoIterator for &'a Regimen {
    type Item = (&'a str, &'a Value);
    type IntoIter = Box<dyn Iterator<Item = (&'a str, &'a Value)> + 'a>;

    fn into_iter(self) -> Self::IntoIter {
        Box::new(self.iter())
    }
}

/// Why a document is not a regimen.
#[derive(Debug)]
pub enum ParseError {
    /// The document does not match the grammar.
    Syntax(Box<pest::error::Error<Rule>>),
    /// The document binds the same key more than once in one table.
    DuplicateKey {
        /// The table the key was bound in, or `None` at the top level.
        table: Option<String>,
        /// The key bound twice.
        key: String,
    },
    /// The document opens the same table twice.
    DuplicateTable {
        /// The header that arrived a second time.
        name: String,
    },
    /// A two-segment header whose parent is bound to something that is not a
    /// table.
    ParentIsNotATable {
        /// The header that could not be opened.
        name: String,
        /// The parent segment that is bound to a scalar.
        parent: String,
    },
    /// A table header with no binding under it before the next header or the
    /// end of the document.
    ///
    /// A header that binds nothing is either a placeholder or a mistake, and
    /// both should be loud: an arm that "declares" `[serving]` and says
    /// nothing under it has declared nothing, and `[serving.flags]` opens
    /// `serving` on its own. Ruled on #51 (2026-09-15); narrowing is the
    /// direction a subset may take.
    EmptyTable {
        /// The header that bound nothing.
        name: String,
    },
    /// One key bound under both its spellings, before and after #583's
    /// rename: two values for one setting, and no saying which was meant.
    BothSpellings {
        /// The spelling before the rename.
        old: String,
        /// The current one.
        new: String,
    },
    /// The document opens a table whose name a top-level key already holds.
    ///
    /// Its own variant rather than a second spelling of `DuplicateTable`:
    /// the two are different facts about the document, they are told apart
    /// by different fixtures, and a corpus whose reasons differ while its
    /// messages do not pins one case twice and the other never.
    TableShadowsKey {
        /// The header that collided with a binding.
        name: String,
    },
    /// A float the grammar accepted that the record's decimal constructor
    /// refuses.
    ///
    /// Unreachable while the two rules agree, and the reason it is an error
    /// rather than an `expect`: the regimen grammar spells a decimal and the
    /// record grammar enforces one, so a drift between them has to surface
    /// as a verdict on the document rather than as a panic in the reader.
    FloatNotADecimal {
        /// The key the literal was bound to.
        key: String,
        /// The literal as it appeared in the document.
        literal: String,
    },
    /// An integer literal is well-formed but does not fit in an `i64`.
    IntegerOutOfRange {
        /// The key the literal was bound to.
        key: String,
        /// The literal as it appeared in the document.
        literal: String,
    },
    /// A `[reasoning]` table naming one of its two fields and not the other.
    ///
    /// **An effort level is an instruction, not a budget.** The chat template
    /// renders it as a sentence in the system message; the model may spend
    /// six tokens thinking or six thousand, and nothing about the level
    /// bounds which. So a regimen that names a level and no cap has declared
    /// a reasoning state nobody can reproduce and no claim can be fixed in --
    /// and the fix is one integer, or the word `none` where there genuinely
    /// is no cap. #94 design point 1, whose acceptance row is exactly this
    /// document exiting 1.
    ///
    /// Symmetric, and deliberately wider than that row: a cap with no level
    /// is the same pair half-written. `medium` is a real level -- the one
    /// that injects nothing -- so a regimen capping the spend under the
    /// default has a word for what it did, and "nobody said" stops being
    /// indistinguishable from "the default, on purpose".
    ReasoningPairIncomplete {
        /// The field the table does carry.
        present: &'static str,
        /// The one it does not.
        missing: &'static str,
    },
    /// A `reasoning.effort` bound to something that is not a level.
    ///
    /// Its own variant rather than a second spelling of
    /// [`Self::ReasoningPairIncomplete`]: `effort = 3` DOES bind the key, and
    /// a message saying the table "binds `budget_tokens` and not `effort`"
    /// about it would send the reader to look for a key that is right there.
    ///
    /// A level is text, and which text is the chat template's business --
    /// this refuses the shape and takes no view on the spelling. See
    /// [`crate::formats::record::ReasoningControl::effort`] for why the set
    /// of levels is open.
    ReasoningEffortNotALevel {
        /// What the document bound, rendered as the document's own kind.
        found: String,
    },
    /// A `reasoning.budget_tokens` that is neither a cap nor `"none"`.
    ///
    /// A cap is a count of tokens. The only other thing this field may say is
    /// that there is no cap, spelled `none`, and spelled rather than left out
    /// so that the absence is a declaration a reader can see.
    ReasoningBudgetNotACapOrNone {
        /// What the document bound, rendered as the document's own kind.
        found: String,
    },
    /// The grammar produced a value rule the reader does not know.
    ///
    /// Unreachable against the grammar as written -- and it used to say so,
    /// with `unreachable!`. But the pairing is maintained by hand: adding a
    /// value rule to the `.pest` file and not here turned a document the
    /// grammar accepts into a panic, which is a crash where the caller asked
    /// for a verdict. Refusing it says the same thing and survives.
    UnexpectedRule {
        /// The key whose value could not be read.
        key: String,
        /// The rule the grammar produced, named as the grammar names it.
        rule: String,
    },
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax(err) => write!(f, "regimen syntax error: {err}"),
            Self::DuplicateKey { table: None, key } => write!(f, "duplicate key `{key}`"),
            Self::DuplicateKey {
                table: Some(table),
                key,
            } => write!(f, "duplicate key `{key}` in table `{table}`"),
            Self::DuplicateTable { name } => write!(f, "duplicate table `{name}`"),
            Self::BothSpellings { old, new } => write!(
                f,
                "`{old}` and `{new}` are one key, spelled before and after the boundary \
                 became `meditation`; bind it once, as `{new}`"
            ),
            Self::ParentIsNotATable { name, parent } => write!(
                f,
                "table `{name}` cannot be opened: `{parent}` is bound to a value, \
                 not to a table"
            ),
            Self::TableShadowsKey { name } => write!(
                f,
                "table `{name}` has the name of a key the document already binds"
            ),
            Self::EmptyTable { name } => write!(
                f,
                "table `{name}` binds nothing; a header with no key under it is a \
                 placeholder or a mistake, and a nested header opens its parent \
                 on its own"
            ),
            Self::FloatNotADecimal { key, literal } => write!(
                f,
                "float `{literal}` bound to `{key}` is not a decimal the record \
                 would read back; the regimen grammar and the record grammar \
                 have drifted"
            ),
            Self::IntegerOutOfRange { key, literal } => {
                write!(
                    f,
                    "integer `{literal}` bound to `{key}` does not fit in i64"
                )
            }
            Self::ReasoningPairIncomplete { present, missing } => write!(
                f,
                "`[{REASONING}]` binds `{present}` and not `{missing}`; a reasoning \
                 state is two facts, because an effort level is an instruction the \
                 template renders as text and bounds nothing -- write the other one, \
                 or `{BUDGET} = \"{NO_BUDGET}\"` where there is no cap"
            ),
            Self::ReasoningEffortNotALevel { found } => write!(
                f,
                "`{REASONING}.{EFFORT}` is bound to {found}; an effort level is the text \
                 a chat template renders into the head of the prompt, and which text is \
                 the template's business rather than this format's"
            ),
            Self::ReasoningBudgetNotACapOrNone { found } => write!(
                f,
                "`{REASONING}.{BUDGET}` is bound to {found}; a budget is a count of \
                 tokens, or the word `{NO_BUDGET}` where there is no cap"
            ),
            Self::UnexpectedRule { key, rule } => {
                write!(
                    f,
                    "the value bound to `{key}` parsed as `{rule}`, which this \
                     reader does not know how to read"
                )
            }
        }
    }
}

impl Error for ParseError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Syntax(err) => Some(err),
            Self::DuplicateKey { .. }
            | Self::DuplicateTable { .. }
            | Self::ParentIsNotATable { .. }
            | Self::TableShadowsKey { .. }
            | Self::EmptyTable { .. }
            | Self::BothSpellings { .. }
            | Self::FloatNotADecimal { .. }
            | Self::IntegerOutOfRange { .. }
            | Self::ReasoningPairIncomplete { .. }
            | Self::ReasoningEffortNotALevel { .. }
            | Self::ReasoningBudgetNotACapOrNone { .. }
            | Self::UnexpectedRule { .. } => None,
        }
    }
}

/// Parse `input` as a regimen document.
///
/// # Errors
///
/// Returns [`ParseError::Syntax`] if the input does not match the grammar,
/// [`ParseError::DuplicateKey`] if a key is bound twice in one table,
/// [`ParseError::DuplicateTable`] if a header arrives twice,
/// [`ParseError::TableShadowsKey`] if a header takes a top-level key's name,
/// [`ParseError::EmptyTable`] if a header binds nothing before the next one
/// or the end, [`ParseError::BothSpellings`] if a key renamed by #583 is
/// bound under both its names,
/// [`ParseError::IntegerOutOfRange`] if an integer literal
/// overflows `i64`, [`ParseError::FloatNotADecimal`] if the record's decimal
/// constructor refuses a float this grammar accepted, and
/// [`ParseError::UnexpectedRule`] if the grammar produced a value rule this
/// reader does not know.
///
/// # Panics
///
/// Panics if the generated parser disagrees with the grammar file about the
/// shape of a successful parse. That is a build-time inconsistency between
/// `grammar.pest` and this module, not an input the caller can supply.
pub fn parse(input: &str) -> Result<Regimen, ParseError> {
    let file = RegimenParser::parse(Rule::file, input)
        .map_err(|err| ParseError::Syntax(Box::new(err)))?
        .next()
        .expect("Rule::file yields exactly one pair on success");

    let mut entries: BTreeMap<String, Value> = BTreeMap::new();
    // Which table the pairs now arriving belong to. `None` until the first
    // header, which is the only place a top-level binding may sit -- as in
    // TOML, where a key after `[sampler]` is `sampler`'s and not the
    // document's.
    let mut table: Option<Vec<String>> = None;
    // Whether the open table has bound a key yet. Checked when the next
    // header arrives and again at the end, so a header with nothing under
    // it is refused wherever it sits.
    let mut bound = false;
    for pair in file.into_inner() {
        match pair.as_rule() {
            Rule::table_header => {
                if let Some(segments) = &table
                    && !bound
                {
                    return Err(ParseError::EmptyTable {
                        name: segments.join("."),
                    });
                }
                // Only the keys. `comment` is a non-silent rule, so a
                // header with a trailing comment yields it as one more
                // child -- and taking every child as a segment made
                // `[sampler] # which sampler` open a table NAMED for the
                // comment. Three ways for one cause: the projection said
                // `sampler."# which sampler".seed` where TOML says
                // `sampler.seed`, a third segment walked off the end of
                // `scope_of` into `unreachable!`, and `[b]` twice with a
                // comment on the second stopped colliding -- which is the
                // one direction a subset may never take.
                let segments: Vec<String> = pair
                    .into_inner()
                    .filter(|part| part.as_rule() == Rule::key)
                    .map(|part| part.as_str().to_owned())
                    .collect();
                open_table(&mut entries, &segments)?;
                table = Some(segments);
                bound = false;
            }
            Rule::pair => {
                let (key, value) = binding(pair)?;
                bound = true;
                let scope = match &table {
                    None => &mut entries,
                    Some(segments) => scope_of(&mut entries, segments),
                };
                match scope.entry(key) {
                    Entry::Vacant(slot) => {
                        slot.insert(value);
                    }
                    Entry::Occupied(slot) => {
                        return Err(ParseError::DuplicateKey {
                            table: table.as_ref().map(|segments| segments.join(".")),
                            key: slot.key().clone(),
                        });
                    }
                }
            }
            _ => {}
        }
    }
    if let Some(segments) = &table
        && !bound
    {
        return Err(ParseError::EmptyTable {
            name: segments.join("."),
        });
    }
    let aliased = aliased(&entries)?;
    let parsed = Regimen { entries, aliased };
    // THE SAME READER THE CROSSING USES. `reasoning_of` is called here for
    // its verdict and by `drive::regimen::regime_of` for its value, so the
    // rule that refuses a half-written pair and the rule that builds the
    // regime out of a whole one are one function. A second reader of this
    // question is the defect class this repository keeps finding in itself,
    // and the `Decimal` above is the same device one field over.
    reasoning_of(&parsed)?;
    Ok(parsed)
}

/// What `[reasoning]` declares, as the record's own type.
///
/// `None` when the document declares no reasoning state at all -- no
/// `[reasoning]` table, or one carrying neither field. That is a legal
/// regimen: a run against a substrate with no reasoning controls has none to
/// declare, and it is a different fact from a run that named a level and
/// forgot the cap.
///
/// The RECORD's [`ReasoningControl`] and not a type of this module's own, for
/// the reason a regimen float is built through the record's [`Decimal`]: the
/// regimen spells a reasoning control and the record enforces one, and two
/// types would be two rules that can drift.
///
/// # Errors
///
/// [`ParseError::ReasoningPairIncomplete`] when the table names one field and
/// not the other, and [`ParseError::ReasoningBudgetNotACapOrNone`] when the
/// budget is neither a count of tokens nor `"none"`.
pub fn reasoning_of(regimen: &Regimen) -> Result<Option<ReasoningControl>, ParseError> {
    let Some(Value::Table(table)) = regimen.get(REASONING) else {
        return Ok(None);
    };
    let effort = table.get(EFFORT);
    let budget = table.get(BUDGET);
    let (Some(effort), Some(budget)) = (effort, budget) else {
        return match (effort, budget) {
            (Some(_), None) => Err(ParseError::ReasoningPairIncomplete {
                present: EFFORT,
                missing: BUDGET,
            }),
            (None, Some(_)) => Err(ParseError::ReasoningPairIncomplete {
                present: BUDGET,
                missing: EFFORT,
            }),
            // A `[reasoning]` table carrying neither declares no reasoning
            // state. It is not empty -- the parser refuses an empty table
            // (`ParseError::EmptyTable`) before this reader ever sees it --
            // so it says something this reader is not the reader of.
            _ => Ok(None),
        };
    };
    // BOUND, and bound to a level. A key bound to something that is not text
    // is a different finding from a key that is not there, and the two get
    // different refusals so that neither message describes the other's
    // document.
    let Value::String(level) = effort else {
        return Err(ParseError::ReasoningEffortNotALevel {
            found: rendered(effort),
        });
    };
    if level.trim().is_empty() {
        return Err(ParseError::ReasoningEffortNotALevel {
            found: rendered(effort),
        });
    }
    let budget_tokens = match budget {
        // Through `Count`, which is the record's own bound on a number it
        // can spell: a cap no record can write down is not a cap this
        // regimen may declare. A negative one is not a cap at all, and both
        // land in the same refusal naming the literal.
        Value::Integer(tokens) => {
            match u64::try_from(*tokens).ok().and_then(|n| Count::new(n).ok()) {
                Some(count) => Budget::Tokens(count),
                None => {
                    return Err(ParseError::ReasoningBudgetNotACapOrNone {
                        found: rendered(budget),
                    });
                }
            }
        }
        Value::String(word) if word == NO_BUDGET => Budget::Uncapped,
        other => {
            return Err(ParseError::ReasoningBudgetNotACapOrNone {
                found: rendered(other),
            });
        }
    };
    Ok(Some(ReasoningControl {
        effort: level.clone(),
        budget_tokens,
    }))
}

/// One value, named the way a refusal has to name it: what it says, and what
/// kind the document made it.
///
/// A message that printed only the text would say `budget_tokens is bound to
/// none` for both `"none"` and a bare word the grammar refuses anyway, and a
/// message that printed only the kind would not say which value was wrong.
fn rendered(value: &Value) -> String {
    match value {
        Value::String(text) => format!("the string `{text}`"),
        Value::Integer(number) => format!("`{number}`"),
        Value::Float(number) => format!("the float `{}`", number.as_str()),
        Value::Boolean(flag) => format!("the boolean `{flag}`"),
        Value::Array(_) => "an array".to_owned(),
        Value::Table(_) => "a table".to_owned(),
    }
}

/// Open the table a header names, creating a parent the document has not
/// declared.
///
/// TOML admits `[serving.flags]` with no `[serving]` before it, so this does
/// too -- the alternative would refuse a document the other reader of these
/// bytes accepts, which is the one direction a subset may not take. What it
/// refuses is the same header twice and a header over a key already bound to
/// a value: either way one of the two bindings would have to disappear.
fn open_table(
    entries: &mut BTreeMap<String, Value>,
    segments: &[String],
) -> Result<(), ParseError> {
    let name = segments.join(".");
    let [parent, rest @ ..] = segments else {
        unreachable!("a table header always carries at least one key")
    };
    match entries.get(parent) {
        Some(Value::Table(_)) if rest.is_empty() => {
            return Err(ParseError::DuplicateTable { name });
        }
        Some(Value::Table(_)) => {}
        Some(_) if rest.is_empty() => return Err(ParseError::TableShadowsKey { name }),
        Some(_) => {
            return Err(ParseError::ParentIsNotATable {
                name,
                parent: parent.clone(),
            });
        }
        None => {
            entries.insert(parent.clone(), Value::Table(BTreeMap::new()));
        }
    }
    let Some(child) = rest.first() else {
        return Ok(());
    };
    let Some(Value::Table(inner)) = entries.get_mut(parent) else {
        unreachable!("the parent was just established as a table")
    };
    if inner.contains_key(child) {
        return Err(ParseError::DuplicateTable { name });
    }
    inner.insert(child.clone(), Value::Table(BTreeMap::new()));
    Ok(())
}

/// The map a header's bindings go into. The header was opened first, so every
/// segment on the way is a table.
fn scope_of<'a>(
    entries: &'a mut BTreeMap<String, Value>,
    segments: &[String],
) -> &'a mut BTreeMap<String, Value> {
    let mut scope = entries;
    for segment in segments {
        let Some(Value::Table(inner)) = scope.get_mut(segment) else {
            unreachable!("every segment of an opened header is a table")
        };
        scope = inner;
    }
    scope
}

fn binding(pair: Pair<'_, Rule>) -> Result<(String, Value), ParseError> {
    let mut inner = pair.into_inner();
    let key = inner
        .next()
        .expect("a pair always starts with a key")
        .as_str()
        .to_owned();
    let raw = inner.next().expect("a pair always carries a value");
    let value = value_of(&key, &raw)?;
    Ok((key, value))
}

/// One value, whatever rule the grammar read it as.
///
/// Shared by a binding and by an array's items so that a decimal inside an
/// array is built by the same constructor as one beside it. A second reader
/// for array items is how `0.6` comes to mean one thing at the top level and
/// another inside brackets.
fn value_of(key: &str, raw: &Pair<'_, Rule>) -> Result<Value, ParseError> {
    Ok(match raw.as_rule() {
        Rule::string => Value::String(
            raw.clone()
                .into_inner()
                .next()
                .expect("a string always wraps an inner")
                .as_str()
                .to_owned(),
        ),
        // On the rule, not on the text. A string arm compiles fine when a third
        // spelling is added to the grammar and quietly stops covering it; an
        // unknown RULE is refused below by name. The compiler is not the gate
        // here -- `Rule` is generated, so no arm is missing until the grammar
        // grows one -- but the failure is a verdict rather than a default.
        Rule::boolean_true => Value::Boolean(true),
        Rule::boolean_false => Value::Boolean(false),
        Rule::integer => {
            let literal = raw.as_str();
            Value::Integer(literal.parse().map_err(|_| ParseError::IntegerOutOfRange {
                key: key.to_owned(),
                literal: literal.to_owned(),
            })?)
        }
        Rule::array => Value::Array(
            raw.clone()
                .into_inner()
                .map(|item| value_of(key, &item))
                .collect::<Result<_, _>>()?,
        ),
        // Built through the record's constructor, never from the text
        // directly: that constructor parses with the RECORD's decimal rule,
        // so the two grammars cannot drift without this failing loudly.
        Rule::float => {
            let literal = raw.as_str();
            Value::Float(
                Decimal::new(literal).ok_or_else(|| ParseError::FloatNotADecimal {
                    key: key.to_owned(),
                    literal: literal.to_owned(),
                })?,
            )
        }
        other => {
            return Err(ParseError::UnexpectedRule {
                key: key.to_owned(),
                rule: format!("{other:?}"),
            });
        }
    })
}

/// This document, as the record's value space.
///
/// # Errors
///
/// Returns the reason the text is not a regimen.
pub fn project(source: &str) -> Result<crate::formats::record::json::Value, String> {
    use crate::formats::record::json::Value as Json;
    parse(source)
        .map(|parsed| {
            let mut members = std::collections::BTreeMap::new();
            for (key, value) in parsed.iter() {
                members.insert(key.to_owned(), tagged(value));
            }
            Json::Object(members)
        })
        .map_err(|err| err.to_string())
}

/// One value, tagged with the kind the grammar read it as.
///
/// The tag is the point: a consumer reads `{"integer": 0}` and knows the
/// document said `0` and not `"0"`, which is the whole reason a regime is a
/// format rather than a bag of strings.
fn tagged(value: &Value) -> crate::formats::record::json::Value {
    use crate::formats::record::json::Value as Json;
    let (kind, held) = match value {
        Value::String(text) => ("string", Json::String(text.clone())),
        Value::Integer(number) => ("integer", Json::Integer(*number)),
        Value::Float(number) => ("float", Json::Decimal(number.clone())),
        Value::Boolean(flag) => ("boolean", Json::Boolean(*flag)),
        Value::Array(items) => ("array", Json::Array(items.iter().map(tagged).collect())),
        Value::Table(inner) => (
            "table",
            Json::Object(
                inner
                    .iter()
                    .map(|(key, held)| (key.clone(), tagged(held)))
                    .collect(),
            ),
        ),
    };
    Json::Object(std::collections::BTreeMap::from([(kind.to_owned(), held)]))
}

#[cfg(test)]
mod tests {
    use super::{Decimal, ParseError, Value, parse, reasoning_of};
    use crate::formats::record::{Budget, Count, ReasoningControl};

    /// #583: a regimen written before the rename still says what it said --
    /// each `seam` key read under its `meditation` name, and `seam` as a
    /// value of `fork_delivery` or `interview_warrant` read as
    /// `meditation` -- while the document's own bindings are as written.
    #[test]
    fn a_regimens_seam_keys_and_values_are_read_under_their_meditation_names() {
        let read = parse(
            "seam_every_turns = 3\nprune_seam = \"turn_end\"\nfork_delivery = \"seam\"\n\
             interview_warrant = [\"scoping\", \"seam\"]\n",
        )
        .expect("an old regimen reads");
        assert_eq!(read.get("meditation_every_turns"), Some(&Value::Integer(3)));
        assert_eq!(
            read.get("prune_meditation"),
            Some(&Value::String("turn_end".to_owned()))
        );
        assert_eq!(
            read.get("fork_delivery"),
            Some(&Value::String("meditation".to_owned()))
        );
        assert_eq!(
            read.get("interview_warrant"),
            Some(&Value::Array(vec![
                Value::String("scoping".to_owned()),
                Value::String("meditation".to_owned())
            ]))
        );
        let written: Vec<&str> = read.iter().map(|(key, _)| key).collect();
        assert!(written.contains(&"seam_every_turns"), "{written:?}");
        let new = parse("meditation_every_turns = 3\n").expect("a new regimen reads");
        assert_eq!(new.get("meditation_every_turns"), Some(&Value::Integer(3)));
    }

    /// #583: one key under both its spellings is refused, naming both.
    #[test]
    fn a_key_under_both_its_spellings_is_refused() {
        let refused = parse("seam_audit = \"on\"\nmeditation_audit = \"off\"\n")
            .expect_err("both spellings of one key");
        let why = refused.to_string();
        assert!(
            why.contains("`seam_audit`") && why.contains("`meditation_audit`"),
            "{why}"
        );
    }

    /// An effort level is an instruction and a budget is a cap, and #94's
    /// first design point is that one of them is not the other.
    ///
    /// Both directions, because the pair is a pair: the acceptance row names
    /// the level-without-cap half, and a cap with no level is the same
    /// document written the other way round.
    #[test]
    fn a_reasoning_state_is_two_fields_and_half_of_one_is_not_a_regimen() {
        // Compared against the module's own constants rather than spelled
        // again as literals: this crate keeps no string literal in a match
        // pattern, and a second spelling of a field name is the drift that
        // rule exists for.
        assert!(
            matches!(
                parse("[reasoning]\neffort = \"high\"\n"),
                Err(ParseError::ReasoningPairIncomplete { present, missing })
                    if present == super::EFFORT && missing == super::BUDGET
            ),
            "a level with no cap declares a reasoning state nothing bounds"
        );
        assert!(
            matches!(
                parse("[reasoning]\nbudget_tokens = 4096\n"),
                Err(ParseError::ReasoningPairIncomplete { present, missing })
                    if present == super::BUDGET && missing == super::EFFORT
            ),
            "and a cap with no level is a run whose instruction nobody wrote down"
        );
        // A level whose value is not a level. Its OWN refusal: the key IS
        // bound, so a message saying the table does not bind it would send
        // the reader looking for something that is right there.
        assert!(matches!(
            parse("[reasoning]\neffort = 3\nbudget_tokens = 4096\n"),
            Err(ParseError::ReasoningEffortNotALevel { .. })
        ));
        assert!(matches!(
            parse("[reasoning]\neffort = \"  \"\nbudget_tokens = 4096\n"),
            Err(ParseError::ReasoningEffortNotALevel { .. })
        ));
    }

    /// The budget is a count of tokens or the declared absence of one, and
    /// nothing else. `none` is a DECLARATION: the whole point of refusing the
    /// half-written pair is that "no cap" and "nobody said" stop being the
    /// same document.
    #[test]
    fn a_budget_is_a_count_of_tokens_or_the_word_none() {
        let capped = parse("[reasoning]\neffort = \"high\"\nbudget_tokens = 4096\n")
            .expect("document is a regimen");
        assert_eq!(
            reasoning_of(&capped).expect("it was already accepted"),
            Some(ReasoningControl {
                effort: "high".to_owned(),
                budget_tokens: Budget::Tokens(Count::new(4096).expect("4096 is a count")),
            })
        );
        let uncapped = parse("[reasoning]\neffort = \"medium\"\nbudget_tokens = \"none\"\n")
            .expect("document is a regimen");
        assert_eq!(
            reasoning_of(&uncapped).expect("it was already accepted"),
            Some(ReasoningControl {
                effort: "medium".to_owned(),
                budget_tokens: Budget::Uncapped,
            })
        );
        for refused in [
            "[reasoning]\neffort = \"high\"\nbudget_tokens = true\n",
            "[reasoning]\neffort = \"high\"\nbudget_tokens = \"lots\"\n",
            "[reasoning]\neffort = \"high\"\nbudget_tokens = -1\n",
            "[reasoning]\neffort = \"high\"\nbudget_tokens = 0.5\n",
        ] {
            assert!(
                matches!(
                    parse(refused),
                    Err(ParseError::ReasoningBudgetNotACapOrNone { .. })
                ),
                "{refused:?} was read as a budget"
            );
        }
        // Zero IS a cap: a run that allotted no thinking tokens is a run
        // somebody configured, and reading it as "no cap" would invert it.
        let none_at_all = parse("[reasoning]\neffort = \"medium\"\nbudget_tokens = 0\n")
            .expect("document is a regimen");
        assert_eq!(
            reasoning_of(&none_at_all).expect("it was already accepted"),
            Some(ReasoningControl {
                effort: "medium".to_owned(),
                budget_tokens: Budget::Tokens(Count::default()),
            })
        );
    }

    /// A regimen that declares no reasoning state is a regimen, and this is
    /// the assertion that stops the rule above from being a rule about every
    /// document. Every committed regimen is one of these.
    #[test]
    fn a_regimen_that_declares_no_reasoning_state_declares_none() {
        let plain =
            parse("arm = \"dev-loop\"\ndogma_version = 0\n").expect("document is a regimen");
        assert_eq!(reasoning_of(&plain).expect("nothing to refuse"), None);
        // A `[reasoning]` table that says something else entirely. The
        // grammar refuses an EMPTY table, so a header here always binds
        // something; what it binds is not necessarily this reader's.
        let elsewhere = parse("[reasoning]\nnotes = \"see the arm\"\n").expect("a regimen");
        assert_eq!(reasoning_of(&elsewhere).expect("nothing to refuse"), None);
    }

    #[test]
    fn parses_the_three_scalar_kinds() {
        let regimen = parse("arm = \"baseline\"\ndogma_version = 0\nreplay = false\n")
            .expect("document is a regimen");
        assert_eq!(regimen.len(), 3);
        assert_eq!(regimen.get("arm"), Some(&Value::String("baseline".into())));
        assert_eq!(regimen.get("dogma_version"), Some(&Value::Integer(0)));
        assert_eq!(regimen.get("replay"), Some(&Value::Boolean(false)));
    }

    #[test]
    fn key_order_is_not_part_of_the_regimen() {
        let one = parse("a = 1\nb = 2\n").expect("document is a regimen");
        let other = parse("b = 2\na = 1\n").expect("document is a regimen");
        assert_eq!(one, other);
    }

    #[test]
    fn a_comments_only_document_is_an_empty_regimen() {
        let regimen = parse("# nothing but this\n").expect("document is a regimen");
        assert!(regimen.is_empty());
    }

    #[test]
    fn a_duplicate_key_is_rejected() {
        let err = parse("arm = \"a\"\narm = \"b\"\n").expect_err("duplicate key");
        assert!(
            matches!(err, ParseError::DuplicateKey { table: None, key } if key == "arm"),
            "a duplicate at the top level is not a duplicate inside a table"
        );
    }

    #[test]
    fn an_oversized_integer_is_rejected() {
        let err = parse("n = 99999999999999999999\n").expect_err("overflows i64");
        assert!(matches!(err, ParseError::IntegerOutOfRange { key, .. } if key == "n"));
    }

    #[test]
    fn a_comment_after_a_table_header_is_not_part_of_the_table() {
        // `comment` is a non-silent rule, so a header carrying one yields it
        // among the header's children. Taking every child as a segment named
        // a table for the comment -- and since a comment is arbitrary text,
        // that is an arbitrary table name arriving from a place the document
        // does not bind anything.
        let plain = parse("[sampler]\nseed = 7\n").expect("document is a regimen");
        let noted = parse("[sampler] # which sampler\nseed = 7\n").expect("document is a regimen");
        assert_eq!(
            noted, plain,
            "a comment after a table header is not a table the header opened"
        );

        // Two levels, where the third segment used to walk off the end of
        // `scope_of` into `unreachable!` -- a crash where the caller asked
        // for a verdict.
        let deep = parse("[a.b] # noted\nx = 1\n").expect("document is a regimen");
        assert_eq!(
            deep,
            parse("[a.b]\nx = 1\n").expect("document is a regimen"),
            "a comment after a table header is not a table the header opened"
        );

        // And the collision must survive the comment: `[b]` twice is refused
        // by TOML, so a comment that made the second one a different table
        // would accept a document the other reader of these bytes rejects.
        assert!(
            parse("[b]\n[b] # noted\n").is_err(),
            "a comment after a table header is not a table the header opened"
        );
    }

    #[test]
    fn a_table_scopes_the_keys_that_follow_it() {
        // The length first, and with a message: a reader that opened the
        // table and then bound its keys at the top level anyway would leave
        // an empty `sampler` beside a stray `temperature`, which is three
        // bindings where the document names two.
        let one = parse("arm = \"baseline\"\n\n[sampler]\ntemperature = 0.6\n")
            .expect("document is a regimen");
        assert_eq!(
            one.len(),
            2,
            "a table is one binding of the document, and its keys are not the document's"
        );

        let regimen = parse(
            "arm = \"baseline\"\nseed = 1\n\n[sampler]\nseed = 7\ntemperature = 0.6\n\n[limits]\nwall_seconds = 1800\n",
        )
        .expect("document is a regimen");

        // `seed` is bound at the top level and again under `[sampler]`, and
        // the two are different bindings. A reader that flattened the
        // document would have reported a duplicate, or kept one of them.
        assert_eq!(regimen.get("seed"), Some(&Value::Integer(1)));
        let Some(Value::Table(sampler)) = regimen.get("sampler") else {
            panic!("`[sampler]` did not become a table");
        };
        assert_eq!(sampler.get("seed"), Some(&Value::Integer(7)));
        assert_eq!(
            sampler.get("temperature"),
            Some(&Value::Float(
                Decimal::new("0.6").expect("0.6 is a decimal")
            ))
        );
        let Some(Value::Table(limits)) = regimen.get("limits") else {
            panic!("`[limits]` did not become a table");
        };
        assert_eq!(limits.get("wall_seconds"), Some(&Value::Integer(1800)));
        assert_eq!(regimen.len(), 4, "arm, seed, sampler, limits");
    }

    /// Two levels, and the second is where a sweep cell states the binding
    /// that makes it what it is.
    ///
    /// Four of nineteen ported arms projected identically to their siblings
    /// except by name while the grammar had one level: the cache-ram sweep
    /// puts `--cache-ram` under `[serving.flags]`, and a regimen that cannot
    /// spell that cannot tell those regimes apart. The grammar refused the
    /// header rather than dropping the binding, which was the right refusal
    /// and the reason this level exists now.
    #[test]
    fn a_table_may_hold_one_table_and_no_more() {
        let regimen = parse(
            "name = \"sweep\"\n\n[serving]\nexpected_absent = [\"--cache-ram\"]\n\n[serving.flags]\n--cache-ram = 16384\n",
        )
        .expect("document is a regimen");
        let Some(Value::Table(serving)) = regimen.get("serving") else {
            panic!("`[serving]` did not become a table");
        };
        let Some(Value::Table(flags)) = serving.get("flags") else {
            panic!("`[serving.flags]` did not become a table inside `serving`");
        };
        assert_eq!(
            flags.get("--cache-ram"),
            Some(&Value::Integer(16384)),
            "the table below `serving` holds its own binding and the table below it"
        );
        assert_eq!(
            serving.len(),
            2,
            "`serving` holds its own binding and the table below it"
        );

        // A parent the document never declared is created, because TOML
        // admits `[a.b]` with no `[a]` and a subset may not refuse what the
        // other reader of these bytes accepts.
        let implied = parse("[serving.flags]\nx = 1\n").expect("document is a regimen");
        assert!(matches!(implied.get("serving"), Some(Value::Table(_))));

        // A third level is refused. Two has a case behind it; three does not.
        assert!(matches!(
            parse("[a.b.c]\nx = 1\n"),
            Err(ParseError::Syntax(_))
        ));
    }

    #[test]
    fn a_header_may_not_open_over_a_value_or_open_twice() {
        assert!(
            matches!(
                parse("serving = 1\n[serving.flags]\nx = 2\n"),
                Err(ParseError::ParentIsNotATable { name, parent })
                    if name == "serving.flags" && parent == "serving"
            ),
            "a header whose parent is a value was not refused"
        );
        assert!(
            matches!(
                parse("[a.b]\nx = 1\n[a.b]\ny = 2\n"),
                Err(ParseError::DuplicateTable { name }) if name == "a.b"
            ),
            "a nested table opened twice was not refused"
        );
        // Keys are unique per table, and `x` under `[a]` is not `x` under
        // `[a.b]`.
        let regimen = parse("[a]\nx = 1\n[a.b]\nx = 2\n").expect("document is a regimen");
        let Some(Value::Table(a)) = regimen.get("a") else {
            panic!("`[a]` did not become a table");
        };
        assert_eq!(a.get("x"), Some(&Value::Integer(1)));
        let Some(Value::Table(b)) = a.get("b") else {
            panic!("`[a.b]` did not become a table");
        };
        assert_eq!(b.get("x"), Some(&Value::Integer(2)));
    }

    /// An array holds scalars, on one line, and its items are read by the
    /// same reader as a binding's value -- so a decimal inside brackets is
    /// the decimal the record would read, not a second opinion about digits.
    #[test]
    fn an_array_holds_scalars_read_by_the_same_reader() {
        let regimen =
            parse("ops = [\"extraction\", \"judgment\"]\nmixed = [1, 0.5, true]\nempty = []\n")
                .expect("document is a regimen");
        assert_eq!(
            regimen.get("ops"),
            Some(&Value::Array(vec![
                Value::String("extraction".into()),
                Value::String("judgment".into()),
            ])),
            "an array item was read by something other than the value reader"
        );
        assert_eq!(
            regimen.get("mixed"),
            Some(&Value::Array(vec![
                Value::Integer(1),
                Value::Float(Decimal::new("0.5").expect("0.5 is a decimal")),
                Value::Boolean(true),
            ])),
            "an array item was read by something other than the value reader"
        );
        assert_eq!(regimen.get("empty"), Some(&Value::Array(vec![])));

        // A trailing comma is TOML's and so is admitted; the forms nothing
        // writes are not.
        assert!(parse("a = [\"x\", ]\n").is_ok());
        for refused in ["a = [[1]]\n", "a = [{ b = 1 }]\n", "a = [\n  1,\n]\n"] {
            assert!(
                matches!(parse(refused), Err(ParseError::Syntax(_))),
                "{refused:?} was accepted"
            );
        }
        // The decimal rule is the record's inside an array too.
        assert!(matches!(parse("a = [-0.0]\n"), Err(ParseError::Syntax(_))));
    }

    /// A float reaches the value space as a NUMBER. Rendering `0.6` as the
    /// string `"0.6"` loses the one thing the type carries -- a consumer
    /// then cannot tell a temperature from a label that reads like one --
    /// and it is the exact lie the ruling that added floats refused.
    #[test]
    fn a_float_projects_as_a_number_and_not_as_its_digits_in_quotes() {
        use crate::formats::record::json::Value as Json;
        let projected = super::project("temperature = 0.6\n").expect("document is a regimen");
        let Json::Object(members) = &projected else {
            panic!("a regimen projects as an object");
        };
        let Some(Json::Object(tagged)) = members.get("temperature") else {
            panic!("`temperature` is missing from the projection");
        };
        assert!(
            matches!(tagged.get("float"), Some(Json::Decimal(_))),
            "a float projected as something other than a decimal: {tagged:?}"
        );
    }

    #[test]
    fn a_table_may_not_arrive_twice_or_take_a_key_s_name() {
        assert!(
            matches!(
                parse("[sampler]\na = 1\n[sampler]\nb = 2\n"),
                Err(ParseError::DuplicateTable { name }) if name == "sampler"
            ),
            "a table opened twice was not refused"
        );
        assert!(
            matches!(
                parse("sampler = 1\n[sampler]\na = 2\n"),
                Err(ParseError::TableShadowsKey { name }) if name == "sampler"
            ),
            "a table opened twice was not refused: it took a key's name"
        );
        assert!(matches!(
            parse("[sampler]\na = 1\na = 2\n"),
            Err(ParseError::DuplicateKey { table: Some(table), key }) if table == "sampler" && key == "a"
        ));
    }

    /// A temperature is the digits it was written as, through and back.
    ///
    /// This is the whole reason a float is a `Decimal` and not an `f64`:
    /// `0.6` through a double is `0.59999999999999998`, and a regime
    /// identified by its settings would then be a different regime on the
    /// way out than it was on the way in.
    #[test]
    fn a_float_round_trips_byte_exact() {
        for literal in ["0.6", "0.95", "1.0", "0.000", "-0.142", "12.750", "0.1"] {
            let regimen = parse(&format!("t = {literal}\n")).expect("document is a regimen");
            let Some(Value::Float(held)) = regimen.get("t") else {
                panic!("{literal} did not read as a float");
            };
            assert_eq!(held.as_str(), literal, "{literal} did not survive the read");
        }
    }

    /// The regimen grammar spells a decimal and the RECORD's grammar
    /// enforces one. Two rules that must agree, so a table of literals is
    /// driven through both and they must give the same verdict.
    ///
    /// It asks the GRAMMAR, not `parse`. Asking `parse` proves nothing about
    /// the grammar: `Decimal::new` refuses anything the record would not
    /// read, so a widened `float` rule turns into a `FloatNotADecimal` on
    /// the same documents and every corpus fixture stays rejected. That is
    /// the parser covering for the normative file -- the same shape as a
    /// `ParseError::Shape` standing in for a grammar refusal -- and it is
    /// what this test is placed one level down to see.
    #[test]
    fn the_float_rule_and_the_records_decimal_rule_agree() {
        fn the_grammar_reads_a_float(literal: &str) -> bool {
            use pest::Parser as _;
            super::RegimenParser::parse(super::Rule::float, literal)
                .ok()
                .and_then(|mut pairs| pairs.next())
                // A rule that matched a prefix has not read this text.
                .is_some_and(|matched| matched.as_str() == literal)
        }

        for literal in [
            "0.6", "0.0", "-0.1", "10.25", "0.000", "-12.5", "1.0", "0.10",
            // and the spellings both must refuse
            "-0.0", "-0.00", "7e-1", "1.", ".5", "01.5", "+1.5", "1.5.2", "1_0.5", "0x1.5",
        ] {
            assert_eq!(
                the_grammar_reads_a_float(literal),
                Decimal::new(literal).is_some(),
                "`{literal}`: the regimen grammar and the record's decimal disagree"
            );
        }
    }

    /// No document the corpus holds may be refused by
    /// [`ParseError::FloatNotADecimal`]. That error exists so a drift
    /// between the two grammars surfaces instead of panicking, and reaching
    /// it means the drift has already happened.
    #[test]
    fn no_invalid_fixture_is_refused_for_a_drift_between_the_grammars() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("formats/regimen/fixtures/invalid");
        let mut checked = 0;
        for entry in std::fs::read_dir(&dir).expect("the invalid fixture directory") {
            let path = entry.expect("a readable entry").path();
            if path.extension().is_none_or(|ext| ext != "toml") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            checked += 1;
            assert!(
                !matches!(parse(&text), Err(ParseError::FloatNotADecimal { .. })),
                "{}: refused because the regimen grammar and the record's decimal \
                 have drifted, not because the document is wrong",
                path.display()
            );
        }
        assert!(checked >= 20, "only {checked} invalid fixtures were read");
    }
}
