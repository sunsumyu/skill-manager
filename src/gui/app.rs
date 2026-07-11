use std::sync::Arc;

use eframe::egui;

use crate::config::Config;
use crate::core::manager::SkillManager;
use crate::core::registry::Registry;
use crate::core::skill::{Skill, ToolKind};
use crate::gui::views::skill_detail;
use crate::gui::views::skill_list;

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

    // ---- Dialogs ----
    confirm: Option<PendingConfirm>,
    pub(crate) show_settings: bool,
}

impl GuiApp {
    pub fn new(config: Config) -> Self {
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
            confirm: None,
            show_settings: false,
        };
        app.discover();
        app
    }

    /// Run a blocking discover_all, then update state.
    pub(crate) fn discover(&mut self) {
        self.status = GuiStatus::Loading("Scanning skill directories…".into());
        self.selected = 0;
        self.show_detail = false;

        let manager_clone = self.manager.clone();
        let result = self.runtime.block_on(async move {
            manager_clone.discover_all().await
        });

        match result {
            Ok(skills) => {
                self.skills = skills;
                self.apply_filters();
                self.status = GuiStatus::Success(format!("Found {} skill(s)", self.skills.len()));
            }
            Err(e) => {
                self.status = GuiStatus::Error(format!("Discovery failed: {}", e));
            }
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
                self.discover();
            }
            Err(e) => {
                self.status = GuiStatus::Error(format!("Toggle failed: {}", e));
            }
        }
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
                    self.discover();
                }
                if ui.button("⚙ Settings").clicked() {
                    self.show_settings = !self.show_settings;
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
            // Loading state
            if let GuiStatus::Loading(_) = &self.status {
                ui.vertical_centered(|ui| {
                    ui.add_space(40.0);
                    ui.colored_label(egui::Color32::KHAKI, "⏳ Scanning skill directories…");
                });
                return;
            }

            if self.skills.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(40.0);
                    ui.colored_label(egui::Color32::GRAY, "No skills found.");
                    ui.label("Run 'skill-manager init' to set up, or check your config.");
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
            egui::Window::new("⚙ Settings")
                .open(&mut self.show_settings)
                .vscroll(true)
                .default_width(500.0)
                .show(&ctx, |ui| {
                    crate::gui::views::settings::show(ui);
                });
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
                        cancelled = true;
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
