use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use eframe::egui;

use crate::config::Config;
use crate::core::manager::SkillManager;
use crate::core::registry::Registry;
use crate::core::skill::{Skill, ToolKind};
use crate::gui::views::skill_detail;
use crate::gui::views::skill_list;
use crate::gui::views::settings::SettingsState;

/// Status of an ongoing backend operation.
#[derive(Debug, Clone)]
pub(crate) enum GuiStatus {
    Idle,
    Loading(String),
    Success(String),
    Error(String),
}

/// A pending confirmation request.
struct PendingConfirm {
    title: String,
    msg: String,
    action: Box<dyn FnOnce(&mut GuiApp) + Send>,
}

/// Main desktop GUI application state.
pub struct GuiApp {
    // ---- Backend ----
    pub(crate) manager: SkillManager,
    /// Dedicated tokio runtime for GUI async operations.
    pub(crate) runtime: tokio::runtime::Runtime,

    // ---- Data ----
    pub(crate) skills: Vec<Skill>,
    /// Indices into `skills` after filtering/search.
    pub(crate) filtered: Vec<usize>,
    /// Currently selected row in the filtered list.
    pub(crate) selected: usize,
    /// Available tools (from connectors).
    pub(crate) tools: Vec<ToolKind>,

    // ---- UI state ----
    pub(crate) search_query: String,
    pub(crate) tool_filter: Option<ToolKind>,
    pub(crate) show_detail: bool,
    pub(crate) status: GuiStatus,
    /// Status to surface after the next discovery refresh completes (e.g. batch results).
    pending_status: Option<GuiStatus>,
    /// Selected skills for batch operations (tool + name pairs).
    pub(crate) selected_skills: HashSet<(ToolKind, String)>,

    // ---- Dialogs ----
    confirm: Option<PendingConfirm>,
    pub(crate) show_settings: bool,
    settings_state: Option<SettingsState>,
    config_path: PathBuf,

    // ---- Async operation tracking ----
    /// Receiver for pending discover results.
    discover_rx: Option<std::sync::mpsc::Receiver<Result<Vec<Skill>, String>>>,
    /// Flag set by background tasks to trigger a refresh.
    needs_refresh: Arc<AtomicBool>,
}

impl GuiApp {
    pub fn new(config: Config, config_path: PathBuf) -> Self {
        let runtime = tokio::runtime::Runtime::new().expect("Failed to create tokio runtime");
        let registry = Arc::new(Registry::new(&config));
        let manager = SkillManager::new(registry);
        let tools = manager.get_tools();

        let mut app = Self {
            manager,
            runtime,
            skills: Vec::new(),
            filtered: Vec::new(),
            selected: 0,
            tools,
            search_query: String::new(),
            tool_filter: None,
            show_detail: false,
            status: GuiStatus::Idle,
            pending_status: None,
            selected_skills: HashSet::new(),
            confirm: None,
            show_settings: false,
            settings_state: None,
            config_path,
            discover_rx: None,
            needs_refresh: Arc::new(AtomicBool::new(false)),
        };
        app.queue_discover();
        app
    }

    /// Queue an async discover operation (non-blocking).
    pub(crate) fn queue_discover(&mut self) {
        self.status = GuiStatus::Loading("Scanning skill directories…".into());
        self.selected = 0;
        self.show_detail = false;

        let manager = self.manager.clone();
        let (tx, rx) = std::sync::mpsc::channel();

        self.runtime.spawn(async move {
            let result = manager.discover_all().await;
            let _ = tx.send(result.map_err(|e| e.to_string()));
        });

        self.discover_rx = Some(rx);
    }

    /// Check if async discover has completed and update state.
    fn check_discovery(&mut self) {
        if let Some(rx) = &self.discover_rx {
            match rx.try_recv() {
                Ok(result) => {
                    self.discover_rx = None;
                    match result {
                        Ok(skills) => {
                            self.skills = skills;
                            self.apply_filters();
                            let found = self.skills.len();
                            self.status = self.pending_status.take().unwrap_or_else(|| {
                                GuiStatus::Success(format!("Found {} skill(s)", found))
                            });
                        }
                        Err(e) => {
                            self.status = GuiStatus::Error(format!("Discovery failed: {}", e));
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.discover_rx = None;
                }
            }
        }
    }

    /// Check if a background task requested a refresh.
    fn check_refresh(&mut self) {
        if self.needs_refresh.load(Ordering::Relaxed) {
            self.needs_refresh.store(false, Ordering::Relaxed);
            self.queue_discover();
        }
    }

    pub(crate) fn apply_filters(&mut self) {
        let q = self.search_query.to_lowercase();
        let tool_filter = &self.tool_filter;

        self.filtered = self
            .skills
            .iter()
            .enumerate()
            .filter(|(_, skill)| {
                if let Some(tf) = tool_filter {
                    if &skill.source_tool != tf {
                        return false;
                    }
                }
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

    pub(crate) fn current_skill(&self) -> Option<&Skill> {
        self.filtered
            .get(self.selected)
            .and_then(|&i| self.skills.get(i))
    }

    /// Toggle enabled/disabled for the currently selected skill.
    pub(crate) fn toggle_enabled_current(&mut self) {
        let skill = match self.current_skill() {
            Some(s) => s.clone(),
            None => return,
        };
        let new_enabled = !skill.enabled;
        let manager_clone = self.manager.clone();
        let name = skill.name.clone();
        let tool = skill.source_tool.clone();
        let name_clone = name.clone();
        let tool_clone = tool.clone();

        let result = self.runtime.block_on(async move {
            manager_clone
                .toggle_enabled(&name, &tool, new_enabled)
                .await
        });

        match result {
            Ok(()) => {
                self.status = GuiStatus::Success(format!(
                    "{} '{}' on {}",
                    if new_enabled { "Enabled" } else { "Disabled" },
                    name_clone,
                    tool_clone.display_name()
                ));
                self.queue_discover();
            }
            Err(e) => {
                self.status = GuiStatus::Error(format!("Toggle failed: {}", e));
            }
        }
    }

    /// Toggle enabled/disabled for a specific skill by name and tool.
    pub(crate) fn toggle_enabled_for_skill(&mut self, name: &str, tool: &ToolKind) {
        tracing::info!("toggle_enabled_for_skill called: name={}, tool={}", name, tool);
        
        // Find the skill to get current enabled state
        let current_enabled = self.skills.iter()
            .find(|s| s.name == name && s.source_tool == *tool)
            .map(|s| s.enabled)
            .unwrap_or(true);
        
        let new_enabled = !current_enabled;
        tracing::info!("Current state: {}, New state: {}", current_enabled, new_enabled);
        
        let manager_clone = self.manager.clone();
        let name = name.to_string();
        let tool = tool.clone();
        let name_clone = name.clone();
        let tool_clone = tool.clone();
        let needs_refresh = self.needs_refresh.clone();
        
        self.runtime.spawn(async move {
            tracing::info!("Spawning async toggle task");
            match manager_clone
                .toggle_enabled(&name, &tool, new_enabled)
                .await
            {
                Ok(()) => {
                    tracing::info!("Toggle succeeded for {}", name);
                }
                Err(e) => {
                    tracing::error!("Toggle failed for {}: {}", name, e);
                }
            }
            needs_refresh.store(true, Ordering::Relaxed);
        });

        self.status = GuiStatus::Success(format!(
            "{} '{}' on {}...",
            if new_enabled { "Enabling" } else { "Disabling" },
            name_clone,
            tool_clone.display_name()
        ));
    }

    /// Batch uninstall selected skills.
    pub(crate) fn batch_uninstall(&mut self) {
        let selected: Vec<(ToolKind, String)> = self.selected_skills.iter().cloned().collect();
        if selected.is_empty() {
            return;
        }
        let count = selected.len();
        let manager = self.manager.clone();
        let mut errors: Vec<String> = Vec::new();
        for (tool, name) in &selected {
            let n = name.clone();
            let t = tool.clone();
            let value = manager.clone();
            let result = self.runtime.block_on(async move {
                value.uninstall_from(&n, &t).await
            });
            if let Err(e) = result {
                errors.push(format!("{} [{}]: {}", name, tool.display_name(), e));
            }
        }
        if errors.is_empty() {
            self.pending_status = Some(GuiStatus::Success(format!("Uninstalled {} skill(s)", count)));
        } else {
            self.pending_status =
                Some(GuiStatus::Error(format!("Uninstall errors: {}", errors.join("; "))));
        }
        self.selected_skills.clear();
        self.queue_discover();
    }

    /// Batch disable selected skills.
    pub(crate) fn batch_disable(&mut self) {
        let selected: Vec<(ToolKind, String)> = self.selected_skills.iter().cloned().collect();
        if selected.is_empty() {
            return;
        }
        let count = selected.len();
        let manager = self.manager.clone();
        let mut errors: Vec<String> = Vec::new();
        for (tool, name) in &selected {
            let n = name.clone();
            let t = tool.clone();
            let value = manager.clone();
            let result = self.runtime.block_on(async move {
                value.toggle_enabled(&n, &t, false).await
            });
            if let Err(e) = result {
                errors.push(format!("{} [{}]: {}", name, tool.display_name(), e));
            }
        }
        if errors.is_empty() {
            self.pending_status = Some(GuiStatus::Success(format!("Disabled {} skill(s)", count)));
        } else {
            self.pending_status =
                Some(GuiStatus::Error(format!("Disable errors: {}", errors.join("; "))));
        }
        self.selected_skills.clear();
        self.queue_discover();
    }

    /// Show a confirmation dialog.
    pub(crate) fn confirm(
        &mut self,
        title: &str,
        msg: &str,
        action: Box<dyn FnOnce(&mut GuiApp) + Send>,
    ) {
        self.confirm = Some(PendingConfirm {
            title: title.to_string(),
            msg: msg.to_string(),
            action,
        });
    }
}

impl eframe::App for GuiApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        // Check async results
        self.check_discovery();
        self.check_refresh();

        // Re-apply filters each frame (handles search/tool changes)
        self.apply_filters();

        // ── Top toolbar ──
        egui::Panel::top("toolbar").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("🔧 Skill Manager");
                ui.separator();

                // Search box
                ui.label("🔍");
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.search_query)
                        .hint_text("Search skills…")
                        .desired_width(220.0),
                );
                if resp.changed() {
                    self.apply_filters();
                }

                ui.separator();

                // Tool filter combo
                egui::ComboBox::from_label("Tool")
                    .selected_text(
                        self.tool_filter
                            .as_ref()
                            .map(|t| t.display_name().to_string())
                            .unwrap_or_else(|| "All".into()),
                    )
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.tool_filter, None, "All");
                        for tool in &self.tools {
                            let t = tool.clone();
                            ui.selectable_value(
                                &mut self.tool_filter,
                                Some(t),
                                tool.display_name(),
                            );
                        }
                    });

                ui.separator();

                if ui.button("🔄 Refresh").clicked() {
                    self.queue_discover();
                }
                if ui.button("⚙ Settings").clicked() {
                    self.show_settings = !self.show_settings;
                    if self.show_settings && self.settings_state.is_none() {
                        let config = Config::load(&self.config_path);
                        self.settings_state = Some(SettingsState::new(config));
                    }
                }
            });
        });

        // ── Bottom status bar ──
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| {
                match &self.status {
                    GuiStatus::Idle => {
                        ui.label(format!(
                            "Skills: {} / {}",
                            self.filtered.len(),
                            self.skills.len()
                        ));
                    }
                    GuiStatus::Loading(msg) => {
                        ui.colored_label(egui::Color32::KHAKI, format!("⏳ {}", msg));
                    }
                    GuiStatus::Success(msg) => {
                        ui.colored_label(egui::Color32::GREEN, format!("✅ {}", msg));
                    }
                    GuiStatus::Error(msg) => {
                        ui.colored_label(egui::Color32::RED, format!("❌ {}", msg));
                    }
                }
            });
        });

        // ── Central content ──
        egui::CentralPanel::default().show(ui, |ui| {
            // Loading state (only during initial scan)
            if let GuiStatus::Loading(_) = &self.status {
                if self.skills.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(40.0);
                        ui.colored_label(egui::Color32::KHAKI, "⏳ Scanning skill directories…");
                    });
                    return;
                }
            }

            if self.skills.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(60.0);
                    ui.heading("👋 Welcome to Skill Manager");
                    ui.add_space(16.0);
                    ui.colored_label(
                        egui::Color32::GRAY,
                        "No skills were found in any of the configured directories.",
                    );
                    ui.add_space(8.0);
                    ui.label("Here's how to get started:");
                    ui.add_space(8.0);

                    ui.label(egui::RichText::new("📁 Configured skill directories:").strong());
                    let dirs = [
                        "~/.agents/skills/     (ZCode, Codex)",
                        "~/.autohand/skills/   (Antigravity)",
                        "~/.claude/skills/     (Claude Code)",
                        "~/.codex/skills/      (Codex CLI)",
                    ];
                    for dir in &dirs {
                        ui.label(format!("  • {}", dir));
                    }
                    ui.add_space(12.0);

                    ui.label(egui::RichText::new("🚀 Quick start:").strong());
                    ui.label("  1. Run 'skill-manager init' to create the config file");
                    ui.label("  2. Add skill directories to ~/.skill-manager/config.yaml");
                    ui.label("  3. Or create a SKILL.md in any directory above");
                    ui.add_space(12.0);

                    ui.colored_label(
                        egui::Color32::DARK_GRAY,
                        "Tip: Use the Settings button (⚙) to add custom tool directories.",
                    );
                });
                return;
            }

            // Left: skill list panel
            egui::Panel::left("skill_list")
                .resizable(true)
                .min_size(250.0)
                .show(ui, |ui| {
                    skill_list::show(ui, self);
                });

            // Right: detail panel
            if self.show_detail {
                if let Some(skill) = self.current_skill().cloned() {
                    skill_detail::show(ui, &skill, self);
                } else {
                    self.show_detail = false;
                    ui.vertical_centered(|ui| {
                        ui.add_space(60.0);
                        ui.colored_label(
                            egui::Color32::DARK_GRAY,
                            "Select a skill to view details.",
                        );
                    });
                }
            } else {
                ui.vertical_centered(|ui| {
                    ui.add_space(60.0);
                    ui.colored_label(
                        egui::Color32::DARK_GRAY,
                        "Select a skill and press Enter or double-click to view details.",
                    );
                });
            }
        });

        // ── Settings window ──
        if self.show_settings {
            if let Some(settings_state) = &mut self.settings_state {
                egui::Window::new("⚙ Settings")
                    .open(&mut self.show_settings)
                    .vscroll(true)
                    .default_width(500.0)
                    .show(&ctx, |ui| {
                        let _modified = crate::gui::views::settings::show(
                            ui,
                            settings_state,
                            &self.config_path,
                        );
                    });
            }
        }

        // ── Confirm dialog ──
        if let Some(confirm) = self.confirm.take() {
            let title = confirm.title.clone();
            let msg = confirm.msg.clone();
            let mut confirmed = false;
            let mut cancelled = false;

            egui::Modal::new(egui::Id::new("confirm")).show(&ctx, |ui| {
                ui.set_min_width(400.0);
                ui.heading(&title);
                ui.label(&msg);
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Yes").clicked() {
                        confirmed = true;
                    }
                    if ui.button("No").clicked() {
                        cancelled = true;
                    }
                });
            });

            if confirmed {
                (confirm.action)(self);
            } else if !cancelled {
                self.confirm = Some(confirm);
            }
        }
    }
}
