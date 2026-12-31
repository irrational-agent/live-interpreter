//! The two API keys: where they are kept, how the window saves them, and whether they work.
//! They live in `.env.local` in the program's folder, as `NAME=value` lines.

use crate::settings::home_dir;
use crate::translate::{API_VERSION, api_base_url};
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    ElevenLabs,
    Claude,
}

impl Service {
    pub const ALL: [Service; 2] = [Service::ElevenLabs, Service::Claude];

    pub fn variable(self) -> &'static str {
        match self {
            Service::ElevenLabs => "ELEVENLABS_API_KEY",
            Service::Claude => "ANTHROPIC_API_KEY",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Service::ElevenLabs => "Ключ ElevenLabs",
            Service::Claude => "Ключ Claude API",
        }
    }

    /// The page where the key is created.
    pub fn page(self) -> &'static str {
        match self {
            Service::ElevenLabs => "https://elevenlabs.io/app/settings/api-keys",
            Service::Claude => "https://platform.claude.com/settings/keys",
        }
    }

    fn prefix(self) -> &'static str {
        match self {
            Service::ElevenLabs => "sk_",
            Service::Claude => "sk-ant-",
        }
    }
}

fn file() -> PathBuf {
    home_dir().join(".env.local")
}

pub fn read_from(path: &Path, name: &str) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    // Notepad can put a byte order mark in front of the first name.
    dotenvy::from_read_iter(text.trim_start_matches('\u{feff}').as_bytes())
        .filter_map(|line| line.ok())
        .find(|(key, value)| key == name && !value.trim().is_empty())
        .map(|(_, value)| value)
}

/// The saved key. The file wins over the environment, so a key changed in the window takes effect
/// at once; the environment is for running without a file.
pub fn get(service: Service) -> Option<String> {
    read_from(&file(), service.variable())
        .or_else(|| std::env::var(service.variable()).ok().filter(|v| !v.trim().is_empty()))
}

/// Trims pasted text and refuses what cannot be a key of this service.
pub fn clean(service: Service, pasted: &str) -> Result<String> {
    let key = pasted.trim();
    ensure!(!key.is_empty(), "Поле порожнє");
    ensure!(
        key.starts_with(service.prefix()) && key.chars().all(|c| c.is_ascii_graphic()),
        "Це не схоже на ключ: він має починатися з {}",
        service.prefix()
    );
    Ok(key.to_string())
}

fn save_to(path: &Path, name: &str, key: &str) -> Result<()> {
    let old = std::fs::read_to_string(path).unwrap_or_default();
    let mut lines: Vec<&str> = old
        .trim_start_matches('\u{feff}')
        .lines()
        .filter(|line| line.split_once('=').is_none_or(|(key, _)| key.trim() != name))
        .collect();
    let new = format!("{name}={key}");
    lines.push(&new);
    std::fs::write(path, lines.join("\n") + "\n").with_context(|| format!("Не вдалося записати {}", path.display()))
}

/// Asks the service whether it accepts the key, and saves the key only if it does, so a wrong key
/// never replaces a working one. The requests are free.
pub async fn check_and_save(service: Service, key: &str) -> Result<()> {
    let http = crate::engine::http_client()?;
    let request = match service {
        // The voice list, because the program needs it anyway.
        Service::ElevenLabs => http.get("https://api.elevenlabs.io/v2/voices?page_size=1").header("xi-api-key", key),
        Service::Claude => http
            .get(format!("{}/v1/models?limit=1", api_base_url()))
            .header("x-api-key", key)
            .header("anthropic-version", API_VERSION),
    };
    let response = request.send().await.map_err(|_| anyhow::anyhow!("Немає зв'язку з сервісом. Спробуй ще раз"))?;
    let status = response.status();
    if !status.is_success() {
        bail!(refusal(status.as_u16(), &response.text().await.unwrap_or_default()));
    }
    save_to(&file(), service.variable(), key)
}

/// Explains a refusal. A key can be valid and still lack a permission, which only the service's
/// own message tells.
fn refusal(status: u16, body: &str) -> String {
    let v: Value = serde_json::from_str(body).unwrap_or_default();
    let message = v["detail"]["message"].as_str().or(v["error"]["message"].as_str()).unwrap_or(body);
    if message.contains("permission") {
        format!("Ключу бракує дозволу: {message}")
    } else if status == 401 || message.to_lowercase().contains("key is invalid") {
        "Сервіс не приймає цей ключ. Перевір, чи скопійовано його повністю".into()
    } else {
        format!("Сервіс відповів помилкою {status}: {message}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_what_is_not_a_key() {
        assert_eq!(clean(Service::ElevenLabs, "  sk_abc123\r\n").unwrap(), "sk_abc123");
        assert!(clean(Service::ElevenLabs, "sk-ant-api03-abc").is_err());
        assert!(clean(Service::Claude, "sk_abc123").is_err());
        assert!(clean(Service::Claude, "sk-ant-abc\nOTHER=1").is_err());
        assert!(clean(Service::Claude, "   ").is_err());
    }

    #[test]
    fn saving_keeps_the_other_lines() {
        let path = std::env::temp_dir().join("li-keys-test.env");
        std::fs::write(&path, "\u{feff}ELEVENLABS_API_KEY=sk_old\r\n# note\r\nOTHER=1\r\n").unwrap();
        assert_eq!(read_from(&path, "ELEVENLABS_API_KEY").as_deref(), Some("sk_old"));
        save_to(&path, "ELEVENLABS_API_KEY", "sk_new").unwrap();
        save_to(&path, "ANTHROPIC_API_KEY", "sk-ant-x").unwrap();
        assert_eq!(read_from(&path, "ELEVENLABS_API_KEY").as_deref(), Some("sk_new"));
        assert_eq!(read_from(&path, "ANTHROPIC_API_KEY").as_deref(), Some("sk-ant-x"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "# note\nOTHER=1\nELEVENLABS_API_KEY=sk_new\nANTHROPIC_API_KEY=sk-ant-x\n");
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn refusals_are_explained() {
        assert!(refusal(401, r#"{"detail":{"status":"invalid_api_key","message":"Invalid API key"}}"#).contains("не приймає"));
        // ElevenLabs answers 400 to a key it does not know.
        assert!(refusal(400, r#"{"detail":{"message":"API key is invalid."}}"#).contains("не приймає"));
        let limited = r#"{"detail":{"status":"missing_permissions","message":"The API key is missing the permission voices_read"}}"#;
        assert!(refusal(401, limited).contains("voices_read"));
        assert!(refusal(529, r#"{"error":{"message":"Overloaded"}}"#).contains("529: Overloaded"));
    }
}
