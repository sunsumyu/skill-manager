use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, Borders, Row, Table, TableState};
use ratatui::Frame;

use crate::core::skill::Skill;

/// Renders the skill list view.
pub struct SkillListView;

impl SkillListView {
    pub fn render(
        f: &mut Frame,
        area: Rect,
        skills: &[Skill],
        filtered: &[usize],
        selected: usize,
    ) {
        let header_style = Style::default()
            .fg(Color::White)
            .bg(Color::DarkGray)
            .add_modifier(Modifier::BOLD);

        let selected_style = Style::default()
            .fg(Color::White)
            .bg(Color::Blue)
            .add_modifier(Modifier::BOLD);

        let header = Row::new(vec!["#", "Name", "Tool", "Status", "Tags"])
            .style(header_style);

        let rows: Vec<Row> = filtered
            .iter()
            .enumerate()
            .map(|(i, &skill_idx)| {
                let skill = &skills[skill_idx];
                let is_selected = i == selected;

                let (status_icon, _status_color) = if skill.enabled {
                    ("●", Color::Green)
                } else {
                    ("○", Color::Red)
                };

                let tool_short = skill.source_tool.short_name().to_string();

                let tags_str = if skill.tags.is_empty() && skill.frontmatter.category.is_some() {
                    skill.frontmatter.category.as_deref().unwrap_or("").to_string()
                } else {
                    skill.tags.join(", ")
                };

                let name_truncated = if skill.name.len() > 28 {
                    format!("{}...", &skill.name[..25])
                } else {
                    skill.name.clone()
                };

                let cells = vec![
                    format!("{}", i + 1),
                    name_truncated,
                    tool_short,
                    format!("{}", status_icon),
                    if tags_str.len() > 20 {
                        format!("{}...", &tags_str[..17])
                    } else {
                        tags_str
                    },
                ];

                let row_style = if is_selected {
                    selected_style
                } else {
                    Style::default()
                };

                Row::new(cells)
                    .style(row_style)
                    .height(1)
            })
            .collect();

        let widths = [
            Constraint::Length(4),
            Constraint::Length(30),
            Constraint::Length(8),
            Constraint::Length(8),
            Constraint::Min(10),
        ];

        let table = Table::new(rows, widths)
            .header(header)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(" Skills "),
            )
            .row_highlight_style(selected_style)
            .highlight_symbol("▸ ");

        let mut state = TableState::new()
            .with_selected(if filtered.is_empty() { None } else { Some(selected) });

        f.render_stateful_widget(table, area, &mut state);
    }
}
