//! Building a provider from what the settings keep.

use crate::anthropic::AnthropicProvider;
use crate::cost::PriceTable;
use crate::error::ProviderError;
use crate::keys::KeyStore;
use crate::openai::OpenAiProvider;
use crate::provider::{ApiStyle, ChatProvider, ProviderKind};
use crate::sendlog::Transport;
use std::sync::Arc;

/// What the settings keep about one provider (never the key).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderConfig {
    /// The kind (a preset).
    pub kind: ProviderKind,
    /// The address. Empty means the preset's own; a preset with a fixed address ignores it.
    pub base_url: String,
    /// The model to use.
    pub model: String,
}

/// The name of the key of a provider in the key store: `provider:<kind id>`.
pub fn key_id(kind: ProviderKind) -> String {
    format!("provider:{}", kind.id())
}

impl ProviderConfig {
    /// The address that will be used.
    pub fn effective_base_url(&self) -> String {
        let preset = self.kind.preset();
        if preset.fixed_address || self.base_url.trim().is_empty() {
            preset.default_base_url.to_owned()
        } else {
            self.base_url.trim().to_owned()
        }
    }
}

/// Builds the provider of `config`. Fails when the address is neither HTTPS nor this computer.
pub fn build_provider(
    config: &ProviderConfig,
    transport: Transport,
    keys: Arc<dyn KeyStore>,
    prices: PriceTable,
) -> Result<Box<dyn ChatProvider>, ProviderError> {
    let base_url = config.effective_base_url();
    let id = key_id(config.kind);
    match config.kind.preset().api {
        ApiStyle::Anthropic => {
            let mut p =
                AnthropicProvider::new(transport, keys, id, base_url, config.model.clone())?;
            p.set_prices(prices);
            Ok(Box::new(p))
        }
        ApiStyle::OpenAiCompatible => {
            let mut p = OpenAiProvider::new(
                config.kind,
                transport,
                keys,
                id,
                base_url,
                config.model.clone(),
            )?;
            p.set_prices(prices);
            Ok(Box::new(p))
        }
    }
}
