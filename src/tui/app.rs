use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use crossterm::terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::ExecutableCommand;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Paragraph};
use ratatui::{Frame, Terminal};
use std::io::stdout;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::time::sleep;
use tracing::info;

use crate::config::Config;
use crate::core::manager::SkillManager;
use crate::core::registry::Registry;
use crate::core::skill::{Skill, ToolKind};
use crate::tui::views::skill_detail::SkillDetailView;
use crate::tui::views::skill_list::SkillListView;

/// Application mode/state.
#[derive(Debug, Clone, PartialEq, Default)]
enum AppMode {
    /// Normal browsing mode — keyboard shortcuts active.
    #[default]
    Normal,
    /// Search/filter input mode.
    Search,
    /// Confirm dialog.
    Confirm { message: String, action: Box<AppAction> },
    /// Loading skills.
    Loading,
    /// Error displayed.
    Error(String),
    /// Settings / help panel.
    Settings,
}

#[derive(Debug, Clone, PartialEq)]
enum AppAction {
    Quit,
    ToggleEnable(usize),
    Uninstall(usize),
    InstallTo(usize, ToolKind),
}

/// Main application state.
pub struct App {
    /// The skill manager backend.
    manager: SkillManager,
    /// All discovered skills.
    skills: Vec<Skill>,
    /// Filtered skills (by search + tool filter).
    filtered: Vec<usize>, // indices into `skills`
    /// Selected index in the filtered list.
    selected: usize,
    /// Current mode.
    mode: AppMode,
    /// Current tool filter (None = all).
    tool_filter: Option<ToolKind>,
    /// Search query string.
    search_query: String,
    /// Available tools from connectors.
    tools: Vec<ToolKind>,
    /// Last error message.
    last_error: Option<String>,
    /// Should quit.
    should_quit: bool,
    /// Detail panel open?
    show_detail: bool,
    /// Scrolled offset in detail view.
    detail_scroll: u16,
    /// Last refresh time.
    last_refresh: Instant,
    /// Config reference.
    config: Config,
}

impl App {
    pub fn new(config: Config) -> Self {
        let registry = Arc::new(Registry::new(&config));
        let manager = SkillManager::new(registry);
        let tools = manager.get_tools();

        Self {
            manager,
            skills: Vec::new(),
            filtered: Vec::new(),
            selected: 0,
            mode: AppMode::Loading,
            tool_filter: None,
            search_query: String::new(),
            tools,
            last_error: None,
            should_quit: false,
            show_detail: false,
            detail_scroll: 0,
            last_refresh: Instant::now(),
            config,
        }
    }

    /// Run the main event loop.
    pub async fn run(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        enable_raw_mode()?;
        let mut stdout = stdout();
        stdout.execute(EnterAlternateScreen)?;

        let mut terminal = Terminal::new(ratatui::backend::CrosstermBackend::new(stdout))?;

        // Initial discovery
        self.refresh_skills().await;

        // Refresh interval (None = no auto-scan when configured 0)
        let refresh_interval = if self.config.auto_scan_interval_secs == 0 {
            None
        } else {
            Some(Duration::from_secs(self.config.auto_scan_interval_secs))
        };

        loop {
            terminal.draw(|f| self.render(f))?;

            if self.should_quit {
                break;
            }

            // Check for refresh
            if let Some(interval) = refresh_interval {
                if self.last_refresh.elapsed() >= interval {
                    self.refresh_skills().await;
                    self.last_refresh = Instant::now();
                }
            }

            // Wait for input with timeout
            if event::poll(Duration::from_millis(250))? {
                match self.handle_event(event::read()?).await {
                    Ok(()) => {}
                    Err(e) => {
                        self.mode = AppMode::Error(format!("Error: {}", e));
                    }
                }
            }
        }

        disable_raw_mode()?;
        terminal.backend_mut().execute(LeaveAlternateScreen)?;
        terminal.show_cursor()?;
        info!("Skill-manager shutdown complete");
        Ok(())
    }

    async fn refresh_skills(&mut self) {
        self.mode = AppMode::Loading;
        // Brief yield so UI updates
        sleep(Duration::from_millis(10)).await;

        match self.manager.discover_all().await {
            Ok(skills) => {
                self.skills = skills;
                self.apply_filters();
                if self.selected >= self.filtered.len() {
                    self.selected = self.filtered.len().saturating_sub(1);
                }
                self.last_error = None;
                if self.filtered.is_empty() && !self.skills.is_empty() {
                    self.mode = AppMode::Normal;
                } else {
                    self.mode = AppMode::Normal;
                }
            }
            Err(e) => {
                self.last_error = Some(format!("Discovery error: {}", e));
                self.mode = AppMode::Error(format!("Discovery error: {}", e));
            }
        }
    }

    fn apply_filters(&mut self) {
        let q = self.search_query.to_lowercase();
        let tool_filter = &self.tool_filter;

        self.filtered = self
            .skills
            .iter()
            .enumerate()
            .filter(|(_, skill)| {
                // Tool filter
                if let Some(tf) = tool_filter {
                    if &skill.source_tool != tf {
                        return false;
                    }
                }
                // Search filter
                if q.is_empty() {
                    true
                } else {
                    skill.matches(&q)
                }
            })
            .map(|(i, _)| i)
            .collect();

        if self.selected >= self.filtered.len() {
            self.selected = self.filtered.len().saturating_sub(1);
        }
    }

    fn current_skill(&self) -> Option<&Skill> {
        self.filtered
            .get(self.selected)
            .and_then(|&i| self.skills.get(i))
    }

    async fn handle_event(&mut self, event: Event) -> Result<(), Box<dyn std::error::Error>> {
        if let AppMode::Confirm { .. } = &self.mode {
            return self.handle_confirm_event(event).await;
        }
        if let AppMode::Error(_) = &self.mode {
            if let Event::Key(key) = event {
                if key.kind == KeyEventKind::Press {
                    self.mode = AppMode::Normal;
                }
            }
            return Ok(());
        }

        match event {
            Event::Key(key) if key.kind == KeyEventKind::Press => {
                match &self.mode {
                    AppMode::Search => {
                        return self.handle_search_input(key).await;
                    }
                    AppMode::Loading => {
                        // Allow quit during loading
                        if let KeyCode::Char('q') | KeyCode::Esc = key.code {
                            self.should_quit = true;
                        }
                        return Ok(());
                    }
                    _ => {}
                }

                match key.code {
                    KeyCode::Char('q') | KeyCode::Esc => {
                        match self.mode {
                            AppMode::Settings => {
                                self.mode = AppMode::Normal;
                            }
                            _ => {
                                if self.show_detail {
                                    self.show_detail = false;
                                } else {
                                    self.should_quit = true;
                                }
                            }
                        }
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        self.selected = self.selected.saturating_sub(1);
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        let max = self.filtered.len().saturating_sub(1);
                        self.selected = self.selected.saturating_add(1).min(max);
                    }
                    KeyCode::Enter => {
                        if self.current_skill().is_some() {
                            self.show_detail = !self.show_detail;
                            self.detail_scroll = 0;
                        }
                    }
                    KeyCode::Char('/') => {
                        self.mode = AppMode::Search;
                    }
                    KeyCode::Char('r') => {
                        self.refresh_skills().await;
                    }
                    KeyCode::Char('d') => {
                        // Toggle enable/disable on current skill
                        if self.filtered.is_empty() {
                            return Ok(());
                        }
                        let idx = self.filtered[self.selected];
                        let skill = &self.skills[idx];
                        let new_enabled = !skill.enabled;
                        if let Err(e) = self
                            .manager
                            .toggle_enabled(&skill.name, &skill.source_tool, new_enabled)
                            .await
                        {
                            self.last_error = Some(format!("Failed to toggle: {}", e));
                        }
                        self.refresh_skills().await;
                    }
                    KeyCode::Char('t') => {
                        // Cycle through tool filters
                        self.tool_filter = self.next_tool_filter();
                        self.apply_filters();
                    }
                    KeyCode::Char('i') => {
                        // Install to another tool
                        if let Some(skill) = self.current_skill().cloned() {
                            if let Some(target) = self.pick_install_target(&skill) {
                                match self.manager.install_to(&skill, &target).await {
                                    Ok(()) => {
                                        let msg = format!(
                                            "Installed '{}' to {} ✓",
                                            skill.name,
                                            target.display_name()
                                        );
                                        self.last_error = Some(msg);
                                        self.refresh_skills().await;
                                    }
                                    Err(e) => {
                                        self.last_error =
                                            Some(format!("Install failed: {}", e));
                                    }
                                }
                            }
                        }
                    }
                    KeyCode::Char('x') => {
                        // Uninstall
                        if let Some(skill) = self.current_skill().cloned() {
                            let tool = skill.source_tool.clone();
                            let name = skill.name.clone();
                            let msg = format!("Uninstall '{}' from {}? (y/n)", name, tool);
                            self.mode = AppMode::Confirm {
                                message: msg,
                                action: Box::new(AppAction::Uninstall(self.selected)),
                            };
                        }
                    }
                    KeyCode::Char('?') => {
                        self.mode = AppMode::Settings;
                    }
                    KeyCode::PageDown => {
                        self.detail_scroll = self.detail_scroll.saturating_add(5);
                    }
                    KeyCode::PageUp => {
                        self.detail_scroll = self.detail_scroll.saturating_sub(5);
                    }
                    _ => {}
                }
            }
            Event::Resize(_, _) => {}
            _ => {}
        }
        Ok(())
    }

    async fn handle_search_input(&mut self, key: event::KeyEvent) -> Result<(), Box<dyn std::error::Error>> {
        match key.code {
            KeyCode::Esc => {
                self.mode = AppMode::Normal;
                self.search_query.clear();
                self.apply_filters();
            }
            KeyCode::Enter => {
                self.mode = AppMode::Normal;
                self.apply_filters();
            }
            KeyCode::Backspace => {
                self.search_query.pop();
                self.apply_filters();
            }
            KeyCode::Char(c) => {
                self.search_query.push(c);
                self.apply_filters();
            }
            _ => {}
        }
        Ok(())
    }

    async fn handle_confirm_event(
        &mut self,
        event: Event,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if let Event::Key(key) = event {
            if key.kind == KeyEventKind::Press {
                match key.code {
                    KeyCode::Char('y') | KeyCode::Enter => {
                        if let AppMode::Confirm { action, .. } = std::mem::take(&mut self.mode) {
                            self.mode = AppMode::Normal;
                            match *action {
                                AppAction::Quit => self.should_quit = true,
                                AppAction::Uninstall(_) => {
                                    if let Some(skill) = self.current_skill().cloned() {
                                        let tool = skill.source_tool.clone();
                                        if let Err(e) = self
                                            .manager
                                            .uninstall_from(&skill.name, &tool)
                                            .await
                                        {
                                            self.last_error =
                                                Some(format!("Uninstall failed: {}", e));
                                        }
                                        self.refresh_skills().await;
                                    } else {
                                        self.mode = AppMode::Normal;
                                    }
                                }
                                _ => {
                                    self.mode = AppMode::Normal;
                                }
                            }
                        }
                    }
                    KeyCode::Char('n') | KeyCode::Esc => {
                        self.mode = AppMode::Normal;
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }

    fn next_tool_filter(&self) -> Option<ToolKind> {
        let all_tools: Vec<ToolKind> = self.tools.clone();
        if all_tools.is_empty() {
            return None;
        }
        match &self.tool_filter {
            None => Some(all_tools[0].clone()),
            Some(current) => {
                let pos = all_tools.iter().position(|t| t == current);
                match pos {
                    Some(i) if i + 1 < all_tools.len() => Some(all_tools[i + 1].clone()),
                    _ => None, // Cycle back to "all"
                }
            }
        }
    }

    fn pick_install_target(&mut self, skill: &Skill) -> Option<ToolKind> {
        let targets: Vec<ToolKind> = self
            .tools
            .iter()
            .filter(|t| *t != &skill.source_tool)
            .cloned()
            .collect();

        if targets.is_empty() {
            self.last_error = Some("No other tools available to install to".to_string());
            return None;
        }
        // Pick first (simplest). In real usage, show a picker.
        Some(targets[0].clone())
    }

    /// Render the UI.
    fn render(&self, f: &mut Frame) {
        let area = f.area();
        let vertical = Layout::vertical([
            Constraint::Length(1),   // Top status bar
            Constraint::Min(1),      // Main content
            Constraint::Length(2),   // Bottom help bar
        ]);
        let [top_bar, main_area, bottom_bar] = vertical.areas(area);

        // Top bar: tool info + search
        self.render_top_bar(f, top_bar);

        // Main content
        match &self.mode {
            AppMode::Loading => {
                let loading = Paragraph::new(" Discovering skills...")
                    .style(Style::default().fg(Color::Cyan))
                    .block(
                        Block::default()
                            .borders(Borders::ALL)
                            .title(" Loading "),
                    );
                f.render_widget(loading, main_area);
            }
            AppMode::Error(msg) => {
                let err = Paragraph::new(msg.as_str())
                    .style(Style::default().fg(Color::Red))
                    .block(
                        Block::default()
                            .borders(Borders::ALL)
                            .title(" Error "),
                    );
                f.render_widget(err, main_area);
            }
            AppMode::Confirm { message, .. } => {
                // Overlay confirm dialog
                let confirm = Paragraph::new(message.as_str())
                    .style(Style::default().fg(Color::Yellow))
                    .block(
                        Block::default()
                            .borders(Borders::ALL)
                            .title(" Confirm "),
                    );
                // Centered box
                let area = centered_rect(60, 20, main_area);
                f.render_widget(confirm, area);
            }
            AppMode::Settings => {
                let unified_status = if self.config.use_unified_dir {
                    "Enabled"
                } else {
                    "Disabled"
                };
                let unified_path = self.config.unified_skills_dir.to_string_lossy();
                let settings_text = vec![
                    Line::from(vec![
                        Span::styled("⚙ Settings & Help", Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)),
                    ]),
                    Line::from(""),
                    Line::from(vec![
                        Span::styled("Config path:", Style::default().add_modifier(Modifier::BOLD)),
                        Span::raw(" ~/.skill-manager/config.yaml"),
                    ]),
                    Line::from(vec![
                        Span::styled("Sync repo:", Style::default().add_modifier(Modifier::BOLD)),
                        Span::raw(" ~/.skill-manager/repo/"),
                    ]),
                    Line::from(vec![
                        Span::styled("Database:", Style::default().add_modifier(Modifier::BOLD)),
                        Span::raw(" ~/.skill-manager/skills.db"),
                    ]),
                    Line::from(vec![
                        Span::styled("Unified storage:", Style::default().add_modifier(Modifier::BOLD)),
                        Span::styled(unified_status, if self.config.use_unified_dir {
                            Style::default().fg(Color::Green)
                        } else {
                            Style::default().fg(Color::DarkGray)
                        }),
                        Span::raw(format!(" ({})", unified_path)),
                    ]),
                    Line::from(""),
                    Line::from(vec![
                        Span::styled("Keyboard shortcuts:", Style::default().add_modifier(Modifier::UNDERLINED)),
                    ]),
                    Line::from("  q / Esc   Quit or close panel"),
                    Line::from("  j / ↓     Move down"),
                    Line::from("  k / ↑     Move up"),
                    Line::from("  Enter     Toggle detail view"),
                    Line::from("  /         Search/filter"),
                    Line::from("  d         Toggle enable/disable"),
                    Line::from("  i         Install to another tool"),
                    Line::from("  x         Uninstall"),
                    Line::from("  t         Filter by tool"),
                    Line::from("  r         Refresh"),
                    Line::from("  ?         Show this help"),
                    Line::from(""),
                    Line::from(vec![
                        Span::styled("Built-in connectors:", Style::default().add_modifier(Modifier::UNDERLINED)),
                    ]),
                    Line::from("  ZCode       ~/.agents/skills/"),
                    Line::from("  Antigravity ~/.autohand/skills/"),
                    Line::from("  Claude Code ~/.claude/skills/"),
                    Line::from("  Codex CLI   ~/.codex/skills/"),
                ];
                let settings = Paragraph::new(settings_text)
                    .style(Style::default().fg(Color::Gray))
                    .block(
                        Block::default()
                            .borders(Borders::ALL)
                            .title(" Help & Settings "),
                    );
                f.render_widget(settings, main_area);
            }
            AppMode::Search | AppMode::Normal => {
                // If no skills at all, show welcome/empty state
                if self.skills.is_empty() {
                    let welcome_text = vec![
                        Line::from(vec![
                            Span::styled("👋 Welcome to Skill Manager", Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)),
                        ]),
                        Line::from(""),
                        Line::from("No skills found in any configured directories."),
                        Line::from(""),
                        Line::from(vec![
                            Span::styled("Configured directories:", Style::default().add_modifier(Modifier::UNDERLINED)),
                        ]),
                        Line::from("  ~/.agents/skills/     (ZCode, Codex)"),
                        Line::from("  ~/.autohand/skills/   (Antigravity)"),
                        Line::from("  ~/.claude/skills/     (Claude Code)"),
                        Line::from("  ~/.codex/skills/      (Codex CLI)"),
                        Line::from(""),
                        Line::from(vec![
                            Span::styled("Quick start:", Style::default().add_modifier(Modifier::UNDERLINED)),
                        ]),
                        Line::from("  1. Run 'skill-manager init' to create config"),
                        Line::from("  2. Add SKILL.md files to any directory above"),
                        Line::from("  3. Or edit ~/.skill-manager/config.yaml"),
                    ];
                    let welcome = Paragraph::new(welcome_text)
                        .style(Style::default().fg(Color::Gray))
                        .block(
                            Block::default()
                                .borders(Borders::ALL)
                                .title(" Welcome "),
                        );
                    f.render_widget(welcome, main_area);
                } else if self.show_detail && self.current_skill().is_some() {
                    let main_split = Layout::vertical([
                        Constraint::Length(8),  // filtered count
                        Constraint::Min(5),
                        Constraint::Min(5),
                    ]);
                    let [count_area, list_area, detail_area] = main_split.areas(main_area);

                    // Show count
                    let count_text = Line::from(vec![
                        Span::raw(" Skills: "),
                        Span::styled(
                            format!("{}", self.filtered.len()),
                            Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
                        ),
                        Span::raw(" total, "),
                        Span::styled(
                            format!("{}", self.skills.len()),
                            Style::default().fg(Color::DarkGray),
                        ),
                        Span::raw(" discovered"),
                    ]);
                    f.render_widget(Paragraph::new(count_text), count_area);

                    // List panel (top)
                    SkillListView::render(
                        f,
                        list_area,
                        &self.skills,
                        &self.filtered,
                        self.selected,
                    );

                    // Detail panel (bottom)
                    let skill = self.current_skill().unwrap();
                    SkillDetailView::render(
                        f,
                        detail_area,
                        skill,
                        self.detail_scroll,
                    );
                } else {
                    let main_split = Layout::vertical([
                        Constraint::Length(1),
                        Constraint::Min(1),
                    ]);
                    let [count_area, list_area] = main_split.areas(main_area);

                    let count_text = Line::from(vec![
                        Span::raw(" Skills: "),
                        Span::styled(
                            format!("{}", self.filtered.len()),
                            Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
                        ),
                        Span::raw(" total"),
                        if self.tool_filter.is_some() {
                            Span::styled(
                                format!(" (filtered: {})", self.tool_filter.as_ref().unwrap()),
                                Style::default().fg(Color::Yellow),
                            )
                        } else {
                            Span::raw("")
                        },
                    ]);
                    f.render_widget(Paragraph::new(count_text), count_area);

                    SkillListView::render(
                        f,
                        list_area,
                        &self.skills,
                        &self.filtered,
                        self.selected,
                    );
                }
            }
        }

        // Bottom bar
        self.render_bottom_bar(f, bottom_bar);
    }

    fn render_top_bar(&self, f: &mut Frame, area: Rect) {
        let title = Line::from(vec![
            Span::styled(" SKILL-MANAGER ", Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)),
            Span::raw(" │ "),
            if self.tool_filter.is_some() {
                Span::styled(
                    format!("Tool: {}", self.tool_filter.as_ref().unwrap()),
                    Style::default().fg(Color::Yellow),
                )
            } else {
                Span::styled("Tool: all", Style::default().fg(Color::DarkGray))
            },
            Span::raw(" │ "),
            if !self.search_query.is_empty() {
                Span::styled(
                    format!("Q:{}", self.search_query),
                    Style::default().fg(Color::Cyan),
                )
            } else if self.mode == AppMode::Search {
                Span::styled("Q:_", Style::default().fg(Color::Cyan).add_modifier(Modifier::SLOW_BLINK))
            } else {
                Span::styled("/ for search", Style::default().fg(Color::DarkGray))
            },
        ]);

        let block = Block::default()
            .borders(Borders::BOTTOM)
            .border_type(BorderType::Plain);
        let inner = block.inner(area);
        f.render_widget(block, area);
        f.render_widget(Paragraph::new(title), inner);
    }

    fn render_bottom_bar(&self, f: &mut Frame, area: Rect) {
        let help = Line::from(vec![
            Span::styled(" ^Q", Style::default().fg(Color::DarkGray)),
            Span::styled("quit", Style::default().fg(Color::Gray)),
            Span::raw("  "),
            Span::styled("/", Style::default().fg(Color::DarkGray)),
            Span::styled("search", Style::default().fg(Color::Gray)),
            Span::raw("  "),
            Span::styled("j↓/k↑", Style::default().fg(Color::DarkGray)),
            Span::styled("nav", Style::default().fg(Color::Gray)),
            Span::raw("  "),
            Span::styled("↵", Style::default().fg(Color::DarkGray)),
            Span::styled("detail", Style::default().fg(Color::Gray)),
            Span::raw("  "),
            Span::styled("d", Style::default().fg(Color::DarkGray)),
            Span::styled("toggle", Style::default().fg(Color::Gray)),
            Span::raw("  "),
            Span::styled("i", Style::default().fg(Color::DarkGray)),
            Span::styled("install", Style::default().fg(Color::Gray)),
            Span::raw("  "),
            Span::styled("x", Style::default().fg(Color::DarkGray)),
            Span::styled("uninstall", Style::default().fg(Color::Gray)),
            Span::raw("  "),
            Span::styled("t", Style::default().fg(Color::DarkGray)),
            Span::styled("filter", Style::default().fg(Color::Gray)),
            Span::raw("  "),
            Span::styled("r", Style::default().fg(Color::DarkGray)),
            Span::styled("refresh", Style::default().fg(Color::Gray)),
            Span::raw("  "),
            Span::styled("?", Style::default().fg(Color::DarkGray)),
            Span::styled("help", Style::default().fg(Color::Gray)),
        ]);

        let block = Block::default()
            .borders(Borders::TOP)
            .border_type(BorderType::Plain);
        let inner = block.inner(area);
        f.render_widget(block, area);
        f.render_widget(Paragraph::new(help), inner);
    }
}

/// Helper: create a centered rect
fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::vertical([
        Constraint::Percentage((100 - percent_y) / 2),
        Constraint::Percentage(percent_y),
        Constraint::Percentage((100 - percent_y) / 2),
    ])
    .split(r);

    Layout::horizontal([
        Constraint::Percentage((100 - percent_x) / 2),
        Constraint::Percentage(percent_x),
        Constraint::Percentage((100 - percent_x) / 2),
    ])
    .split(popup_layout[1])[1]
}
