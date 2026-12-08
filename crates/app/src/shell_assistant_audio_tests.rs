//! Audio per request, end to end and without a network: the toggle in the composer, the line that
//! says what will go, the render on its worker, what the provider's request carries, and that
//! nothing else ever sends audio.
//!
//! * a request without the toggle carries no audio or picture part; the toggle is off for every new
//!   request and resets after one send (and after a cancel);
//! * with it on, Send renders the range and waits: nothing is sent until the user's Send;
//! * a provider with audio input gets a 16 kHz mono WAV, one with picture input only a
//!   spectrogram PNG, one with neither has the toggle disabled with the reason;
//! * the Claude adapter over a fake client shows the image block, the send log records
//!   `spectrogram 28 KB bars 1-15` and never the bytes, and the request cap rises for it alone;
//! * the audio is never kept in the conversation.

use super::assistant_e2e_tests::{anthropic_answer, song};
use super::assistant_tests::{Config, claude, prefs_with_claude};
use super::*;
use crate::assist::audio::{AttachKind, IMAGE_H, IMAGE_W};
use crate::session::NullBackend;
use atomik_ai::testing::{FakeHandle, FakeHttp, FakeProvider, Reply};
use atomik_ai::{Capabilities, ChatProvider, MAX_REQUEST, MAX_REQUEST_ATTACHMENT, Part};
use atomik_core::PPQ;
use atomik_model::{Command, SongCommand};
use atomik_ui::{AssistantAction, UiAction};
use std::sync::{Arc, Mutex};

const BAR: i64 = 4 * PPQ;

fn caps(image: bool, audio: bool) -> Capabilities {
    Capabilities {
        tools: true,
        streaming_tools: true,
        image_in: image,
        audio_in: audio,
        prompt_cache: false,
        usage_in_stream: true,
    }
}

/// A shell on a scripted provider that takes `caps`; every request gets a fresh provider that
/// answers "ok", and the handles of the providers made are returned to look at the requests.
fn shell_on(c: Capabilities) -> (Shell<NullBackend>, Arc<Mutex<Vec<FakeHandle>>>, Config) {
    let cfg = Config::new();
    let mut s = cfg.shell(&Arc::new(FakeHttp::new()));
    song(&mut s, "Bass");
    let handles = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&handles);
    let make: crate::assist::agent::ProviderMaker = Arc::new(move || {
        let p = FakeProvider::new()
            .with_capabilities(c)
            .then(Reply::text("ok"));
        if let Ok(mut h) = seen.lock() {
            h.push(p.handle());
        }
        Ok(Box::new(p) as Box<dyn ChatProvider>)
    });
    s.assistant_qa_start(make);
    s.assistant_mut().set_stand_in_capabilities(c);
    (s, handles, cfg)
}

fn act(s: &mut Shell<NullBackend>, a: AssistantAction) {
    s.core_mut().handle_action(UiAction::Assistant(a));
    s.assistant_step();
}

/// Runs the frame until the request that runs has ended.
fn finish(s: &mut Shell<NullBackend>) {
    for _ in 0..5_000 {
        s.frame();
        if !s.assistant_agent().busy() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("the request did not end");
}

fn requests(h: &Arc<Mutex<Vec<FakeHandle>>>) -> Vec<atomik_ai::ChatRequest> {
    h.lock()
        .unwrap()
        .iter()
        .flat_map(FakeHandle::requests)
        .collect()
}

fn attachments(req: &atomik_ai::ChatRequest) -> Vec<&Part> {
    req.messages
        .iter()
        .flat_map(|m| &m.parts)
        .filter(|p| matches!(p, Part::Image(_) | Part::Audio(_)))
        .collect()
}

fn audio_line(s: &Shell<NullBackend>) -> Option<String> {
    s.core()
        .assistant_view()
        .model()
        .audio
        .confirm
        .as_ref()
        .map(|c| c.line.clone())
}

/// Toggles audio on, sends `text`, and waits for the render: the message waits for its Send.
fn prepare(s: &mut Shell<NullBackend>, text: &str) {
    act(s, AssistantAction::ToggleAudio);
    assert!(s.assistant_audio_on());
    s.assistant_send(text.to_owned());
    assert!(s.assistant_audio_waiting());
    s.assistant_audio_wait();
    s.assistant_step();
}

#[test]
fn a_request_without_the_toggle_carries_no_audio_or_picture() {
    let (mut s, handles, _cfg) = shell_on(caps(true, true));
    assert!(!s.assistant_audio_on(), "off for a new request");
    s.assistant_send("what is this song?".to_owned());
    finish(&mut s);
    let seen = requests(&handles);
    assert_eq!(seen.len(), 1);
    assert!(attachments(&seen[0]).is_empty());
    assert!(
        !seen[0].content_kinds.iter().any(|k| k.starts_with("audio")),
        "{:?}",
        seen[0].content_kinds
    );
}

#[test]
fn the_toggle_is_off_for_every_new_request_and_resets_after_one_send() {
    let (mut s, handles, _cfg) = shell_on(caps(false, true));
    prepare(&mut s, "how is the low end?");
    assert_eq!(requests(&handles).len(), 0, "nothing is sent before Send");
    assert!(!s.assistant_agent().busy());
    act(&mut s, AssistantAction::ConfirmAudio);
    assert!(!s.assistant_audio_on(), "it resets as the request goes");
    finish(&mut s);
    // The next message carries none.
    s.assistant_send("and the mids?".to_owned());
    finish(&mut s);
    let seen = requests(&handles);
    assert_eq!(seen.len(), 2);
    assert_eq!(attachments(&seen[0]).len(), 1);
    assert!(attachments(&seen[1]).is_empty());
    // The conversation kept the words of the first turn and not the bytes.
    let kept = &s.assistant_agent().chat().messages;
    assert!(kept.iter().all(|m| !m.has_attachment()));
    assert!(
        kept.iter()
            .flat_map(|m| &m.parts)
            .any(|p| matches!(p, Part::Text(t) if t.contains("sent with this request only")))
    );
}

#[test]
fn a_cancel_puts_the_message_back_and_the_toggle_off() {
    let (mut s, handles, _cfg) = shell_on(caps(false, true));
    prepare(&mut s, "how is the low end?");
    act(&mut s, AssistantAction::CancelAudio);
    assert!(!s.assistant_audio_on() && !s.assistant_audio_waiting());
    assert_eq!(
        s.core().assistant_view().composer_text(),
        "how is the low end?"
    );
    assert_eq!(requests(&handles).len(), 0);
}

#[test]
fn the_line_says_what_will_go_before_it_is_sent() {
    let (mut s, _handles, _cfg) = shell_on(caps(false, true));
    act(&mut s, AssistantAction::ToggleAudio);
    s.assistant_send("how is the low end?".to_owned());
    // While the worker renders (or once it has) the line is there, and Send is not yet ready or
    // is ready with the size.
    s.assistant_step();
    let first = audio_line(&s).expect("a line while the audio is prepared");
    assert!(
        first.starts_with("Preparing") || first.starts_with("Audio: master, bars 1-15,"),
        "{first}"
    );
    s.assistant_audio_wait();
    s.assistant_step();
    let line = audio_line(&s).unwrap();
    assert!(line.starts_with("Audio: master, bars 1-15, "), "{line}");
    assert!(line.ends_with("KB") || line.ends_with("MB"), "{line}");
    assert!(
        s.core()
            .assistant_view()
            .model()
            .audio
            .confirm
            .as_ref()
            .unwrap()
            .ready
    );
}

#[test]
fn a_provider_with_audio_input_gets_a_16k_mono_wav_of_the_range() {
    let (mut s, handles, _cfg) = shell_on(caps(true, true));
    prepare(&mut s, "how is the low end?");
    act(&mut s, AssistantAction::ConfirmAudio);
    finish(&mut s);
    let seen = requests(&handles);
    let parts = attachments(&seen[0]);
    let [Part::Audio(a)] = parts.as_slice() else {
        panic!("one audio part, not {parts:?}");
    };
    assert_eq!(a.format, "wav");
    assert!(a.data_base64.starts_with("UklGR"), "a RIFF file");
    assert!(a.data_base64.len() < 1_400_000, "under a megabyte of WAV");
    assert!(
        seen[0]
            .content_kinds
            .iter()
            .any(|k| k.starts_with("audio ") && k.ends_with(" bars 1-15")),
        "{:?}",
        seen[0].content_kinds
    );
}

#[test]
fn a_provider_with_pictures_only_gets_a_spectrogram() {
    let (mut s, handles, _cfg) = shell_on(caps(true, false));
    prepare(&mut s, "how is the low end?");
    act(&mut s, AssistantAction::ConfirmAudio);
    finish(&mut s);
    let seen = requests(&handles);
    let parts = attachments(&seen[0]);
    let [Part::Image(i)] = parts.as_slice() else {
        panic!("one picture, not {parts:?}");
    };
    assert_eq!(i.media_type, "image/png");
    assert!(i.data_base64.starts_with("iVBORw0KGgo"), "a PNG");
    assert!(i.data_base64.len() < 200_000, "a small picture");
    assert!(
        seen[0]
            .content_kinds
            .iter()
            .any(|k| k.starts_with("spectrogram ") && k.ends_with(" bars 1-15")),
        "{:?}",
        seen[0].content_kinds
    );
    let words: String = seen[0]
        .messages
        .iter()
        .flat_map(|m| &m.parts)
        .filter_map(|p| match p {
            Part::Text(t) => Some(t.as_str()),
            _ => None,
        })
        .collect();
    assert!(words.contains("spectrogram picture of master for bars 1-15"));
}

#[test]
fn a_provider_with_neither_disables_the_toggle_with_the_reason() {
    let (mut s, handles, _cfg) = shell_on(caps(false, false));
    s.assistant_step();
    let model = s.core().assistant_view().model().clone();
    assert_eq!(
        model.audio.disabled.as_deref(),
        Some("This provider takes neither audio nor pictures")
    );
    act(&mut s, AssistantAction::ToggleAudio);
    assert!(!s.assistant_audio_on(), "it cannot be switched on");
    s.assistant_send("hello".to_owned());
    finish(&mut s);
    assert!(attachments(&requests(&handles)[0]).is_empty());
}

#[test]
fn the_range_is_the_loop_then_the_playhead_and_never_over_thirty_seconds() {
    let cfg = Config::new();
    let mut s = cfg.shell(&Arc::new(FakeHttp::new()));
    song(&mut s, "Bass");
    // The song is 80 s long at 120 bpm: from the start, the plan stops at 30 s (bars 1-15).
    s.core_mut()
        .apply_command(Command::Song(SongCommand::SetSongEnd(40 * BAR)))
        .unwrap();
    let plan = s
        .core()
        .assist_audio_plan(AttachKind::Audio, false, false)
        .unwrap();
    assert!(
        plan.seconds <= 30.0 + 1e-6 && plan.seconds > 29.0,
        "{}",
        plan.seconds
    );
    assert_eq!((plan.from_bar, plan.to_bar), (1, 15));
    assert!(plan.strips.is_empty(), "the master");
}

#[test]
fn the_render_is_the_same_every_time() {
    let (mut s, _handles, _cfg) = shell_on(caps(true, false));
    let bytes = |s: &mut Shell<NullBackend>| {
        let plan = s
            .core()
            .assist_audio_plan(AttachKind::Spectrogram, false, false)
            .unwrap();
        let job = s.core().assist_audio_start(plan).unwrap();
        job.wait().unwrap().unwrap().bytes
    };
    let (a, b) = (bytes(&mut s), bytes(&mut s));
    assert_eq!(a, b, "the same song gives the same picture");
    let decoder = png::Decoder::new(std::io::Cursor::new(&a));
    let reader = decoder.read_info().unwrap();
    assert_eq!(
        (reader.info().width as usize, reader.info().height as usize),
        (IMAGE_W, IMAGE_H)
    );
}

#[test]
fn claude_sees_the_picture_the_send_log_names_it_and_the_cap_rises_for_it_alone() {
    let cfg = Config::new();
    let http = Arc::new(FakeHttp::new());
    let mut s = cfg.shell(&http);
    song(&mut s, "Bass");
    s.assistant_mut().apply(prefs_with_claude()).unwrap();
    s.assistant_mut().grant(&claude()).unwrap();
    http.push(anthropic_answer("The low end is tight."));
    http.push(anthropic_answer("Fine."));
    prepare(&mut s, "how is the low end?");
    assert_eq!(http.count(), 0, "nothing is sent before the user's Send");
    act(&mut s, AssistantAction::ConfirmAudio);
    finish(&mut s);
    // A second message with the toggle off.
    s.assistant_send("thanks".to_owned());
    finish(&mut s);
    let sent = http.requests();
    assert_eq!(sent.len(), 2);
    let body: serde_json::Value = serde_json::from_slice(&sent[0].body).unwrap();
    let blocks = body["messages"][0]["content"].as_array().unwrap();
    let image = blocks
        .iter()
        .find(|b| b["type"] == "image")
        .expect("an image block");
    assert_eq!(image["source"]["media_type"], "image/png");
    assert_eq!(sent[0].max_body, MAX_REQUEST_ATTACHMENT);
    assert_eq!(sent[1].max_body, MAX_REQUEST, "the plain cap otherwise");
    assert!(!String::from_utf8_lossy(&sent[1].body).contains("\"type\":\"image\""));
    // The log: the kind, the range and the size; never the bytes.
    let records = s.assistant().send_log().unwrap().read_all();
    assert_eq!(records.len(), 2);
    let logged = records
        .iter()
        .find(|r| r.kinds.iter().any(|k| k.starts_with("spectrogram ")))
        .expect("a record for the request with the picture");
    assert!(
        logged
            .kinds
            .iter()
            .any(|k| k.starts_with("spectrogram ") && k.ends_with(" bars 1-15")),
        "{:?}",
        logged.kinds
    );
    assert!(logged.request_text.contains("[attachment: "));
    assert!(
        logged.request_text.len() < sent[0].body.len(),
        "the viewer holds no bytes"
    );
    assert_eq!(
        logged.bytes_up,
        sent[0].body.len() as u64,
        "but the size is true"
    );
}
