//! The agent loop: the conversation between the user, the model and the tools.
//!
//! * [`AssistAgent`] (`run.rs`) starts a request, runs the tool calls the worker sends once a
//!   frame within a time budget, keeps the conversation ([`Chat`]) and ends the request on a
//!   final answer, a limit, Stop or an error ([`EndKind`]).
//! * The [`driver`] holds the conversation policy of one request, a turn at a time: what the
//!   history is, when it ends and how. The worker (`worker.rs`) is the `atomik-assist` thread
//!   that steps it, talking to the model through the provider and the transport (which writes the
//!   send log) and never touching the song; [`runner`] is the seam that lets tests and the QA
//!   server step it on the interface thread instead.
//! * [`prompt`] holds the fixed system prompt and the shape of a user turn; [`trim`] keeps the
//!   history short (old summaries and tool results stubbed, the oldest turns dropped).
//!
//! The model cannot start a request: each one comes from a user action. Cost is shown, never a
//! reason to stop.

mod chat;
mod clock;
mod driver;
mod ends;
pub mod prompt;
mod run;
mod runner;
pub mod trim;
mod worker;

pub use chat::{Chat, ChatStore, Entry};
pub use clock::AssistClock;
pub use ends::EndKind;
pub use run::{AssistAgent, FRAME_BUDGET_US, StartRequest};
pub use worker::ProviderMaker;

#[cfg(test)]
mod analysis_tests;
#[cfg(test)]
mod command_tests;
#[cfg(test)]
mod fix_tests;
#[cfg(test)]
mod gen_tests;
#[cfg(test)]
mod inline_tests;
#[cfg(test)]
mod library_tests;
#[cfg(test)]
mod measure_tests;
#[cfg(test)]
mod mix_tests;
#[cfg(test)]
mod routing_tests;
#[cfg(test)]
mod tests;

#[cfg(test)]
mod arrange_tests;
#[cfg(test)]
mod beat_tests;
