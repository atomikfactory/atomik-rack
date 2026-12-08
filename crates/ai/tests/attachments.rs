//! Attachments on the wire: a picture in Claude's request, a sound clip in the OpenAI-compatible
//! one, the request cap that rises only for them, and the send log that never keeps the bytes.

mod common;

use atomik_ai::testing::FakeReply;
use atomik_ai::{
    ChatRequest, MAX_REQUEST, MAX_REQUEST_ATTACHMENT, Message, Part, ProviderKind, Role, png_part,
    wav_part,
};
use common::{anthropic, body_of, collect, openai};

const OPENAI: &str = "https://api.openai.com/v1";

fn with_attachment(attachment: Part, text: &str) -> ChatRequest {
    let mut r = ChatRequest::new("");
    r.messages = vec![Message {
        role: Role::User,
        parts: vec![Part::Text(text.to_owned()), attachment],
    }];
    r.content_kinds = vec!["audio 3.1 MB bars 25-40".to_owned()];
    r
}

fn ok_anthropic() -> FakeReply {
    FakeReply::sse(&[
        "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"id\":\"m\",\"type\":\"message\",\"role\":\"assistant\",\"content\":[],\"model\":\"x\",\"stop_reason\":null,\"usage\":{\"input_tokens\":1,\"output_tokens\":1}}}\n\n",
        "event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":1}}\n\nevent: message_stop\ndata: {\"type\":\"message_stop\"}\n\n",
    ])
}

fn ok_openai() -> FakeReply {
    FakeReply::sse(&[
        "data: {\"id\":\"c\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"ok\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n",
    ])
}

#[test]
fn claude_gets_the_spectrogram_as_an_image_block() {
    let mut rig = anthropic();
    rig.http.push(ok_anthropic());
    let (turn, _) = collect(
        &mut rig.provider,
        &with_attachment(png_part(b"\x89PNGfake"), "how does the low end sit?"),
    );
    turn.unwrap();
    let body = body_of(&rig.http, 0);
    let content = &body["messages"][0]["content"];
    assert_eq!(content[1]["type"], "image");
    assert_eq!(content[1]["source"]["media_type"], "image/png");
    assert_eq!(content[1]["source"]["data"], "iVBOR2Zha2U=");
}

#[test]
fn claude_is_never_sent_an_audio_block() {
    let mut rig = anthropic();
    rig.http.push(ok_anthropic());
    let (turn, _) = collect(
        &mut rig.provider,
        &with_attachment(wav_part(b"RIFFfake"), "listen"),
    );
    turn.unwrap();
    let text = serde_json::to_string(&body_of(&rig.http, 0)).unwrap();
    assert!(!text.contains("audio"), "{text}");
    assert!(!text.contains("UklGRmZha2U"), "{text}");
}

#[test]
fn an_openai_compatible_server_gets_the_clip_as_input_audio() {
    let mut rig = openai(ProviderKind::OpenAi, OPENAI, true);
    rig.http.push(ok_openai());
    let (turn, _) = collect(
        &mut rig.provider,
        &with_attachment(wav_part(b"RIFFfake"), "listen"),
    );
    turn.unwrap();
    let body = body_of(&rig.http, 0);
    let content = &body["messages"][0]["content"];
    assert_eq!(content[1]["type"], "input_audio");
    assert_eq!(content[1]["input_audio"]["format"], "wav");
    assert_eq!(content[1]["input_audio"]["data"], "UklGRmZha2U=");
}

#[test]
fn an_openai_compatible_server_gets_a_picture_as_an_image_url() {
    let mut rig = openai(ProviderKind::OpenAi, OPENAI, true);
    rig.http.push(ok_openai());
    let (turn, _) = collect(&mut rig.provider, &with_attachment(png_part(b"x"), "look"));
    turn.unwrap();
    let body = body_of(&rig.http, 0);
    let url = body["messages"][0]["content"][1]["image_url"]["url"]
        .as_str()
        .unwrap();
    assert!(url.starts_with("data:image/png;base64,"), "{url}");
}

#[test]
fn the_request_cap_rises_only_for_a_request_with_an_attachment() {
    // 6 MiB of audio: over the plain cap, under the attachment cap.
    let big = vec![0u8; 6 << 20];
    assert!(big.len() > MAX_REQUEST && big.len() < MAX_REQUEST_ATTACHMENT);
    let mut rig = openai(ProviderKind::OpenAi, OPENAI, true);
    rig.http.push(ok_openai());
    let (turn, _) = collect(&mut rig.provider, &with_attachment(wav_part(&big), "x"));
    turn.unwrap();
    assert_eq!(rig.http.requests()[0].max_body, MAX_REQUEST_ATTACHMENT);

    // The same size as plain text is refused.
    let mut rig = openai(ProviderKind::OpenAi, OPENAI, true);
    let mut plain = ChatRequest::new("");
    plain.messages = vec![Message::user_text("a".repeat(6 << 20))];
    let (turn, _) = collect(&mut rig.provider, &plain);
    assert!(turn.is_err(), "{turn:?}");
    assert_eq!(rig.http.count(), 0, "nothing was sent");
}

#[test]
fn a_request_without_an_attachment_keeps_the_plain_cap() {
    let mut rig = openai(ProviderKind::OpenAi, OPENAI, true);
    rig.http.push(ok_openai());
    let (turn, _) = collect(&mut rig.provider, &common::request("hi"));
    turn.unwrap();
    assert_eq!(rig.http.requests()[0].max_body, MAX_REQUEST);
}

#[test]
fn the_send_log_shows_the_kind_and_the_size_and_never_the_bytes() {
    let mut rig = openai(ProviderKind::OpenAi, OPENAI, true);
    rig.http.push(ok_openai());
    let clip = vec![7u8; 600_000];
    let (turn, _) = collect(&mut rig.provider, &with_attachment(wav_part(&clip), "x"));
    turn.unwrap();
    let records = rig.sink.records();
    assert_eq!(records.len(), 1);
    let r = &records[0];
    assert!(r.kinds.iter().any(|k| k == "audio 3.1 MB bars 25-40"));
    assert!(
        r.kinds.iter().any(|k| k == "audio clips: 1"),
        "{:?}",
        r.kinds
    );
    assert!(
        r.bytes_up > 800_000,
        "the real size is counted: {}",
        r.bytes_up
    );
    assert!(
        r.request_text.len() < 4_000,
        "the viewer text holds no bytes: {}",
        r.request_text.len()
    );
    assert!(r.request_text.contains("[attachment: "));
}
