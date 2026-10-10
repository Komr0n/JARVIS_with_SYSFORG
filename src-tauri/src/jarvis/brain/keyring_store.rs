use keyring::Entry;

const SERVICE_NAME: &str = "com.jarvis.sysforge";

/// Keyring storage manager for securely storing LLM provider API keys
/// directly in the host OS credential manager (Windows Credential Manager / Keychain / SecretService).
pub struct KeyringStore;

impl KeyringStore {
    fn normalize_provider(provider: &str) -> String {
        provider.trim().to_lowercase()
    }

    /// Retrieve an API key from OS keyring for the specified provider.
    pub fn get_api_key(provider: &str) -> Result<Option<String>, String> {
        let p = Self::normalize_provider(provider);
        let entry = Entry::new(SERVICE_NAME, &p)
            .map_err(|e| format!("Failed to create keyring entry for '{}': {}", p, e))?;

        match entry.get_password() {
            Ok(key) => {
                if key.trim().is_empty() {
                    Ok(None)
                } else {
                    Ok(Some(key))
                }
            }
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(format!("Keyring read error for '{}': {}", p, e)),
        }
    }

    /// Store an API key into OS keyring for the specified provider.
    pub fn set_api_key(provider: &str, api_key: &str) -> Result<(), String> {
        let p = Self::normalize_provider(provider);
        let key = api_key.trim();
        if key.is_empty() {
            return Self::delete_api_key(&p);
        }

        let entry = Entry::new(SERVICE_NAME, &p)
            .map_err(|e| format!("Failed to create keyring entry for '{}': {}", p, e))?;

        entry
            .set_password(key)
            .map_err(|e| format!("Failed to save secret to OS keyring for '{}': {}", p, e))
    }

    /// Delete an API key from OS keyring for the specified provider.
    pub fn delete_api_key(provider: &str) -> Result<(), String> {
        let p = Self::normalize_provider(provider);
        let entry = Entry::new(SERVICE_NAME, &p)
            .map_err(|e| format!("Failed to create keyring entry for '{}': {}", p, e))?;

        match entry.delete_credential() {
            Ok(_) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(format!("Failed to delete secret from OS keyring for '{}': {}", p, e)),
        }
    }

    /// Check whether an API key exists in OS keyring for the given provider.
    pub fn has_api_key(provider: &str) -> bool {
        match Self::get_api_key(provider) {
            Ok(Some(_)) => true,
            _ => false,
        }
    }

    /// Return list of recognized providers that currently have an API key stored.
    pub fn list_configured_providers() -> Vec<String> {
        let common = ["openai", "anthropic", "gemini", "groq", "deepseek", "cohere", "openrouter"];
        common
            .into_iter()
            .filter(|p| Self::has_api_key(p))
            .map(|p| p.to_string())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_provider() {
        assert_eq!(KeyringStore::normalize_provider(" OpenAi "), "openai");
        assert_eq!(KeyringStore::normalize_provider("GEMINI"), "gemini");
    }
}
