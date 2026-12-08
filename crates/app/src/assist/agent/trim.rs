//! Keeping the conversation short enough (old tool results stubbed past 60 000 tokens, the
//! oldest turns dropped past 150 000).
//!
//! The conversation is trimmed **on a copy for each request**; the stored conversation is not
//! changed. The one exception is by construction: each request carries a fresh song summary, and
//! every earlier one in the copy is replaced by a stub, because it describes a song that has
//! moved on.

use super::prompt::SUMMARY_MARK;
use atomik_ai::{Message, Part, Role};

/// Past this many tokens the results of old tool calls are cleared to a stub.
pub const STUB_AFTER_TOKENS: usize = 60_000;
/// Past this many tokens the oldest turns are dropped.
pub const DROP_AFTER_TOKENS: usize = 150_000;

/// What stands in place of a cleared tool result.
pub const RESULT_STUB: &str = "[tool result cleared to save space]";

/// The tokens of a message, estimated as bytes / 4 (the rule of the summary's budget).
fn tokens(m: &Message) -> usize {
    let bytes: usize = m
        .parts
        .iter()
        .map(|p| match p {
            Part::Text(t) => t.len(),
            Part::ToolCall { name, args, .. } => name.len() + args.to_string().len(),
            Part::ToolResult { content, .. } => content.len(),
            Part::Image(i) => i.data_base64.len() / 2,
            Part::Audio(a) => a.data_base64.len() / 2,
            Part::Opaque { json, .. } => json.to_string().len(),
        })
        .sum();
    bytes.div_ceil(4)
}

/// Takes the pictures and sound clips out of a conversation. Audio is for one request only: what
/// the program keeps (and sends again with the next request) holds the words that described it
/// and never the bytes.
pub fn strip_attachments(messages: &mut [Message]) {
    for m in messages {
        m.parts
            .retain(|p| !matches!(p, Part::Image(_) | Part::Audio(_)));
    }
}

/// The tokens of a conversation.
pub fn conversation_tokens(messages: &[Message]) -> usize {
    messages.iter().map(tokens).sum()
}

/// Whether a user message starts a turn (it has text, not only tool results).
fn starts_turn(m: &Message) -> bool {
    m.role == Role::User && m.parts.iter().any(|p| matches!(p, Part::Text(_)))
}

fn is_live_text(t: &str) -> bool {
    t.starts_with(SUMMARY_MARK) && !t.lines().next().is_some_and(|l| l.ends_with("superseded]"))
}

/// The stub of the summary that `text` starts.
fn stub_of(text: &str) -> String {
    let rest = text.strip_prefix(SUMMARY_MARK).unwrap_or_default();
    let rev: String = rest.chars().take_while(char::is_ascii_digit).collect();
    format!("{SUMMARY_MARK}{rev}, superseded]")
}

/// Replaces every song summary but the newest by its stub. Idempotent.
pub fn supersede_summaries(messages: &mut [Message]) {
    let newest = messages.iter().rposition(|m| {
        m.role == Role::User
            && m.parts
                .iter()
                .any(|p| matches!(p, Part::Text(t) if is_live_text(t)))
    });
    for (i, m) in messages.iter_mut().enumerate() {
        if Some(i) == newest {
            continue;
        }
        for p in &mut m.parts {
            if let Part::Text(t) = p
                && is_live_text(t)
            {
                *t = stub_of(t);
            }
        }
    }
}

/// The conversation as one request sends it: summaries superseded, then, while it is longer than
/// [`STUB_AFTER_TOKENS`], the oldest tool results cleared one by one, then, while it is longer
/// than [`DROP_AFTER_TOKENS`], the oldest turns dropped with a short note saying so. The latest
/// turn is always kept whole.
pub fn trim_history(messages: &[Message]) -> Vec<Message> {
    let mut out = messages.to_vec();
    supersede_summaries(&mut out);
    let last_turn = out.iter().rposition(starts_turn).unwrap_or(0);
    let mut total = conversation_tokens(&out);
    if total > STUB_AFTER_TOKENS {
        'clear: for m in out.iter_mut().take(last_turn) {
            for p in &mut m.parts {
                if let Part::ToolResult { content, .. } = p
                    && content != RESULT_STUB
                {
                    total = total.saturating_sub(content.len().div_ceil(4));
                    RESULT_STUB.clone_into(content);
                    total += RESULT_STUB.len().div_ceil(4);
                    if total <= STUB_AFTER_TOKENS {
                        break 'clear;
                    }
                }
            }
        }
    }
    if conversation_tokens(&out) > DROP_AFTER_TOKENS {
        let mut dropped = 0usize;
        loop {
            let second_turn = out
                .iter()
                .enumerate()
                .filter(|(_, m)| starts_turn(m))
                .map(|(i, _)| i)
                .nth(1);
            let Some(cut) = second_turn else { break };
            if conversation_tokens(&out) <= DROP_AFTER_TOKENS {
                break;
            }
            out.drain(..cut);
            dropped += 1;
        }
        if dropped > 0 {
            let plural = if dropped == 1 { "" } else { "s" };
            out.insert(
                0,
                Message::user_text(format!(
                    "[{dropped} earlier request{plural} of this conversation were dropped to keep it short]"
                )),
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(rev: u64, text: &str) -> Message {
        Message {
            role: Role::User,
            parts: vec![
                Part::Text(format!("{SUMMARY_MARK}{rev}]\nSONG tempo=90")),
                Part::Text(text.to_owned()),
            ],
        }
    }

    fn result(id: &str, size: usize) -> Message {
        Message::tool_results([(id.to_owned(), "x".repeat(size), false)])
    }

    fn call(id: &str) -> Message {
        Message {
            role: Role::Assistant,
            parts: vec![Part::ToolCall {
                id: id.to_owned(),
                name: "get_notes".into(),
                args: serde_json::json!({}),
            }],
        }
    }

    #[test]
    fn older_summaries_become_stubs_and_the_newest_stays() {
        let m = vec![
            turn(1, "a"),
            Message::assistant_text("ok"),
            turn(2, "b"),
            Message::assistant_text("ok"),
            turn(3, "c"),
        ];
        let out = trim_history(&m);
        assert_eq!(
            out[0].parts[0],
            Part::Text("[song summary rev 1, superseded]".into())
        );
        assert_eq!(
            out[2].parts[0],
            Part::Text("[song summary rev 2, superseded]".into())
        );
        assert!(matches!(&out[4].parts[0], Part::Text(t) if t.contains("SONG tempo=90")));
        // Idempotent, and the input is untouched.
        assert_eq!(trim_history(&out), out);
        assert!(matches!(&m[0].parts[0], Part::Text(t) if t.contains("SONG")));
    }

    #[test]
    fn old_tool_results_are_cleared_past_the_first_limit_but_the_last_turn_is_whole() {
        let m = vec![
            turn(1, "a"),
            call("c1"),
            result("c1", 300_000),
            Message::assistant_text("done"),
            turn(2, "b"),
            call("c2"),
            result("c2", 1_000),
        ];
        let out = trim_history(&m);
        assert!(
            matches!(&out[2].parts[0], Part::ToolResult { content, .. } if content == RESULT_STUB)
        );
        assert!(
            matches!(&out[6].parts[0], Part::ToolResult { content, .. } if content.len() == 1_000)
        );
    }

    #[test]
    fn a_small_conversation_is_left_alone() {
        let m = vec![turn(1, "a"), call("c1"), result("c1", 500)];
        assert_eq!(trim_history(&m), m);
    }

    #[test]
    fn the_oldest_turns_are_dropped_past_the_second_limit_with_a_note() {
        let mut m = Vec::new();
        for i in 0..6 {
            m.push(turn(i, &"w".repeat(120_000)));
            m.push(Message::assistant_text("ok"));
        }
        let out = trim_history(&m);
        assert!(conversation_tokens(&out) <= DROP_AFTER_TOKENS + 40_000);
        assert!(out.len() < m.len());
        assert!(matches!(&out[0].parts[0], Part::Text(t) if t.contains("were dropped")));
        assert!(starts_turn(&out[0]));
        assert!(matches!(&out.last().unwrap().parts[0], Part::Text(t) if t == "ok"));
    }
}
