use super::keyring_store::KeyringStore;
use super::memory::MemoryCoordinator;
use super::redaction::Redactor;

use genai::chat::{ChatMessage, ChatOptions, ChatRequest, ChatResponse, MessageContent};
use genai::resolver::{AuthData, AuthResolver};
use genai::{Client, ModelIden};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Mode of routing between Local LLM and Cloud LLM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoutingPolicyMode {
    /// Smart routing: Simple commands -> local; complex (code, letters, research) -> cloud;
    /// if offline or cloud errors -> auto-fallback to local.
    Auto,
    /// Always use local model (Ollama / llama.cpp).
    AlwaysLocal,
    /// Prefer cloud model, fallback to local on failure.
    AlwaysCloud,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelProfile {
    pub id: String,
    pub name: String,
    pub provider: String,
    pub model_id: String,
    pub is_local: bool,
    pub base_url: Option<String>,
    pub temperature: Option<f32>,
    pub max_tokens: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrainConfig {
    pub policy_mode: RoutingPolicyMode,
    pub local_model: String,
    pub cloud_provider: String,
    pub cloud_model: String,
    pub auto_fallback: bool,
    pub sanitize_cloud_requests: bool,
    pub complex_word_threshold: usize,
}

impl Default for BrainConfig {
    fn default() -> Self {
        Self {
            policy_mode: RoutingPolicyMode::Auto,
            local_model: "ollama::qwen2.5:3b".to_string(),
            cloud_provider: "openai".to_string(),
            cloud_model: "openai::gpt-4o-mini".to_string(),
            auto_fallback: true,
            sanitize_cloud_requests: true,
            complex_word_threshold: 25,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrainChatMessage {
    pub role: String, // "system", "user", "assistant"
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrainChatRequest {
    pub prompt: String,
    pub system_prompt: Option<String>,
    #[serde(default)]
    pub history: Vec<BrainChatMessage>,
    pub force_profile: Option<String>, // "local" | "cloud"
    pub temperature: Option<f32>,
    pub max_tokens: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrainChatResponse {
    pub content: String,
    pub provider_used: String,
    pub model_used: String,
    pub is_local: bool,
    pub sanitized_for_cloud: bool,
    pub duration_ms: u64,
    pub fallback_occurred: bool,
    pub fallback_reason: Option<String>,
}

/// The Brain Router orchestrating local and cloud LLM execution,
/// security redaction, and graceful fallback.
#[derive(Clone)]
pub struct BrainRouter {
    config: Arc<Mutex<BrainConfig>>,
    memory: MemoryCoordinator,
    genai_client: Client,
}

impl BrainRouter {
    pub fn new(memory: MemoryCoordinator) -> Self {
        let auth_resolver = AuthResolver::from_resolver_fn(|model_iden: ModelIden| {
            let provider = model_iden.adapter_kind.as_str();
            // Look up provider key securely from OS Keyring
            match KeyringStore::get_api_key(provider) {
                Ok(Some(key)) => Ok(Some(AuthData::from_single(key))),
                _ => {
                    // Also check standard environment variables as non-keyring secondary fallback
                    let env_key = match provider {
                        "openai" => std::env::var("OPENAI_API_KEY").ok(),
                        "anthropic" => std::env::var("ANTHROPIC_API_KEY").ok(),
                        "gemini" => std::env::var("GEMINI_API_KEY").ok(),
                        "groq" => std::env::var("GROQ_API_KEY").ok(),
                        "deepseek" => std::env::var("DEEPSEEK_API_KEY").ok(),
                        _ => None,
                    };
                    if let Some(k) = env_key {
                        Ok(Some(AuthData::from_single(k)))
                    } else {
                        Ok(None)
                    }
                }
            }
        });

        let genai_client = Client::builder()
            .with_auth_resolver(auth_resolver)
            .build();

        Self {
            config: Arc::new(Mutex::new(BrainConfig::default())),
            memory,
            genai_client,
        }
    }

    pub fn get_config(&self) -> BrainConfig {
        self.config.lock().unwrap().clone()
    }

    pub fn update_config(&self, new_cfg: BrainConfig) {
        let mut cfg = self.config.lock().unwrap();
        *cfg = new_cfg;
    }

    /// Fast connectivity check via TCP connection to public DNS with timeout.
    pub async fn is_online() -> bool {
        tokio::select! {
            res = tokio::net::TcpStream::connect("1.1.1.1:53") => res.is_ok(),
            _ = tokio::time::sleep(Duration::from_millis(1500)) => false,
        }
    }

    /// Determine whether a user prompt represents a complex task
    /// requiring cloud-tier reasoning vs a simple direct local command.
    pub fn is_complex_task(text: &str, threshold: usize) -> bool {
        let word_count = text.split_whitespace().count();
        if word_count >= threshold {
            return true;
        }

        let lower = text.to_lowercase();

        // Complex code / scripting markers
        let code_markers = [
            "напиши код", "напиши скрипт", "сделай функцию", "разработай",
            "write code", "implement", "script", "refactor", "debug this",
            "алгоритм", "создай класс", "напиши парсер",
        ];
        if code_markers.iter().any(|m| lower.contains(m)) {
            return true;
        }

        // Long text composition / letters / analysis
        let comp_markers = [
            "напиши письмо", "составь эссе", "напиши статью", "подробный отчет",
            "draft an email", "write an essay", "detailed report", "глубокий анализ",
            "исследуй тему", "research", "сравни преимущества и недостатки",
        ];
        if comp_markers.iter().any(|m| lower.contains(m)) {
            return true;
        }

        false
    }

    /// Resolve whether the given request should be routed to Cloud or Local.
    pub async fn decide_target(
        &self,
        req: &BrainChatRequest,
    ) -> (bool, Option<String>) {
        let cfg = self.get_config();

        // 1. Explicit override in request
        if let Some(ref forced) = req.force_profile {
            if forced == "local" {
                return (false, None);
            }
            if forced == "cloud" {
                return (true, None);
            }
        }

        // 2. Strict policy modes
        match cfg.policy_mode {
            RoutingPolicyMode::AlwaysLocal => return (false, None),
            RoutingPolicyMode::AlwaysCloud => {
                let online = Self::is_online().await;
                if !online {
                    return (false, Some("Offline: no internet connection".into()));
                }
                return (true, None);
            }
            RoutingPolicyMode::Auto => {
                // Smart auto-routing:
                // Check connectivity
                let online = Self::is_online().await;
                if !online {
                    return (false, Some("Offline: routed to local model".into()));
                }

                // Check cloud provider key availability
                if !KeyringStore::has_api_key(&cfg.cloud_provider) {
                    return (false, Some(format!("No API key for cloud provider '{}'", cfg.cloud_provider)));
                }

                // Check task complexity
                if Self::is_complex_task(&req.prompt, cfg.complex_word_threshold) {
                    return (true, None);
                }

                // Simple command -> local model
                (false, Some("Simple command: routed locally for zero latency".into()))
            }
        }
    }

    /// Execute a chat completion through the router with full fallback,
    /// redaction, and performance timing.
    pub async fn chat(&self, req: BrainChatRequest) -> Result<BrainChatResponse, String> {
        let start_time = Instant::now();
        let cfg = self.get_config();

        let (use_cloud, routing_reason) = self.decide_target(&req).await;

        if use_cloud {
            // Attempt Cloud generation
            match self.execute_cloud(&req, &cfg).await {
                Ok(mut resp) => {
                    resp.duration_ms = start_time.elapsed().as_millis() as u64;
                    Ok(resp)
                }
                Err(cloud_err) => {
                    if cfg.auto_fallback {
                        // Automatic fallback to local model!
                        let mut local_resp = self.execute_local(&req, &cfg).await
                            .map_err(|e| format!("Cloud failed ({}), local fallback also failed: {}", cloud_err, e))?;

                        local_resp.duration_ms = start_time.elapsed().as_millis() as u64;
                        local_resp.fallback_occurred = true;
                        local_resp.fallback_reason = Some(format!("Cloud error: {}", cloud_err));
                        Ok(local_resp)
                    } else {
                        Err(format!("Cloud execution failed: {}", cloud_err))
                    }
                }
            }
        } else {
            // Execute Local generation
            let mut resp = self.execute_local(&req, &cfg).await?;
            resp.duration_ms = start_time.elapsed().as_millis() as u64;
            if let Some(reason) = routing_reason {
                resp.fallback_reason = Some(reason);
            }
            Ok(resp)
        }
    }

    async fn execute_local(
        &self,
        req: &BrainChatRequest,
        cfg: &BrainConfig,
    ) -> Result<BrainChatResponse, String> {
        // Claim VRAM priority for Local LLM
        self.memory.request_llm_priority();

        let model_id = &cfg.local_model;
        let chat_req = Self::build_chat_request(req, false);

        let chat_options = ChatOptions::default()
            .with_temperature(req.temperature.unwrap_or(0.7) as f64);

        let exec_result = self.genai_client.exec_chat(model_id, chat_req, Some(&chat_options)).await;

        // Release VRAM priority
        self.memory.release_llm_priority();

        match exec_result {
            Ok(resp) => {
                let content = Self::extract_text_content(&resp);
                Ok(BrainChatResponse {
                    content,
                    provider_used: "local_ollama".into(),
                    model_used: model_id.clone(),
                    is_local: true,
                    sanitized_for_cloud: false,
                    duration_ms: 0,
                    fallback_occurred: false,
                    fallback_reason: None,
                })
            }
            Err(e) => Err(format!("Local LLM error (model '{}'): {}", model_id, e)),
        }
    }

    async fn execute_cloud(
        &self,
        req: &BrainChatRequest,
        cfg: &BrainConfig,
    ) -> Result<BrainChatResponse, String> {
        let model_id = &cfg.cloud_model;
        // Build chat request with cloud sanitization/redaction if enabled
        let chat_req = Self::build_chat_request(req, cfg.sanitize_cloud_requests);

        let chat_options = ChatOptions::default()
            .with_temperature(req.temperature.unwrap_or(0.7) as f64);

        let resp = self.genai_client.exec_chat(model_id, chat_req, Some(&chat_options)).await
            .map_err(|e| format!("Cloud LLM error (model '{}'): {}", model_id, e))?;

        let content = Self::extract_text_content(&resp);

        Ok(BrainChatResponse {
            content,
            provider_used: cfg.cloud_provider.clone(),
            model_used: model_id.clone(),
            is_local: false,
            sanitized_for_cloud: cfg.sanitize_cloud_requests,
            duration_ms: 0,
            fallback_occurred: false,
            fallback_reason: None,
        })
    }

    fn build_chat_request(req: &BrainChatRequest, sanitize: bool) -> ChatRequest {
        let mut messages = Vec::new();

        // 1. System prompt
        let sys_content = req.system_prompt.as_deref().unwrap_or(
            "You are J.A.R.V.I.S., an intelligent and concise tactical assistant. Address the user respectfully."
        );
        let sys_text = if sanitize { Redactor::sanitize(sys_content) } else { sys_content.to_string() };
        messages.push(ChatMessage::system(sys_text));

        // 2. History
        for msg in &req.history {
            let text = if sanitize { Redactor::sanitize(&msg.content) } else { msg.content.clone() };
            match msg.role.as_str() {
                "user" => messages.push(ChatMessage::user(text)),
                "assistant" => messages.push(ChatMessage::assistant(text)),
                "system" => messages.push(ChatMessage::system(text)),
                _ => messages.push(ChatMessage::user(text)),
            }
        }

        // 3. Current user prompt
        let user_prompt = if sanitize { Redactor::sanitize(&req.prompt) } else { req.prompt.clone() };
        messages.push(ChatMessage::user(user_prompt));

        ChatRequest::new(messages)
    }

    fn extract_text_content(resp: &ChatResponse) -> String {
        match &resp.content {
            Some(MessageContent::Text(t)) => t.clone(),
            Some(MessageContent::Parts(parts)) => {
                let mut buf = String::new();
                for p in parts {
                    if let genai::chat::ContentPart::Text(t) = p {
                        buf.push_str(t);
                    }
                }
                buf
            }
            _ => String::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_complex_task() {
        assert!(BrainRouter::is_complex_task("напиши скрипт на Python для бэкапа базы данных", 25));
        assert!(BrainRouter::is_complex_task("draft an email to the client apologizing for delay", 25));
        assert!(!BrainRouter::is_complex_task("открой калькулятор", 25));
        assert!(!BrainRouter::is_complex_task("сколько времени", 25));
        assert!(!BrainRouter::is_complex_task("mute volume", 25));
    }
}
