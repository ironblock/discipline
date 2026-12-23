//! What a turn leaves out of the conversation when the server would not take
//! its last request ([`log::not_taken`](crate::formats::log::not_taken),
//! #1200).
//!
//! A turn that fails after a step stays in the conversation: its ask, each
//! step that it finished, and what the operator said in it. A server that
//! refused the last request refuses every later one that holds the same, so
//! what that request alone held goes ([`withhold`]). The session leaves it out
//! as it keeps the turn, and the log's rebuild as it reads the turn back. The
//! page marks it, since the operator said part of it.
//!
//! A turn whose first request was refused leaves nothing, as any that failed
//! on its first request. What the first request of a resumed turn held had
//! gone out before, in the session that it was carried from, so nothing of
//! that is left out.

use crate::client::shape::{Message, Role};

/// What stands in place of a refused output, since every call needs its
/// result.
pub const LEFT_OUT: &str = "This output is left out: the model server refused the request that \
     held it. What the call did still stands.";

/// Take out of `trunk`, which a turn that was refused has just joined, what
/// its last request alone held: the messages that the operator sent since its
/// last step, with the notes they carried, and the results of that step, each
/// of which gives way to [`LEFT_OUT`].
pub fn withhold(trunk: &mut Vec<Message>) {
    while trunk.last().is_some_and(|message| message.steered) {
        trunk.pop();
    }
    let results = trunk.iter_mut().rev();
    for result in results.take_while(|message| message.role == Role::Tool) {
        LEFT_OUT.clone_into(&mut result.content);
        result.images.clear();
    }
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
        withhold(&mut trunk);
        let left_out = ["call-2", "call-3"].map(|id| Message::tool_result(id, LEFT_OUT));
        assert_eq!(trunk, [&taken[..], &left_out[..]].concat());
    }
}
