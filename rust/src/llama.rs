//! llama.cpp + Cloud LLM client.
//!
//! Dual backend:
//! - Local: llama.cpp server (`llama-server`) OpenAI-compatible endpoint,
//!   GGUF Q4_K_M + KV-Cache q8_0 (`-ctk q8_0 -ctv q8_0`) + `--mmap`.
//! - Cloud: OpenAI-compatible API (OpenAI / OpenRouter) or Gemini.
//!
//! Every call is a real HTTP request. When no backend is reachable the
//! caller gets an error and must fall back honestly (never silently invent).

use anyhow::{anyhow, Context, Result};
use serde_json::json;

/// System prompt that enforces the anti-hallucination rule for grounded mode.
pub const GROUNDED_SYSTEM_PROMPT: &str = "You are a study assistant. You may ONLY use the facts \
from the source text provided by the user. Adding any fact from outside the source text is strictly \
forbidden. If the answer is not in the source text, say so explicitly. Do not invent dates, names, \
numbers or definitions.";

pub const VERBATIM_SYSTEM_PROMPT: &str = "Copy the provided text exactly, without changing, \
summarizing or adding anything.";

/// Local llama.cpp server endpoint (default llama-server port).
pub const DEFAULT_LOCAL_URL: &str = "http://127.0.0.1:8080";

/// Build the `llama-server` command line for a model (golden standard flags).
pub fn llama_server_command(model_path: &str, context: u32, port: u16) -> Vec<String> {
    vec![
        "llama-server".to_string(),
        "-m".to_string(),
        model_path.to_string(),
        "-c".to_string(),
        context.to_string(),
        "-ctk".to_string(),
        "q8_0".to_string(),
        "-ctv".to_string(),
        "q8_0".to_string(),
        "--mmap".to_string(),
        "--port".to_string(),
        port.to_string(),
    ]
}

pub struct LlamaClient {
    pub base_url: String,
    pub timeout_secs: u64,
}

impl LlamaClient {
    pub fn new(base_url: &str) -> Self {
        Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            timeout_secs: 120,
        }
    }

    /// Real HTTP completion against the local llama.cpp server
    /// (OpenAI-compatible `/v1/chat/completions`).
    pub fn complete(&self, system: &str, user: &str, max_tokens: u32) -> Result<String> {
        let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(self.timeout_secs))
            .build()
            .context("failed to build HTTP client")?;
        let body = json!({
            "model": "local-model",
            "messages": [
                {"role": "system", "content": system},
                {"role": "user", "content": user},
            ],
            "temperature": 0.2,
            "max_tokens": max_tokens,
        });
        let resp = client
            .post(format!("{}/v1/chat/completions", self.base_url))
            .json(&body)
            .send()
            .map_err(|e| {
                anyhow!(
                    "local llama.cpp server not reachable at {}: {}",
                    self.base_url,
                    e
                )
            })?;
        if !resp.status().is_success() {
            return Err(anyhow!(
                "local llama.cpp server returned HTTP {}",
                resp.status()
            ));
        }
        let v: serde_json::Value = resp.json().context("invalid JSON from llama.cpp")?;
        let text = v["choices"][0]["message"]["content"]
            .as_str()
            .ok_or_else(|| anyhow!("llama.cpp response has no choices[0].message.content"))?;
        Ok(text.to_string())
    }

    /// Cheap liveness check: GET /health (llama-server) or /v1/models.
    pub fn is_reachable(&self) -> bool {
        let client = match reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(3))
            .build()
        {
            Ok(c) => c,
            Err(_) => return false,
        };
        client
            .get(format!("{}/health", self.base_url))
            .send()
            .map(|r| r.status().is_success())
            .unwrap_or(false)
            || client
                .get(format!("{}/v1/models", self.base_url))
                .send()
                .map(|r| r.status().is_success())
                .unwrap_or(false)
    }
}

/// Cloud backend provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloudProvider {
    OpenAi,
    OpenRouter,
    Gemini,
}

impl CloudProvider {
    pub fn from_name(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase().as_str() {
            "openai" => Some(CloudProvider::OpenAi),
            "openrouter" => Some(CloudProvider::OpenRouter),
            "gemini" => Some(CloudProvider::Gemini),
            _ => None,
        }
    }
}

/// Real HTTP completion against a cloud provider. `api_key` is used only for
/// this one request and is never stored or logged.
pub fn cloud_complete(
    provider: CloudProvider,
    api_key: &str,
    system: &str,
    user: &str,
    max_tokens: u32,
) -> Result<String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .context("failed to build HTTP client")?;
    match provider {
        CloudProvider::OpenAi | CloudProvider::OpenRouter => {
            let url = match provider {
                CloudProvider::OpenAi => "https://api.openai.com/v1/chat/completions",
                _ => "https://openrouter.ai/api/v1/chat/completions",
            };
            let model = match provider {
                CloudProvider::OpenAi => "gpt-4o-mini",
                _ => "openai/gpt-4o-mini",
            };
            let body = json!({
                "model": model,
                "messages": [
                    {"role": "system", "content": system},
                    {"role": "user", "content": user},
                ],
                "temperature": 0.2,
                "max_tokens": max_tokens,
            });
            let resp = client
                .post(url)
                .bearer_auth(api_key)
                .json(&body)
                .send()
                .context("cloud API request failed")?;
            if !resp.status().is_success() {
                return Err(anyhow!("cloud API returned HTTP {}", resp.status()));
            }
            let v: serde_json::Value = resp.json().context("invalid JSON from cloud API")?;
            v["choices"][0]["message"]["content"]
                .as_str()
                .map(|s| s.to_string())
                .ok_or_else(|| anyhow!("cloud API response has no content"))
        }
        CloudProvider::Gemini => {
            let url = format!(
                "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.0-flash:generateContent?key={}",
                api_key
            );
            let body = json!({
                "contents": [{"parts": [{"text": format!("{system}\n\n{user}")}]}],
                "generationConfig": {"temperature": 0.2, "maxOutputTokens": max_tokens},
            });
            let resp = client
                .post(url)
                .json(&body)
                .send()
                .context("Gemini API request failed")?;
            if !resp.status().is_success() {
                return Err(anyhow!("Gemini API returned HTTP {}", resp.status()));
            }
            let v: serde_json::Value = resp.json().context("invalid JSON from Gemini")?;
            v["candidates"][0]["content"]["parts"][0]["text"]
                .as_str()
                .map(|s| s.to_string())
                .ok_or_else(|| anyhow!("Gemini response has no text"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_command_uses_golden_flags() {
        let cmd = llama_server_command("/models/qwen.gguf", 2048, 8080);
        let joined = cmd.join(" ");
        assert!(joined.contains("-ctk q8_0"));
        assert!(joined.contains("-ctv q8_0"));
        assert!(joined.contains("--mmap"));
        assert!(joined.contains("-c 2048"));
    }

    #[test]
    fn grounded_prompt_forbids_outside_facts() {
        assert!(GROUNDED_SYSTEM_PROMPT.contains("strictly forbidden"));
    }

    #[test]
    fn unreachable_local_server_errors() {
        // Port 1 is guaranteed closed; the call must fail fast, not hang.
        let client = LlamaClient {
            base_url: "http://127.0.0.1:1".to_string(),
            timeout_secs: 5,
        };
        assert!(!client.is_reachable());
        assert!(client.complete("sys", "hi", 8).is_err());
    }
}
