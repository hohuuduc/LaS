use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::library::{exclusive_lock, subdirectory, write_json};

const SETTINGS_FILE: &str = "settings.json";
const UI_LANGUAGE: &str = "ui_language";
const UI_THEME: &str = "ui_theme";
const ASSISTANT: &str = "assistant";
const ASSISTANT_PROFILES: &str = "assistant_profiles";
pub const OLLAMA_BASE_URL: &str = "http://127.0.0.1:11434/v1";
pub const MAX_INSTRUCTIONS_BYTES: usize = 32 * 1024;

#[derive(Clone)]
pub struct Settings {
    data: PathBuf,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum UiLanguage {
    #[default]
    Vi,
    En,
}

impl UiLanguage {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "vi" => Some(Self::Vi),
            "en" => Some(Self::En),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum UiTheme {
    Light,
    Dark,
    #[default]
    System,
}

impl UiTheme {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            "system" => Some(Self::System),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AssistantProvider {
    #[default]
    Compatible,
    Ollama,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub struct AssistantSettings {
    pub provider: AssistantProvider,
    pub base_url: String,
    pub model: String,
    pub instructions: String,
    pub auto_on_pause: bool,
}

#[derive(Deserialize, Serialize)]
pub struct AssistantProfileDraft {
    pub name: String,
    pub introduction: String,
}

impl AssistantProfileDraft {
    pub fn normalized(mut self) -> Option<Self> {
        self.name = self.name.trim().to_owned();
        self.introduction = self.introduction.trim().to_owned();
        (!self.name.is_empty()
            && self.name.chars().count() <= 80
            && !self.name.chars().any(char::is_control)
            && !self.introduction.is_empty()
            && self.introduction.len() <= MAX_INSTRUCTIONS_BYTES)
            .then_some(self)
    }
}

#[derive(Deserialize, Serialize)]
pub struct AssistantProfile {
    id: Uuid,
    #[serde(flatten)]
    details: AssistantProfileDraft,
}

impl AssistantSettings {
    pub fn base_url(&self) -> &str {
        match self.provider {
            AssistantProvider::Compatible => &self.base_url,
            AssistantProvider::Ollama => OLLAMA_BASE_URL,
        }
    }
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub struct StoredAssistant {
    #[serde(flatten)]
    pub settings: AssistantSettings,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub protected_api_key: Option<Vec<u8>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    compatible: Option<StoredCompatible>,
    #[serde(skip_serializing_if = "String::is_empty")]
    ollama_model: String,
}

#[derive(Default, Deserialize, Serialize)]
struct StoredCompatible {
    base_url: String,
    model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    protected_api_key: Option<Vec<u8>>,
}

impl StoredAssistant {
    pub fn public(&self) -> Value {
        let compatible = if self.settings.provider == AssistantProvider::Compatible {
            json!({
                "base_url": self.settings.base_url,
                "model": self.settings.model,
                "has_api_key": self.protected_api_key.is_some(),
            })
        } else if let Some(saved) = &self.compatible {
            json!({
                "base_url": saved.base_url,
                "model": saved.model,
                "has_api_key": saved.protected_api_key.is_some(),
            })
        } else {
            json!({"base_url": "", "model": "", "has_api_key": false})
        };
        let ollama_model = match self.settings.provider {
            AssistantProvider::Compatible => &self.ollama_model,
            AssistantProvider::Ollama => &self.settings.model,
        };
        json!({
            "provider": self.settings.provider,
            "base_url": self.settings.base_url(),
            "model": self.settings.model,
            "instructions": self.settings.instructions,
            "auto_on_pause": self.settings.auto_on_pause,
            "has_api_key": self.settings.provider == AssistantProvider::Compatible && self.protected_api_key.is_some(),
            "compatible": compatible,
            "ollama": {"model": ollama_model},
        })
    }

    fn into_compatible(self) -> Option<StoredCompatible> {
        match self.settings.provider {
            AssistantProvider::Compatible => Some(StoredCompatible {
                base_url: self.settings.base_url,
                model: self.settings.model,
                protected_api_key: self.protected_api_key,
            }),
            AssistantProvider::Ollama => self.compatible,
        }
    }

    pub fn compatible_key_for(self, base_url: &str) -> Option<Vec<u8>> {
        self.into_compatible()
            .filter(|saved| saved.base_url.trim().trim_end_matches('/') == base_url)
            .and_then(|saved| saved.protected_api_key)
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ReadSettings {
    ui_language: Value,
    ui_theme: Value,
    assistant: Value,
    assistant_profiles: Value,
}

impl Settings {
    pub fn open(portable_root: &Path) -> Result<Self> {
        Ok(Self {
            data: subdirectory(&portable_root.canonicalize()?, "data")?,
        })
    }

    pub fn public(&self) -> Result<Value> {
        let document = self.read()?;
        let assistant = Self::read_assistant(document.assistant);
        Ok(json!({
            "ui_language": document.ui_language.as_str().and_then(UiLanguage::parse).unwrap_or_default(),
            "ui_theme": document.ui_theme.as_str().and_then(UiTheme::parse).unwrap_or_default(),
            "assistant": assistant.public(),
            "assistant_profiles": Self::read_profiles(document.assistant_profiles, &assistant),
        }))
    }

    pub fn assistant(&self) -> Result<StoredAssistant> {
        Ok(Self::read_assistant(self.read()?.assistant))
    }

    pub fn assistant_for_analysis(
        &self,
        profile_id: Option<Uuid>,
    ) -> Result<Option<StoredAssistant>> {
        let document = self.read()?;
        let mut assistant = Self::read_assistant(document.assistant);
        if let Some(id) = profile_id {
            let profile = Self::read_profiles(document.assistant_profiles, &assistant)
                .into_iter()
                .find(|profile| profile.id == id);
            let Some(profile) = profile else {
                return Ok(None);
            };
            assistant.settings.instructions = profile.details.introduction;
        }
        Ok(Some(assistant))
    }

    pub fn save_assistant_profile(
        &self,
        id: Uuid,
        details: AssistantProfileDraft,
    ) -> Result<Value> {
        self.update(|document| {
            let assistant =
                Self::read_assistant(document.get(ASSISTANT).cloned().unwrap_or_default());
            let mut profiles = Self::read_profiles(
                document.remove(ASSISTANT_PROFILES).unwrap_or_default(),
                &assistant,
            );
            let profile = AssistantProfile { id, details };
            if let Some(existing) = profiles.iter_mut().find(|existing| existing.id == id) {
                *existing = profile;
            } else {
                profiles.push(profile);
            }
            let value = json!(profiles);
            document.insert(ASSISTANT_PROFILES.into(), value.clone());
            value
        })
    }

    fn read_profiles(value: Value, assistant: &StoredAssistant) -> Vec<AssistantProfile> {
        if let Ok(profiles) = serde_json::from_value(value) {
            return profiles;
        }
        let introduction = assistant.settings.instructions.trim();
        if introduction.is_empty() {
            return Vec::new();
        }
        // Keep the legacy instructions editable as a profile with a stable ID.
        vec![AssistantProfile {
            id: Uuid::nil(),
            details: AssistantProfileDraft {
                name: String::new(),
                introduction: introduction.to_owned(),
            },
        }]
    }

    fn read(&self) -> Result<ReadSettings> {
        Ok(self
            .document()?
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default())
    }

    fn read_assistant(value: Value) -> StoredAssistant {
        serde_json::from_value(value).unwrap_or_default()
    }

    pub fn set_ui_language(&self, language: UiLanguage) -> Result<UiLanguage> {
        self.update(|document| {
            document.insert(UI_LANGUAGE.into(), json!(language));
            language
        })
    }

    pub fn set_ui_theme(&self, theme: UiTheme) -> Result<UiTheme> {
        self.update(|document| {
            document.insert(UI_THEME.into(), json!(theme));
            theme
        })
    }

    pub fn set_assistant(
        &self,
        settings: AssistantSettings,
        api_key_update: Option<Option<Vec<u8>>>,
    ) -> Result<Value> {
        self.update(|document| {
            let previous = Self::read_assistant(document.remove(ASSISTANT).unwrap_or_default());
            let assistant = match settings.provider {
                AssistantProvider::Ollama => StoredAssistant {
                    settings,
                    protected_api_key: None,
                    compatible: previous.into_compatible(),
                    ollama_model: String::new(),
                },
                AssistantProvider::Compatible => {
                    let ollama_model = match previous.settings.provider {
                        AssistantProvider::Compatible => previous.ollama_model.clone(),
                        AssistantProvider::Ollama => previous.settings.model.clone(),
                    };
                    let protected_api_key = api_key_update
                        .unwrap_or_else(|| previous.compatible_key_for(&settings.base_url));
                    StoredAssistant {
                        settings,
                        protected_api_key,
                        compatible: None,
                        ollama_model,
                    }
                }
            };
            document.insert(ASSISTANT.into(), json!(assistant));
            assistant.public()
        })
    }

    fn update<T>(&self, edit: impl FnOnce(&mut Map<String, Value>) -> T) -> Result<T> {
        // Desktop and browser servers can share the same portable data directory.
        let _guard = exclusive_lock(&self.data.join("settings.lock"))?;
        let mut document = match self.document()? {
            Some(bytes) => serde_json::from_slice::<Map<String, Value>>(&bytes)
                .context("Parse settings.json")?,
            None => Map::new(),
        };
        let result = edit(&mut document);
        write_json(&self.data, SETTINGS_FILE, &document)?;
        Ok(result)
    }

    fn document(&self) -> Result<Option<Vec<u8>>> {
        let path = self.data.join(SETTINGS_FILE);
        match fs::symlink_metadata(&path) {
            Ok(metadata) => ensure!(metadata.is_file(), "settings.json must be a regular file"),
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error).context("Inspect settings.json"),
        }
        Ok(Some(fs::read(path).context("Read settings.json")?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_persists_while_preserving_other_keys() {
        let portable = tempfile::tempdir().unwrap();
        let settings = Settings::open(portable.path()).unwrap();
        let path = settings.data.join(SETTINGS_FILE);
        assert_eq!(settings.public().unwrap()["ui_language"], "vi");
        assert!(!path.exists());

        fs::write(&path, br#"{"ui_language":"fr","example":{"enabled":true}}"#).unwrap();
        assert_eq!(settings.public().unwrap()["ui_language"], "vi");
        settings.set_ui_language(UiLanguage::En).unwrap();
        let reopened = Settings::open(portable.path()).unwrap();
        assert_eq!(reopened.public().unwrap()["ui_language"], "en");
        assert_eq!(
            serde_json::from_slice::<Value>(&fs::read(&path).unwrap()).unwrap(),
            json!({ "ui_language": "en", "example": { "enabled": true } }),
        );
        reopened.set_ui_language(UiLanguage::Vi).unwrap();
        assert_eq!(settings.public().unwrap()["ui_language"], "vi");
    }

    #[test]
    fn malformed_settings_fall_back_without_overwriting_the_document() {
        let portable = tempfile::tempdir().unwrap();
        let settings = Settings::open(portable.path()).unwrap();
        let path = settings.data.join(SETTINGS_FILE);
        fs::write(&path, b"invalid settings").unwrap();
        assert_eq!(settings.public().unwrap()["ui_language"], "vi");
        assert!(settings.set_ui_language(UiLanguage::En).is_err());
        assert_eq!(fs::read(path).unwrap(), b"invalid settings");
    }

    #[test]
    fn assistant_profiles_keep_legacy_instructions_and_route_analysis_by_id() {
        let portable = tempfile::tempdir().unwrap();
        let settings = Settings::open(portable.path()).unwrap();
        fs::write(
            settings.data.join(SETTINGS_FILE),
            br#"{"assistant":{"model":"saved-model","instructions":"Legacy directions"}} "#,
        )
        .unwrap();
        let legacy = Uuid::nil();
        let new = Uuid::new_v4();
        let draft = |name: &str, introduction: &str| {
            AssistantProfileDraft {
                name: name.into(),
                introduction: introduction.into(),
            }
            .normalized()
            .unwrap()
        };
        settings
            .save_assistant_profile(new, draft(" New assistant ", " New directions "))
            .unwrap();
        settings
            .save_assistant_profile(new, draft("Edited assistant", "Edited directions"))
            .unwrap();
        let reopened = Settings::open(portable.path()).unwrap();
        assert_eq!(
            reopened.public().unwrap()["assistant_profiles"],
            json!([
                {"id": legacy, "name": "", "introduction": "Legacy directions"},
                {"id": new, "name": "Edited assistant", "introduction": "Edited directions"}
            ])
        );
        let selected = reopened.assistant_for_analysis(Some(new)).unwrap().unwrap();
        assert_eq!(selected.settings.instructions, "Edited directions");
        assert_eq!(selected.settings.model, "saved-model");
        let legacy = reopened
            .assistant_for_analysis(Some(legacy))
            .unwrap()
            .unwrap();
        assert_eq!(legacy.settings.instructions, "Legacy directions");
        assert!(
            reopened
                .assistant_for_analysis(Some(Uuid::new_v4()))
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn assistant_key_is_private_and_bound_to_provider() {
        let portable = tempfile::tempdir().unwrap();
        let settings = Settings::open(portable.path()).unwrap();
        assert_eq!(settings.public().unwrap()["ui_theme"], "system");
        let config = || AssistantSettings {
            base_url: "https://example.com/v1".into(),
            ..Default::default()
        };
        settings
            .set_assistant(config(), Some(Some(vec![1, 2, 3])))
            .unwrap();
        let public = settings.public().unwrap();
        assert_eq!(public["assistant"]["has_api_key"], true);
        assert!(public["assistant"].get("protected_api_key").is_none());
        settings.set_assistant(config(), None).unwrap();
        assert_eq!(
            settings.assistant().unwrap().protected_api_key,
            Some(vec![1, 2, 3])
        );
        settings
            .set_assistant(
                AssistantSettings {
                    base_url: "https://other.example/v1".into(),
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        assert!(settings.assistant().unwrap().protected_api_key.is_none());
        settings
            .set_assistant(config(), Some(Some(vec![4])))
            .unwrap();
        settings.set_assistant(config(), Some(None)).unwrap();
        assert!(settings.assistant().unwrap().protected_api_key.is_none());
    }

    #[test]
    fn assistant_provider_defaults_for_old_settings_and_persists_ollama() {
        let portable = tempfile::tempdir().unwrap();
        let settings = Settings::open(portable.path()).unwrap();
        fs::write(
            settings.data.join(SETTINGS_FILE),
            br#"{"assistant":{"base_url":"https://example.com/v1","model":"old"}}"#,
        )
        .unwrap();
        assert_eq!(
            settings.public().unwrap()["assistant"]["provider"],
            "compatible"
        );
        assert_eq!(settings.assistant().unwrap().settings.model, "old");
        settings
            .set_assistant(
                AssistantSettings {
                    base_url: "https://example.com/v1".into(),
                    model: "old".into(),
                    ..Default::default()
                },
                Some(Some(vec![2])),
            )
            .unwrap();

        settings
            .set_assistant(
                AssistantSettings {
                    provider: AssistantProvider::Ollama,
                    model: "qwen:latest".into(),
                    ..Default::default()
                },
                Some(Some(vec![1])),
            )
            .unwrap();
        let reopened = Settings::open(portable.path()).unwrap();
        let assistant = reopened.public().unwrap()["assistant"].clone();
        assert_eq!(assistant["provider"], "ollama");
        assert_eq!(assistant["base_url"], OLLAMA_BASE_URL);
        assert_eq!(assistant["model"], "qwen:latest");
        assert_eq!(assistant["has_api_key"], false);
        assert!(reopened.assistant().unwrap().protected_api_key.is_none());
        assert_eq!(
            assistant["compatible"],
            json!({"base_url":"https://example.com/v1","model":"old","has_api_key":true}),
        );
        assert_eq!(
            reopened
                .assistant()
                .unwrap()
                .compatible_key_for("https://example.com/v1"),
            Some(vec![2]),
        );
        assert!(
            reopened
                .assistant()
                .unwrap()
                .compatible_key_for("https://other.example/v1")
                .is_none()
        );

        let restored = reopened
            .set_assistant(
                AssistantSettings {
                    base_url: "https://example.com/v1".into(),
                    model: "old".into(),
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        assert_eq!(restored["has_api_key"], true);
        assert_eq!(restored["ollama"]["model"], "qwen:latest");
    }
}
