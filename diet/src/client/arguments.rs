//! A call's arguments as they go back to a server: always a JSON object. And
//! its name ([`a_name`]).
//!
//! The output cap may end an answer in the middle of a call, and a model may
//! write arguments that are no JSON at all. The log and the conversation keep
//! them as they came. A server may have to parse them before its template can
//! write the conversation out, and then it refuses every later request that
//! holds them: llama.cpp answers `500`, "Failed to parse tool call arguments
//! as JSON" (`common/chat.cpp`, `func_args_not_string`, at `4b48a53b`).
//!
//! Pi and Qwen Code send as much as they can read of such arguments, and an
//! empty object where that is nothing
//! (`pi:packages/ai/src/utils/json-parse.ts:104`,
//! `qc:core/openaiContentGenerator/streamingToolCallParser.ts:372`). `OpenCode`
//! 2 sends the empty object for each
//! (`oc:packages/core/src/session/message-updater.ts:372`). This does as the
//! first two: the model finds in the conversation what it wrote.
//!
//! What is read here is only what goes back. Whether a call runs is decided on
//! what the model wrote.

use std::borrow::Cow;
use std::fmt::Write as _;
use std::str::Chars;

/// The longest name of a tool that `OpenAI` and Anthropic take.
const LONGEST_NAME: usize = 64;

/// `written`, the name of a call, as every server takes it back: with `_` in
/// the place of each character but a letter, a digit, `_` and `-`, and no
/// longer than [`LONGEST_NAME`]. A model may call a tool that is not there,
/// such as `functions.bash`. The call stays in the conversation, and a server
/// that holds a name to those rules would refuse every later request.
#[must_use]
pub fn a_name(written: &str) -> Cow<'_, str> {
    let taken = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    if written.len() <= LONGEST_NAME && written.chars().all(taken) {
        return Cow::Borrowed(written);
    }
    let mended = written.chars().map(|c| if taken(c) { c } else { '_' });
    Cow::Owned(mended.take(LONGEST_NAME).collect())
}

/// `written`, where it is a JSON object: byte for byte, so that no
/// conversation that a server could read changes. Else as much of it as can be
/// read as one, closed where it breaks off, or `{}`.
#[must_use]
pub fn as_an_object(written: &str) -> Cow<'_, str> {
    if is_an_object(written) {
        return Cow::Borrowed(written);
    }
    Cow::Owned(readable(written).unwrap_or_else(|| "{}".to_owned()))
}

/// Whether `text` is a JSON object, and nothing but one.
#[must_use]
pub fn is_an_object(text: &str) -> bool {
    matches!(serde_json::from_str(text), Ok(serde_json::Value::Object(_)))
}

/// The object that can be read from the start of `written`, if there is one.
fn readable(written: &str) -> Option<String> {
    let mut read = String::new();
    // What closes each bracket that is open, and how much of `read` ended in
    // something whole: a bracket, or what stood before a comma.
    let mut open = Vec::new();
    let mut whole = 0;
    let mut rest = written.chars();
    while let Some(next) = rest.next() {
        match next {
            '"' => string(&mut rest, &mut read),
            '{' | '[' => {
                open.push(if next == '{' { '}' } else { ']' });
                read.push(next);
                whole = read.len();
            }
            '}' | ']' => {
                open.pop();
                read.push(next);
                whole = read.len();
                // What follows the object is no part of it.
                if open.is_empty() {
                    break;
                }
            }
            ',' => {
                whole = read.len();
                read.push(next);
            }
            _ => read.push(next),
        }
    }
    // As far as it goes, or without what breaks off: a key with no value, or
    // half a word.
    [read.as_str(), &read[..whole]]
        .into_iter()
        .find_map(|text| {
            let closed: String = text.chars().chain(open.iter().rev().copied()).collect();
            is_an_object(&closed).then_some(closed)
        })
}

/// A string from behind its opening quote, as JSON takes it: closed where it
/// breaks off, a control character escaped, and a backslash that begins no
/// escape doubled, as Pi mends them.
fn string(rest: &mut Chars<'_>, read: &mut String) {
    read.push('"');
    while let Some(next) = rest.next() {
        match next {
            '"' => break,
            '\\' => {
                let after = rest.as_str();
                let (escape, length) = escaped(after);
                read.push_str(&escape);
                *rest = after[length..].chars();
            }
            next if next < ' ' => {
                let _ = write!(read, "\\u{:04x}", u32::from(next));
            }
            next => read.push(next),
        }
    }
    read.push('"');
}

/// `json`, with U+FFFD in the place of each half of a character that stands
/// alone in it, as [`string`] has it. JavaScript escapes each half by itself,
/// so a text that was cut between them ends in one (`"\ud83d"`). Its own
/// reader takes that, and `serde_json` does not.
#[must_use]
pub fn without_halves(json: &str) -> String {
    let (mut read, mut rest) = (String::with_capacity(json.len()), json);
    while let Some((before, after)) = rest.split_once('\\') {
        let (escape, length) = escaped(after);
        read.push_str(before);
        read.push_str(&escape);
        rest = &after[length..];
    }
    read + rest
}

/// What goes in the place of a backslash with `after` behind it, and how much
/// of `after` that takes: an escape as it is, U+FFFD for half of one that
/// stands for a character with another, and nothing where the text breaks off.
fn escaped(after: &str) -> (String, usize) {
    let code = |at: usize| {
        let digits = after.get(at..at + 4)?;
        let all = digits.bytes().all(|digit| digit.is_ascii_hexdigit());
        u16::from_str_radix(digits, 16).ok().filter(|_| all)
    };
    let as_it_is = |length: usize| (format!("\\{}", &after[..length]), length);
    match after.chars().next() {
        None => (String::new(), 0),
        Some('"' | '\\' | '/' | 'b' | 'f' | 'n' | 'r' | 't') => as_it_is(1),
        Some('u') if after.len() < "uXXXX".len() => (String::new(), after.len()),
        Some('u') => match (code(1), code(7).filter(|_| after.get(5..7) == Some("\\u"))) {
            (Some(0xD800..=0xDBFF), Some(0xDC00..=0xDFFF)) => as_it_is(11),
            (Some(0xD800..=0xDFFF), _) => ("\u{fffd}".to_owned(), 5),
            (Some(_), _) => as_it_is(5),
            (None, _) => ("\\\\".to_owned(), 0),
        },
        Some(_) => ("\\\\".to_owned(), 0),
    }
}

#[cfg(test)]
mod tests {
    use super::super::shape::{Limits, Message, RequestShape, Role, SamplerCard, ToolCall};
    use super::super::{anthropic, compatible, wire};
    use super::*;

    /// Half of a character alone reads as U+FFFD. A pair, an escaped backslash
    /// and all that is no escape stay as they are.
    #[test]
    fn json_with_half_of_a_character_can_be_read() {
        for (json, read) in [
            (r#"{"a":"morning \ud83d"}"#, "morning \u{fffd}"),
            (
                r#"{"a":"\ude00 and \ud83d\ude00"}"#,
                "\u{fffd} and \u{1f600}",
            ),
            (
                r#"{"a":"\ud83d\n\\ud83d \u00e9"}"#,
                "\u{fffd}\n\\ud83d \u{e9}",
            ),
        ] {
            assert!(serde_json::from_str::<serde_json::Value>(json).is_err());
            let whole: serde_json::Value =
                serde_json::from_str(&without_halves(json)).expect("it reads");
            assert_eq!(whole["a"], read, "{json}");
        }
        let whole = r#"{"a":"\ud83d\ude00 \"b\" \\ c","d":[1,2]}"#;
        assert_eq!(without_halves(whole), whole);
    }

    /// Each kind of server is sent the object, and the name that it takes, in
    /// the head and in the last message alike.
    #[test]
    fn every_request_carries_a_call_as_a_strict_server_takes_it() {
        let mut said = Message::new(Role::Assistant, "");
        said.tool_calls = vec![ToolCall {
            id: "call-1".to_owned(),
            name: "functions.write".to_owned(),
            arguments: r#"{"path":"a.txt","content":"half"#.to_owned(),
        }];
        let limit = std::time::Duration::from_secs(1);
        let shape = RequestShape {
            model: "a-model".to_owned(),
            cache_prefix: None,
            messages: vec![said.clone(), said],
            sampler: SamplerCard::empty(),
            limits: Limits {
                attempt: limit,
                call: limit,
                max_output_tokens: 64,
                retries: 0,
                context_window: None,
                idle: None,
            },
            grammar: None,
            template_kwargs: std::collections::BTreeMap::new(),
            tools: Vec::new(),
        };
        let read = serde_json::json!({"path": "a.txt", "content": "half"});
        let of = |body: &str| -> serde_json::Value { serde_json::from_str(body).expect("JSON") };
        let no_images = std::collections::BTreeSet::new();
        for body in [
            wire::streaming_body(&shape),
            wire::compatible_body(&shape, (compatible::Takes::default(), None, &no_images)),
        ] {
            for message in of(&body)["messages"].as_array().expect("messages") {
                let sent = &message["tool_calls"][0]["function"];
                let arguments = sent["arguments"].as_str().expect("a text");
                assert_eq!(of(arguments), read, "{body}");
                assert_eq!(sent["name"], "functions_write", "{body}");
            }
        }
        let body = anthropic::body(&shape, &anthropic::Options::default()).expect("a body");
        for block in of(&body)["messages"][0]["content"]
            .as_array()
            .expect("blocks")
        {
            assert_eq!(block["input"], read, "{body}");
            assert_eq!(block["name"], "functions_write", "{body}");
        }
    }

    /// A name that every server takes goes back byte for byte. In any other,
    /// `_` stands in the place of each character that is not taken, and it ends
    /// after the longest.
    #[test]
    fn a_name_goes_back_as_every_server_takes_it() {
        let longest = "a".repeat(LONGEST_NAME);
        for written in [
            "bash",
            "mcp__chrome-devtools__take_snapshot",
            "B2",
            &longest,
        ] {
            assert!(matches!(a_name(written), Cow::Borrowed(same) if same == written));
        }
        for (written, sent) in [
            ("functions.bash", "functions_bash"),
            ("bash ", "bash_"),
            ("bash\n{\"command\"", "bash___command_"),
            ("\u{e9}crire:\u{1f600}", "_crire__"),
            (&format!("{longest}b"), &longest),
            (&"\u{e9}".repeat(65), &"_".repeat(LONGEST_NAME)),
        ] {
            assert_eq!(a_name(written), sent, "{written}");
        }
    }

    /// What a server can read already goes back byte for byte, its spaces
    /// and the order of its keys among them.
    #[test]
    fn an_object_goes_back_as_it_was_written() {
        for written in [
            "{}",
            r#"{"path":"a.txt","content":"one\ntwo"}"#,
            " { \"b\" : 1.50, \"a\" : [ null, { } ] }\n",
        ] {
            assert!(matches!(as_an_object(written), Cow::Borrowed(same) if same == written));
        }
    }

    /// Of what is no object, as much goes back as can be read.
    #[test]
    fn of_any_other_text_goes_back_what_can_be_read_of_it() {
        for (written, sent) in [
            // The answer was cut off: in a string, in an escape, in a key,
            // behind a key, in a word, in a list.
            (
                r#"{"path":"a","content":"one\ntw"#,
                r#"{"path":"a","content":"one\ntw"}"#,
            ),
            (r#"{"content":"one\"#, r#"{"content":"one"}"#),
            (r#"{"content":"one\u00"#, r#"{"content":"one"}"#),
            (r#"{"path":"a","cont"#, r#"{"path":"a"}"#),
            (r#"{"path":"a","content":"#, r#"{"path":"a"}"#),
            (r#"{"path":"a","all":tru"#, r#"{"path":"a"}"#),
            (
                r#"{"edits":[{"old":"a","new":"b"},{"old":"c"#,
                r#"{"edits":[{"old":"a","new":"b"},{"old":"c"}]}"#,
            ),
            (r#"{"edits":[{"old":"a"},"#, r#"{"edits":[{"old":"a"}]}"#),
            ("{", "{}"),
            ("", "{}"),
            // A line break and a tab in a string, and a backslash that is one.
            (
                "{\"command\":\"ls\n\t-l\"}",
                r#"{"command":"ls\u000a\u0009-l"}"#,
            ),
            (
                r#"{"command":"grep '\d' \u12"}"#,
                r#"{"command":"grep '\\d' \\u12"}"#,
            ),
            // Half of the two escapes that stand for one character.
            (
                r#"{"path":"a","content":"x\ud83dy\ude00\ud83d\ude00"}"#,
                "{\"path\":\"a\",\"content\":\"x\u{fffd}y\u{fffd}\\ud83d\\ude00\"}",
            ),
            (r#"{"content":"x\ud83d"#, "{\"content\":\"x\u{fffd}\"}"),
            // No escape at all, before characters of more than one byte.
            (
                "{\"a\":\"\\u\u{20ac}\u{e9}x0000\"}",
                "{\"a\":\"\\\\u\u{20ac}\u{e9}x0000\"}",
            ),
            // Something follows the object.
            (
                r#"{"command":"ls"}{"command":"pwd"}"#,
                r#"{"command":"ls"}"#,
            ),
            (r#"{"command":"ls"}</tool_call>"#, r#"{"command":"ls"}"#),
            // There is no object to read.
            ("ls -l", "{}"),
            ("{'command': 'ls'}", "{}"),
            (r#""{\"command\":\"ls\"}""#, "{}"),
            ("[1, 2]", "{}"),
            ("null", "{}"),
        ] {
            assert_eq!(as_an_object(written), sent, "{written}");
        }
    }

    /// Wherever an answer is cut off, an object goes back, and its text is the
    /// start of what the model was writing.
    #[test]
    fn wherever_a_call_breaks_off_the_start_of_it_goes_back() {
        let content = "<p class=\"a\">\u{e9}\t\\ caf\u{1f600}</p>\n{\"b\": [1, 2]}";
        let text = serde_json::Value::from(content);
        let whole = format!(r#"{{"path":"a/b.html","content":{text}}}"#)
            .replace('\u{e9}', "\\u00e9")
            .replace('\u{1f600}', "\\ud83d\\ude00");
        let begun = whole.find("<p").expect("the content");
        for (cut, _) in whole.char_indices() {
            let sent = as_an_object(&whole[..cut]);
            // All of it but half an escape, once the content has begun.
            assert!(cut <= begun || sent.len() + 12 > cut, "{sent}");
            let read: serde_json::Value = serde_json::from_str(&sent).expect("JSON");
            for (key, full) in [("path", "a/b.html"), ("content", content)] {
                let read = read[key].as_str().unwrap_or_default();
                assert!(
                    full.starts_with(read.trim_end_matches('\u{fffd}')),
                    "{sent}"
                );
            }
        }
    }
}
