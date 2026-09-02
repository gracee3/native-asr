use crate::app::{App, State};
use crate::review;
use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, Paragraph, Wrap};

const MIN_WIDTH: u16 = 60;
const MIN_HEIGHT: u16 = 15;

pub fn render(frame: &mut Frame, app: &App) {
    let area = frame.area();
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        frame.render_widget(
            Paragraph::new("Terminal too small\nResize to at least 60×15")
                .alignment(Alignment::Center)
                .block(Block::bordered().title(" native-asr-tui ")),
            area,
        );
        return;
    }
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(6),
            Constraint::Length(4),
            Constraint::Length(2),
        ])
        .split(area);
    let title = format!(" native-asr-tui — {} ", app.state.label());
    frame.render_widget(
        Paragraph::new(state_summary(app))
            .block(Block::default().borders(Borders::ALL).title(title)),
        chunks[0],
    );
    if app.state == State::Idle {
        render_sources(frame, app, chunks[1]);
    } else if app.state == State::Paused && !app.review.candidates.is_empty() {
        // Split the middle area: transcript (with pins) on the left,
        // review candidates on the right.
        let split = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(45), Constraint::Percentage(55)])
            .split(chunks[1]);
        render_transcript(frame, app, split[0]);
        render_review(frame, app, split[1]);
    } else {
        render_transcript(frame, app, chunks[1]);
    }
    frame.render_widget(
        Paragraph::new(metrics(app))
            .wrap(Wrap { trim: true })
            .block(Block::default().borders(Borders::ALL).title(" Status ")),
        chunks[2],
    );
    frame.render_widget(
        Paragraph::new(controls(app)).alignment(Alignment::Center),
        chunks[3],
    );

    if let Some(value) = &app.audit_edit {
        modal(
            frame,
            " Audit destination ",
            &format!(
                "Explicit new directory (blank disables):\n{value}_\n\nEnter save · Esc cancel"
            ),
        );
    } else if let Some(buffer) = &app.review_edit {
        let title = match buffer.field {
            crate::app::ReviewEdit::Spoken => " Edit spoken draft ",
            crate::app::ReviewEdit::Written => " Edit written draft ",
            crate::app::ReviewEdit::Speaker => " Edit speaker label ",
            crate::app::ReviewEdit::Role => " Edit role ",
            crate::app::ReviewEdit::Sound => " Edit sound tag ",
        };
        modal(
            frame,
            title,
            &format!("{}_\n\nEnter save · Esc cancel", buffer.value),
        );
    } else if app.confirm_cancel {
        modal(
            frame,
            " Hard cancellation ",
            "Stop immediately? A successful audit will not be published.\n\nx confirm · Esc keep listening",
        );
    } else if app.state == State::Failed {
        modal(
            frame,
            " Session failed ",
            &format!(
                "{}\n\nEsc return · q exit",
                app.error.as_deref().unwrap_or("Unknown failure")
            ),
        );
    }
}

fn render_sources(frame: &mut Frame, app: &App, area: Rect) {
    let mut items = Vec::new();
    if app.sources.is_empty() {
        items.push(ListItem::new("No PipeWire audio sources found."));
    }
    for (index, source) in app.sources.iter().enumerate() {
        let marker = if app.selected == Some(index) {
            ">"
        } else {
            " "
        };
        let style = if app.selected == Some(index) {
            styled(app, Color::Cyan).add_modifier(Modifier::BOLD)
        } else {
            Style::default()
        };
        items.push(ListItem::new(vec![
            Line::styled(format!("{marker} {}", source.description), style),
            Line::from(format!(
                "    node={} · {} · serial={}",
                source.node_name,
                source.kind(),
                source.serial
            )),
        ]));
    }
    frame.render_widget(
        List::new(items).block(
            Block::default()
                .borders(Borders::ALL)
                .title(" PipeWire sources — selection is required "),
        ),
        area,
    );
}

fn render_transcript(frame: &mut Frame, app: &App, area: Rect) {
    let mut lines = Vec::new();
    if let Some(pinned) = &app.pinned {
        let marker = if pinned.degraded {
            Span::styled(
                "⌖ pinned ! degraded ",
                styled(app, Color::Magenta).add_modifier(Modifier::BOLD),
            )
        } else {
            Span::styled(
                "⌖ pinned ",
                styled(app, Color::Magenta).add_modifier(Modifier::BOLD),
            )
        };
        lines.push(Line::from(vec![marker, Span::raw(&pinned.text)]));
    }
    for segment in &app.transcript.committed {
        if segment.degraded {
            lines.push(Line::from(vec![
                Span::styled(
                    "! degraded ",
                    styled(app, Color::Red).add_modifier(Modifier::BOLD),
                ),
                Span::raw(&segment.text),
            ]));
        } else {
            lines.push(Line::raw(&segment.text));
        }
    }
    for segment in app.transcript.pending.values() {
        lines.push(Line::from(vec![
            Span::styled("… correcting ", styled(app, Color::Yellow)),
            Span::raw(&segment.text),
        ]));
    }
    if let Some(segment) = &app.transcript.provisional {
        lines.push(Line::from(vec![
            Span::styled("~ provisional ", styled(app, Color::Cyan)),
            Span::raw(&segment.text),
        ]));
    }
    if lines.is_empty() {
        lines.push(Line::raw("Waiting for speech…"));
    }
    let scroll = u16::try_from(
        lines
            .len()
            .saturating_sub(usize::from(area.height.saturating_sub(2))),
    )
    .unwrap_or(u16::MAX);
    frame.render_widget(
        Paragraph::new(Text::from(lines))
            .scroll((scroll, 0))
            .wrap(Wrap { trim: false })
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(" Live transcript "),
            ),
        area,
    );
}

fn render_review(frame: &mut Frame, app: &App, area: Rect) {
    let mut lines = Vec::new();
    if app.review.candidates.is_empty() {
        lines.push(Line::raw("No review candidates yet."));
    }
    for (id, candidate) in &app.review.candidates {
        let marker = if app.review.selected.as_ref() == Some(id) {
            ">"
        } else {
            " "
        };
        let accept = if candidate.accepted { "✓ " } else { "" };
        let uncertain = if candidate.uncertain { "? " } else { "" };
        let speaker = if candidate.speaker.is_empty() {
            "—"
        } else {
            candidate.speaker.as_str()
        };
        lines.push(Line::from(vec![
            Span::raw(format!("{marker} {accept}{uncertain}[{id}] {speaker} ")),
            Span::styled(format!("[{}]", candidate.role), styled(app, Color::Cyan)),
        ]));
        // Evidence line: session, segment, revision, model, timing, degraded.
        let ev = &candidate.evidence;
        let revision = ev.revision.map_or("—".to_owned(), |r| format!("rev {r}"));
        let model = ev.model.as_deref().unwrap_or("—");
        let timing = match (ev.audio_start_ms, ev.audio_end_ms) {
            (Some(s), Some(e)) => format!("{s}–{e}ms"),
            _ => "—".to_owned(),
        };
        let degraded = if ev.degraded {
            Span::styled(" ! degraded", styled(app, Color::Red))
        } else {
            Span::raw("")
        };
        lines.push(Line::from(vec![
            Span::styled("    evidence: ", styled(app, Color::DarkGray)),
            Span::raw(format!(
                "seg {} · {} · {} · {}{}",
                ev.segment_id, revision, model, timing, ""
            )),
            degraded,
        ]));
        // Raw evidence text (ASR-owned, never human-edited).
        lines.push(Line::from(vec![
            Span::styled("    raw: ", styled(app, Color::DarkGray)),
            Span::raw(&ev.text),
        ]));
        // Spoken draft (human-editable).
        let spoken_owned = if candidate.spoken_edited || candidate.accepted {
            " (human)"
        } else {
            ""
        };
        lines.push(Line::from(vec![
            Span::styled("    spoken: ", styled(app, Color::Blue)),
            Span::raw(&candidate.spoken_draft),
            Span::styled(spoken_owned, styled(app, Color::DarkGray)),
        ]));
        // Written draft (human-editable).
        let written_owned = if candidate.written_edited || candidate.accepted {
            " (human)"
        } else {
            ""
        };
        lines.push(Line::from(vec![
            Span::styled("    written: ", styled(app, Color::Green)),
            Span::raw(&candidate.written_draft),
            Span::styled(written_owned, styled(app, Color::DarkGray)),
        ]));
        // Sound tag if present.
        let sound = candidate.sound.render();
        if !sound.is_empty() {
            lines.push(Line::from(vec![
                Span::styled("    sound: ", styled(app, Color::Yellow)),
                Span::raw(sound),
            ]));
        }
        // Rule messages (suggestions/warnings).
        for msg in review::check_rules(candidate, &app.review.profile) {
            let color = match msg.kind {
                review::RuleKind::Warning => Color::Red,
                review::RuleKind::Suggestion => Color::Yellow,
            };
            lines.push(Line::from(vec![
                Span::styled(
                    format!("    {} [{}]: ", msg.kind.label(), msg.field.label()),
                    styled(app, color),
                ),
                Span::raw(msg.message),
            ]));
        }
    }
    if lines.is_empty() {
        lines.push(Line::raw("Waiting for speech…"));
    }
    let scroll = u16::try_from(
        lines
            .len()
            .saturating_sub(usize::from(area.height.saturating_sub(2))),
    )
    .unwrap_or(u16::MAX);
    frame.render_widget(
        Paragraph::new(Text::from(lines))
            .scroll((scroll, 0))
            .wrap(Wrap { trim: false })
            .block(Block::default().borders(Borders::ALL).title(
                " Review — Tab/Shift-Tab · e/w/t/o/g edit · u uncertain · a accept · y/Y copy ",
            )),
        area,
    );
}

fn state_summary(app: &App) -> String {
    let source = app
        .selected
        .and_then(|index| app.sources.get(index))
        .map_or("none", |source| source.node_name.as_str());
    let audit = app.audit.as_deref().unwrap_or("disabled");
    format!("source: {source} · audit: {audit}")
}

fn metrics(app: &App) -> String {
    let partial = app
        .transcript
        .latest_partial_latency_ms
        .map_or_else(|| "—".to_owned(), |value| format!("{value} ms"));
    let commit = app
        .transcript
        .latest_commit_latency_ms
        .map_or_else(|| "—".to_owned(), |value| format!("{value} ms"));
    let reason = app
        .transcript
        .last_degradation_reason
        .as_deref()
        .unwrap_or("—");
    let copy = match &app.copy_status {
        Some(crate::app::CopyStatus::Copied { characters }) => {
            format!("\ncopied {characters} characters")
        }
        Some(crate::app::CopyStatus::Failed { error }) => {
            format!("\ncopy failed: {error}")
        }
        None => String::new(),
    };
    let error = app
        .error
        .as_deref()
        .map_or(String::new(), |value| format!("\n{value}"));
    format!(
        "partial {partial} · commit {commit} · pending {} · degraded {} · last reason {reason}{copy}{error}",
        app.transcript.pending.len(),
        app.transcript.degraded_count,
    )
}

fn controls(app: &App) -> &'static str {
    match app.state {
        State::Idle => "↑/↓ or j/k select · r refresh · a audit · Enter/s start · q quit",
        State::Listening => {
            "p pause · s graceful stop · x hard cancel · q stop and quit · Ctrl-C cancel and quit"
        }
        State::Paused => {
            "p resume · n pin · c clear · m copy · Tab/Shift-Tab review · e/w/t/o/g edit · u uncertain · a accept · y/Y copy · q quit"
        }
        State::Loading | State::Stopping | State::Pausing | State::Cancelling => {
            "x hard cancel · q stop and quit · Ctrl-C cancel and quit"
        }
        State::Completed | State::Failed => "Esc return · q quit",
    }
}

fn styled(app: &App, color: Color) -> Style {
    if app.no_color {
        Style::default()
    } else {
        Style::default().fg(color)
    }
}

fn modal(frame: &mut Frame, title: &str, text: &str) {
    let area = centered(70, 45, frame.area());
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(text)
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: true })
            .block(Block::default().borders(Borders::ALL).title(title)),
        area,
    );
}

fn centered(horizontal: u16, vertical: u16, area: Rect) -> Rect {
    let vertical_chunks = Layout::vertical([
        Constraint::Percentage((100 - vertical) / 2),
        Constraint::Percentage(vertical),
        Constraint::Percentage((100 - vertical) / 2),
    ])
    .split(area);
    Layout::horizontal([
        Constraint::Percentage((100 - horizontal) / 2),
        Constraint::Percentage(horizontal),
        Constraint::Percentage((100 - horizontal) / 2),
    ])
    .split(vertical_chunks[1])[1]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipewire::Source;
    use crate::protocol::TextSegment;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    fn rendered(app: &App, width: u16, height: u16) -> (String, Vec<Color>) {
        let backend = TestBackend::new(width, height);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|frame| render(frame, app)).unwrap();
        let buffer = terminal.backend().buffer();
        let mut text = String::new();
        let mut colors = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let cell = &buffer[(x, y)];
                text.push_str(cell.symbol());
                colors.push(cell.fg);
            }
            text.push('\n');
        }
        (text, colors)
    }

    #[test]
    fn snapshots_source_selector_and_audit_editor() {
        let mut app = App::new(false).expect("embedded profile is valid");
        app.sources.push(Source {
            node_name: "alsa_input.test".to_owned(),
            description: "Built-in Microphone".to_owned(),
            serial: "42".to_owned(),
            is_virtual: false,
        });
        app.selected = Some(0);
        let (text, _) = rendered(&app, 80, 24);
        assert!(text.contains("Built-in Microphone"));
        assert!(text.contains("node=alsa_input.test · physical · serial=42"));
        app.audit_edit = Some("/tmp/new.audit".to_owned());
        let (text, _) = rendered(&app, 80, 24);
        assert!(text.contains("Explicit new directory"));
        assert!(text.contains("/tmp/new.audit_"));
    }

    #[test]
    fn snapshots_loading_transcript_degradation_and_no_color() {
        let mut app = App::new(false).expect("embedded profile is valid");
        app.state = State::Loading;
        app.transcript.committed.push(TextSegment {
            segment_id: 0,
            text: "committed words".to_owned(),
            degraded: false,
            degradation_reason: None,
        });
        app.transcript.committed.push(TextSegment {
            segment_id: 1,
            text: "fallback words".to_owned(),
            degraded: true,
            degradation_reason: Some("timeout".to_owned()),
        });
        app.transcript.pending.insert(
            2,
            TextSegment {
                segment_id: 2,
                text: "pending words".to_owned(),
                degraded: false,
                degradation_reason: None,
            },
        );
        app.transcript.provisional = Some(TextSegment {
            segment_id: 3,
            text: "active words".to_owned(),
            degraded: false,
            degradation_reason: None,
        });
        let (text, colors) = rendered(&app, 90, 24);
        assert!(text.contains("! degraded fallback words"));
        assert!(text.contains("… correcting pending words"));
        assert!(text.contains("~ provisional active words"));
        assert!(colors.contains(&Color::Red));
        app.no_color = true;
        let (_, colors) = rendered(&app, 90, 24);
        assert!(!colors.contains(&Color::Red));
        assert!(!colors.contains(&Color::Cyan));
    }

    #[test]
    fn snapshots_paused_pin_copy_and_clear_states() {
        let mut app = App::new(false).expect("embedded profile is valid");
        app.state = State::Paused;
        app.pinned = Some(crate::app::PinnedSegment {
            segment_id: 1,
            text: "pinned words".to_owned(),
            degraded: false,
            degradation_reason: None,
        });
        app.transcript.committed.push(TextSegment {
            segment_id: 2,
            text: "committed words".to_owned(),
            degraded: false,
            degradation_reason: None,
        });
        app.copy_status = Some(crate::app::CopyStatus::Copied { characters: 12 });
        let (text, colors) = rendered(&app, 90, 24);
        assert!(text.contains("⌖ pinned pinned words"));
        assert!(text.contains("copied 12 characters"));
        assert!(text.contains("p resume · n pin · c clear · m copy"));
        assert!(colors.contains(&Color::Magenta));

        // A copy failure must be visible, not swallowed.
        app.copy_status = Some(crate::app::CopyStatus::Failed {
            error: "clipboard unavailable".to_owned(),
        });
        let (text, _) = rendered(&app, 90, 24);
        assert!(text.contains("copy failed: clipboard unavailable"));

        // A cleared transcript while paused shows the waiting line.
        app.copy_status = None;
        app.transcript = crate::protocol::Transcript::default();
        app.pinned = None;
        let (text, _) = rendered(&app, 90, 24);
        assert!(text.contains("Waiting for speech…"));
    }

    #[test]
    fn snapshots_paused_review_split_with_evidence_and_rules() {
        let mut app = App::new(false).expect("embedded profile is valid");
        app.state = State::Paused;
        // A pinned segment and a committed segment remain visible in the
        // transcript pane (left side of the split).
        app.pinned = Some(crate::app::PinnedSegment {
            segment_id: 0,
            text: "pinned words".to_owned(),
            degraded: false,
            degradation_reason: None,
        });
        app.transcript.committed.push(TextSegment {
            segment_id: 0,
            text: "committed words".to_owned(),
            degraded: false,
            degradation_reason: None,
        });
        // Seed a review candidate from committed evidence.
        app.review.upsert_committed(crate::review::Evidence {
            session_id: "s".to_owned(),
            segment_id: 0,
            text: "raw evidence".to_owned(),
            degraded: true,
            degradation_reason: Some("timeout".to_owned()),
            audio_start_ms: Some(0),
            audio_end_ms: Some(100),
            model: Some("nemo:nemotron-streaming-en".to_owned()),
            revision: Some(3),
        });
        let (text, colors) = rendered(&app, 120, 24);
        // Transcript pane (left) still shows the pin and committed text.
        assert!(text.contains("⌖ pinned pinned words"));
        assert!(text.contains("committed words"));
        // Review pane (right) shows the candidate with evidence metadata.
        assert!(text.contains("s#0"));
        assert!(text.contains("raw: raw evidence"));
        assert!(text.contains("spoken: raw evidence"));
        assert!(text.contains("written: raw evidence"));
        assert!(text.contains("rev 3"));
        assert!(text.contains("nemo:nemotron-streaming-en"));
        assert!(text.contains("0–100ms"));
        assert!(text.contains("! degraded"));
        // The role is not in the profile vocabulary, so a rule warning shows.
        assert!(text.contains("role_unknown"));
        assert!(colors.contains(&Color::Red));
        // The UI advertises the per-field copy keys y/W/T/O/G/Y.
        assert!(text.contains("y/Y copy"));
    }

    #[test]
    fn snapshots_failure_confirmation_and_narrow_terminal() {
        let mut app = App::new(false).expect("embedded profile is valid");
        app.state = State::Failed;
        app.error = Some("wrapper failed".to_owned());
        let (text, _) = rendered(&app, 80, 24);
        assert!(text.contains("Session failed"));
        assert!(text.contains("wrapper failed"));
        app.state = State::Listening;
        app.confirm_cancel = true;
        let (text, _) = rendered(&app, 80, 24);
        assert!(text.contains("Hard cancellation"));
        let (text, _) = rendered(&app, 59, 14);
        assert!(text.contains("Terminal too small"));
        assert!(text.contains("60×15"));
    }

    #[test]
    fn snapshots_idle_after_source_invalidation_shows_selector() {
        // After source_invalidated, the app is in Idle with a source list
        // and an error. The UI must show the source selector controls and
        // the source list, not the paused controls.
        let mut app = App::new(false).expect("embedded profile is valid");
        app.state = State::Idle;
        app.error = Some("The selected source disappeared or changed. Select it again.".to_owned());
        app.sources = vec![crate::pipewire::Source {
            node_name: "other.source".to_owned(),
            description: "Other".to_owned(),
            serial: "99".to_owned(),
            is_virtual: false,
        }];
        app.selected = Some(0);
        let (text, _) = rendered(&app, 90, 24);
        // Idle controls are visible (source selector), not paused controls.
        assert!(text.contains("↑/↓ or j/k select"));
        assert!(text.contains("Enter/s start"));
        // The source list is rendered.
        assert!(text.contains("other.source"));
        // The error is visible.
        assert!(text.contains("disappeared"));
        // Paused controls must NOT be present.
        assert!(!text.contains("p resume"));
    }
}
