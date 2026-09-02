use crate::clipboard::{Clipboard, HostClipboard};
use crate::pipewire::{self, Source};
use crate::profile::Profile;
use crate::protocol::{Transcript, Validator};
use crate::review::{self, ReviewState};
use crate::session::{self, Config, Handle, Message};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, TryRecvError};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    Idle,
    Loading,
    Listening,
    Stopping,
    /// Graceful stop requested for a pause: the session is still draining
    /// its final canonical events and has not yet reached a clean exit.
    Pausing,
    Paused,
    Completed,
    Failed,
    Cancelling,
}

impl State {
    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "Idle",
            Self::Loading => "Loading",
            Self::Listening => "Listening",
            Self::Stopping => "Stopping",
            Self::Pausing => "Pausing",
            Self::Paused => "Paused",
            Self::Completed => "Completed",
            Self::Failed => "Failed",
            Self::Cancelling => "Cancelling",
        }
    }

    pub fn is_active(self) -> bool {
        matches!(
            self,
            Self::Loading | Self::Listening | Self::Stopping | Self::Pausing | Self::Cancelling
        )
    }
}

#[derive(Debug)]
pub struct App {
    pub state: State,
    pub sources: Vec<Source>,
    pub selected: Option<usize>,
    pub audit: Option<String>,
    pub audit_edit: Option<String>,
    pub confirm_cancel: bool,
    pub transcript: Transcript,
    pub error: Option<String>,
    pub diagnostics: VecDeque<String>,
    pub no_color: bool,
    /// Candidate segment pinned for review. The pin survives transcript
    /// clears and session boundaries; it is a UI projection, never a
    /// runtime or journal fact.
    pub pinned: Option<PinnedSegment>,
    /// Last explicit copy outcome, shown until the next copy attempt.
    pub copy_status: Option<CopyStatus>,
    /// Tromso review state: candidates, profile, selection.
    pub review: ReviewState,
    /// Active modal review editor buffer (like `audit_edit`).
    pub review_edit: Option<ReviewBuffer>,
    validator: Validator,
    session: Option<Handle>,
    messages: Option<Receiver<Message>>,
    exit_when_done: bool,
    ctrl_c_exit: bool,
    cancel_to_idle: bool,
    /// A graceful stop was requested as a pause. When the session reaches a
    /// clean exit with this set, the app transitions to `Paused` (retaining
    /// the transcript) instead of `Completed`. Cleared on any new start.
    pause_requested: bool,
    protocol_failure: Option<String>,
    clipboard: Box<dyn Clipboard>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PinnedSegment {
    pub segment_id: u64,
    pub text: String,
    pub degraded: bool,
    pub degradation_reason: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CopyStatus {
    Copied { characters: usize },
    Failed { error: String },
}

/// Which review field is being edited in the modal editor.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReviewEdit {
    Spoken,
    Written,
    Speaker,
    Role,
    Sound,
}

impl ReviewEdit {
    pub fn label(self) -> &'static str {
        match self {
            Self::Spoken => "spoken",
            Self::Written => "written",
            Self::Speaker => "speaker",
            Self::Role => "role",
            Self::Sound => "sound",
        }
    }

    /// The current value of the field for the given candidate, used to seed
    /// the modal buffer.
    pub fn current_value(&self, candidate: &crate::review::ReviewCandidate) -> String {
        match self {
            Self::Spoken => candidate.spoken_draft.clone(),
            Self::Written => candidate.written_draft.clone(),
            Self::Speaker => candidate.speaker.clone(),
            Self::Role => candidate.role.clone(),
            Self::Sound => candidate.sound.render(),
        }
    }

    /// Commit the buffer value to the candidate. This is the single point
    /// where a human edit is applied and `human_revision` is incremented.
    pub fn commit(&self, candidate: &mut crate::review::ReviewCandidate, value: &str) {
        match self {
            Self::Spoken => candidate.edit_spoken(value),
            Self::Written => candidate.edit_written(value),
            Self::Speaker => candidate.set_speaker(value),
            Self::Role => candidate.set_role(value),
            Self::Sound => candidate.set_sound(crate::review::SoundDecision::parse(value)),
        }
    }
}

/// The modal review editor buffer. Keystrokes mutate only this buffer; the
/// candidate is touched exactly once, on Enter (commit). Esc discards.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReviewBuffer {
    pub field: ReviewEdit,
    pub value: String,
}

impl App {
    pub fn new(no_color: bool) -> Result<Self, Vec<String>> {
        Self::with_clipboard(no_color, Box::new(HostClipboard::new()))
    }

    /// Construct with an injected clipboard so tests never touch a desktop
    /// session. A profile load failure is a visible app failure, never a
    /// silent fallback.
    pub fn with_clipboard(
        no_color: bool,
        clipboard: Box<dyn Clipboard>,
    ) -> Result<Self, Vec<String>> {
        let profile = Profile::load_default()?;
        let review = ReviewState::new(profile);
        Ok(Self {
            state: State::Idle,
            sources: Vec::new(),
            selected: None,
            audit: None,
            audit_edit: None,
            confirm_cancel: false,
            transcript: Transcript::default(),
            error: None,
            diagnostics: VecDeque::new(),
            no_color,
            pinned: None,
            copy_status: None,
            review,
            review_edit: None,
            validator: Validator::default(),
            session: None,
            messages: None,
            exit_when_done: false,
            ctrl_c_exit: false,
            cancel_to_idle: false,
            pause_requested: false,
            protocol_failure: None,
            clipboard,
        })
    }

    pub fn refresh_sources(&mut self) {
        self.selected = None;
        match pipewire::enumerate() {
            Ok(sources) => {
                self.sources = sources;
                self.error = None;
                if self.state == State::Failed {
                    self.state = State::Idle;
                }
            }
            Err(error) => {
                self.sources.clear();
                self.error = Some(error);
                self.state = State::Failed;
            }
        }
    }

    fn start(&mut self) {
        let Some(selected) = self
            .selected
            .and_then(|index| self.sources.get(index))
            .cloned()
        else {
            self.error = Some("Select a PipeWire source before starting.".to_owned());
            return;
        };
        let refreshed = match pipewire::enumerate() {
            Ok(sources) => sources,
            Err(error) => {
                self.fail(format!("Could not revalidate the selected source: {error}"));
                return;
            }
        };
        let Some(index) = pipewire::revalidate(&refreshed, &selected) else {
            self.source_invalidated(refreshed);
            return;
        };
        self.sources = refreshed;
        self.selected = Some(index);
        let config = Config {
            source: selected.node_name,
            audit: self.audit.clone(),
        };
        match session::spawn(&config) {
            Ok((handle, messages)) => {
                self.session = Some(handle);
                self.messages = Some(messages);
                self.validator = Validator::default();
                self.transcript = Transcript::default();
                self.error = None;
                self.diagnostics.clear();
                self.state = State::Loading;
                self.exit_when_done = false;
                self.ctrl_c_exit = false;
                self.cancel_to_idle = false;
                self.pause_requested = false;
                self.protocol_failure = None;
            }
            Err(error) => self.fail(error),
        }
    }

    /// The selected source disappeared or changed during revalidation.
    /// Transition to Idle so the source selector is visible and the user can
    /// pick a replacement. The pin is retained (it is a human review choice,
    /// not a runtime fact). Reset pause_requested so a stale flag cannot
    /// convert an unrelated future exit into a Paused state.
    fn source_invalidated(&mut self, refreshed: Vec<pipewire::Source>) {
        self.sources = refreshed;
        self.selected = None;
        self.error =
            Some("The selected source disappeared or changed. Select it again.".to_owned());
        self.state = State::Idle;
        self.pause_requested = false;
    }

    pub fn drain_messages(&mut self) -> Option<i32> {
        loop {
            let message = match self.messages.as_ref().map(Receiver::try_recv) {
                Some(Ok(message)) => message,
                Some(Err(TryRecvError::Empty)) | None => return None,
                Some(Err(TryRecvError::Disconnected)) => {
                    self.messages = None;
                    return None;
                }
            };
            if let Some(exit) = self.handle_message(message) {
                return Some(exit);
            }
        }
    }

    fn handle_message(&mut self, message: Message) -> Option<i32> {
        match message {
            Message::JsonLine(line) => match self.validator.parse_and_validate(&line) {
                Ok(event) => {
                    self.transcript.apply(&event);
                    // Mirror committed events into the review state.
                    if event.state == crate::protocol::EventState::Committed {
                        let evidence = crate::review::Evidence {
                            session_id: event.session_id.clone(),
                            segment_id: event.segment_id,
                            text: event.text.clone(),
                            degraded: event.degraded,
                            degradation_reason: event.degradation_reason.clone(),
                            audio_start_ms: Some(event.audio_start_ms),
                            audio_end_ms: Some(event.audio_end_ms),
                            model: Some(event.model.clone()),
                            revision: Some(event.revision),
                        };
                        self.review.upsert_committed(evidence);
                    }
                }
                Err(error) => self.protocol_error(error),
            },
            Message::ProtocolError(error) => self.protocol_error(error),
            Message::Diagnostic(line) => {
                if line == "cascade: ready" && self.state == State::Loading {
                    self.state = State::Listening;
                }
                if self.diagnostics.len() == 20 {
                    self.diagnostics.pop_front();
                }
                self.diagnostics.push_back(line);
            }
            Message::Exited { code, signal } => {
                self.session = None;
                self.messages = None;
                if self.ctrl_c_exit {
                    return Some(130);
                }
                if self.cancel_to_idle {
                    self.reset_to_idle();
                    return None;
                }
                if let Some(error) = self.protocol_failure.take() {
                    self.fail(error);
                } else if code == Some(0) {
                    // A clean exit after a requested pause becomes a Paused
                    // session: the transcript is retained for review and the
                    // old handle/receiver are cleared. A clean exit without a
                    // pause request is a Completed session.
                    if self.pause_requested {
                        self.state = State::Paused;
                    } else {
                        self.state = State::Completed;
                    }
                } else {
                    let status = code.map_or_else(
                        || format!("signal {}", signal.unwrap_or_default()),
                        |value| format!("status {value}"),
                    );
                    let detail = self.diagnostics.back().cloned().unwrap_or_default();
                    self.fail(if detail.is_empty() {
                        format!("Cascade exited with {status}.")
                    } else {
                        format!("Cascade exited with {status}: {detail}")
                    });
                }
                if self.exit_when_done {
                    return Some(if code == Some(0) { 0 } else { 1 });
                }
            }
        }
        None
    }

    fn protocol_error(&mut self, error: String) {
        if self.protocol_failure.is_none() {
            self.protocol_failure = Some(error);
            if let Some(handle) = &self.session {
                handle.cancel();
            }
            self.state = State::Cancelling;
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> Option<i32> {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            if self.state.is_active() {
                self.ctrl_c_exit = true;
                self.state = State::Cancelling;
                if let Some(handle) = &self.session {
                    handle.cancel();
                }
                return None;
            }
            return Some(130);
        }
        if self.audit_edit.is_some() {
            return self.handle_audit_key(key);
        }
        if self.review_edit.is_some() {
            return self.handle_review_key(key);
        }
        if self.confirm_cancel {
            match key.code {
                KeyCode::Char('x') => {
                    self.confirm_cancel = false;
                    self.cancel_to_idle = true;
                    self.state = State::Cancelling;
                    if let Some(handle) = &self.session {
                        handle.cancel();
                    }
                }
                KeyCode::Esc => self.confirm_cancel = false,
                _ => {}
            }
            return None;
        }
        match key.code {
            KeyCode::Esc if self.state == State::Failed || self.state == State::Completed => {
                self.reset_to_idle();
            }
            KeyCode::Up | KeyCode::Char('k') if self.state == State::Idle => self.select_previous(),
            KeyCode::Down | KeyCode::Char('j') if self.state == State::Idle => self.select_next(),
            KeyCode::Char('r') if self.state == State::Idle => self.refresh_sources(),
            KeyCode::Char('a') if self.state == State::Idle => {
                self.audit_edit = Some(self.audit.clone().unwrap_or_default());
            }
            KeyCode::Enter if self.state == State::Idle => self.start(),
            KeyCode::Char('s') if self.state == State::Idle => self.start(),
            KeyCode::Char('s') if self.state == State::Listening => self.graceful_stop(false),
            KeyCode::Char('p') if self.state == State::Listening => self.pause(),
            KeyCode::Char('p') if self.state == State::Paused => self.resume(),
            // While Pausing, `p` is a no-op: the session is still draining
            // to a clean exit and cannot be resumed or re-paused yet.
            KeyCode::Char('c') if self.state == State::Paused => self.clear_transcript(),
            KeyCode::Char('n') if self.state == State::Paused => self.pin_candidate(),
            KeyCode::Char('m') if self.state == State::Paused => self.copy_selected(),
            // Review navigation and editing (Paused only).
            KeyCode::Tab if self.state == State::Paused => self.review.select_next(),
            KeyCode::BackTab if self.state == State::Paused => self.review.select_previous(),
            KeyCode::Char('e') if self.state == State::Paused => {
                self.open_review_editor(ReviewEdit::Spoken);
            }
            KeyCode::Char('w') if self.state == State::Paused => {
                self.open_review_editor(ReviewEdit::Written);
            }
            KeyCode::Char('t') if self.state == State::Paused => {
                self.open_review_editor(ReviewEdit::Speaker);
            }
            KeyCode::Char('o') if self.state == State::Paused => {
                self.open_review_editor(ReviewEdit::Role);
            }
            KeyCode::Char('g') if self.state == State::Paused => {
                self.open_review_editor(ReviewEdit::Sound);
            }
            KeyCode::Char('u') if self.state == State::Paused => {
                if let Some(candidate) = self.review.selected_candidate() {
                    candidate.toggle_uncertain();
                }
            }
            KeyCode::Char('a') if self.state == State::Paused => {
                if let Some(candidate) = self.review.selected_candidate() {
                    if candidate.accepted {
                        candidate.reject();
                    } else {
                        candidate.accept();
                    }
                }
            }
            // Distinct copy actions per field; none default to another.
            KeyCode::Char('y') if self.state == State::Paused => {
                self.copy_review_field(ReviewEdit::Spoken);
            }
            KeyCode::Char('W') if self.state == State::Paused => {
                self.copy_review_field(ReviewEdit::Written);
            }
            KeyCode::Char('T') if self.state == State::Paused => {
                self.copy_review_field(ReviewEdit::Speaker);
            }
            KeyCode::Char('O') if self.state == State::Paused => {
                self.copy_review_field(ReviewEdit::Role);
            }
            KeyCode::Char('G') if self.state == State::Paused => {
                self.copy_review_field(ReviewEdit::Sound);
            }
            KeyCode::Char('Y') if self.state == State::Paused => self.copy_review_segment(),
            KeyCode::Char('x') if self.state.is_active() && self.state != State::Cancelling => {
                self.confirm_cancel = true;
            }
            KeyCode::Char('q') if self.state.is_active() => self.graceful_stop(true),
            KeyCode::Char('q') => return Some(0),
            _ => {}
        }
        None
    }

    fn handle_audit_key(&mut self, key: KeyEvent) -> Option<i32> {
        match key.code {
            KeyCode::Esc => self.audit_edit = None,
            KeyCode::Enter => {
                let value = self.audit_edit.take().unwrap_or_default();
                self.audit = if value.trim().is_empty() {
                    None
                } else {
                    Some(value)
                };
            }
            KeyCode::Backspace => {
                self.audit_edit.as_mut().expect("editing").pop();
            }
            KeyCode::Char(character) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.audit_edit.as_mut().expect("editing").push(character);
            }
            _ => {}
        }
        None
    }

    /// Open the modal editor for a review field, seeding the buffer from the
    /// candidate's current value.
    fn open_review_editor(&mut self, field: ReviewEdit) {
        if let Some(candidate) = self.review.selected_candidate() {
            let value = field.current_value(candidate);
            self.review_edit = Some(ReviewBuffer { field, value });
        }
    }

    fn handle_review_key(&mut self, key: KeyEvent) -> Option<i32> {
        let buffer = self.review_edit.as_mut()?;
        match key.code {
            // Esc discards the buffer; the candidate is untouched.
            KeyCode::Esc => self.review_edit = None,
            // Enter commits the buffer exactly once.
            KeyCode::Enter => {
                let value = buffer.value.clone();
                let field = buffer.field;
                self.review_edit = None;
                if let Some(candidate) = self.review.selected_candidate() {
                    field.commit(candidate, &value);
                }
            }
            // Keystrokes mutate only the buffer, never the candidate.
            KeyCode::Backspace => {
                buffer.value.pop();
            }
            KeyCode::Char(character) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                buffer.value.push(character);
            }
            _ => {}
        }
        None
    }

    fn graceful_stop(&mut self, exit: bool) {
        self.exit_when_done |= exit;
        if self.state != State::Cancelling {
            self.state = State::Stopping;
            if let Some(handle) = &self.session {
                handle.graceful_stop();
            }
        }
    }

    /// Pause: gracefully flush and stop the current native session. The
    /// session handle and receiver are retained so the wrapper can flush its
    /// final canonical events (endpoints, pending corrections) and reach a
    /// clean exit; only then does the app transition to `Paused`, retaining
    /// the transcript for review. This is a graceful stop, never a hard
    /// cancellation: no `Cancel` is sent and no final event is discarded.
    fn pause(&mut self) {
        if self.state != State::Listening {
            return;
        }
        self.pause_requested = true;
        self.state = State::Pausing;
        if let Some(handle) = &self.session {
            handle.graceful_stop();
        }
    }

    /// Resume: only valid from the terminal `Paused` state (after the old
    /// session reached a clean exit). Revalidates the selected PipeWire
    /// identity and starts a new session generation; the transcript
    /// projection is reset so the new session's canonical stream is the only
    /// source of truth. The pin is deliberately retained because it is a
    /// human review choice, not a runtime fact.
    fn resume(&mut self) {
        if self.state != State::Paused {
            return;
        }
        self.start();
    }

    /// Deliberate clear: empties the live transcript projection only. It
    /// never touches the native runtime, the canonical journal, or the pin,
    /// and it is only offered while paused so it cannot race a live session.
    fn clear_transcript(&mut self) {
        if self.state != State::Paused {
            return;
        }
        self.transcript = Transcript::default();
    }

    /// Pin the candidate segment: the newest committed segment, falling back
    /// to the newest correction-pending segment. The pin is a UI projection
    /// and survives clears and session boundaries.
    fn pin_candidate(&mut self) {
        if self.state != State::Paused {
            return;
        }
        let candidate = self
            .transcript
            .committed
            .last()
            .or_else(|| self.transcript.pending.values().next_back());
        let Some(candidate) = candidate else {
            return;
        };
        self.pinned = Some(PinnedSegment {
            segment_id: candidate.segment_id,
            text: candidate.text.clone(),
            degraded: candidate.degraded,
            degradation_reason: candidate.degradation_reason.clone(),
        });
    }

    /// Explicit copy of the selected text: the pinned segment when one
    /// exists, otherwise the newest committed segment. The outcome is always
    /// visible; a clipboard failure is reported, never swallowed.
    fn copy_selected(&mut self) {
        if self.state != State::Paused {
            return;
        }
        let text = match self.pinned.as_ref() {
            Some(pinned) => pinned.text.clone(),
            None => match self.transcript.committed.last() {
                Some(segment) => segment.text.clone(),
                None => {
                    self.copy_status = Some(CopyStatus::Failed {
                        error: "no text selected to copy".to_owned(),
                    });
                    return;
                }
            },
        };
        self.copy_status = match self.clipboard.copy(&text) {
            Ok(()) => Some(CopyStatus::Copied {
                characters: text.chars().count(),
            }),
            Err(error) => Some(CopyStatus::Failed { error }),
        };
    }

    /// Copy a specific review field of the selected candidate to the
    /// clipboard. Each field has its own key and action; outside the editor
    /// they never default to one another.
    fn copy_review_field(&mut self, field: ReviewEdit) {
        if self.state != State::Paused {
            return;
        }
        let Some(candidate) = self.review.selected_candidate() else {
            self.copy_status = Some(CopyStatus::Failed {
                error: "no review candidate selected".to_owned(),
            });
            return;
        };
        let text = field.current_value(candidate);
        if text.is_empty() {
            self.copy_status = Some(CopyStatus::Failed {
                error: format!("{} field is empty", field.label()),
            });
            return;
        }
        self.copy_status = match self.clipboard.copy(&text) {
            Ok(()) => Some(CopyStatus::Copied {
                characters: text.chars().count(),
            }),
            Err(error) => Some(CopyStatus::Failed { error }),
        };
    }

    /// Copy the deterministic structured complete-segment serialization.
    fn copy_review_segment(&mut self) {
        if self.state != State::Paused {
            return;
        }
        let Some(candidate) = self.review.selected_candidate() else {
            self.copy_status = Some(CopyStatus::Failed {
                error: "no review candidate selected".to_owned(),
            });
            return;
        };
        let text = review::serialize_segment(candidate);
        self.copy_status = match self.clipboard.copy(&text) {
            Ok(()) => Some(CopyStatus::Copied {
                characters: text.chars().count(),
            }),
            Err(error) => Some(CopyStatus::Failed { error }),
        };
    }

    fn select_previous(&mut self) {
        if self.sources.is_empty() {
            return;
        }
        self.selected = Some(self.selected.map_or(self.sources.len() - 1, |index| {
            index.checked_sub(1).unwrap_or(self.sources.len() - 1)
        }));
        self.error = None;
    }

    fn select_next(&mut self) {
        if self.sources.is_empty() {
            return;
        }
        self.selected = Some(
            self.selected
                .map_or(0, |index| (index + 1) % self.sources.len()),
        );
        self.error = None;
    }

    fn fail(&mut self, error: String) {
        self.error = Some(error);
        self.state = State::Failed;
    }

    fn reset_to_idle(&mut self) {
        self.state = State::Idle;
        self.error = None;
        self.confirm_cancel = false;
        self.exit_when_done = false;
        self.ctrl_c_exit = false;
        self.cancel_to_idle = false;
        self.pause_requested = false;
        self.protocol_failure = None;
        self.copy_status = None;
        self.review_edit = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyEvent;

    #[test]
    fn readiness_requires_the_exact_diagnostic() {
        let mut app = App::new(false).expect("embedded profile is valid");
        app.state = State::Loading;
        app.handle_message(Message::Diagnostic("loading models".to_owned()));
        assert_eq!(app.state, State::Loading);
        app.handle_message(Message::Diagnostic("cascade: ready".to_owned()));
        assert_eq!(app.state, State::Listening);
    }

    #[test]
    fn start_requires_deliberate_source_selection() {
        let mut app = App::new(false).expect("embedded profile is valid");
        app.handle_key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::NONE));
        assert_eq!(app.state, State::Idle);
        assert!(app.error.as_deref().unwrap().contains("Select"));
    }

    #[test]
    fn audit_editor_saves_only_explicit_nonblank_text() {
        let mut app = App::new(false).expect("embedded profile is valid");
        app.handle_key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
        app.handle_key(KeyEvent::new(KeyCode::Char('/'), KeyModifiers::NONE));
        app.handle_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(app.audit.as_deref(), Some("/x"));
        app.handle_key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
        for _ in 0..2 {
            app.handle_key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
        }
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(app.audit, None);
    }

    #[test]
    fn capture_failure_with_nonzero_exit_fails_the_session() {
        // A capture/format failure surfaces as a nonzero exit plus a
        // diagnostic line. The app must surface it as a Failed session with
        // the diagnostic detail, not as a clean completion.
        let mut app = App::new(false).expect("embedded profile is valid");
        app.state = State::Listening;
        app.handle_message(Message::Diagnostic(
            "cascade: capture failed with status 19".to_owned(),
        ));
        app.handle_message(Message::Exited {
            code: Some(1),
            signal: None,
        });
        assert_eq!(app.state, State::Failed);
        let error = app.error.as_deref().expect("failure must carry an error");
        assert!(error.contains("status 1"));
        assert!(error.contains("capture failed with status 19"));
    }

    #[test]
    fn clean_exit_after_ready_completes_without_failure() {
        // A graceful stop that reaches end-of-input exits zero and must be a
        // Completed session, not a failure.
        let mut app = App::new(false).expect("embedded profile is valid");
        app.state = State::Listening;
        app.handle_message(Message::Diagnostic("cascade: ready".to_owned()));
        app.handle_message(Message::Exited {
            code: Some(0),
            signal: None,
        });
        assert_eq!(app.state, State::Completed);
        assert!(app.error.is_none());
    }

    #[test]
    fn diagnostics_interleave_with_jsonl_without_breaking_order() {
        // Diagnostics arrive on a separate thread from canonical JSONL. The
        // app must apply a valid event and still accept later diagnostics in
        // the same drain without corrupting transcript state.
        let mut app = App::new(false).expect("embedded profile is valid");
        app.state = State::Listening;
        let event = br#"{"sequence":0,"monotonic_ms":0,"session_id":"s","track_id":"interactive","segment_id":0,"revision":0,"state":"model_final","audio_start_ms":0,"audio_end_ms":100,"model":"nemo:nemotron-streaming-en","latency_ms":4,"text":"hello","degraded":false,"degradation_reason":null}"#;
        app.handle_message(Message::JsonLine(event.to_vec()));
        assert_eq!(app.transcript.pending.len(), 1);
        app.handle_message(Message::Diagnostic("loading models".to_owned()));
        assert_eq!(app.transcript.pending.len(), 1);
        assert_eq!(
            app.diagnostics.back().map(String::as_str),
            Some("loading models")
        );
    }

    #[derive(Debug)]
    struct FakeClipboard {
        copied: Vec<String>,
        fail: bool,
    }

    impl Clipboard for FakeClipboard {
        fn copy(&mut self, text: &str) -> Result<(), String> {
            if self.fail {
                return Err("clipboard unavailable".to_owned());
            }
            self.copied.push(text.to_owned());
            Ok(())
        }
    }

    /// A recording clipboard that exposes its payload log for assertions.
    /// The `App` owns the `Box<dyn Clipboard>`, so the test constructs the
    /// app with a shared `Arc<Mutex<...>>` to read back the exact payloads.
    #[derive(Debug, Default)]
    struct RecordingClipboard {
        payloads: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    }

    impl Clipboard for RecordingClipboard {
        fn copy(&mut self, text: &str) -> Result<(), String> {
            self.payloads.lock().unwrap().push(text.to_owned());
            Ok(())
        }
    }

    fn app_with_fake_clipboard(fail: bool) -> App {
        App::with_clipboard(
            false,
            Box::new(FakeClipboard {
                copied: Vec::new(),
                fail,
            }),
        )
        .expect("embedded profile is valid")
    }

    fn app_with_recording_clipboard() -> (App, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        let payloads = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let app = App::with_clipboard(
            false,
            Box::new(RecordingClipboard {
                payloads: payloads.clone(),
            }),
        )
        .expect("embedded profile is valid");
        (app, payloads)
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn model_final_event(sequence: u64, segment: u64, text: &str) -> Vec<u8> {
        format!(
            r#"{{"sequence":{sequence},"monotonic_ms":{sequence},"session_id":"s","track_id":"interactive","segment_id":{segment},"revision":0,"state":"model_final","audio_start_ms":0,"audio_end_ms":100,"model":"nemo:nemotron-streaming-en","latency_ms":4,"text":"{text}","degraded":false,"degradation_reason":null}}"#
        )
        .into_bytes()
    }

    /// Install a real (detached) session handle so pause's `graceful_stop`
    /// has a live control channel to signal. The handle is dropped at the
    /// end of the test, which sends a harmless `Cancel` to a channel with no
    /// manager.
    fn install_handle(app: &mut App) {
        app.session = Some(Handle::detached());
    }

    #[test]
    fn pause_requires_listening_and_requests_a_graceful_stop() {
        let mut app = app_with_fake_clipboard(false);
        // Pause is a no-op while idle.
        app.handle_key(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE));
        assert_eq!(app.state, State::Idle);

        app.state = State::Listening;
        install_handle(&mut app);
        app.handle_message(Message::JsonLine(model_final_event(0, 0, "hello world")));
        app.handle_key(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE));
        // Pause requests a graceful stop; the session is retained while it
        // drains to a clean exit (it becomes Paused only after Exited).
        assert_eq!(app.state, State::Pausing);
        assert!(app.session.is_some());
        assert_eq!(app.transcript.pending.len(), 1);
    }

    #[test]
    fn pause_isolates_late_events_from_the_old_session() {
        // The real isolation invariant: pause is a graceful stop that drains
        // to a clean exit, then transitions to Paused and clears the old
        // handle/receiver. After that, a late send on the old session's
        // sender cannot enter the app's state, while a send on the new
        // session's sender can.
        let (old_tx, old_rx) = std::sync::mpsc::channel();
        let (new_tx, new_rx) = std::sync::mpsc::channel();

        let mut app = app_with_fake_clipboard(false);
        app.state = State::Listening;
        install_handle(&mut app);
        app.messages = Some(old_rx);
        app.handle_message(Message::JsonLine(model_final_event(
            0,
            0,
            "old session text",
        )));
        assert_eq!(app.transcript.pending.len(), 1);

        // Pause requests a graceful stop; the session is still draining.
        app.handle_key(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE));
        assert_eq!(app.state, State::Pausing);
        assert!(app.session.is_some());
        assert!(app.messages.is_some());

        // The wrapper flushes a final canonical event (contiguous sequence
        // and segment), then exits cleanly.
        old_tx
            .send(Message::JsonLine(model_final_event(1, 1, "final flush")))
            .unwrap();
        old_tx
            .send(Message::Exited {
                code: Some(0),
                signal: None,
            })
            .unwrap();
        assert!(app.drain_messages().is_none());
        // The clean exit after a requested pause becomes Paused, retaining
        // the transcript and clearing the old handle/receiver.
        assert_eq!(app.state, State::Paused);
        assert!(app.session.is_none());
        assert!(app.messages.is_none());
        assert_eq!(app.transcript.pending.len(), 2);

        // A late send on the old session's sender cannot be delivered: the
        // old receiver is gone, so the send fails rather than mutating the
        // paused projection.
        assert!(
            old_tx
                .send(Message::JsonLine(model_final_event(2, 2, "late old event")))
                .is_err()
        );
        assert_eq!(app.transcript.pending.len(), 2);
        assert_eq!(app.state, State::Paused);

        // A new session's receiver is installed (resume does this through
        // `start`); its events are admitted normally. The validator is reset
        // so the new session's canonical stream is the only source of truth.
        app.state = State::Loading;
        app.transcript = Transcript::default();
        app.validator = Validator::default();
        app.messages = Some(new_rx);
        new_tx
            .send(Message::JsonLine(model_final_event(
                0,
                0,
                "new session text",
            )))
            .unwrap();
        assert!(app.drain_messages().is_none());
        assert_eq!(app.transcript.pending.len(), 1);
        assert_eq!(
            app.transcript.pending.get(&0).map(|s| s.text.as_str()),
            Some("new session text")
        );
    }

    #[test]
    fn clear_is_deliberate_and_only_while_paused() {
        let mut app = app_with_fake_clipboard(false);
        // Clear is a no-op while listening.
        app.state = State::Listening;
        app.handle_message(Message::JsonLine(model_final_event(0, 0, "keep me")));
        app.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE));
        assert_eq!(app.transcript.pending.len(), 1);

        // Pause requests a graceful stop; the session drains to a clean
        // exit before becoming Paused.
        app.handle_key(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE));
        assert_eq!(app.state, State::Pausing);
        app.handle_message(Message::Exited {
            code: Some(0),
            signal: None,
        });
        assert_eq!(app.state, State::Paused);
        app.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE));
        assert!(app.transcript.pending.is_empty());
        assert!(app.transcript.committed.is_empty());
        assert!(app.transcript.provisional.is_none());
    }

    #[test]
    fn pin_selects_newest_committed_then_pending_and_survives_clear() {
        let mut app = app_with_fake_clipboard(false);
        app.state = State::Paused;
        // No candidate yet: pin is a no-op.
        app.handle_key(KeyEvent::new(KeyCode::Char('n'), KeyModifiers::NONE));
        assert!(app.pinned.is_none());

        // A pending segment is pinned when nothing is committed.
        app.handle_message(Message::JsonLine(model_final_event(0, 0, "pending text")));
        app.handle_key(KeyEvent::new(KeyCode::Char('n'), KeyModifiers::NONE));
        assert_eq!(
            app.pinned.as_ref().map(|p| p.text.as_str()),
            Some("pending text")
        );

        // A committed segment takes precedence over pending.
        app.transcript.committed.push(crate::protocol::TextSegment {
            segment_id: 1,
            text: "committed text".to_owned(),
            degraded: false,
            degradation_reason: None,
        });
        app.handle_key(KeyEvent::new(KeyCode::Char('n'), KeyModifiers::NONE));
        assert_eq!(
            app.pinned.as_ref().map(|p| p.text.as_str()),
            Some("committed text")
        );

        // The pin survives a deliberate clear.
        app.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE));
        assert!(app.transcript.pending.is_empty());
        assert!(app.transcript.committed.is_empty());
        assert_eq!(
            app.pinned.as_ref().map(|p| p.text.as_str()),
            Some("committed text")
        );
    }

    #[test]
    fn copy_prefers_pin_and_reports_success_and_failure_visibly() {
        let mut app = app_with_fake_clipboard(false);
        // Copy is a no-op while not paused.
        app.state = State::Listening;
        app.handle_key(KeyEvent::new(KeyCode::Char('m'), KeyModifiers::NONE));
        assert!(app.copy_status.is_none());
        app.state = State::Paused;

        // No text selected: a visible failure, not a silent success.
        app.handle_key(KeyEvent::new(KeyCode::Char('m'), KeyModifiers::NONE));
        assert!(matches!(app.copy_status, Some(CopyStatus::Failed { .. })));

        // With a committed segment and no pin, the newest committed copies.
        app.transcript.committed.push(crate::protocol::TextSegment {
            segment_id: 0,
            text: "committed text".to_owned(),
            degraded: false,
            degradation_reason: None,
        });
        app.handle_key(KeyEvent::new(KeyCode::Char('m'), KeyModifiers::NONE));
        assert!(matches!(
            app.copy_status,
            Some(CopyStatus::Copied { characters: 14 })
        ));

        // A pin takes precedence over the committed fallback.
        app.pinned = Some(PinnedSegment {
            segment_id: 9,
            text: "pinned text".to_owned(),
            degraded: false,
            degradation_reason: None,
        });
        app.handle_key(KeyEvent::new(KeyCode::Char('m'), KeyModifiers::NONE));
        assert!(matches!(
            app.copy_status,
            Some(CopyStatus::Copied { characters: 11 })
        ));

        // A clipboard failure is reported, never swallowed.
        let mut failing = app_with_fake_clipboard(true);
        failing.state = State::Paused;
        failing
            .transcript
            .committed
            .push(crate::protocol::TextSegment {
                segment_id: 0,
                text: "committed text".to_owned(),
                degraded: false,
                degradation_reason: None,
            });
        failing.handle_key(KeyEvent::new(KeyCode::Char('m'), KeyModifiers::NONE));
        assert!(matches!(
            failing.copy_status,
            Some(CopyStatus::Failed { error }) if error == "clipboard unavailable"
        ));
    }

    #[test]
    fn source_invalidated_returns_to_idle_retaining_pin_and_clearing_pause() {
        let mut app = app_with_fake_clipboard(false);
        app.state = State::Paused;
        app.pause_requested = true;
        app.sources = vec![pipewire::Source {
            node_name: "old.source".to_owned(),
            description: "Old".to_owned(),
            serial: "1".to_owned(),
            is_virtual: false,
        }];
        app.selected = Some(0);
        app.pinned = Some(PinnedSegment {
            segment_id: 5,
            text: "pinned text".to_owned(),
            degraded: false,
            degradation_reason: None,
        });

        // Simulate the revalidate-failure path: the refreshed list does not
        // contain the selected source.
        let refreshed = vec![pipewire::Source {
            node_name: "other.source".to_owned(),
            description: "Other".to_owned(),
            serial: "99".to_owned(),
            is_virtual: false,
        }];
        app.source_invalidated(refreshed);

        // The app must be in Idle (source selector visible), retain the pin,
        // set an explicit error, and clear pause_requested.
        assert_eq!(app.state, State::Idle);
        assert!(app.pinned.is_some(), "pin must survive invalidation");
        assert!(
            app.error
                .as_deref()
                .is_some_and(|e| e.contains("disappeared")),
            "expected source-disappearance error, got: {:?}",
            app.error
        );
        assert!(
            !app.pause_requested,
            "stale pause_requested must be cleared"
        );
        assert!(app.selected.is_none());
        assert_eq!(app.sources.len(), 1);
        assert_eq!(app.sources[0].node_name, "other.source");
    }

    #[test]
    fn reset_to_idle_clears_stale_pause_requested() {
        let mut app = app_with_fake_clipboard(false);
        app.state = State::Completed;
        app.pause_requested = true;
        // Esc from Completed calls reset_to_idle.
        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(app.state, State::Idle);
        assert!(
            !app.pause_requested,
            "reset_to_idle must clear stale pause_requested"
        );
    }

    /// A paused app with one review candidate seeded from committed evidence.
    fn paused_app_with_candidate() -> App {
        let mut app = app_with_fake_clipboard(false);
        app.state = State::Paused;
        app.review.upsert_committed(crate::review::Evidence {
            session_id: "s".to_owned(),
            segment_id: 0,
            text: "raw evidence".to_owned(),
            degraded: false,
            degradation_reason: None,
            audio_start_ms: Some(0),
            audio_end_ms: Some(100),
            model: Some("m".to_owned()),
            revision: Some(1),
        });
        app
    }

    #[test]
    fn review_editor_buffer_commits_once_and_esc_discards() {
        let mut app = paused_app_with_candidate();
        let id = crate::review::CandidateId::new("s", 0);
        let before = app.review.candidates[&id].spoken_draft.clone();
        // Open the spoken editor; the buffer is seeded from the candidate.
        app.handle_key(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::NONE));
        assert!(app.review_edit.is_some());
        // Keystrokes mutate only the buffer, not the candidate.
        app.handle_key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
        assert_eq!(app.review.candidates[&id].spoken_draft, before);
        // Esc discards the buffer; the candidate is untouched.
        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(app.review_edit.is_none());
        assert_eq!(app.review.candidates[&id].spoken_draft, before);

        // Re-open, type, and commit with Enter exactly once.
        app.handle_key(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::NONE));
        app.handle_key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
        let rev_before = app.review.candidates[&id].human_revision;
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert!(app.review_edit.is_none());
        assert_eq!(
            app.review.candidates[&id].spoken_draft,
            format!("{before}y")
        );
        assert_eq!(app.review.candidates[&id].human_revision, rev_before + 1);
    }

    struct EventSpec {
        sequence: u64,
        segment: u64,
        revision: u64,
        state: &'static str,
        model: &'static str,
        text: &'static str,
        degraded: bool,
        reason: Option<&'static str>,
    }

    impl EventSpec {
        fn build(&self) -> Vec<u8> {
            let reason_json = match self.reason {
                Some(r) => format!("\"{r}\""),
                None => "null".to_owned(),
            };
            format!(
                r#"{{"sequence":{},"monotonic_ms":{},"session_id":"s1","track_id":"interactive","segment_id":{},"revision":{},"state":"{}","audio_start_ms":0,"audio_end_ms":100,"model":"{}","latency_ms":4,"text":"{}","degraded":{},"degradation_reason":{}}}"#,
                self.sequence, self.sequence, self.segment, self.revision,
                self.state, self.model, self.text, self.degraded, reason_json
            )
            .into_bytes()
        }
    }

    fn ev(
        sequence: u64,
        segment: u64,
        revision: u64,
        state: &'static str,
        model: &'static str,
        text: &'static str,
    ) -> EventSpec {
        EventSpec {
            sequence,
            segment,
            revision,
            state,
            model,
            text,
            degraded: false,
            reason: None,
        }
    }

    fn ev_degraded(
        sequence: u64,
        segment: u64,
        revision: u64,
        state: &'static str,
        model: &'static str,
        text: &'static str,
        reason: &'static str,
    ) -> EventSpec {
        EventSpec {
            sequence,
            segment,
            revision,
            state,
            model,
            text,
            degraded: true,
            reason: Some(reason),
        }
    }

    #[test]
    fn wp5_full_scenario_revalidation_revision_correction_drafts_pin_clipboard_degraded() {
        let (mut app, payloads) = app_with_recording_clipboard();
        // Phase 1: Selected-source revalidation (synthetic sources).
        app.sources = vec![
            pipewire::Source {
                node_name: "mic.left".to_owned(),
                description: "Left Mic".to_owned(),
                serial: "10".to_owned(),
                is_virtual: false,
            },
            pipewire::Source {
                node_name: "mic.right".to_owned(),
                description: "Right Mic".to_owned(),
                serial: "11".to_owned(),
                is_virtual: false,
            },
        ];
        app.selected = Some(0);
        let selected = app.sources[0].clone();
        assert_eq!(pipewire::revalidate(&app.sources, &selected), Some(0));
        let without = vec![app.sources[1].clone()];
        assert_eq!(pipewire::revalidate(&without, &selected), None);
        app.source_invalidated(without);
        assert_eq!(app.state, State::Idle);
        assert!(app.error.is_some());
        assert!(app.selected.is_none());
        app.selected = Some(0);
        app.error = None;
        // Phase 2: Provisional -> replacement -> correction-pending -> committed.
        app.state = State::Listening;
        app.handle_message(Message::JsonLine(
            ev(0, 0, 0, "provisional", "nemo:nemotron-streaming-en", "hel").build(),
        ));
        assert!(app.transcript.provisional.is_some());
        app.handle_message(Message::JsonLine(
            ev(
                1,
                0,
                1,
                "model_final",
                "nemo:nemotron-streaming-en",
                "hello",
            )
            .build(),
        ));
        assert!(app.transcript.provisional.is_none());
        assert_eq!(app.transcript.pending.len(), 1);
        app.handle_message(Message::JsonLine(
            ev(
                2,
                0,
                2,
                "model_final",
                "nemo:parakeet-tdt-v3",
                "hello world",
            )
            .build(),
        ));
        assert_eq!(app.transcript.pending.len(), 1);
        assert_eq!(
            app.transcript.pending.get(&0).map(|s| s.text.as_str()),
            Some("hello world")
        );
        app.handle_message(Message::JsonLine(
            ev(3, 0, 2, "committed", "nemo:parakeet-tdt-v3", "hello world").build(),
        ));
        assert!(app.transcript.pending.is_empty());
        assert_eq!(app.transcript.committed.len(), 1);
        assert_eq!(app.transcript.committed[0].text, "hello world");
        // Phase 3: Committed evidence creates separate Tromso spoken/written
        // drafts and an explainable rule suggestion.
        let id = crate::review::CandidateId::new("s1", 0);
        let candidate = &app.review.candidates[&id];
        assert_eq!(candidate.spoken_draft, "hello world");
        assert_eq!(candidate.written_draft, "hello world");
        assert!(!candidate.spoken_edited);
        assert!(!candidate.written_edited);
        assert!(!candidate.accepted);
        let messages = crate::review::check_rules(candidate, &app.review.profile);
        assert!(
            messages
                .iter()
                .any(|m| m.message.contains("terminal punctuation")),
            "expected a terminal-punctuation suggestion, got: {:?}",
            messages.iter().map(|m| &m.message).collect::<Vec<_>>()
        );
        // Phase 4: Keyboard editor proves editability and separation.
        app.state = State::Paused;
        app.handle_key(key(KeyCode::Char('e')));
        assert!(app.review_edit.is_some());
        app.handle_key(key(KeyCode::Char('!')));
        app.handle_key(key(KeyCode::Enter));
        assert!(app.review_edit.is_none());
        let candidate = &app.review.candidates[&id];
        assert_eq!(candidate.spoken_draft, "hello world!");
        assert_eq!(candidate.written_draft, "hello world");
        assert!(candidate.spoken_edited);
        assert!(!candidate.written_edited);
        assert_eq!(candidate.human_revision, 1);
        // Phase 5: Pin the committed segment.
        app.handle_key(key(KeyCode::Char('n')));
        assert_eq!(
            app.pinned.as_ref().map(|p| p.text.as_str()),
            Some("hello world")
        );
        assert_eq!(app.pinned.as_ref().map(|p| p.segment_id), Some(0));
        // Phase 6: Explicit field and structured-segment clipboard with
        // exact payload assertions.
        app.handle_key(key(KeyCode::Char('y')));
        app.handle_key(key(KeyCode::Char('W')));
        app.handle_key(key(KeyCode::Char('Y')));
        let log = payloads.lock().unwrap();
        assert_eq!(log.len(), 3);
        assert_eq!(log[0], "hello world!");
        assert_eq!(log[1], "hello world");
        let seg: serde_json::Value = serde_json::from_str(&log[2]).unwrap();
        assert_eq!(seg["session_id"], "s1");
        assert_eq!(seg["segment_id"], 0);
        assert_eq!(seg["spoken"], "hello world!");
        assert_eq!(seg["written"], "hello world");
        assert_eq!(seg["model"], "nemo:parakeet-tdt-v3");
        assert_eq!(seg["revision"], 2);
        assert_eq!(seg["degraded"], false);
        assert_eq!(seg["human_revision"], 1);
        assert_eq!(seg["accepted"], false);
        drop(log);
        // Phase 7: Visible degraded state.
        // A degraded commit (Nemotron fallback due to timeout) is visible
        // in the transcript and the review candidate.
        app.state = State::Listening;
        app.handle_message(Message::JsonLine(
            ev(
                4,
                1,
                0,
                "model_final",
                "nemo:nemotron-streaming-en",
                "fallback",
            )
            .build(),
        ));
        app.handle_message(Message::JsonLine(
            ev_degraded(
                5,
                1,
                0,
                "committed",
                "nemo:nemotron-streaming-en",
                "fallback",
                "timeout",
            )
            .build(),
        ));
        assert_eq!(app.transcript.degraded_count, 1);
        assert_eq!(
            app.transcript.last_degradation_reason.as_deref(),
            Some("timeout")
        );
        let degraded_id = crate::review::CandidateId::new("s1", 1);
        let degraded_candidate = &app.review.candidates[&degraded_id];
        assert!(degraded_candidate.evidence.degraded);
        assert_eq!(
            degraded_candidate.evidence.degradation_reason.as_deref(),
            Some("timeout")
        );
        // Phase 8: Visible reset.
        // Esc from Failed/Completed resets to Idle, clearing error and
        // copy_status but retaining the pin (a human review choice).
        app.state = State::Completed;
        app.error = Some("stale error".to_owned());
        app.copy_status = Some(CopyStatus::Copied { characters: 5 });
        app.handle_key(key(KeyCode::Esc));
        assert_eq!(app.state, State::Idle);
        assert!(app.error.is_none());
        assert!(app.copy_status.is_none());
        assert!(
            app.pinned.is_some(),
            "pin must survive reset (human review choice)"
        );
    }
}
