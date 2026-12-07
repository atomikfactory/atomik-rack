//! Attachments: a picture or a sound clip the user switched on for one request, and what each
//! kind of provider can take.
//!
//! Nothing here sends anything. The application builds the bytes (a spectrogram picture, a 16 kHz
//! mono clip), wraps them with [`png_part`] or [`wav_part`], and puts the part in the user's
//! message. The adapters put it on the wire; the send log never keeps the bytes
//! ([`crate::redact_request`]).

use crate::message::{AudioPart, Capabilities, ImagePart, Part};
use crate::provider::{ApiStyle, ProviderKind};

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// `bytes` in standard base64 with padding.
pub fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(char::from(ALPHABET[(n >> 18) as usize & 63]));
        out.push(char::from(ALPHABET[(n >> 12) as usize & 63]));
        out.push(if chunk.len() > 1 {
            char::from(ALPHABET[(n >> 6) as usize & 63])
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            char::from(ALPHABET[n as usize & 63])
        } else {
            '='
        });
    }
    out
}

/// A PNG picture as a message part.
pub fn png_part(png: &[u8]) -> Part {
    Part::Image(ImagePart {
        media_type: "image/png".to_owned(),
        data_base64: base64_encode(png),
    })
}

/// A WAV clip as a message part.
pub fn wav_part(wav: &[u8]) -> Part {
    Part::Audio(AudioPart {
        format: "wav".to_owned(),
        data_base64: base64_encode(wav),
    })
}

/// Whether the model id says the model hears audio (the OpenAI-compatible servers do not report
/// it): the id names audio or an omni model.
pub fn model_takes_audio(model: &str) -> bool {
    let m = model.to_ascii_lowercase();
    m.contains("audio") || m.contains("omni")
}

/// What a provider of this kind is assumed to take before "Test connection" says otherwise.
/// The pane asks this to enable or disable "Include audio" without building the provider (which
/// reads the key, on the worker).
pub fn default_capabilities(kind: ProviderKind, model: &str) -> Capabilities {
    match kind.preset().api {
        ApiStyle::Anthropic => Capabilities {
            tools: true,
            streaming_tools: true,
            image_in: true,
            audio_in: false,
            prompt_cache: true,
            usage_in_stream: true,
        },
        ApiStyle::OpenAiCompatible => Capabilities {
            tools: true,
            streaming_tools: true,
            image_in: kind == ProviderKind::OpenAi,
            audio_in: model_takes_audio(model),
            prompt_cache: false,
            usage_in_stream: true,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_standard_vectors() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn audio_is_assumed_only_for_models_named_for_it() {
        assert!(model_takes_audio("gpt-audio"));
        assert!(model_takes_audio("Qwen-Omni-7b"));
        assert!(!model_takes_audio("llama3"));
        let claude = default_capabilities(ProviderKind::Anthropic, "claude-opus-5-5");
        assert!(claude.image_in && !claude.audio_in);
        let local = default_capabilities(ProviderKind::Ollama, "llama3");
        assert!(!local.image_in && !local.audio_in);
        assert!(default_capabilities(ProviderKind::Custom, "x-audio").audio_in);
    }
}
