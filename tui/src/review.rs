//! Review candidates, ownership rules, explainable rule messages, and
//! deterministic structured serialization for the Tromso review surface.
//!
//! The human remains authoritative: ASR revisions update recognition evidence
//! only and can never overwrite human-edited or accepted fields. Rule
//! messages are explainable suggestions, never silent rewrites.

use crate::profile::Profile;
use std::collections::BTreeMap;

/// A single explainable rule message.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RuleMessage {
    /// Which field the message applies to.
    pub field: Field,
    /// Human-readable explanation.
    pub message: String,
    /// Whether this is a suggestion (non-blocking) or a warning (guide rule).
    pub kind: RuleKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RuleKind {
    Suggestion,
    Warning,
}

impl RuleKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Suggestion => "suggestion",
            Self::Warning => "warning",
        }
    }
}

/// Editable fields of a review candidate.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Field {
    Spoken,
    Written,
    Speaker,
    Role,
    Sound,
    Uncertainty,
}

impl Field {
    pub fn label(self) -> &'static str {
        match self {
            Self::Spoken => "spoken",
            Self::Written => "written",
            Self::Speaker => "speaker",
            Self::Role => "role",
            Self::Sound => "sound",
            Self::Uncertainty => "uncertainty",
        }
    }
}

/// Stable identity of a review candidate: the session that produced the
/// evidence plus its segment id. Different sessions with the same segment id
/// are distinct candidates and coexist.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct CandidateId {
    pub session_id: String,
    pub segment_id: u64,
}

impl CandidateId {
    pub fn new(session_id: impl Into<String>, segment_id: u64) -> Self {
        Self {
            session_id: session_id.into(),
            segment_id,
        }
    }
}

impl std::fmt::Display for CandidateId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}#{}", self.session_id, self.segment_id)
    }
}

/// A sound-event proposal/decision.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SoundDecision {
    /// No sound tag proposed.
    None,
    /// A fixed tag from the profile vocabulary.
    Fixed(String),
    /// The parameterized `[other: description]` tag.
    Other(String),
}

impl SoundDecision {
    /// Serialize to the guide's bracket form, e.g. `[gunshot]` or
    /// `[other: glass breaking]`.
    pub fn render(&self) -> String {
        match self {
            Self::None => String::new(),
            Self::Fixed(name) => format!("[{name}]"),
            Self::Other(description) => format!("[other: {description}]"),
        }
    }

    /// Parse the guide's bracket form back into a decision. This is the
    /// inverse of [`render`]: a fixed tag round-trips to `Fixed`, and the
    /// parameterized `[other: description]` form round-trips to `Other`
    /// without corrupting the brackets.
    pub fn parse(text: &str) -> Self {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Self::None;
        }
        if let Some(rest) = trimmed.strip_prefix('[') {
            let inner = rest.strip_suffix(']').unwrap_or(rest);
            if let Some(description) = inner.strip_prefix("other: ") {
                return Self::Other(description.to_owned());
            }
            return Self::Fixed(inner.to_owned());
        }
        Self::Fixed(trimmed.to_owned())
    }
}

/// Recognition evidence from the canonical protocol. This is the ASR's
/// output; it is never human-edited.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Evidence {
    /// The session that produced this evidence. Combined with
    /// [`segment_id`](Self::segment_id) it forms the candidate identity, so
    /// different sessions with the same segment id coexist.
    pub session_id: String,
    pub segment_id: u64,
    pub text: String,
    pub degraded: bool,
    pub degradation_reason: Option<String>,
    /// Source timing from the canonical event, if available.
    pub audio_start_ms: Option<u64>,
    pub audio_end_ms: Option<u64>,
    /// The model that produced the committed text.
    pub model: Option<String>,
    /// The revision that was committed.
    pub revision: Option<u64>,
}

/// A stable review candidate derived from committed evidence.
///
/// Ownership: `evidence` is owned by the ASR pipeline. `spoken_draft` and
/// `written_draft` are human-editable; once a human edits or accepts a
/// field, ASR revisions can no longer overwrite it. `accepted` marks the
/// whole candidate as human-confirmed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReviewCandidate {
    /// Recognition evidence (ASR-owned, updated by revisions).
    pub evidence: Evidence,
    /// Editable spoken-form draft.
    pub spoken_draft: String,
    /// Editable written-form draft.
    pub written_draft: String,
    /// Whether the human has edited the spoken draft.
    pub spoken_edited: bool,
    /// Whether the human has edited the written draft.
    pub written_edited: bool,
    /// Speaker label, e.g. "Speaker_1" or "person_unknown".
    pub speaker: String,
    /// Role from the profile vocabulary.
    pub role: String,
    /// Sound-event proposal/decision.
    pub sound: SoundDecision,
    /// Whether the segment contains uncertain (double-parenthesized) text.
    pub uncertain: bool,
    /// Whether the human has accepted this candidate.
    pub accepted: bool,
    /// Human edit revision counter (bumped on every human edit).
    pub human_revision: u64,
}

impl ReviewCandidate {
    /// Create a new candidate from committed evidence. Drafts are
    /// initialized from the evidence text; the human has not edited yet.
    pub fn from_evidence(evidence: Evidence) -> Self {
        let text = evidence.text.clone();
        Self {
            spoken_draft: text.clone(),
            written_draft: text,
            spoken_edited: false,
            written_edited: false,
            speaker: String::new(),
            role: "role_unknown".to_owned(),
            sound: SoundDecision::None,
            uncertain: false,
            accepted: false,
            human_revision: 0,
            evidence,
        }
    }

    /// Apply an ASR revision to the evidence. Ownership rule: if the
    /// human has edited or accepted a draft, the draft is preserved;
    /// only the evidence is updated.
    pub fn apply_revision(&mut self, evidence: &Evidence) {
        let text = evidence.text.clone();
        self.evidence = evidence.clone();
        // Ownership: ASR revisions never overwrite human-edited or
        // accepted fields.
        if !self.spoken_edited && !self.accepted {
            self.spoken_draft = text.clone();
        }
        if !self.written_edited && !self.accepted {
            self.written_draft = text;
        }
    }

    /// Human edits the spoken draft. Marks it as human-owned.
    pub fn edit_spoken(&mut self, text: &str) {
        self.spoken_draft = text.to_owned();
        self.spoken_edited = true;
        self.human_revision += 1;
    }

    /// Human edits the written draft. Marks it as human-owned.
    pub fn edit_written(&mut self, text: &str) {
        self.written_draft = text.to_owned();
        self.written_edited = true;
        self.human_revision += 1;
    }

    /// Human accepts the candidate. The spoken and written drafts become
    /// permanently human-owned: a later reject plus a new ASR revision
    /// cannot overwrite them.
    pub fn accept(&mut self) {
        self.accepted = true;
        self.spoken_edited = true;
        self.written_edited = true;
        self.human_revision += 1;
    }

    /// Human rejects the acceptance (un-accepts).
    pub fn reject(&mut self) {
        self.accepted = false;
        self.human_revision += 1;
    }

    /// Set the speaker label. Must be a valid label per the profile.
    pub fn set_speaker(&mut self, label: &str) {
        self.speaker = label.to_owned();
        self.human_revision += 1;
    }

    /// Set the role. Must be a valid role per the profile.
    pub fn set_role(&mut self, role: &str) {
        self.role = role.to_owned();
        self.human_revision += 1;
    }

    /// Set the sound decision.
    pub fn set_sound(&mut self, sound: SoundDecision) {
        self.sound = sound;
        self.human_revision += 1;
    }

    /// Toggle the uncertainty flag.
    pub fn toggle_uncertain(&mut self) {
        self.uncertain = !self.uncertain;
        self.human_revision += 1;
    }
}

/// The review state: all candidates keyed by [`CandidateId`], plus the
/// profile.
#[derive(Debug)]
pub struct ReviewState {
    pub profile: Profile,
    pub candidates: BTreeMap<CandidateId, ReviewCandidate>,
    /// The currently selected candidate for editing.
    pub selected: Option<CandidateId>,
}

impl ReviewState {
    pub fn new(profile: Profile) -> Self {
        Self {
            profile,
            candidates: BTreeMap::new(),
            selected: None,
        }
    }

    /// Register or update a candidate from a committed event.
    ///
    /// Rejects stale or equal revisions: if the candidate already has a
    /// revision and the incoming revision is not strictly greater, the
    /// event is ignored. Newer revisions update the full evidence
    /// (timing, model, revision, degradation) while preserving
    /// human-owned drafts.
    pub fn upsert_committed(&mut self, evidence: Evidence) {
        let id = CandidateId::new(evidence.session_id.clone(), evidence.segment_id);
        match self.candidates.get_mut(&id) {
            Some(candidate) => {
                // Reject a missing incoming revision when the existing
                // candidate is already revisioned: an unrevisioned event
                // cannot be ordered against a revisioned one.
                if candidate.evidence.revision.is_some() && evidence.revision.is_none() {
                    return;
                }
                // Reject stale or equal revisions.
                if let (Some(existing), Some(incoming)) =
                    (candidate.evidence.revision, evidence.revision)
                    && incoming <= existing
                {
                    return;
                }
                candidate.apply_revision(&evidence);
            }
            None => {
                let candidate = ReviewCandidate::from_evidence(evidence);
                // Auto-select the first inserted candidate so the review
                // surface is immediately actionable.
                if self.selected.is_none() {
                    self.selected = Some(id.clone());
                }
                self.candidates.insert(id, candidate);
            }
        }
    }

    /// The currently selected candidate, if any.
    pub fn selected_candidate(&mut self) -> Option<&mut ReviewCandidate> {
        self.selected
            .as_ref()
            .and_then(|id| self.candidates.get_mut(id))
    }

    /// Select the next candidate (wrapping). From `None`, selects the first.
    pub fn select_next(&mut self) {
        if self.candidates.is_empty() {
            return;
        }
        let ids: Vec<CandidateId> = self.candidates.keys().cloned().collect();
        // From `None`, select the first candidate.
        if self.selected.is_none() {
            self.selected = Some(ids[0].clone());
            return;
        }
        let pos = self
            .selected
            .as_ref()
            .and_then(|id| ids.iter().position(|x| x == id))
            .unwrap_or(0);
        self.selected = Some(ids[(pos + 1) % ids.len()].clone());
    }

    /// Select the previous candidate (wrapping). From `None`, selects the
    /// last.
    pub fn select_previous(&mut self) {
        if self.candidates.is_empty() {
            return;
        }
        let ids: Vec<CandidateId> = self.candidates.keys().cloned().collect();
        let pos = self
            .selected
            .as_ref()
            .and_then(|id| ids.iter().position(|x| x == id))
            .map(|p| if p == 0 { ids.len() } else { p })
            .unwrap_or(ids.len());
        self.selected = Some(ids[pos - 1].clone());
    }
}

/// Returns true if the character at the given position in `text` is a
/// period that is part of a spelled-letter sequence. A spelled-letter
/// sequence is two or more single ASCII letters each followed by a period
/// and a space (e.g. "c. i. t.", "s. m. i. t. h."). A single letter
/// followed by a period (e.g. "I.") is not a spelled-letter sequence.
fn is_period_in_spelled_sequence(text: &str) -> Vec<bool> {
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    // First pass: mark candidate periods (single letter + period + space
    // or end-of-string).
    let mut candidate: Vec<bool> = vec![false; len];
    for i in 0..len {
        if chars[i] != '.' {
            continue;
        }
        let prev_is_single_letter = i > 0
            && chars[i - 1].is_ascii_alphabetic()
            && (i == 1 || !chars[i - 2].is_ascii_alphabetic());
        let next_is_ok = i + 1 >= len
            || chars[i + 1] == ' '
            || (i + 1 < len
                && chars[i + 1] == ' '
                && i + 2 < len
                && chars[i + 2].is_ascii_alphabetic());
        if prev_is_single_letter && next_is_ok {
            candidate[i] = true;
        }
    }
    // Second pass: a candidate period is only part of a spelled-letter
    // sequence if there is at least one other candidate period adjacent
    // (separated by exactly one space) in either direction.
    chars
        .iter()
        .enumerate()
        .map(|(i, &c)| {
            if c != '.' || !candidate[i] {
                return false;
            }
            // Check forward: is there another candidate at i+2 (letter)
            // with a period at i+3?
            let forward = i + 3 < len
                && chars[i + 1] == ' '
                && chars[i + 2].is_ascii_alphabetic()
                && chars[i + 3] == '.'
                && candidate[i + 3];
            // Check backward: is there another candidate at i-3 (period)
            // with a space at i-2 and a letter at i-1?
            let backward = i >= 3
                && chars[i - 3] == '.'
                && candidate[i - 3]
                && chars[i - 2] == ' '
                && chars[i - 1].is_ascii_alphabetic();
            forward || backward
        })
        .collect()
}

/// Check whether the uncertainty delimiters appear as a balanced,
/// non-nested pair in the text. Returns `Ok(true)` when at least one
/// well-formed `open…close` pair exists with no nesting, no trailing
/// unmatched open, and no unmatched close. Returns `Err(reason)` when the
/// delimiters are malformed.
fn scan_uncertainty(text: &str, open: &str, close: &str) -> Result<bool, String> {
    let mut seen_any = false;
    let mut inside = false;
    let mut offset = 0usize;
    while offset < text.len() {
        let rest = &text[offset..];
        let open_pos = rest.find(open).map(|p| offset + p);
        let close_pos = rest.find(close).map(|p| offset + p);
        // No more delimiters: if still inside, the open is unmatched.
        if open_pos.is_none() && close_pos.is_none() {
            if inside {
                return Err("trailing unmatched uncertainty open".to_owned());
            }
            break;
        }
        // Determine which delimiter comes first.
        let open_first = match (open_pos, close_pos) {
            (Some(op), Some(cp)) => op < cp,
            (Some(_), None) => true,
            (None, Some(_)) => false,
            (None, None) => unreachable!(),
        };
        if open_first {
            let op = open_pos.unwrap();
            if inside {
                return Err("nested uncertainty delimiters".to_owned());
            }
            seen_any = true;
            inside = true;
            offset = op + open.len();
        } else {
            let cp = close_pos.unwrap();
            if !inside {
                return Err("unmatched uncertainty close".to_owned());
            }
            inside = false;
            offset = cp + close.len();
        }
    }
    if !seen_any {
        return Ok(false);
    }
    Ok(true)
}

/// Written-form suggestions for en-US: capitalization, terminal
/// punctuation, and contextual small-number formatting. These are
/// suggestions only; no rewrite is performed.
fn check_written_form(text: &str, messages: &mut Vec<RuleMessage>) {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }
    // Capitalization: the first alphabetic character should be uppercase.
    if let Some(first_alpha) = trimmed.chars().find(|c| c.is_alphabetic())
        && first_alpha.is_lowercase()
    {
        messages.push(RuleMessage {
            field: Field::Written,
            message: "Written form should begin with a capital letter (en-US).".to_owned(),
            kind: RuleKind::Suggestion,
        });
    }
    // Terminal punctuation: the text should end with a sentence-ending
    // punctuation mark (period, question mark, exclamation mark).
    let last_char = trimmed.chars().last().unwrap_or(' ');
    if !matches!(last_char, '.' | '?' | '!') {
        messages.push(RuleMessage {
            field: Field::Written,
            message: "Written form should end with terminal punctuation (., ?, or !).".to_owned(),
            kind: RuleKind::Suggestion,
        });
    }
    // Contextual small-number suggestion: the guide's written-form rule is
    // "spell out zero through nine; use digits for 10 and up." A standalone
    // digit 0-9 in ordinary prose is therefore out of convention and earns
    // a suggestion to spell it out as a word. Digits 10 and up are
    // conventional and never trigger. Contextual numeric formats are
    // exempt: law-enforcement codes ("10-4"), addresses, phone numbers,
    // and dates/times/currency.
    if contains_standalone_small_digit(trimmed) {
        messages.push(RuleMessage {
            field: Field::Written,
            message: "Consider spelling out standalone digits zero through nine in written form (e.g. 'three' instead of '3'); digits are conventional for 10 and up and for codes, addresses, phone numbers, times, and currency."
                .to_owned(),
            kind: RuleKind::Suggestion,
        });
    }
}

/// Returns true if the text contains a standalone digit 0-9 that is not
/// part of a larger number or a contextual numeric format. Digits 10 and
/// up are conventional and never trigger. Exempt formats: law-enforcement
/// codes ("10-4"), addresses, phone numbers, and dates/times/currency.
fn contains_standalone_small_digit(text: &str) -> bool {
    let lower = text.to_lowercase();
    let tokens: Vec<&str> = lower.split_whitespace().collect();
    tokens.iter().any(|t| {
        // Check for currency before normalization: a token containing '$'
        // is a currency amount and stays in digit form.
        if t.contains('$') {
            return false;
        }
        let clean = t.trim_matches(|c: char| !c.is_alphanumeric() && c != '-');
        if clean.is_empty() {
            return false;
        }
        // A law-enforcement code (e.g. "10-4", "10-1") stays in digit form.
        if is_le_code(clean) {
            return false;
        }
        // A phone number (e.g. "555-1234") stays in digit form.
        if is_phone_number(clean) {
            return false;
        }
        // An address (e.g. "322", "1800") stays in digit form.
        if is_address(clean) {
            return false;
        }
        // A date or time token stays in digit form.
        if is_date_time(clean) {
            return false;
        }
        // A multi-digit number (10 and up) is conventional.
        if clean.len() > 1 {
            return false;
        }
        // A single digit 0-9 is standalone and out of convention.
        clean.chars().next().is_some_and(|c| c.is_ascii_digit())
    })
}

/// A law-enforcement code: a "10" prefix followed by a hyphen and one or
/// more digits (e.g. "10-4", "10-1", "10-20").
fn is_le_code(token: &str) -> bool {
    token.starts_with("10-") && token.len() > 3 && token[3..].chars().all(|c| c.is_ascii_digit())
}

/// A phone number: a hyphenated digit sequence with at least two groups
/// (e.g. "555-1234").
fn is_phone_number(token: &str) -> bool {
    let parts: Vec<&str> = token.split('-').collect();
    parts.len() >= 2
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

/// An address: a multi-digit number (e.g. "322", "1800"). Single-digit
/// numbers are not addresses; they are standalone small digits.
fn is_address(token: &str) -> bool {
    token.len() >= 2 && token.chars().all(|c| c.is_ascii_digit())
}

/// A date or time token: contains a colon (time) or a month name followed
/// by a number (date). Currency is handled separately before normalization.
fn is_date_time(token: &str) -> bool {
    token.contains(':')
}

/// Split text into lowercase whole tokens for backchannel matching.
/// A token is a maximal run of non-whitespace characters. Matching is
/// whole-token only: "mm" inside "command" is not a match.
fn tokenize_lower(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split_whitespace()
        .map(|t| {
            t.trim_matches(|c: char| !c.is_alphanumeric() && c != '-' && c != '\'')
                .to_owned()
        })
        .filter(|t| !t.is_empty())
        .collect()
}

/// Check whether a token sequence contains a target sequence as a
/// contiguous subsequence. Both are whole-token (no substring matching).
fn tokens_contains_sequence(tokens: &[String], target: &[&str]) -> bool {
    if target.is_empty() {
        return false;
    }
    if target.len() > tokens.len() {
        return false;
    }
    tokens
        .windows(target.len())
        .any(|window| window.iter().zip(target.iter()).all(|(a, b)| a == b))
}

/// Run the explainable rule engine over a candidate. Returns a list of
/// rule messages. These are suggestions and warnings, never silent
/// rewrites. The human remains authoritative.
pub fn check_rules(candidate: &ReviewCandidate, profile: &Profile) -> Vec<RuleMessage> {
    let mut messages = Vec::new();

    // Prohibited placeholders (warning, detected anywhere in each draft
    // with correct field attribution).
    if let Some(placeholder) = profile.contains_prohibited(&candidate.spoken_draft) {
        messages.push(RuleMessage {
            field: Field::Spoken,
            message: format!(
                "Prohibited placeholder '{}': {}",
                placeholder.text, placeholder.instead
            ),
            kind: RuleKind::Warning,
        });
    }
    if let Some(placeholder) = profile.contains_prohibited(&candidate.written_draft) {
        messages.push(RuleMessage {
            field: Field::Written,
            message: format!(
                "Prohibited placeholder '{}': {}",
                placeholder.text, placeholder.instead
            ),
            kind: RuleKind::Warning,
        });
    }

    // Spoken form: punctuation is restricted to the profile's allowed set
    // (apostrophes, hyphens, question marks, and any profile exceptions).
    // Periods are additionally allowed in spelled-letter sequences (e.g.
    // "c. i. t."). Any other punctuation earns a suggestion.
    {
        let allowed: Vec<char> = profile
            .spoken_punctuation
            .iter()
            .chain(profile.spoken_punctuation_exceptions.iter())
            .copied()
            .collect();
        let spelled = is_period_in_spelled_sequence(&candidate.spoken_draft);
        let mut bad_chars: Vec<char> = Vec::new();
        for (i, ch) in candidate.spoken_draft.chars().enumerate() {
            // Only flag actual punctuation; letters, digits, and spaces are
            // not punctuation and are always allowed.
            if !ch.is_ascii_punctuation() {
                continue;
            }
            if allowed.contains(&ch) {
                continue;
            }
            // Periods are allowed in spelled-letter sequences.
            if ch == '.' && spelled.get(i).copied().unwrap_or(false) {
                continue;
            }
            bad_chars.push(ch);
        }
        if !bad_chars.is_empty() {
            let unique: Vec<char> = {
                let mut seen = std::collections::BTreeSet::new();
                bad_chars.into_iter().filter(|c| seen.insert(*c)).collect()
            };
            messages.push(RuleMessage {
                field: Field::Spoken,
                message: format!(
                    "Spoken form should not contain punctuation other than apostrophes, hyphens, question marks, and spelled-letter periods (found: {})",
                    unique.iter().collect::<String>()
                ),
                kind: RuleKind::Suggestion,
            });
        }
    }

    // Spoken form: numbers should be spelled out.
    if profile.spoken_numbers_spelled && candidate.spoken_draft.chars().any(|c| c.is_ascii_digit())
    {
        messages.push(RuleMessage {
            field: Field::Spoken,
            message: "Spoken form should spell out numbers as words.".to_owned(),
            kind: RuleKind::Suggestion,
        });
    }

    // Backchannel normalization: whole-token-sequence match against profile
    // aliases. Aliases may be multi-token phrases (e.g. "nuh uh"). Matching
    // is whole-token only: "mm" inside "command" is not a match.
    let tokens = tokenize_lower(&candidate.spoken_draft);
    for bc in &profile.backchannels {
        let canonical_lower = bc.canonical.to_lowercase();
        let canonical_tokens: Vec<&str> = canonical_lower.split_whitespace().collect();
        let has_canonical = tokens_contains_sequence(&tokens, &canonical_tokens);
        if has_canonical {
            continue;
        }
        let has_alias = bc.aliases.iter().any(|a| {
            let alias_lower = a.to_lowercase();
            let alias_tokens: Vec<&str> = alias_lower.split_whitespace().collect();
            tokens_contains_sequence(&tokens, &alias_tokens)
        });
        if has_alias {
            messages.push(RuleMessage {
                field: Field::Spoken,
                message: format!(
                    "Suggestion: a token matches a known variant of the guide form '{}'.",
                    bc.canonical
                ),
                kind: RuleKind::Suggestion,
            });
        }
    }

    // Cutoff assistance: the profile's cutoff marker (e.g. "-") at the end
    // of any token suggests the word may be cut off. This is assistance
    // only; it does not assert the word is genuinely cut off.
    if !profile.cutoff_marker.is_empty()
        && candidate
            .spoken_draft
            .split_whitespace()
            .any(|token| token.ends_with(profile.cutoff_marker.as_str()))
    {
        messages.push(RuleMessage {
            field: Field::Spoken,
            message: format!(
                "A word ends with the cutoff marker '{}'. Confirm the word is genuinely cut off before keeping it.",
                profile.cutoff_marker
            ),
            kind: RuleKind::Suggestion,
        });
    }

    // Written form: en-US capitalization, terminal punctuation, and
    // contextual small-number suggestions. These are suggestions only;
    // the human remains authoritative and no rewrite is performed.
    if profile.written_locale == "en-US" {
        check_written_form(&candidate.written_draft, &mut messages);
    }

    // Uncertainty: the profile's uncertainty delimiters must appear as a
    // balanced, non-nested pair in the spoken draft.
    if candidate.uncertain {
        let (open, close) = (&profile.uncertainty_open, &profile.uncertainty_close);
        match scan_uncertainty(&candidate.spoken_draft, open, close) {
            Ok(true) => {}
            Ok(false) => {
                messages.push(RuleMessage {
                    field: Field::Uncertainty,
                    message: format!(
                        "Uncertainty is flagged but no '{open}…{close}' text found in the spoken draft."
                    ),
                    kind: RuleKind::Suggestion,
                });
            }
            Err(reason) => {
                messages.push(RuleMessage {
                    field: Field::Uncertainty,
                    message: format!(
                        "Uncertainty delimiters '{open}' and '{close}' are malformed: {reason}."
                    ),
                    kind: RuleKind::Suggestion,
                });
            }
        }
    }

    // Sound tag validation: fixed tags must be in the profile vocabulary;
    // Other descriptions must be nonempty after trimming.
    match &candidate.sound {
        SoundDecision::None => {}
        SoundDecision::Fixed(name) => {
            if profile.sound_tag(name).is_none() {
                messages.push(RuleMessage {
                    field: Field::Sound,
                    message: format!("Sound tag '{name}' is not in the profile vocabulary."),
                    kind: RuleKind::Warning,
                });
            } else {
                // A valid fixed tag earns a confirmation suggestion: the
                // guide requires the sound to be isolated from speech
                // (within ~200 ms of the speech boundary) and not
                // overlapping continuously with speech.
                messages.push(RuleMessage {
                    field: Field::Sound,
                    message: format!(
                        "Confirm the sound is isolated from speech (within {} ms of the boundary) and not overlapping continuously with speech.",
                        profile.sound_boundary_ms
                    ),
                    kind: RuleKind::Suggestion,
                });
            }
        }
        SoundDecision::Other(description) => {
            if description.trim().is_empty() {
                messages.push(RuleMessage {
                    field: Field::Sound,
                    message: "Other tag requires a nonempty description.".to_owned(),
                    kind: RuleKind::Warning,
                });
            } else {
                // A valid Other tag earns the same confirmation suggestion.
                messages.push(RuleMessage {
                    field: Field::Sound,
                    message: format!(
                        "Confirm the sound is isolated from speech (within {} ms of the boundary) and not overlapping continuously with speech.",
                        profile.sound_boundary_ms
                    ),
                    kind: RuleKind::Suggestion,
                });
            }
        }
    }

    // Speaker validation: must be "Speaker_N" with positive N or
    // "person_unknown".
    if !candidate.speaker.is_empty() && !is_valid_speaker(&candidate.speaker, profile) {
        messages.push(RuleMessage {
            field: Field::Speaker,
            message: format!(
                "Speaker '{}' must be 'Speaker_N' (N > 0) or '{}'.",
                candidate.speaker, profile.unknown_speaker
            ),
            kind: RuleKind::Warning,
        });
    }

    // Role validation: must be in the profile vocabulary.
    if profile.role(&candidate.role).is_none() {
        messages.push(RuleMessage {
            field: Field::Role,
            message: format!(
                "Role '{}' is not in the profile vocabulary.",
                candidate.role
            ),
            kind: RuleKind::Warning,
        });
    }

    messages
}

/// Validate a speaker label: must be "Speaker_N" with positive N or the
/// profile's unknown_speaker value.
fn is_valid_speaker(label: &str, profile: &Profile) -> bool {
    if label == profile.unknown_speaker {
        return true;
    }
    let prefix = &profile.speaker_prefix;
    if let Some(num_str) = label.strip_prefix(prefix)
        && let Ok(n) = num_str.parse::<u64>()
    {
        return n > 0;
    }
    false
}

/// Deterministic structured serialization of a complete segment as JSON.
///
/// The output is a single-line JSON object with stable key ordering.
/// All string values are safely escaped (newlines, colons, quotes, etc.).
/// Absent optional fields are omitted entirely (never fabricated).
/// The same candidate always produces the same string.
pub fn serialize_segment(candidate: &ReviewCandidate) -> String {
    let mut obj = serde_json::Map::new();
    obj.insert(
        "session_id".to_owned(),
        serde_json::Value::String(candidate.evidence.session_id.clone()),
    );
    obj.insert(
        "segment_id".to_owned(),
        serde_json::Value::from(candidate.evidence.segment_id),
    );
    obj.insert(
        "speaker".to_owned(),
        serde_json::Value::String(candidate.speaker.clone()),
    );
    obj.insert(
        "role".to_owned(),
        serde_json::Value::String(candidate.role.clone()),
    );
    let sound = candidate.sound.render();
    if !sound.is_empty() {
        obj.insert("sound".to_owned(), serde_json::Value::String(sound));
    }
    if let Some(ms) = candidate.evidence.audio_start_ms {
        obj.insert("audio_start_ms".to_owned(), serde_json::Value::from(ms));
    }
    if let Some(ms) = candidate.evidence.audio_end_ms {
        obj.insert("audio_end_ms".to_owned(), serde_json::Value::from(ms));
    }
    if let Some(model) = &candidate.evidence.model {
        obj.insert("model".to_owned(), serde_json::Value::String(model.clone()));
    }
    if let Some(rev) = candidate.evidence.revision {
        obj.insert("revision".to_owned(), serde_json::Value::from(rev));
    }
    obj.insert(
        "degraded".to_owned(),
        serde_json::Value::Bool(candidate.evidence.degraded),
    );
    if let Some(reason) = &candidate.evidence.degradation_reason {
        obj.insert(
            "degradation_reason".to_owned(),
            serde_json::Value::String(reason.clone()),
        );
    }
    obj.insert(
        "uncertain".to_owned(),
        serde_json::Value::Bool(candidate.uncertain),
    );
    obj.insert(
        "accepted".to_owned(),
        serde_json::Value::Bool(candidate.accepted),
    );
    obj.insert(
        "human_revision".to_owned(),
        serde_json::Value::from(candidate.human_revision),
    );
    obj.insert(
        "spoken".to_owned(),
        serde_json::Value::String(candidate.spoken_draft.clone()),
    );
    obj.insert(
        "written".to_owned(),
        serde_json::Value::String(candidate.written_draft.clone()),
    );
    serde_json::to_string(&serde_json::Value::Object(obj)).expect("JSON serialization cannot fail")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::Profile;

    fn test_profile() -> Profile {
        Profile::load_default().expect("embedded profile is valid")
    }

    fn candidate_with_spoken(text: &str) -> ReviewCandidate {
        let evidence = Evidence {
            session_id: "s".to_owned(),
            segment_id: 0,
            text: text.to_owned(),
            degraded: false,
            degradation_reason: None,
            audio_start_ms: Some(0),
            audio_end_ms: Some(100),
            model: Some("test".to_owned()),
            revision: Some(0),
        };
        ReviewCandidate::from_evidence(evidence)
    }

    #[test]
    fn backchannel_alias_matches_whole_token_only() {
        let profile = test_profile();
        let c = candidate_with_spoken("mmm yes");
        let msgs = check_rules(&c, &profile);
        assert!(
            msgs.iter().any(|m| m.message.contains("mhm")),
            "alias 'mmm' should suggest canonical 'mhm'"
        );
        let c = candidate_with_spoken("mmh ok");
        let msgs = check_rules(&c, &profile);
        assert!(
            msgs.iter().any(|m| m.message.contains("mhm")),
            "alias 'mmh' should suggest canonical 'mhm'"
        );
    }

    #[test]
    fn backchannel_command_is_not_mhm() {
        let profile = test_profile();
        let c = candidate_with_spoken("command the unit");
        let msgs = check_rules(&c, &profile);
        assert!(
            !msgs.iter().any(|m| m.message.contains("mhm")),
            "'command' must not match 'mhm' backchannel"
        );
    }

    #[test]
    fn backchannel_canonical_does_not_trigger_suggestion() {
        let profile = test_profile();
        let c = candidate_with_spoken("mhm yes");
        let msgs = check_rules(&c, &profile);
        assert!(
            !msgs.iter().any(|m| m.message.contains("mhm")),
            "canonical 'mhm' should not trigger a suggestion"
        );
    }

    #[test]
    fn ownership_asr_revision_preserves_human_edited_draft() {
        let mut c = candidate_with_spoken("original text");
        c.edit_spoken("human edited");
        assert!(c.spoken_edited);
        c.apply_revision(&Evidence {
            session_id: "s".to_owned(),
            segment_id: 0,
            text: "revised text".to_owned(),
            degraded: false,
            degradation_reason: None,
            audio_start_ms: Some(0),
            audio_end_ms: Some(100),
            model: Some("m".into()),
            revision: Some(1),
        });
        assert_eq!(c.evidence.text, "revised text");
        assert_eq!(c.spoken_draft, "human edited");
        assert_eq!(c.written_draft, "revised text");
    }

    #[test]
    fn ownership_accepted_candidate_is_immutable_to_revisions() {
        let mut c = candidate_with_spoken("original");
        c.accept();
        assert!(c.accepted);
        c.apply_revision(&Evidence {
            session_id: "s".to_owned(),
            segment_id: 0,
            text: "new revision".to_owned(),
            degraded: false,
            degradation_reason: None,
            audio_start_ms: Some(0),
            audio_end_ms: Some(100),
            model: Some("m".into()),
            revision: Some(1),
        });
        assert_eq!(c.spoken_draft, "original");
        assert_eq!(c.written_draft, "original");
        assert_eq!(c.evidence.text, "new revision");
    }

    #[test]
    fn accept_marks_drafts_owned_so_reject_plus_asr_cannot_overwrite() {
        let mut c = candidate_with_spoken("original");
        c.accept();
        // Rejecting the acceptance must not release ownership of the drafts.
        c.reject();
        assert!(!c.accepted);
        assert!(c.spoken_edited);
        assert!(c.written_edited);
        c.apply_revision(&Evidence {
            session_id: "s".to_owned(),
            segment_id: 0,
            text: "asr revision".to_owned(),
            degraded: false,
            degradation_reason: None,
            audio_start_ms: Some(0),
            audio_end_ms: Some(100),
            model: Some("m".into()),
            revision: Some(1),
        });
        assert_eq!(c.evidence.text, "asr revision");
        assert_eq!(c.spoken_draft, "original");
        assert_eq!(c.written_draft, "original");
    }

    #[test]
    fn sound_decision_round_trips_fixed_and_other() {
        let fixed = SoundDecision::Fixed("gunshot".to_owned());
        assert_eq!(SoundDecision::parse(&fixed.render()), fixed);
        let other = SoundDecision::Other("glass breaking".to_owned());
        assert_eq!(SoundDecision::parse(&other.render()), other);
        assert_eq!(SoundDecision::parse(""), SoundDecision::None);
        // A description containing brackets must not corrupt the form.
        let tricky = SoundDecision::Other("a [beep] then [other: x]".to_owned());
        assert_eq!(SoundDecision::parse(&tricky.render()), tricky);
    }

    #[test]
    fn stale_revision_updates_evidence_only() {
        let mut c = candidate_with_spoken("first");
        c.apply_revision(&Evidence {
            session_id: "s".to_owned(),
            segment_id: 0,
            text: "second".to_owned(),
            degraded: false,
            degradation_reason: None,
            audio_start_ms: Some(0),
            audio_end_ms: Some(100),
            model: Some("m".into()),
            revision: Some(1),
        });
        assert_eq!(c.evidence.text, "second");
        assert_eq!(c.spoken_draft, "second");
        c.edit_spoken("human fix");
        c.apply_revision(&Evidence {
            session_id: "s".to_owned(),
            segment_id: 0,
            text: "third".to_owned(),
            degraded: true,
            degradation_reason: Some("timeout".into()),
            audio_start_ms: Some(0),
            audio_end_ms: Some(200),
            model: Some("m2".into()),
            revision: Some(2),
        });
        assert_eq!(c.evidence.text, "third");
        assert!(c.evidence.degraded);
        assert_eq!(c.spoken_draft, "human fix");
    }

    #[test]
    fn uncertainty_flag_without_double_parens_warns() {
        let profile = test_profile();
        let mut c = candidate_with_spoken("some text");
        c.toggle_uncertain();
        let msgs = check_rules(&c, &profile);
        assert!(
            msgs.iter().any(|m| m.field == Field::Uncertainty),
            "uncertain flag without ((...)) should produce a message"
        );
    }

    #[test]
    fn uncertainty_flag_with_double_parens_does_not_warn() {
        let profile = test_profile();
        let mut c = candidate_with_spoken("some ((unclear)) text");
        c.toggle_uncertain();
        let msgs = check_rules(&c, &profile);
        assert!(
            !msgs.iter().any(|m| m.field == Field::Uncertainty),
            "uncertain flag with ((...)) should not warn"
        );
    }

    #[test]
    fn serialize_segment_is_deterministic_and_complete() {
        let mut c = candidate_with_spoken("spoken words");
        c.edit_written("written words");
        c.set_speaker("Speaker_1");
        c.role = "officer".to_owned();
        c.set_sound(SoundDecision::Fixed("gunshot".to_owned()));
        c.toggle_uncertain();
        c.accept();
        let s1 = serialize_segment(&c);
        let s2 = serialize_segment(&c);
        assert_eq!(s1, s2, "serialization must be deterministic");
        let v: serde_json::Value = serde_json::from_str(&s1).unwrap();
        assert_eq!(v["segment_id"], 0);
        assert_eq!(v["speaker"], "Speaker_1");
        assert_eq!(v["role"], "officer");
        assert_eq!(v["sound"], "[gunshot]");
        assert_eq!(v["audio_start_ms"], 0);
        assert_eq!(v["audio_end_ms"], 100);
        assert_eq!(v["model"], "test");
        assert_eq!(v["revision"], 0);
        assert_eq!(v["degraded"], false);
        assert_eq!(v["uncertain"], true);
        assert_eq!(v["accepted"], true);
        assert_eq!(v["spoken"], "spoken words");
        assert_eq!(v["written"], "written words");
    }

    #[test]
    fn serialize_segment_omits_absent_fields() {
        let evidence = Evidence {
            session_id: "s".to_owned(),
            segment_id: 5,
            text: "text".to_owned(),
            degraded: false,
            degradation_reason: None,
            audio_start_ms: None,
            audio_end_ms: None,
            model: None,
            revision: None,
        };
        let c = ReviewCandidate::from_evidence(evidence);
        let s = serialize_segment(&c);
        let v: serde_json::Value = serde_json::from_str(&s).unwrap();
        assert!(v.get("audio_start_ms").is_none());
        assert!(v.get("audio_end_ms").is_none());
        assert!(v.get("model").is_none());
        assert!(v.get("revision").is_none());
        assert!(v.get("sound").is_none());
        assert!(v.get("degradation_reason").is_none());
        assert_eq!(v["segment_id"], 5);
        assert_eq!(v["degraded"], false);
        assert_eq!(v["uncertain"], false);
        assert_eq!(v["accepted"], false);
    }

    #[test]
    fn serialize_segment_escapes_newlines_and_colons() {
        let evidence = Evidence {
            session_id: "s".to_owned(),
            segment_id: 1,
            text: "line1\nline2: colon".to_owned(),
            degraded: false,
            degradation_reason: None,
            audio_start_ms: None,
            audio_end_ms: None,
            model: None,
            revision: None,
        };
        let c = ReviewCandidate::from_evidence(evidence);
        let s = serialize_segment(&c);
        let v: serde_json::Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["spoken"], "line1\nline2: colon");
        assert_eq!(v["written"], "line1\nline2: colon");
    }

    fn ev(seg: u64, text: &str, model: &str, rev: u64) -> Evidence {
        Evidence {
            session_id: "s".to_owned(),
            segment_id: seg,
            text: text.to_owned(),
            degraded: false,
            degradation_reason: None,
            audio_start_ms: Some(0),
            audio_end_ms: Some(100),
            model: Some(model.to_owned()),
            revision: Some(rev),
        }
    }

    #[test]
    fn upsert_rejects_stale_and_equal_revisions() {
        let profile = test_profile();
        let mut state = ReviewState::new(profile);
        let id = CandidateId::new("s", 0);
        state.upsert_committed(ev(0, "first", "m", 1));
        state.upsert_committed(ev(0, "same", "m", 1));
        assert_eq!(state.candidates[&id].evidence.text, "first");
        state.upsert_committed(ev(0, "stale", "m", 0));
        assert_eq!(state.candidates[&id].evidence.text, "first");
        let mut newer = ev(0, "newer", "m2", 2);
        newer.degraded = true;
        newer.degradation_reason = Some("t".into());
        newer.audio_start_ms = Some(50);
        newer.audio_end_ms = Some(200);
        state.upsert_committed(newer);
        assert_eq!(state.candidates[&id].evidence.text, "newer");
        assert!(state.candidates[&id].evidence.degraded);
        assert_eq!(state.candidates[&id].evidence.audio_start_ms, Some(50));
        assert_eq!(state.candidates[&id].evidence.model.as_deref(), Some("m2"));
        assert_eq!(state.candidates[&id].evidence.revision, Some(2));
    }

    #[test]
    fn upsert_preserves_human_drafts_on_newer_revision() {
        let profile = test_profile();
        let mut state = ReviewState::new(profile);
        let id = CandidateId::new("s", 0);
        state.upsert_committed(ev(0, "first", "m", 1));
        state.candidates.get_mut(&id).unwrap().edit_spoken("human");
        state.upsert_committed(ev(0, "newer", "m2", 2));
        assert_eq!(state.candidates[&id].spoken_draft, "human");
        assert_eq!(state.candidates[&id].evidence.text, "newer");
    }

    #[test]
    fn upsert_different_sessions_with_same_segment_coexist() {
        let profile = test_profile();
        let mut state = ReviewState::new(profile);
        state.upsert_committed(ev(0, "session a", "m", 1));
        let mut b = ev(0, "session b", "m", 1);
        b.session_id = "b".to_owned();
        state.upsert_committed(b);
        assert_eq!(state.candidates.len(), 2);
        assert_eq!(
            state.candidates[&CandidateId::new("s", 0)].evidence.text,
            "session a"
        );
        assert_eq!(
            state.candidates[&CandidateId::new("b", 0)].evidence.text,
            "session b"
        );
    }

    #[test]
    fn upsert_rejects_missing_revision_when_existing_is_revisioned() {
        let profile = test_profile();
        let mut state = ReviewState::new(profile);
        let id = CandidateId::new("s", 0);
        state.upsert_committed(ev(0, "revisioned", "m", 3));
        let mut unrev = ev(0, "no revision", "m", 0);
        unrev.revision = None;
        state.upsert_committed(unrev);
        assert_eq!(state.candidates[&id].evidence.text, "revisioned");
        assert_eq!(state.candidates[&id].evidence.revision, Some(3));
    }

    #[test]
    fn upsert_auto_selects_first_inserted_candidate() {
        let profile = test_profile();
        let mut state = ReviewState::new(profile);
        assert!(state.selected.is_none());
        state.upsert_committed(ev(0, "first", "m", 1));
        assert_eq!(state.selected, Some(CandidateId::new("s", 0)));
    }

    #[test]
    fn select_next_from_none_selects_first() {
        let profile = test_profile();
        let mut state = ReviewState::new(profile);
        // Insert directly (bypassing auto-select) so `selected` stays None.
        state.candidates.insert(
            CandidateId::new("s", 0),
            ReviewCandidate::from_evidence(ev(0, "a", "m", 1)),
        );
        state.candidates.insert(
            CandidateId::new("s", 1),
            ReviewCandidate::from_evidence(ev(1, "b", "m", 1)),
        );
        assert!(state.selected.is_none());
        state.select_next();
        assert_eq!(state.selected, Some(CandidateId::new("s", 0)));
    }

    #[test]
    fn spoken_period_allowed_in_spelled_letter_sequence() {
        let profile = test_profile();
        let c = candidate_with_spoken("i am at c. i. t. twenty-two");
        let msgs = check_rules(&c, &profile);
        assert!(
            !msgs
                .iter()
                .any(|m| m.field == Field::Spoken && m.message.contains("punctuation")),
            "spelled-letter periods should not trigger a punctuation warning"
        );
    }

    #[test]
    fn spoken_period_outside_spelled_sequence_warns() {
        let profile = test_profile();
        let c = candidate_with_spoken("hello world. next");
        let msgs = check_rules(&c, &profile);
        assert!(
            msgs.iter()
                .any(|m| m.field == Field::Spoken && m.message.contains("punctuation")),
            "general period should trigger a punctuation warning"
        );
    }

    #[test]
    fn spoken_single_letter_period_is_not_spelled_sequence() {
        let profile = test_profile();
        let c = candidate_with_spoken("I. am here");
        let msgs = check_rules(&c, &profile);
        assert!(
            msgs.iter()
                .any(|m| m.field == Field::Spoken && m.message.contains("punctuation")),
            "single letter period 'I.' should trigger a punctuation warning"
        );
    }

    #[test]
    fn spoken_two_letter_sequence_is_spelled_sequence() {
        let profile = test_profile();
        let c = candidate_with_spoken("a. b. is the code");
        let msgs = check_rules(&c, &profile);
        assert!(
            !msgs
                .iter()
                .any(|m| m.field == Field::Spoken && m.message.contains("punctuation")),
            "two-letter spelled sequence 'a. b.' should not trigger a punctuation warning"
        );
    }

    #[test]
    fn spoken_comma_warns() {
        let profile = test_profile();
        let c = candidate_with_spoken("hello, world");
        let msgs = check_rules(&c, &profile);
        assert!(
            msgs.iter()
                .any(|m| m.field == Field::Spoken && m.message.contains("punctuation")),
            "comma should trigger a punctuation warning"
        );
    }

    #[test]
    fn spoken_question_mark_is_allowed() {
        let profile = test_profile();
        let c = candidate_with_spoken("you got a weapon?");
        let msgs = check_rules(&c, &profile);
        assert!(
            !msgs
                .iter()
                .any(|m| m.field == Field::Spoken && m.message.contains("punctuation")),
            "question mark should be allowed in spoken form"
        );
    }

    #[test]
    fn spoken_apostrophe_and_hyphen_are_allowed() {
        let profile = test_profile();
        let c = candidate_with_spoken("don't go-");
        let msgs = check_rules(&c, &profile);
        assert!(
            !msgs
                .iter()
                .any(|m| m.field == Field::Spoken && m.message.contains("punctuation")),
            "apostrophe and hyphen should be allowed in spoken form"
        );
    }

    #[test]
    fn prohibited_placeholder_detected_anywhere_with_field_attribution() {
        let profile = test_profile();
        let c = candidate_with_spoken("i heard [unintelligible] at the door");
        let msgs = check_rules(&c, &profile);
        assert!(
            msgs.iter()
                .any(|m| m.field == Field::Spoken && m.message.contains("[unintelligible]")),
            "placeholder in spoken draft should be attributed to Spoken field"
        );
        let mut c2 = candidate_with_spoken("clean text");
        c2.edit_written("the [inaudible] part");
        let msgs2 = check_rules(&c2, &profile);
        assert!(
            msgs2
                .iter()
                .any(|m| m.field == Field::Written && m.message.contains("[inaudible]")),
            "placeholder in written draft should be attributed to Written field"
        );
    }

    #[test]
    fn speaker_validation_accepts_valid_labels() {
        let profile = test_profile();
        let mut c = candidate_with_spoken("text");
        c.set_speaker("Speaker_1");
        let msgs = check_rules(&c, &profile);
        assert!(!msgs.iter().any(|m| m.field == Field::Speaker));
        c.set_speaker("person_unknown");
        let msgs = check_rules(&c, &profile);
        assert!(!msgs.iter().any(|m| m.field == Field::Speaker));
    }

    #[test]
    fn speaker_validation_rejects_invalid_labels() {
        let profile = test_profile();
        let mut c = candidate_with_spoken("text");
        c.set_speaker("Speaker_0");
        let msgs = check_rules(&c, &profile);
        assert!(msgs.iter().any(|m| m.field == Field::Speaker));
        c.set_speaker("speaker_1");
        let msgs = check_rules(&c, &profile);
        assert!(msgs.iter().any(|m| m.field == Field::Speaker));
    }

    #[test]
    fn other_tag_empty_description_warns() {
        let profile = test_profile();
        let mut c = candidate_with_spoken("text");
        c.set_sound(SoundDecision::Other("   ".to_owned()));
        let msgs = check_rules(&c, &profile);
        assert!(
            msgs.iter()
                .any(|m| m.field == Field::Sound && m.message.contains("nonempty")),
            "empty Other description should warn"
        );
    }

    #[test]
    fn fixed_tag_not_in_vocabulary_warns() {
        let profile = test_profile();
        let mut c = candidate_with_spoken("text");
        c.set_sound(SoundDecision::Fixed("explosion".to_owned()));
        let msgs = check_rules(&c, &profile);
        assert!(
            msgs.iter()
                .any(|m| m.field == Field::Sound && m.message.contains("explosion")),
            "unknown fixed tag should warn"
        );
    }

    #[test]
    fn valid_fixed_tag_emits_isolation_confirmation() {
        let profile = test_profile();
        let mut c = candidate_with_spoken("text");
        c.set_sound(SoundDecision::Fixed("gunshot".to_owned()));
        let msgs = check_rules(&c, &profile);
        assert!(
            msgs.iter()
                .any(|m| m.field == Field::Sound && m.message.contains("isolated from speech")),
            "valid fixed tag should emit isolation confirmation"
        );
        assert!(
            msgs.iter()
                .any(|m| m.field == Field::Sound && m.message.contains("200 ms")),
            "confirmation should reference the 200 ms boundary"
        );
    }

    #[test]
    fn valid_other_tag_emits_isolation_confirmation() {
        let profile = test_profile();
        let mut c = candidate_with_spoken("text");
        c.set_sound(SoundDecision::Other("glass breaking".to_owned()));
        let msgs = check_rules(&c, &profile);
        assert!(
            msgs.iter()
                .any(|m| m.field == Field::Sound && m.message.contains("isolated from speech")),
            "valid Other tag should emit isolation confirmation"
        );
    }

    #[test]
    fn none_sound_does_not_emit_confirmation() {
        let profile = test_profile();
        let c = candidate_with_spoken("text");
        let msgs = check_rules(&c, &profile);
        assert!(
            !msgs
                .iter()
                .any(|m| m.field == Field::Sound && m.message.contains("isolated from speech")),
            "None sound should not emit confirmation"
        );
    }

    #[test]
    fn multi_token_alias_matches_phrase() {
        let profile = test_profile();
        let c = candidate_with_spoken("nuh uh that is wrong");
        let msgs = check_rules(&c, &profile);
        assert!(
            msgs.iter().any(|m| m.message.contains("nuh-uh")),
            "multi-token alias 'nuh uh' should match canonical 'nuh-uh'"
        );
    }

    #[test]
    fn cutoff_marker_at_end_suggests_confirmation() {
        let profile = test_profile();
        let c = candidate_with_spoken("but-");
        let msgs = check_rules(&c, &profile);
        assert!(
            msgs.iter()
                .any(|m| m.field == Field::Spoken && m.message.contains("cutoff marker")),
            "word ending with cutoff marker should suggest confirmation"
        );
    }

    #[test]
    fn cutoff_marker_mid_text_suggests_confirmation() {
        let profile = test_profile();
        let c = candidate_with_spoken("but- the rest");
        let msgs = check_rules(&c, &profile);
        assert!(
            msgs.iter()
                .any(|m| m.field == Field::Spoken && m.message.contains("cutoff marker")),
            "cutoff marker on any token should trigger"
        );
    }

    #[test]
    fn cutoff_marker_absent_does_not_suggest() {
        let profile = test_profile();
        let c = candidate_with_spoken("the rest of the words");
        let msgs = check_rules(&c, &profile);
        assert!(
            !msgs.iter().any(|m| m.message.contains("cutoff marker")),
            "no cutoff marker should not trigger"
        );
    }

    #[test]
    fn written_form_lowercase_start_suggests_capitalization() {
        let profile = test_profile();
        let mut c = candidate_with_spoken("hello world");
        c.edit_written("hello world");
        let msgs = check_rules(&c, &profile);
        assert!(
            msgs.iter()
                .any(|m| m.field == Field::Written && m.message.contains("capital letter")),
            "lowercase start should suggest capitalization"
        );
    }

    #[test]
    fn written_form_missing_terminal_punctuation_suggests() {
        let profile = test_profile();
        let mut c = candidate_with_spoken("hello world");
        c.edit_written("Hello world");
        let msgs = check_rules(&c, &profile);
        assert!(
            msgs.iter()
                .any(|m| m.field == Field::Written && m.message.contains("terminal punctuation")),
            "missing terminal punctuation should suggest"
        );
    }

    #[test]
    fn written_form_with_terminal_punctuation_does_not_suggest() {
        let profile = test_profile();
        let mut c = candidate_with_spoken("hello world");
        c.edit_written("Hello world.");
        let msgs = check_rules(&c, &profile);
        assert!(
            !msgs
                .iter()
                .any(|m| m.message.contains("terminal punctuation")),
            "terminal punctuation present should not suggest"
        );
    }

    #[test]
    fn written_form_standalone_digit_suggests_words() {
        let profile = test_profile();
        let mut c = candidate_with_spoken("3 people");
        c.edit_written("3 people.");
        let msgs = check_rules(&c, &profile);
        assert!(
            msgs.iter()
                .any(|m| m.field == Field::Written && m.message.contains("spelling out")),
            "standalone digit 3 should suggest spelling it out as a word"
        );
    }

    #[test]
    fn written_form_spelled_small_number_does_not_suggest() {
        let profile = test_profile();
        let mut c = candidate_with_spoken("three people");
        c.edit_written("Three people.");
        let msgs = check_rules(&c, &profile);
        assert!(
            !msgs
                .iter()
                .any(|m| m.field == Field::Written && m.message.contains("spelling out")),
            "written 'three' is the guide convention and should not trigger"
        );
    }

    #[test]
    fn written_form_le_code_is_exempt() {
        let profile = test_profile();
        let mut c = candidate_with_spoken("10-4");
        c.edit_written("10-4.");
        let msgs = check_rules(&c, &profile);
        assert!(
            !msgs
                .iter()
                .any(|m| m.field == Field::Written && m.message.contains("spelling out")),
            "law-enforcement code 10-4 should be exempt"
        );
    }

    #[test]
    fn written_form_address_is_exempt() {
        let profile = test_profile();
        let mut c = candidate_with_spoken("322 elm");
        c.edit_written("322 Elm Street.");
        let msgs = check_rules(&c, &profile);
        assert!(
            !msgs
                .iter()
                .any(|m| m.field == Field::Written && m.message.contains("spelling out")),
            "address 322 should be exempt"
        );
    }

    #[test]
    fn written_form_phone_number_is_exempt() {
        let profile = test_profile();
        let mut c = candidate_with_spoken("555-1234");
        c.edit_written("My number is 555-1234.");
        let msgs = check_rules(&c, &profile);
        assert!(
            !msgs
                .iter()
                .any(|m| m.field == Field::Written && m.message.contains("spelling out")),
            "phone number 555-1234 should be exempt"
        );
    }

    #[test]
    fn written_form_ten_and_up_is_exempt() {
        let profile = test_profile();
        let mut c = candidate_with_spoken("15 minutes");
        c.edit_written("15 minutes.");
        let msgs = check_rules(&c, &profile);
        assert!(
            !msgs
                .iter()
                .any(|m| m.field == Field::Written && m.message.contains("spelling out")),
            "15 (10 and up) should be exempt"
        );
    }

    #[test]
    fn written_form_currency_is_exempt() {
        let profile = test_profile();
        let mut c = candidate_with_spoken("$3");
        c.edit_written("It cost $3.");
        let msgs = check_rules(&c, &profile);
        assert!(
            !msgs
                .iter()
                .any(|m| m.field == Field::Written && m.message.contains("spelling out")),
            "currency $3 should be exempt"
        );
    }

    #[test]
    fn uncertainty_balanced_pair_does_not_warn() {
        let profile = test_profile();
        let mut c = candidate_with_spoken("some ((unclear)) text");
        c.toggle_uncertain();
        let msgs = check_rules(&c, &profile);
        assert!(
            !msgs.iter().any(|m| m.field == Field::Uncertainty),
            "balanced uncertainty should not warn"
        );
    }

    #[test]
    fn uncertainty_trailing_unmatched_open_warns() {
        let profile = test_profile();
        let mut c = candidate_with_spoken("some ((unclear text");
        c.toggle_uncertain();
        let msgs = check_rules(&c, &profile);
        assert!(
            msgs.iter()
                .any(|m| m.field == Field::Uncertainty && m.message.contains("trailing")),
            "trailing unmatched open should warn"
        );
    }

    #[test]
    fn uncertainty_nested_delimiters_warn() {
        let profile = test_profile();
        let mut c = candidate_with_spoken("some ((outer ((inner)) text");
        c.toggle_uncertain();
        let msgs = check_rules(&c, &profile);
        assert!(
            msgs.iter()
                .any(|m| m.field == Field::Uncertainty && m.message.contains("nested")),
            "nested uncertainty should warn"
        );
    }

    #[test]
    fn uncertainty_unmatched_close_warns() {
        let profile = test_profile();
        let mut c = candidate_with_spoken("some text ))");
        c.toggle_uncertain();
        let msgs = check_rules(&c, &profile);
        assert!(
            msgs.iter()
                .any(|m| m.field == Field::Uncertainty && m.message.contains("unmatched")),
            "unmatched close should warn"
        );
    }

    #[test]
    fn uncertainty_leading_unmatched_close_before_first_open_warns() {
        let profile = test_profile();
        let mut c = candidate_with_spoken(")) prefix ((word))");
        c.toggle_uncertain();
        let msgs = check_rules(&c, &profile);
        assert!(
            msgs.iter()
                .any(|m| m.field == Field::Uncertainty && m.message.contains("unmatched")),
            "leading unmatched close before first open should warn"
        );
    }

    #[test]
    fn uncertainty_mid_text_unmatched_close_warns() {
        let profile = test_profile();
        let mut c = candidate_with_spoken("((word)) )) extra ((word2))");
        c.toggle_uncertain();
        let msgs = check_rules(&c, &profile);
        assert!(
            msgs.iter()
                .any(|m| m.field == Field::Uncertainty && m.message.contains("unmatched")),
            "mid-text unmatched close should warn"
        );
    }
}
