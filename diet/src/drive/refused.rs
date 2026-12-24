//! What leaves the conversation when the server would not take a turn's last
//! request ([`log::not_taken`](crate::formats::log::not_taken), #1200).
//!
//! The server took all that a request held which it answered. So what it
//! refuses came since the last answer: the results of that answer's calls, what
//! the operator said while they ran, and the refused turn's own message. A turn
//! that ends on its first request leaves nothing in the conversation, whatever
//! ended it. The rest stands at the conversation's end: in the turn that was
//! refused, or in one before it whose next request met a busy server, a cancel
//! or the end of its session. The server may have refused any of it, so all of
//! it goes ([`withhold`]), or it could refuse every later request.
//!
//! That end is unanswered where it is the step of the server's last answer. A
//! turn that fails in an answer, or is past its limit there, leaves that step
//! out and ends on the one before it, which the answer followed. A turn that
//! fails, is cancelled or is stopped also leaves out each answer that was cut
//! off (#1205). Where that was the server's last one, only what the operator said
//! after it came since ([`unheard`]).
//!
//! A session may go on from another one's end, or from its refill. What another
//! server had answered there stays at the first refusal. This one may refuse it
//! for good, so it goes at the second in a row (#1214): no text may block a
//! session. What the operator had said there comes back to them. A refill that
//! this session makes before its server has answered keeps that out of its own
//! message as well.
//!
//! The session takes it out as the turn ends, and the log's rebuild as it reads
//! that end. The page marks it, since the operator said part of it.

use crate::client::shape::{Message, Role};

/// What stands in place of a refused output, since every call needs its
/// result.
pub const LEFT_OUT: &str = "This output is left out: the model server refused the request that \
     held it. What the call did still stands.";

/// The ids of the calls whose results end `trunk`, with what the operator said
/// since: none where an answer ends it, or a refill has dropped them.
#[must_use]
pub fn last_calls(trunk: &[Message]) -> Vec<&str> {
    let answer = trunk
        .iter()
        .rev()
        .find(|message| message.role == Role::Assistant);
    let calls = answer.map_or(&[][..], |answer| &answer.tool_calls);
    calls.iter().map(|call| call.id.as_str()).collect()
}

/// How many messages at the end of `trunk` no answered request has held. Where
/// the server's last answer `made` its last calls, or it has answered nothing,
/// those are the results of the calls and what the operator said since. Where
/// that answer does not stand there, they are the last of what the operator
/// said: as much as they `said` since that answer.
#[must_use]
pub fn unheard(trunk: &[Message], made: bool, said: usize) -> usize {
    if made {
        let since = trunk.iter().rev();
        since
            .take_while(|message| message.role == Role::Tool || message.steered)
            .count()
    } else {
        joined(trunk, said).len()
    }
}

/// What the operator said since its last calls, at the end of `trunk`: the last
/// of it, `most` messages or fewer.
fn joined(trunk: &[Message], most: usize) -> &[Message] {
    let joined = trunk.iter().rev().take_while(|message| message.steered);
    &trunk[trunk.len() - joined.take(most).count()..]
}

/// Take what the operator said off the end of `trunk`, where it is among the
/// last `unheard` messages.
pub fn unsaid(trunk: &mut Vec<Message>, unheard: usize) -> Vec<Message> {
    let joined = joined(trunk, unheard).len();
    trunk.split_off(trunk.len() - joined)
}

/// The tail of `turns` that a refill keeps within `budget`
/// ([`tail`](crate::meditation::render::tail)). Where it keeps no turn, it keeps
/// what the operator said among the last `unheard` messages. In the refill's own
/// message nothing could take it out again.
#[must_use]
pub fn tail(turns: &[Message], budget: u64, unheard: usize) -> &[Message] {
    let kept = crate::meditation::render::tail(turns, budget);
    if kept.is_empty() {
        joined(turns, unheard)
    } else {
        kept
    }
}

/// Take out of `trunk` its last `unheard` messages: what the operator said, with
/// the notes it carried, and the results of its last calls, each of which gives
/// way to [`LEFT_OUT`]. What they said is given back.
pub fn withhold(trunk: &mut Vec<Message>, unheard: usize) -> Vec<Message> {
    let said = unsaid(trunk, unheard);
    let results = trunk.iter_mut().rev().take(unheard - said.len());
    for result in results.take_while(|message| message.role == Role::Tool) {
        LEFT_OUT.clone_into(&mut result.content);
        result.images.clear();
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::shape::Image;

    /// Only the last step's results give way, a picture among them, and only
    /// what was said behind it goes.
    #[test]
    fn what_was_refused_by_the_server_goes_from_the_end_alone() {
        let steered = |text: &str| Message {
            steered: true,
            ..Message::new(Role::User, text)
        };
        let picture = |id: &str| Message {
            images: vec![Image::carried(
                "image/png".to_owned(),
                "aGk=".to_owned(),
                None,
            )],
            ..Message::tool_result(id, "a chart")
        };
        let taken = [
            Message::new(Role::User, "look"),
            Message::new(Role::Assistant, "One."),
            picture("call-1"),
            steered("and here"),
            Message::new(Role::Assistant, "Two."),
        ];
        let mut trunk = taken.to_vec();
        trunk.extend([picture("call-2"), Message::tool_result("call-3", "a note")]);
        trunk.extend([steered("see that?"), steered("and that?")]);
        let all = trunk.clone();
        let since = unheard(&trunk, true, 0);
        let said = withhold(&mut trunk, since);
        let left_out = ["call-2", "call-3"].map(|id| Message::tool_result(id, LEFT_OUT));
        assert_eq!(trunk, [&taken[..], &left_out[..]].concat());
        assert_eq!(said, [steered("see that?"), steered("and that?")]);

        // An answer that is not there any more followed the rest (#1205).
        for (words, gone) in [(0, 0), (1, 1), (3, 2)] {
            let mut trunk = all.clone();
            let since = unheard(&trunk, false, words);
            let said = withhold(&mut trunk, since);
            assert_eq!((&trunk[..], &said[..]), all.split_at(all.len() - gone));
            // A refill that keeps no turn keeps the same.
            assert_eq!(tail(&all, 0, since), said);
        }
    }
}
