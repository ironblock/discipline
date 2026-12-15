//! The `rows` format, v0.
//!
//! The grammar at `diet/formats/rows/grammar.pest` is normative for what a
//! line is. This module implements it and is the one authorized
//! implementation: the answer to the interview a meditation asks before it
//! rebuilds the context is read through here.
//!
//! The ask (the dogma's `MEDITATION_INTERVIEW` and
//! `MEDITATION_INTERVIEW_KEPT`) wants rows of three lines -- `found`, `see`,
//! `then` -- `NONE` when nothing is new, `drop N` for a kept row that no
//! longer holds, and `PLAN` on a line of its own with the plan under it. A
//! model does not write that shape every time, so the grammar is loose in the
//! ways its header lists, and the parser does what a grammar of lines
//! cannot:
//!
//! * **A `found` opens a row**, and the `see` and `then` after it are that
//!   row's. A `see` or a `then` with no row to belong to is text.
//! * **A wrapped line joins the field above it.** A line that is no field,
//!   written right under one, is the rest of that field's sentence. After a
//!   blank line it is text, and the row above it is over.
//! * **Every line under the first `PLAN` line is the plan**, whatever it
//!   looks like: a plan's step may open with `then:`. So is what follows
//!   the word on that line when it is written `PLAN: first step`.
//!
//! * **A code fence or a horizontal rule is the frame around the rows**,
//!   never a part of one: it ends the field above it, as a blank line does,
//!   and is dropped.
//!
//! As in the `interview` format, **silent drop is not an outcome**: every
//! line of the answer that is not blank, a fence or a rule is in a row, a
//! drop, a `NONE`, the plan, or a [`Part::Text`] kept as written.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

use pest::Parser as _;
use pest::iterators::Pair;
use pest_derive::Parser;

use super::record::json::Value;

#[derive(Parser)]
#[grammar = "../formats/rows/grammar.pest"]
struct RowsParser;

/// One row: what was found or decided, the command that shows it again, and
/// what is meant to be done about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// What named the row before its fields, as written: `Row 2:`.
    pub heading: Option<String>,
    /// What was found or decided. Never empty.
    pub found: String,
    /// The command that shows it again, when the row says one.
    pub see: Option<String>,
    /// What is meant to be done about it, when the row says.
    pub then: Option<String>,
    /// Its lines as written, the heading's on a line of its own among them.
    pub written: String,
}

/// One part of an answer above its plan, in the order written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    /// A row.
    Row(Row),
    /// `drop N`: the kept row shown as `number` no longer holds. A drop
    /// that names several rows is one of these for each, in the order
    /// named, its line beside each.
    Drop {
        /// The number, from 1.
        number: u32,
        /// The line as written, its reason with it.
        line: String,
    },
    /// `NONE`: nothing is new.
    None {
        /// The line as written.
        line: String,
    },
    /// Lines that are none of those, as written: prose, a heading with no
    /// row under it, a `see` with no row to belong to.
    Text(String),
}

/// A parsed answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    /// Everything above the plan's line, in the order written.
    pub parts: Vec<Part>,
    /// The lines under the first `PLAN` line, as written, the blank lines
    /// before and after them left out. `None` when the answer has no such
    /// line, or nothing under it.
    pub plan: Option<String>,
}

/// Why a text is not an answer.
#[derive(Debug)]
pub enum ParseError {
    /// The text does not match the grammar.
    Syntax(Box<pest::error::Error<Rule>>),
    /// The text carries a NUL byte, so it is not a text emission at all: the
    /// one content rejection this format makes, as `interview` makes it.
    NulByte {
        /// Its byte offset in the input.
        offset: usize,
    },
    /// The grammar matched but produced a shape this module does not expect,
    /// which means the two have drifted apart.
    Shape(&'static str),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax(err) => write!(f, "not rows and a plan: {err}"),
            Self::NulByte { offset } => write!(
                f,
                "a NUL byte at offset {offset}: an emitted answer is text, and a NUL is where \
                 a byte stream ends rather than something an emitter writes"
            ),
            Self::Shape(what) => write!(f, "grammar and parser disagree: {what}"),
        }
    }
}

impl Error for ParseError {}

/// Which field of a row a line writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Name {
    Found,
    See,
    Then,
}

/// One line of an answer, classified.
#[derive(Debug)]
enum Line {
    /// The plan's line, and the plan's first line when it follows the word.
    Plan(Option<String>),
    /// A row's fields: the row's name when the line opens with one, then
    /// each field the line writes, in order.
    Fields {
        heading: Option<String>,
        fields: Vec<(Name, String)>,
    },
    /// `drop N`, each number it names; none when one is past what a count
    /// holds, or a range of them runs backward or past [`RANGE_MOST`].
    Drop(Option<Vec<u32>>),
    /// `NONE`.
    None,
    /// A row's heading on a line of its own.
    Heading,
    /// A code fence or a horizontal rule: read as a blank line.
    Frame,
    /// Anything else.
    Text,
}

/// Parse an answer.
///
/// # Errors
///
/// Returns [`ParseError`] only for text that is not an emitted answer at
/// all. Prose, a row with a field missing, a drop that names nothing and an
/// answer with no plan all parse: they are what the answer said.
pub fn parse(input: &str) -> Result<Answer, ParseError> {
    if let Some(offset) = input.find('\0') {
        return Err(ParseError::NulByte { offset });
    }
    let mut parsed = RowsParser::parse(Rule::document, input)
        .map_err(|err| ParseError::Syntax(Box::new(err)))?;
    let document = parsed.next().ok_or(ParseError::Shape("no document"))?;
    let mut reading = Reading::default();
    let mut lines = document
        .into_inner()
        .filter(|pair| pair.as_rule() == Rule::line);
    let mut plan = None;
    for pair in lines.by_ref() {
        let written = strip_eol(pair.as_str()).to_owned();
        match classify(&pair)? {
            Line::Plan(first) => {
                plan = Some(first);
                break;
            }
            Line::Fields { heading, fields } => reading.fields(heading, fields, written),
            Line::Drop(Some(numbers)) => {
                for number in numbers {
                    reading.part(Part::Drop {
                        number,
                        line: written.clone(),
                    });
                }
            }
            Line::None => reading.part(Part::None { line: written }),
            Line::Heading => {
                reading.end_row();
                reading.end_heading();
                reading.heading = Some(written);
            }
            Line::Frame => reading.blank(),
            Line::Text | Line::Drop(None) => reading.other(written),
        }
    }
    reading.end_row();
    reading.end_heading();
    // Every line under the plan's, whatever it looks like.
    let plan = plan.map(|first: Option<String>| {
        let mut under: Vec<String> = first.into_iter().collect();
        under.extend(lines.map(|pair| strip_eol(pair.as_str()).to_owned()));
        under.join("\n").trim().to_owned()
    });
    Ok(Answer {
        parts: reading.parts,
        plan: plan.filter(|plan| !plan.is_empty()),
    })
}

/// One line, from its parse.
fn classify(line: &Pair<'_, Rule>) -> Result<Line, ParseError> {
    let inner = line
        .clone()
        .into_inner()
        .next()
        .ok_or(ParseError::Shape("a line with no content"))?;
    match inner.as_rule() {
        Rule::plan_line => Ok(Line::Plan(
            inner
                .into_inner()
                .find(|pair| pair.as_rule() == Rule::plan_first)
                .map(|first| first.as_str().trim().to_owned()),
        )),
        Rule::field_line => {
            let mut heading = None;
            let mut fields = Vec::new();
            for pair in inner.into_inner() {
                match pair.as_rule() {
                    Rule::row_mark => heading = Some(pair.as_str().trim().to_owned()),
                    Rule::field | Rule::inline => fields.push(field(pair)?),
                    Rule::bullet => {}
                    _ => return Err(ParseError::Shape("an unexpected rule inside a field line")),
                }
            }
            Ok(Line::Fields { heading, fields })
        }
        Rule::drop_line => dropped(inner).map(Line::Drop),
        Rule::none_line => Ok(Line::None),
        Rule::row_line => Ok(Line::Heading),
        Rule::frame_line => Ok(Line::Frame),
        Rule::text_line => Ok(Line::Text),
        _ => Err(ParseError::Shape("an unexpected kind of line")),
    }
}

/// The most numbers one range in a drop names, `drop 2-4` naming three. A
/// longer range, or one that runs backward, is text, as a number no count
/// holds is: no list the ask shows is that long.
const RANGE_MOST: u32 = 100;

/// The numbers a drop's line names, each of a range among them; `None` as
/// [`Line::Drop`] says.
fn dropped(line: Pair<'_, Rule>) -> Result<Option<Vec<u32>>, ParseError> {
    let mut numbers = Vec::new();
    for named in line
        .into_inner()
        .filter(|pair| pair.as_rule() == Rule::dropped)
    {
        let ends: Option<Vec<u32>> = named
            .into_inner()
            .filter(|pair| pair.as_rule() == Rule::number)
            .map(|number| number.as_str().parse().ok())
            .collect();
        match ends.as_deref() {
            Some([one]) => numbers.push(*one),
            Some([from, to]) if from <= to && to - from < RANGE_MOST => {
                numbers.extend(*from..=*to);
            }
            // A number past what a count holds, or a range past the bound.
            None | Some([_, _]) => return Ok(None),
            Some(_) => {
                return Err(ParseError::Shape(
                    "a drop naming other than one or two ends",
                ));
            }
        }
    }
    if numbers.is_empty() {
        return Err(ParseError::Shape("a drop with no number"));
    }
    Ok(Some(numbers))
}

/// A field's name and its value, the space around the value left out.
fn field(pair: Pair<'_, Rule>) -> Result<(Name, String), ParseError> {
    let mut name = None;
    let mut value = "";
    for part in pair.into_inner() {
        match part.as_rule() {
            Rule::name | Rule::inline_name => {
                name = Some(match part.as_str().to_ascii_lowercase().as_str() {
                    "found" => Name::Found,
                    "see" => Name::See,
                    "then" => Name::Then,
                    _ => return Err(ParseError::Shape("a field the grammar does not name")),
                });
            }
            Rule::value => value = part.as_str().trim(),
            Rule::mark => {}
            _ => return Err(ParseError::Shape("an unexpected rule inside a field")),
        }
    }
    let name = name.ok_or(ParseError::Shape("a field with no name"))?;
    Ok((name, value.to_owned()))
}

/// A line without its terminator.
fn strip_eol(line: &str) -> &str {
    let line = line.strip_suffix('\n').unwrap_or(line);
    line.strip_suffix('\r').unwrap_or(line)
}

/// A row being read: its fields so far, the field a wrapped line would join,
/// and its lines as written, which are what it is if nothing was found.
#[derive(Debug)]
struct Open {
    heading: Option<String>,
    found: String,
    see: Option<String>,
    then: Option<String>,
    above: Name,
    written: Vec<String>,
}

impl Open {
    /// `value` written to the field `name`; a field written twice in one row
    /// keeps both.
    fn write(&mut self, name: Name, value: &str, between: &str) {
        self.above = name;
        let held = match name {
            Name::Found => &mut self.found,
            Name::See => self.see.get_or_insert_with(String::new),
            Name::Then => self.then.get_or_insert_with(String::new),
        };
        if !held.is_empty() && !value.is_empty() {
            held.push_str(between);
        }
        held.push_str(value);
    }

    /// The row, or -- with nothing found -- its lines as text.
    fn close(self) -> Part {
        if self.found.is_empty() {
            return Part::Text(self.written.join("\n"));
        }
        let said = |field: Option<String>| field.filter(|value| !value.is_empty());
        Part::Row(Row {
            heading: self.heading,
            found: self.found,
            see: said(self.see),
            then: said(self.then),
            written: self.written.join("\n"),
        })
    }
}

/// What the parser holds between the lines above the plan's.
#[derive(Debug, Default)]
struct Reading {
    parts: Vec<Part>,
    /// The row whose fields are being read.
    open: Option<Open>,
    /// A row's heading whose fields have not come yet.
    heading: Option<String>,
    /// Whether the line before was a field of the open row, or a wrapped
    /// line of one: the next line that is no field is its wrapped line.
    wraps: bool,
    /// Whether the line before was text no field took: the next such line
    /// is the same passage.
    in_text: bool,
}

impl Reading {
    /// Nothing more belongs to the row being read.
    fn end_row(&mut self) {
        if let Some(open) = self.open.take() {
            self.parts.push(open.close());
        }
        self.wraps = false;
        self.in_text = false;
    }

    /// A heading no row followed is text.
    fn end_heading(&mut self) {
        if let Some(heading) = self.heading.take() {
            self.parts.push(Part::Text(heading));
            self.in_text = false;
        }
    }

    /// A part of its own, after whatever was being read.
    fn part(&mut self, part: Part) {
        self.end_row();
        self.end_heading();
        self.parts.push(part);
    }

    /// A line of fields: a `found`, or a row's own name, opens a row; a
    /// `see` or a `then` is the open row's, and with none open it is text.
    fn fields(&mut self, heading: Option<String>, fields: Vec<(Name, String)>, written: String) {
        let found = fields.first().is_some_and(|(name, _)| *name == Name::Found);
        if found || heading.is_some() {
            self.end_row();
        }
        if !found && self.open.is_none() {
            self.part(Part::Text(written));
            return;
        }
        if heading.is_some() {
            self.end_heading();
        }
        // The heading on a line of its own, when the row opens here: its
        // first line as written.
        let above = if self.open.is_none() {
            self.heading.take()
        } else {
            None
        };
        let open = self.open.get_or_insert_with(|| Open {
            heading: heading.or_else(|| above.clone()),
            found: String::new(),
            see: None,
            then: None,
            above: Name::Found,
            written: above.into_iter().collect(),
        });
        open.written.push(written);
        for (name, value) in fields {
            open.write(name, &value, "; ");
        }
        self.wraps = true;
        self.in_text = false;
    }

    /// A blank line, or a fence or a rule read as one: it ends a passage
    /// of text and a field's wrapped lines, and nothing else.
    fn blank(&mut self) {
        self.wraps = false;
        self.in_text = false;
    }

    /// A line that is no field, drop, `NONE`, heading or frame. Blank, it
    /// is [`Self::blank`]. Right under a field, it is that field's wrapped
    /// line. Otherwise it is text, and the row above it is over.
    fn other(&mut self, written: String) {
        if written.trim().is_empty() {
            self.blank();
            return;
        }
        if let Some(open) = self.open.as_mut().filter(|_| self.wraps) {
            open.write(open.above, written.trim(), " ");
            open.written.push(written);
            return;
        }
        let passage = self.in_text;
        self.end_row();
        self.end_heading();
        match self.parts.last_mut() {
            Some(Part::Text(text)) if passage => {
                text.push('\n');
                text.push_str(&written);
            }
            _ => self.parts.push(Part::Text(written)),
        }
        self.in_text = true;
    }
}

/// The answer as the record's value space: its `parts` in the order
/// written -- each a `row`, a `drop` with its `line`, a `none` or a `text`
/// -- and its `plan` when it has one.
///
/// # Errors
///
/// As [`parse`], as a sentence.
pub fn project(source: &str) -> Result<Value, String> {
    let answer = parse(source).map_err(|err| err.to_string())?;
    let text = |text: &str| Value::String(text.to_owned());
    let object = |members: Vec<(&str, Value)>| {
        Value::Object(
            members
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value))
                .collect::<BTreeMap<_, _>>(),
        )
    };
    let parts = answer
        .parts
        .iter()
        .map(|part| match part {
            Part::Row(row) => {
                let mut members = vec![("found", text(&row.found))];
                for (key, value) in [
                    ("heading", &row.heading),
                    ("see", &row.see),
                    ("then", &row.then),
                ] {
                    if let Some(value) = value {
                        members.push((key, text(value)));
                    }
                }
                object(vec![("row", object(members))])
            }
            Part::Drop { number, line } => object(vec![
                ("drop", Value::Integer(i64::from(*number))),
                ("line", text(line)),
            ]),
            Part::None { line } => object(vec![("none", text(line))]),
            Part::Text(passage) => object(vec![("text", text(passage))]),
        })
        .collect();
    let mut members = vec![("parts", Value::Array(parts))];
    if let Some(plan) = &answer.plan {
        members.push(("plan", text(plan)));
    }
    Ok(object(members))
}

#[cfg(test)]
mod tests {
    use super::{ParseError, Part, Row, parse};

    fn rows(answer: &str) -> Vec<Row> {
        parse(answer)
            .expect("an answer")
            .parts
            .into_iter()
            .filter_map(|part| match part {
                Part::Row(row) => Some(row),
                _ => None,
            })
            .collect()
    }

    /// Each way the grammar's header lists of writing a field reads as that
    /// field, with nothing of the way it was written left in its value.
    #[test]
    fn every_register_of_a_field_reads_as_the_field() {
        for answer in [
            "found = a\nsee = b\nthen = c",
            "found: a\nsee: b\nthen: c",
            "found=a\r\nsee=b\r\nthen=c\r\n",
            "FOUND = a\nSee = b\nThen = c",
            "- found = a\n- see = b\n- then = c",
            "1. found = a\n   see = b\n   then = c",
            "2) found = a\n   see = b\n   then = c",
            "**found** = a\n**see** = b\n**then** = c",
            "**found:** a\n**see =** b\n__then__: c",
            "found = a see = b then = c",
            "Row 1 — found = a\nsee = b\nthen = c",
            "**Row 1:** found = a see = b\nthen = c",
            "Row 1\n\nfound = a\n\nsee = b\n\nthen = c",
        ] {
            let read: Vec<(String, Option<String>, Option<String>)> = rows(answer)
                .into_iter()
                .map(|row| (row.found, row.see, row.then))
                .collect();
            assert_eq!(
                read,
                [("a".to_owned(), Some("b".to_owned()), Some("c".to_owned()))],
                "{answer:?}"
            );
        }
    }

    /// A row's first line may open with a label before `found`: the row's
    /// name with a number or a capital letter, a letter or a number with a
    /// period or a bracket, or a bullet. The label is no part of what was
    /// found; the row's name is its heading, as before.
    #[test]
    fn a_label_before_found_opens_the_row() {
        for (label, heading) in [
            ("row A —", Some("row A —")),
            ("Row 1:", Some("Row 1:")),
            ("**Row 1** —", Some("**Row 1** —")),
            ("**Row B** —", Some("**Row B** —")),
            ("A.", None),
            ("b)", None),
            ("1)", None),
            ("-", None),
        ] {
            let read = rows(&format!("{label} found = a\nsee = b\nthen = c\n"));
            let [row] = read.as_slice() else {
                panic!("{label:?}: {read:?}");
            };
            assert_eq!(
                (
                    row.heading.as_deref(),
                    row.found.as_str(),
                    row.see.as_deref(),
                    row.then.as_deref()
                ),
                (heading, "a", Some("b"), Some("c")),
                "{label:?}"
            );
        }
        // A capital alone, as a word in a sentence, names no row.
        assert_eq!(
            parse("Row A is the loader.\n").expect("an answer").parts,
            [Part::Text("Row A is the loader.".to_owned())]
        );
    }

    /// What a value says is the value: its own emphasis and backticks stay,
    /// and a colon inside it opens no field.
    #[test]
    fn a_value_keeps_its_own_marks() {
        let read = rows("found = **two** workers: one reads, one writes\nsee = `ls src`\n");
        assert_eq!(read[0].found, "**two** workers: one reads, one writes");
        assert_eq!(read[0].see.as_deref(), Some("`ls src`"));
        assert_eq!(read[0].then, None);
    }

    /// A line right under a field is its wrapped line. After a blank line
    /// it is text, and the row above it is over, so a field after that
    /// belongs to no row.
    #[test]
    fn a_wrapped_line_is_right_under_its_field() {
        let answer = parse("found = a\nand more of a\n\na remark\nsee = b\n").expect("an answer");
        assert_eq!(
            answer.parts,
            [
                Part::Row(Row {
                    heading: None,
                    found: "a and more of a".to_owned(),
                    see: None,
                    then: None,
                    written: "found = a\nand more of a".to_owned(),
                }),
                Part::Text("a remark".to_owned()),
                Part::Text("see = b".to_owned()),
            ]
        );
    }

    /// A code fence or a horizontal rule is the frame an answer puts around
    /// its rows and never part of one: it ends the field above it, as a
    /// blank line does, and is dropped.
    #[test]
    fn a_fence_or_a_rule_ends_the_field_above_it() {
        let answer = parse(
            "```text\nfound = a\nsee = ls src\n```\n\nfound = b\nthen = go on\n---\n\
             found = c\n* * *\n~~~\n",
        )
        .expect("an answer");
        let read: Vec<(&str, Option<&str>, Option<&str>)> = answer
            .parts
            .iter()
            .map(|part| match part {
                Part::Row(row) => (row.found.as_str(), row.see.as_deref(), row.then.as_deref()),
                other => panic!("{other:?} in {answer:?}"),
            })
            .collect();
        assert_eq!(
            read,
            [
                ("a", Some("ls src"), None),
                ("b", None, Some("go on")),
                ("c", None, None)
            ]
        );
        // What a fence holds is text, and the row above it is over.
        let answer = parse("found = a\nsee =\n```\nls src\n```\nthen = b\n").expect("an answer");
        assert_eq!(
            answer.parts,
            [
                Part::Row(Row {
                    heading: None,
                    found: "a".to_owned(),
                    see: None,
                    then: None,
                    written: "found = a\nsee =".to_owned(),
                }),
                Part::Text("ls src".to_owned()),
                Part::Text("then = b".to_owned()),
            ]
        );
    }

    /// The plan's line is on a line of its own, and the first one counts:
    /// a sentence that opens with the word is text, and everything under
    /// the line is the plan.
    #[test]
    fn the_plan_is_under_a_line_of_its_own() {
        let answer = parse("Plan: the loader first\nfound = a\n\n## Plan\n\none\nPLAN\ntwo\n\n")
            .expect("an answer");
        assert_eq!(answer.parts.len(), 2, "{answer:?}");
        assert_eq!(
            answer.parts[0],
            Part::Text("Plan: the loader first".to_owned())
        );
        assert_eq!(answer.plan.as_deref(), Some("one\nPLAN\ntwo"));
        assert_eq!(parse("found = a\nPLAN\n \n").expect("an answer").plan, None);
        assert_eq!(parse("found = a\n").expect("an answer").plan, None);
    }

    /// The plan's line in the forms answers write it: after a bullet or a
    /// heading's hashes, and closed by a remark in brackets, a colon, a
    /// period or a dash. The lines under it are the plan, so none of them is
    /// read as a row, a drop or `NONE`. In capitals, the word may have the
    /// plan's first line after a colon or a dash.
    #[test]
    fn the_plans_line_in_the_forms_answers_write_it() {
        const STEPS: &str = "1. Drop 2 unused imports\n2. None of the tests cover it";
        for line in [
            "PLAN (as it stands):",
            "PLAN.",
            "PLAN —",
            "- PLAN",
            "## PLAN",
            "**PLAN:**",
            "Plan (next steps)",
        ] {
            let answer =
                parse(&format!("found = a\nsee = b\n{line}\n{STEPS}\n")).expect("an answer");
            assert_eq!(answer.parts.len(), 1, "{line:?}: {answer:?}");
            assert_eq!(answer.plan.as_deref(), Some(STEPS), "{line:?}");
        }
        for line in [
            "PLAN: 1. Drop 2 unused imports",
            "PLAN — 1. Drop 2 unused imports",
            "**PLAN:** 1. Drop 2 unused imports",
            "PLAN (as it stands): 1. Drop 2 unused imports",
        ] {
            let answer = parse(&format!(
                "found = a\n\n{line}\n2. None of the tests cover it\n"
            ))
            .expect("an answer");
            assert_eq!(answer.parts.len(), 1, "{line:?}: {answer:?}");
            assert_eq!(answer.plan.as_deref(), Some(STEPS), "{line:?}");
        }
    }

    /// A row is what was found: a `found` with nothing after it, and no
    /// wrapped line, is its lines as text; a field said twice keeps both.
    #[test]
    fn a_row_with_nothing_found_is_text_and_a_field_said_twice_keeps_both() {
        let answer = parse("Row 3:\nfound =\nsee = b\n").expect("an answer");
        assert_eq!(
            answer.parts,
            [Part::Text("Row 3:\nfound =\nsee = b".to_owned())]
        );
        let read = rows("found =\nthe value, on the line under it\nsee = b\nsee = c\n");
        assert_eq!(read[0].found, "the value, on the line under it");
        assert_eq!(read[0].see.as_deref(), Some("b; c"));
    }

    /// A drop is its number, whatever the line says after it; one whose
    /// number no count holds is text.
    #[test]
    fn a_drop_is_its_number() {
        let answer = parse("- drop 2\ndrop #3 (stale)\ndrop 99999999999\ndropped 4 files\nNone.\n")
            .expect("an answer");
        assert_eq!(
            answer.parts,
            [
                Part::Drop {
                    number: 2,
                    line: "- drop 2".to_owned(),
                },
                Part::Drop {
                    number: 3,
                    line: "drop #3 (stale)".to_owned(),
                },
                Part::Text("drop 99999999999\ndropped 4 files".to_owned()),
                Part::None {
                    line: "None.".to_owned(),
                },
            ]
        );
    }

    /// A drop may name several rows, in a list or a range: each number it
    /// names is a drop of its own, the line as written beside each. A range
    /// that runs backward, or longer than any list the ask shows, is text,
    /// as a number no count holds is.
    #[test]
    fn a_drop_names_each_row_it_lists() {
        let dropped = |line: &str| -> Vec<(u32, String)> {
            parse(line)
                .expect("an answer")
                .parts
                .into_iter()
                .filter_map(|part| match part {
                    Part::Drop { number, line } => Some((number, line)),
                    _ => None,
                })
                .collect()
        };
        let numbers = |line: &str| -> Vec<u32> {
            dropped(line)
                .into_iter()
                .map(|(number, _)| number)
                .collect()
        };
        assert_eq!(
            dropped("drop 2, 5"),
            [(2, "drop 2, 5".to_owned()), (5, "drop 2, 5".to_owned())]
        );
        assert_eq!(numbers("drop 2 and 5"), [2, 5]);
        assert_eq!(numbers("drop 2-4"), [2, 3, 4]);
        assert_eq!(numbers("drop 2–4 (all stale)"), [2, 3, 4]);
        assert_eq!(numbers("- drop rows 2, 3, and 5"), [2, 3, 5]);
        assert_eq!(numbers("drop #2 & #4"), [2, 4]);
        assert_eq!(numbers("drop 3 - no longer needed"), [3]);
        assert_eq!(numbers("drop 3 — 4 of its lines are wrong"), [3]);
        assert_eq!(numbers("drop 3 and its notes"), [3]);
        assert_eq!(numbers("drop 4-2"), Vec::<u32>::new());
        assert_eq!(numbers("drop 1-1000"), Vec::<u32>::new());
    }

    #[test]
    fn a_nul_byte_is_refused_and_names_where() {
        assert!(matches!(
            parse("found = a\0b"),
            Err(ParseError::NulByte { offset: 9 })
        ));
    }
}
