use serde::{Deserialize, Serialize};

const DEFAULT_DURATION_MS: u32 = 200;
const DEFAULT_STAGGER_PERCENT: u32 = 25;

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum MotionCharacter {
    Springy,
    Snappy,
    #[default]
    #[serde(other)]
    Calm,
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(default)]
pub struct MotionSettings {
    pub duration_ms: u32,
    pub character: MotionCharacter,
    pub stagger_percent: u32,
}

impl Default for MotionSettings {
    fn default() -> Self {
        Self {
            duration_ms: DEFAULT_DURATION_MS,
            character: MotionCharacter::Calm,
            stagger_percent: DEFAULT_STAGGER_PERCENT,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{MotionCharacter, MotionSettings};
    use crate::settings::Settings;

    #[test]
    fn old_configs_get_the_default_motion() {
        let upgraded: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(upgraded.motion, MotionSettings::default());
        let partial: MotionSettings = serde_json::from_str(r#"{"duration_ms":0}"#).unwrap();
        assert_eq!(
            partial,
            MotionSettings {
                duration_ms: 0,
                ..MotionSettings::default()
            }
        );
    }

    #[test]
    fn an_unknown_character_reads_as_calm() {
        let motion: MotionSettings = serde_json::from_str(r#"{"character":"bouncy"}"#).unwrap();
        assert_eq!(motion.character, MotionCharacter::Calm);
    }
}
