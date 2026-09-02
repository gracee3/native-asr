//! Versioned, data-driven Tromso annotation profile.
//!
//! The rules live in a checked-in JSON data file (`tui/profiles/tromso-v1.json`),
//! embedded at compile time via `include_str!`. The same fallible parser is used
//! for the shipped profile and for any external data. Parse and validation
//! failures are returned as error lists, never panics. A profile load failure
//! becomes a visible app failure; there is no silent fallback.

use serde::Deserialize;
use std::collections::BTreeSet;

/// Schema version of the profile. Bump when the shape changes.
pub const PROFILE_SCHEMA_VERSION: u32 = 1;

/// The embedded shipped profile bytes.
const EMBEDDED_PROFILE: &str = include_str!("../profiles/tromso-v1.json");

/// Source metadata for provenance.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct ProfileSource {
    pub name: String,
    pub revision: String,
    pub scope: String,
}

/// A fixed sound-event tag from the guide.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct SoundTag {
    pub name: String,
    pub description: String,
}

/// A backchannel normalization: canonical spelling per the guide.
///
/// `aliases` are non-authoritative, local heuristic tokens that the rule
/// engine may match (whole-token only) to *suggest* the canonical form.
/// The guide supplies the canonical outputs; it does not supply an
/// exhaustive recognition map, so aliases are profile metadata, not rules.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct Backchannel {
    pub canonical: String,
    pub description: String,
    /// Non-authoritative whole-token aliases for suggestion matching.
    #[serde(default)]
    pub aliases: Vec<String>,
}

/// A prohibited placeholder that must never appear in a transcript.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct ProhibitedPlaceholder {
    pub text: String,
    pub instead: String,
}

/// The complete Tromso annotation profile.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct Profile {
    pub schema_version: u32,
    pub source: ProfileSource,
    pub roles: Vec<String>,
    pub sound_tags: Vec<SoundTag>,
    /// The parameterized `[other: description]` tag name.
    pub other_tag: String,
    pub backchannels: Vec<Backchannel>,
    pub prohibited_placeholders: Vec<ProhibitedPlaceholder>,
    pub speaker_prefix: String,
    pub unknown_speaker: String,
    /// Punctuation allowed in spoken form (apostrophes, hyphens, question
    /// marks, and any additional characters). The spelled-letter period
    /// exception is handled separately by the rule engine.
    pub spoken_punctuation: Vec<char>,
    pub spoken_numbers_spelled: bool,
    pub written_codes_digit: bool,
    pub written_small_numbers_spelled: bool,
    /// The cutoff marker for interrupted words (e.g. "but-").
    pub cutoff_marker: String,
    /// The uncertainty delimiter pair (e.g. "((" and "))").
    pub uncertainty_open: String,
    pub uncertainty_close: String,
    /// Written-form locale (e.g. "en-US").
    pub written_locale: String,
    /// Approximate sound boundary in milliseconds for tagging.
    pub sound_boundary_ms: u64,
    /// Spoken punctuation exceptions: characters allowed in spoken form
    /// beyond apostrophes, hyphens, and question marks.
    pub spoken_punctuation_exceptions: Vec<char>,
}

impl Profile {
    /// Parse and validate a profile from JSON bytes.
    pub fn parse(data: &[u8]) -> Result<Self, Vec<String>> {
        let profile: Profile =
            serde_json::from_slice(data).map_err(|e| vec![format!("invalid profile JSON: {e}")])?;
        profile.validate()?;
        Ok(profile)
    }

    /// Load the embedded shipped profile. Failure is a hard error.
    pub fn load_default() -> Result<Self, Vec<String>> {
        Self::parse(EMBEDDED_PROFILE.as_bytes())
    }

    /// Structural validation. Returns a list of errors.
    fn validate(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        if self.schema_version != PROFILE_SCHEMA_VERSION {
            errors.push(format!(
                "unsupported schema_version {} (expected {PROFILE_SCHEMA_VERSION})",
                self.schema_version
            ));
        }
        // Source provenance fields must be trimmed nonempty.
        if self.source.name.trim().is_empty() {
            errors.push("source.name must not be empty".to_owned());
        }
        if self.source.revision.trim().is_empty() {
            errors.push("source.revision must not be empty".to_owned());
        }
        if self.source.scope.trim().is_empty() {
            errors.push("source.scope must not be empty".to_owned());
        }
        // New required fields must be trimmed nonempty.
        if self.cutoff_marker.trim().is_empty() {
            errors.push("cutoff_marker must not be empty".to_owned());
        }
        if self.uncertainty_open.trim().is_empty() {
            errors.push("uncertainty_open must not be empty".to_owned());
        }
        if self.uncertainty_close.trim().is_empty() {
            errors.push("uncertainty_close must not be empty".to_owned());
        }
        if self.written_locale.trim().is_empty() {
            errors.push("written_locale must not be empty".to_owned());
        }
        if self.sound_boundary_ms != 200 {
            errors.push(format!(
                "sound_boundary_ms must be 200, got {}",
                self.sound_boundary_ms
            ));
        }
        if self.roles.is_empty() {
            errors.push("roles must not be empty".to_owned());
        }
        if self.sound_tags.is_empty() {
            errors.push("sound_tags must not be empty".to_owned());
        }
        if self.other_tag.trim().is_empty() {
            errors.push("other_tag must not be empty".to_owned());
        }
        if self.backchannels.is_empty() {
            errors.push("backchannels must not be empty".to_owned());
        }
        if self.prohibited_placeholders.is_empty() {
            errors.push("prohibited_placeholders must not be empty".to_owned());
        }
        if self.speaker_prefix.trim().is_empty() {
            errors.push("speaker_prefix must not be empty".to_owned());
        }
        if self.unknown_speaker.trim().is_empty() {
            errors.push("unknown_speaker must not be empty".to_owned());
        }
        let role_set: std::collections::BTreeSet<&str> =
            self.roles.iter().map(String::as_str).collect();
        if role_set.len() != self.roles.len() {
            errors.push("duplicate role names".to_owned());
        }
        let tag_set: std::collections::BTreeSet<&str> =
            self.sound_tags.iter().map(|t| t.name.as_str()).collect();
        if tag_set.len() != self.sound_tags.len() {
            errors.push("duplicate sound tag names".to_owned());
        }
        if tag_set.contains(self.other_tag.as_str()) {
            errors.push("other_tag collides with a fixed sound tag".to_owned());
        }
        // Exact counts per the Tromso guide.
        if self.roles.len() != 6 {
            errors.push(format!(
                "roles must have exactly 6 entries, got {}",
                self.roles.len()
            ));
        }
        if self.sound_tags.len() != 10 {
            errors.push(format!(
                "sound_tags must have exactly 10 entries, got {}",
                self.sound_tags.len()
            ));
        }
        if self.backchannels.len() != 9 {
            errors.push(format!(
                "backchannels must have exactly 9 canonical entries, got {}",
                self.backchannels.len()
            ));
        }
        // Exact sets per the Tromso guide: the profile must carry the
        // guide's exact vocabulary, not just the right count.
        let expected_roles: BTreeSet<&str> = [
            "officer",
            "radio",
            "medic",
            "firefighter",
            "civilian",
            "role_unknown",
        ]
        .iter()
        .copied()
        .collect();
        let actual_roles: BTreeSet<&str> = self.roles.iter().map(String::as_str).collect();
        if actual_roles != expected_roles {
            errors.push("roles do not match the guide's exact six roles".to_owned());
        }
        let expected_tags: BTreeSet<&str> = [
            "gunshot",
            "siren",
            "radio",
            "beeps",
            "wind",
            "traffic",
            "door",
            "dog_barking",
            "scream",
            "taser_deployment",
        ]
        .iter()
        .copied()
        .collect();
        let actual_tags: BTreeSet<&str> = self.sound_tags.iter().map(|t| t.name.as_str()).collect();
        if actual_tags != expected_tags {
            errors.push("sound_tags do not match the guide's exact ten tags".to_owned());
        }
        let expected_backchannels: BTreeSet<&str> = [
            "mhm", "uh-huh", "hmm", "uh", "um", "mm-mm", "nuh-uh", "oh", "ooh",
        ]
        .iter()
        .copied()
        .collect();
        let actual_backchannels: BTreeSet<&str> = self
            .backchannels
            .iter()
            .map(|b| b.canonical.as_str())
            .collect();
        if actual_backchannels != expected_backchannels {
            errors.push("backchannels do not match the guide's exact nine canonicals".to_owned());
        }
        // Trimmed nonempty descriptions for sound tags and backchannels.
        for tag in &self.sound_tags {
            if tag.description.trim().is_empty() {
                errors.push(format!("sound tag '{}' has an empty description", tag.name));
            }
        }
        for bc in &self.backchannels {
            if bc.description.trim().is_empty() {
                errors.push(format!(
                    "backchannel '{}' has an empty description",
                    bc.canonical
                ));
            }
        }
        // Backchannel canonicals must be unique; aliases must be
        // non-empty and must not collide with another canonical.
        let canon_set: std::collections::BTreeSet<&str> = self
            .backchannels
            .iter()
            .map(|b| b.canonical.as_str())
            .collect();
        if canon_set.len() != self.backchannels.len() {
            errors.push("duplicate backchannel canonicals".to_owned());
        }
        for bc in &self.backchannels {
            for alias in &bc.aliases {
                if alias.is_empty() {
                    errors.push(format!("backchannel '{}' has an empty alias", bc.canonical));
                }
                if canon_set.contains(alias.as_str()) && alias != &bc.canonical {
                    errors.push(format!(
                        "backchannel alias '{}' collides with another canonical",
                        alias
                    ));
                }
            }
        }
        // Alias uniqueness: no alias may appear in more than one backchannel.
        let mut alias_owners: std::collections::BTreeMap<&str, &str> =
            std::collections::BTreeMap::new();
        for bc in &self.backchannels {
            for alias in &bc.aliases {
                if let Some(owner) = alias_owners.get(alias.as_str()) {
                    if owner != &bc.canonical {
                        errors.push(format!(
                            "backchannel alias '{}' is shared by '{}' and '{}'",
                            alias, owner, bc.canonical
                        ));
                    }
                } else {
                    alias_owners.insert(alias.as_str(), &bc.canonical);
                }
            }
        }
        // Case-insensitive alias uniqueness: no two aliases (across all
        // backchannels) may be equal when lowercased.
        let mut lower_alias_owners: std::collections::BTreeMap<String, &str> =
            std::collections::BTreeMap::new();
        for bc in &self.backchannels {
            for alias in &bc.aliases {
                let key = alias.to_lowercase();
                if let Some(owner) = lower_alias_owners.get(&key) {
                    if *owner != bc.canonical {
                        errors.push(format!(
                            "backchannel alias '{}' (case-insensitive) is shared by '{}' and '{}'",
                            alias, owner, bc.canonical
                        ));
                    }
                } else {
                    lower_alias_owners.insert(key, &bc.canonical);
                }
            }
        }
        // Trimmed fields: names, canonicals, and aliases must equal their
        // trimmed form (no leading/trailing whitespace).
        for role in &self.roles {
            if role != role.trim() {
                errors.push(format!(
                    "role '{}' has leading or trailing whitespace",
                    role
                ));
            }
        }
        for tag in &self.sound_tags {
            if tag.name != tag.name.trim() {
                errors.push(format!(
                    "sound tag '{}' has leading or trailing whitespace",
                    tag.name
                ));
            }
        }
        for bc in &self.backchannels {
            if bc.canonical != bc.canonical.trim() {
                errors.push(format!(
                    "backchannel '{}' has leading or trailing whitespace",
                    bc.canonical
                ));
            }
            for alias in &bc.aliases {
                if alias != alias.trim() {
                    errors.push(format!(
                        "backchannel '{}' alias '{}' has leading or trailing whitespace",
                        bc.canonical, alias
                    ));
                }
            }
        }
        // Trimmed fields: other_tag, speaker fields, delimiters, locale.
        if self.other_tag != self.other_tag.trim() {
            errors.push(format!(
                "other_tag '{}' has leading or trailing whitespace",
                self.other_tag
            ));
        }
        if self.speaker_prefix != self.speaker_prefix.trim() {
            errors.push(format!(
                "speaker_prefix '{}' has leading or trailing whitespace",
                self.speaker_prefix
            ));
        }
        if self.unknown_speaker != self.unknown_speaker.trim() {
            errors.push(format!(
                "unknown_speaker '{}' has leading or trailing whitespace",
                self.unknown_speaker
            ));
        }
        if self.cutoff_marker != self.cutoff_marker.trim() {
            errors.push(format!(
                "cutoff_marker '{}' has leading or trailing whitespace",
                self.cutoff_marker
            ));
        }
        if self.uncertainty_open != self.uncertainty_open.trim() {
            errors.push(format!(
                "uncertainty_open '{}' has leading or trailing whitespace",
                self.uncertainty_open
            ));
        }
        if self.uncertainty_close != self.uncertainty_close.trim() {
            errors.push(format!(
                "uncertainty_close '{}' has leading or trailing whitespace",
                self.uncertainty_close
            ));
        }
        if self.written_locale != self.written_locale.trim() {
            errors.push(format!(
                "written_locale '{}' has leading or trailing whitespace",
                self.written_locale
            ));
        }
        // Source provenance fields must equal their trimmed form.
        if self.source.name != self.source.name.trim() {
            errors.push(format!(
                "source.name '{}' has leading or trailing whitespace",
                self.source.name
            ));
        }
        if self.source.revision != self.source.revision.trim() {
            errors.push(format!(
                "source.revision '{}' has leading or trailing whitespace",
                self.source.revision
            ));
        }
        if self.source.scope != self.source.scope.trim() {
            errors.push(format!(
                "source.scope '{}' has leading or trailing whitespace",
                self.source.scope
            ));
        }
        // Descriptions must equal their trimmed form.
        for tag in &self.sound_tags {
            if tag.description != tag.description.trim() {
                errors.push(format!(
                    "sound tag '{}' description has leading or trailing whitespace",
                    tag.name
                ));
            }
        }
        for bc in &self.backchannels {
            if bc.description != bc.description.trim() {
                errors.push(format!(
                    "backchannel '{}' description has leading or trailing whitespace",
                    bc.canonical
                ));
            }
        }
        // Prohibited placeholder text and guidance must equal their trimmed
        // form.
        for p in &self.prohibited_placeholders {
            if p.text != p.text.trim() {
                errors.push(format!(
                    "prohibited placeholder '{}' has leading or trailing whitespace",
                    p.text
                ));
            }
            if p.instead != p.instead.trim() {
                errors.push(format!(
                    "prohibited placeholder '{}' guidance has leading or trailing whitespace",
                    p.text
                ));
            }
        }
        // Case-insensitive alias-vs-canonical collision: no alias may
        // equal any canonical (including its own) when lowercased.
        let lower_canon_set: BTreeSet<String> = self
            .backchannels
            .iter()
            .map(|b| b.canonical.to_lowercase())
            .collect();
        for bc in &self.backchannels {
            for alias in &bc.aliases {
                if lower_canon_set.contains(&alias.to_lowercase()) {
                    errors.push(format!(
                        "backchannel alias '{}' collides with a canonical (case-insensitive)",
                        alias
                    ));
                }
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        Ok(())
    }

    /// Look up a role by name.
    pub fn role(&self, name: &str) -> Option<&str> {
        self.roles
            .iter()
            .find(|r| r.as_str() == name)
            .map(String::as_str)
    }

    /// Look up a sound tag by name.
    pub fn sound_tag(&self, name: &str) -> Option<&SoundTag> {
        self.sound_tags.iter().find(|t| t.name == name)
    }

    /// Check whether a string contains a prohibited placeholder anywhere.
    pub fn contains_prohibited(&self, text: &str) -> Option<&ProhibitedPlaceholder> {
        let lower = text.to_lowercase();
        self.prohibited_placeholders
            .iter()
            .find(|p| lower.contains(&p.text.to_lowercase()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_with(mut mutate: impl FnMut(&mut serde_json::Value)) -> Result<Profile, Vec<String>> {
        let mut v: serde_json::Value = serde_json::from_str(EMBEDDED_PROFILE).unwrap();
        mutate(&mut v);
        Profile::parse(serde_json::to_string(&v).unwrap().as_bytes())
    }

    #[test]
    fn shipped_profile_is_valid() {
        assert!(Profile::load_default().is_ok());
    }

    #[test]
    fn rejects_empty_source_name() {
        let err = parse_with(|v| v["source"]["name"] = serde_json::json!("")).unwrap_err();
        assert!(err.iter().any(|e| e.contains("source.name")));
    }

    #[test]
    fn rejects_empty_cutoff_marker() {
        let err = parse_with(|v| v["cutoff_marker"] = serde_json::json!("")).unwrap_err();
        assert!(err.iter().any(|e| e.contains("cutoff_marker")));
    }

    #[test]
    fn rejects_wrong_sound_boundary() {
        let err = parse_with(|v| v["sound_boundary_ms"] = serde_json::json!(150)).unwrap_err();
        assert!(err.iter().any(|e| e.contains("sound_boundary_ms")));
    }

    #[test]
    fn rejects_wrong_role_count() {
        let err = parse_with(|v| v["roles"] = serde_json::json!(["officer", "radio"])).unwrap_err();
        assert!(err.iter().any(|e| e.contains("roles must have exactly 6")));
    }

    #[test]
    fn rejects_wrong_sound_tag_count() {
        let err = parse_with(|v| {
            let tags: Vec<serde_json::Value> =
                serde_json::from_value(v["sound_tags"].clone()).unwrap();
            v["sound_tags"] = serde_json::Value::Array(tags.into_iter().take(5).collect());
        })
        .unwrap_err();
        assert!(
            err.iter()
                .any(|e| e.contains("sound_tags must have exactly 10"))
        );
    }

    #[test]
    fn rejects_wrong_backchannel_count() {
        let err = parse_with(|v| {
            let bcs: Vec<serde_json::Value> =
                serde_json::from_value(v["backchannels"].clone()).unwrap();
            v["backchannels"] = serde_json::Value::Array(bcs.into_iter().take(4).collect());
        })
        .unwrap_err();
        assert!(
            err.iter()
                .any(|e| e.contains("backchannels must have exactly 9"))
        );
    }

    #[test]
    fn rejects_empty_sound_tag_description() {
        let err =
            parse_with(|v| v["sound_tags"][0]["description"] = serde_json::json!("")).unwrap_err();
        assert!(err.iter().any(|e| e.contains("empty description")));
    }

    #[test]
    fn rejects_empty_backchannel_description() {
        let err = parse_with(|v| v["backchannels"][0]["description"] = serde_json::json!(""))
            .unwrap_err();
        assert!(err.iter().any(|e| e.contains("empty description")));
    }

    #[test]
    fn rejects_shared_alias_across_backchannels() {
        let err = parse_with(|v| {
            // Give backchannel 1 an alias that backchannel 0 already uses.
            v["backchannels"][1]["aliases"]
                .as_array_mut()
                .unwrap()
                .push(serde_json::json!("mmm"));
        })
        .unwrap_err();
        assert!(err.iter().any(|e| e.contains("is shared by")));
    }

    #[test]
    fn rejects_alias_colliding_with_canonical() {
        let err = parse_with(|v| {
            // Give backchannel 0 an alias equal to backchannel 1's canonical.
            v["backchannels"][0]["aliases"]
                .as_array_mut()
                .unwrap()
                .push(serde_json::json!("uh-huh"));
        })
        .unwrap_err();
        assert!(
            err.iter()
                .any(|e| e.contains("collides with another canonical"))
        );
    }

    #[test]
    fn rejects_empty_uncertainty_open() {
        let err = parse_with(|v| v["uncertainty_open"] = serde_json::json!("")).unwrap_err();
        assert!(err.iter().any(|e| e.contains("uncertainty_open")));
    }

    #[test]
    fn rejects_empty_written_locale() {
        let err = parse_with(|v| v["written_locale"] = serde_json::json!("")).unwrap_err();
        assert!(err.iter().any(|e| e.contains("written_locale")));
    }

    #[test]
    fn rejects_wrong_role_set() {
        let err = parse_with(|v| {
            v["roles"] = serde_json::json!([
                "officer",
                "radio",
                "medic",
                "firefighter",
                "civilian",
                "dispatcher"
            ]);
        })
        .unwrap_err();
        assert!(err.iter().any(|e| e.contains("exact six roles")));
    }

    #[test]
    fn rejects_wrong_sound_tag_set() {
        let err = parse_with(|v| {
            v["sound_tags"][0]["name"] = serde_json::json!("explosion");
        })
        .unwrap_err();
        assert!(err.iter().any(|e| e.contains("exact ten tags")));
    }

    #[test]
    fn rejects_wrong_backchannel_set() {
        let err = parse_with(|v| {
            v["backchannels"][0]["canonical"] = serde_json::json!("yeah");
        })
        .unwrap_err();
        assert!(err.iter().any(|e| e.contains("exact nine canonicals")));
    }

    #[test]
    fn rejects_role_with_trailing_whitespace() {
        let err = parse_with(|v| {
            v["roles"][0] = serde_json::json!("officer ");
        })
        .unwrap_err();
        assert!(err.iter().any(|e| e.contains("trailing whitespace")));
    }

    #[test]
    fn rejects_backchannel_alias_with_leading_whitespace() {
        let err = parse_with(|v| {
            v["backchannels"][0]["aliases"][0] = serde_json::json!(" mmm");
        })
        .unwrap_err();
        assert!(err.iter().any(|e| e.contains("trailing whitespace")));
    }

    #[test]
    fn rejects_case_insensitive_shared_alias() {
        let err = parse_with(|v| {
            // Give backchannel 1 an alias that is a case variant of
            // backchannel 0's alias "mmm".
            v["backchannels"][1]["aliases"]
                .as_array_mut()
                .unwrap()
                .push(serde_json::json!("MMM"));
        })
        .unwrap_err();
        assert!(err.iter().any(|e| e.contains("case-insensitive")));
    }

    #[test]
    fn rejects_alias_colliding_with_canonical_case_insensitive() {
        let err = parse_with(|v| {
            // Give backchannel 0 an alias "MHM" that collides with
            // canonical "mhm" (case-insensitive).
            v["backchannels"][0]["aliases"]
                .as_array_mut()
                .unwrap()
                .push(serde_json::json!("MHM"));
        })
        .unwrap_err();
        assert!(
            err.iter()
                .any(|e| e.contains("collides with a canonical (case-insensitive)"))
        );
    }

    #[test]
    fn rejects_whitespace_only_source_name() {
        let err = parse_with(|v| v["source"]["name"] = serde_json::json!("   ")).unwrap_err();
        assert!(err.iter().any(|e| e.contains("source.name")));
    }

    #[test]
    fn rejects_whitespace_only_cutoff_marker() {
        let err = parse_with(|v| v["cutoff_marker"] = serde_json::json!("   ")).unwrap_err();
        assert!(err.iter().any(|e| e.contains("cutoff_marker")));
    }

    #[test]
    fn rejects_whitespace_only_other_tag() {
        let err = parse_with(|v| v["other_tag"] = serde_json::json!("   ")).unwrap_err();
        assert!(err.iter().any(|e| e.contains("other_tag")));
    }

    #[test]
    fn rejects_whitespace_only_speaker_prefix() {
        let err = parse_with(|v| v["speaker_prefix"] = serde_json::json!("   ")).unwrap_err();
        assert!(err.iter().any(|e| e.contains("speaker_prefix")));
    }

    #[test]
    fn rejects_whitespace_only_unknown_speaker() {
        let err = parse_with(|v| v["unknown_speaker"] = serde_json::json!("   ")).unwrap_err();
        assert!(err.iter().any(|e| e.contains("unknown_speaker")));
    }

    #[test]
    fn rejects_whitespace_only_uncertainty_open() {
        let err = parse_with(|v| v["uncertainty_open"] = serde_json::json!("   ")).unwrap_err();
        assert!(err.iter().any(|e| e.contains("uncertainty_open")));
    }

    #[test]
    fn rejects_whitespace_only_written_locale() {
        let err = parse_with(|v| v["written_locale"] = serde_json::json!("   ")).unwrap_err();
        assert!(err.iter().any(|e| e.contains("written_locale")));
    }

    #[test]
    fn rejects_whitespace_only_sound_tag_description() {
        let err = parse_with(|v| v["sound_tags"][0]["description"] = serde_json::json!("   "))
            .unwrap_err();
        assert!(err.iter().any(|e| e.contains("empty description")));
    }

    #[test]
    fn rejects_whitespace_only_backchannel_description() {
        let err = parse_with(|v| v["backchannels"][0]["description"] = serde_json::json!("   "))
            .unwrap_err();
        assert!(err.iter().any(|e| e.contains("empty description")));
    }

    #[test]
    fn spoken_punctuation_is_data_driven() {
        let profile = Profile::load_default().unwrap();
        // The shipped profile must carry the guide's exact punctuation set.
        let set: BTreeSet<char> = profile.spoken_punctuation.iter().copied().collect();
        assert_eq!(set, ['\'', '-', '?'].iter().copied().collect());
    }

    #[test]
    fn removing_spoken_punctuation_changes_behavior() {
        // Removing '?' from the profile's spoken_punctuation means
        // question marks are no longer allowed in spoken form.
        let profile = parse_with(|v| {
            v["spoken_punctuation"] = serde_json::json!(["'", "-"]);
        })
        .unwrap();
        let set: BTreeSet<char> = profile.spoken_punctuation.iter().copied().collect();
        assert!(!set.contains(&'?'));
    }

    #[test]
    fn adding_spoken_punctuation_changes_behavior() {
        // Adding '!' to the profile's spoken_punctuation means
        // exclamation marks are now allowed in spoken form.
        let profile = parse_with(|v| {
            v["spoken_punctuation"] = serde_json::json!(["'", "-", "?", '!']);
        })
        .unwrap();
        let set: BTreeSet<char> = profile.spoken_punctuation.iter().copied().collect();
        assert!(set.contains(&'!'));
    }
}
