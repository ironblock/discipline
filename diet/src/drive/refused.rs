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

/// Whether no answered request has held the end of a conversation. `asked` is
/// the request that its last calls came in answer to, where the log holds it,
/// `taken` the last one that the server answered, and `resumed` whether a turn
/// was resumed: all of that turn went out in the session before.
#[must_use]
pub fn unheard(asked: Option<u64>, taken: Option<u64>, resumed: bool) -> bool {
    match asked {
        Some(_) => asked == taken,
        None => taken.is_none() && !resumed,
    }
}

/// What the operator said since its last calls, at the end of `trunk`.
fn joined(trunk: &[Message]) -> &[Message] {
    let joined = trunk.iter().rev().take_while(|message| message.steered);
    &trunk[trunk.len() - joined.count()..]
}

/// Take what the operator said since its last calls off the end of `trunk`.
pub fn unsaid(trunk: &mut Vec<Message>) -> Vec<Message> {
    let joined = joined(trunk).len();
    trunk.split_off(trunk.len() - joined)
}

/// The tail of `turns` that a refill keeps within `budget`
/// ([`tail`](crate::meditation::render::tail)). Where it keeps no turn and no
/// answered request has held their end (`unheard`), it keeps what the operator
/// said there. In the refill's own message nothing could take it out again.
#[must_use]
pub fn tail(turns: &[Message], budget: u64, unheard: bool) -> &[Message] {
    let kept = crate::meditation::render::tail(turns, budget);
    if kept.is_empty() && unheard {
        joined(turns)
    } else {
        kept
    }
}

/// Take out of `trunk` what its end holds and no answered request has: what the
/// operator said since its last calls, with the notes it carried, and the
/// results of those calls, each of which gives way to [`LEFT_OUT`]. What they
/// said is given back.
pub fn withhold(trunk: &mut Vec<Message>) -> Vec<Message> {
    let said = unsaid(trunk);
    let results = trunk.iter_mut().rev();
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
        let said = withhold(&mut trunk);
        let left_out = ["call-2", "call-3"].map(|id| Message::tool_result(id, LEFT_OUT));
        assert_eq!(trunk, [&taken[..], &left_out[..]].concat());
        assert_eq!(said, [steered("see that?"), steered("and that?")]);
    }
}
