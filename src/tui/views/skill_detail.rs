use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Wrap};
use ratatui::Frame;

use crate::core::skill::Skill;
use crate::core::utils::truncate_str;

/// Renders the skill detail panel.
pub struct SkillDetailView;

impl SkillDetailView {
    pub fn render(f: &mut Frame, area: Rect, skill: &Skill, scroll: u16) {
        // Format metadata
        let mut lines = Vec::new();

        // Description
        lines.push(Line::from(vec![
            Span::styled("Description: ", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
            Span::raw(if skill.description.is_empty() { "(none)" } else { &skill.description }),
        ]));

        // Source
        lines.push(Line::from(vec![
            Span::styled("Source Tool: ", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
            Span::styled(skill.source_tool.to_string(), Style::default().fg(Color::Yellow)),
            Span::raw("  "),
            Span::styled("Path: ", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
            Span::styled(
                skill.source_path.to_string_lossy().to_string(),
                Style::default().fg(Color::DarkGray),
            ),
        ]));

        // Status
        let status_style = if skill.enabled {
            Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::Red).add_modifier(Modifier::BOLD)
        };
        lines.push(Line::from(vec![
            Span::styled("Status: ", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
            Span::styled(if skill.enabled { "● Enabled" } else { "○ Disabled" }, status_style),
        ]));

        // Frontmatter metadata
        if let Some(author) = &skill.frontmatter.author {
            lines.push(Line::from(vec![
                Span::styled("Author: ", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
                Span::raw(author),
            ]));
        }
        if let Some(cat) = &skill.frontmatter.category {
            lines.push(Line::from(vec![
                Span::styled("Category: ", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
                Span::raw(cat),
            ]));
        }
        if let Some(risk) = &skill.frontmatter.risk {
            lines.push(Line::from(vec![
                Span::styled("Risk: ", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
                Span::raw(risk),
            ]));
        }
        if let Some(src) = &skill.frontmatter.source {
            lines.push(Line::from(vec![
                Span::styled("Source: ", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
                Span::raw(src),
            ]));
        }
        if let Some(date) = &skill.frontmatter.date_added {
            lines.push(Line::from(vec![
                Span::styled("Added: ", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
                Span::raw(date),
            ]));
        }
        if !skill.tags.is_empty() {
            lines.push(Line::from(vec![
                Span::styled("Tags: ", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
                Span::raw(skill.tags.join(", ")),
            ]));
        }
        if let Some(invocable) = &skill.frontmatter.user_invocable {
            lines.push(Line::from(vec![
                Span::styled("User Invocable: ", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
                Span::raw(if *invocable { "Yes" } else { "No" }),
            ]));
        }
        if let Some(disable) = &skill.frontmatter.disable_model_invocation {
            lines.push(Line::from(vec![
                Span::styled("Model Invocation: ", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
                Span::styled(
                    if *disable { "Disabled" } else { "Enabled" },
                    if *disable { Style::default().fg(Color::Red) } else { Style::default().fg(Color::Green) },
                ),
            ]));
        }
        if let Some(when) = &skill.frontmatter.when_to_use {
            if !when.is_empty() {
                lines.push(Line::from(""));
                lines.push(Line::from(vec![
                    Span::styled(
                        "─── When to Use ────────────────────────────────────────",
                        Style::default().fg(Color::DarkGray),
                    ),
                ]));
                lines.push(Line::from(Span::raw(truncate_str(when, 200))));
            }
        }

        // Body preview
        lines.push(Line::from(""));
        lines.push(Line::from(vec![
            Span::styled(
                "─── Content Preview ───────────────────────────────────────",
                Style::default().fg(Color::DarkGray),
            ),
        ]));
        lines.push(Line::from(""));

        // Show first ~30 lines of body
        let body_preview: Vec<&str> = skill.body.lines().take(30).collect();
        for line in &body_preview {
            let truncated = truncate_str(line, 120);
            lines.push(Line::from(Span::raw(truncated)));
        }
        if skill.body.lines().count() > 30 {
            lines.push(Line::from(vec![
                Span::styled("... (more content below)", Style::default().fg(Color::DarkGray)),
            ]));
        }

        let paragraph = Paragraph::new(lines)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(format!(" {} ", skill.name))
                    .title_style(Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)),
            )
            .scroll((scroll, 0))
            .wrap(Wrap { trim: false });

        f.render_widget(paragraph, area);
    }
}
