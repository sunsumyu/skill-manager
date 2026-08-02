use std::path::PathBuf;

use eframe::egui;

use crate::config::Config;

/// Settings state for the GUI settings dialog.
#[derive(Debug, Clone)]
pub struct SettingsState {
    pub config: Config,
    pub new_tool_name: String,
    pub new_tool_dirs: String,
    pub new_tool_schema: String,
    pub error_msg: Option<String>,
    pub success_msg: Option<String>,
}

impl SettingsState {
    pub fn new(config: Config) -> Self {
        Self {
            config,
            new_tool_name: String::new(),
            new_tool_dirs: String::new(),
            new_tool_schema: "standard".to_string(),
            error_msg: None,
            success_msg: None,
        }
    }
}

/// Show the settings dialog and return true if config was modified.
pub fn show(ui: &mut egui::Ui, state: &mut SettingsState, config_path: &PathBuf) -> bool {
    let mut modified = false;

    ui.heading("⚙ Settings");
    ui.separator();

    // ── Config file path ──
    ui.label("Config file:");
    ui.code(format!("{}", config_path.display()));
    ui.add_space(8.0);

    // ── Sync settings ──
    ui.group(|ui| {
        ui.label(egui::RichText::new("Sync").strong().size(14.0));

        ui.horizontal(|ui| {
            ui.label("Sync repo path:");
            let repo_str = state.config.sync_repo_path.to_string_lossy().to_string();
            let mut new_repo = repo_str.clone();
            if ui.add(egui::TextEdit::singleline(&mut new_repo).desired_width(350.0)).changed() {
                state.config.sync_repo_path = PathBuf::from(new_repo);
                modified = true;
            }
        });

        ui.horizontal(|ui| {
            ui.label("Git remote URL:");
            let mut remote = state.config.git_remote_url.clone().unwrap_or_default();
            if ui.add(egui::TextEdit::singleline(&mut remote).desired_width(350.0)).changed() {
                state.config.git_remote_url = if remote.is_empty() { None } else { Some(remote) };
                modified = true;
            }
        });

        ui.horizontal(|ui| {
            ui.label("SSH key path:");
            let ssh_str = state.config.ssh_key_path.as_ref().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
            let mut new_ssh = ssh_str.clone();
            if ui.add(egui::TextEdit::singleline(&mut new_ssh).desired_width(350.0)).changed() {
                state.config.ssh_key_path = if new_ssh.is_empty() { None } else { Some(PathBuf::from(new_ssh)) };
                modified = true;
            }
        });

        ui.horizontal(|ui| {
            ui.label("Auto-scan interval (seconds):");
            let mut interval = state.config.auto_scan_interval_secs as i64;
            if ui.add(egui::DragValue::new(&mut interval).speed(1.0)).changed() {
                state.config.auto_scan_interval_secs = interval.max(0) as u64;
                modified = true;
            }
        });
    });

    ui.add_space(12.0);

    // ── Unified Storage ──
    ui.group(|ui| {
        ui.label(egui::RichText::new("Unified Storage").strong().size(14.0));
        ui.label("Store all skills in a single directory, shared across all tools.");
        ui.add_space(4.0);

        ui.horizontal(|ui| {
            if ui.checkbox(&mut state.config.use_unified_dir, "Enable unified storage").changed() {
                modified = true;
            }
        });

        if state.config.use_unified_dir {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Unified skills directory:");
                let unified_str = state.config.unified_skills_dir.to_string_lossy().to_string();
                let mut new_unified = unified_str.clone();
                if ui.add(egui::TextEdit::singleline(&mut new_unified).desired_width(350.0)).changed() {
                    state.config.unified_skills_dir = PathBuf::from(new_unified);
                    modified = true;
                }
            });
        }
    });

    ui.add_space(12.0);

    // ── Database path ──
    ui.group(|ui| {
        ui.label(egui::RichText::new("Database").strong().size(14.0));
        ui.horizontal(|ui| {
            ui.label("DB path:");
            let db_str = state.config.db_path.to_string_lossy().to_string();
            let mut new_db = db_str.clone();
            if ui.add(egui::TextEdit::singleline(&mut new_db).desired_width(350.0)).changed() {
                state.config.db_path = PathBuf::from(new_db);
                modified = true;
            }
        });
    });

    ui.add_space(12.0);

    // ── Custom tools ──
    ui.group(|ui| {
        ui.label(egui::RichText::new("Custom Tool Connectors").strong().size(14.0));
        ui.label("Add custom tools that follow the standard SKILL.md format.");
        ui.add_space(4.0);

        // List existing custom tools
        if state.config.custom_tools.is_empty() {
            ui.colored_label(egui::Color32::GRAY, "No custom tools configured.");
        } else {
            egui::Grid::new("custom_tools_grid")
                .num_columns(3)
                .spacing([10.0, 4.0])
                .show(ui, |ui| {
                    ui.label(egui::RichText::new("Name").strong());
                    ui.label(egui::RichText::new("Directories").strong());
                    ui.label("");
                    ui.end_row();

                    for (idx, tool) in state.config.custom_tools.clone().iter().enumerate() {
                        ui.label(&tool.name);
                        let dirs = tool.skill_dirs.join(", ");
                        ui.label(egui::RichText::new(dirs).color(egui::Color32::LIGHT_GRAY).small());
                        if ui.button("🗑 Remove").clicked() {
                            state.config.custom_tools.remove(idx);
                            modified = true;
                        }
                        ui.end_row();
                    }
                });
        }

        ui.add_space(8.0);

        // Add new custom tool
        ui.collapsing("➕ Add custom tool", |ui| {
            ui.horizontal(|ui| {
                ui.label("Name:");
                ui.add(egui::TextEdit::singleline(&mut state.new_tool_name).desired_width(150.0));
            });
            ui.horizontal(|ui| {
                ui.label("Skill dirs (comma-separated):");
                ui.add(egui::TextEdit::singleline(&mut state.new_tool_dirs).desired_width(300.0));
            });
            ui.horizontal(|ui| {
                ui.label("Schema:");
                egui::ComboBox::from_id_salt("schema_combo")
                    .selected_text(&state.new_tool_schema)
                    .width(120.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut state.new_tool_schema, "standard".to_string(), "standard");
                        ui.selectable_value(&mut state.new_tool_schema, "claude".to_string(), "claude");
                        ui.selectable_value(&mut state.new_tool_schema, "codex".to_string(), "codex");
                        ui.selectable_value(&mut state.new_tool_schema, "minimal".to_string(), "minimal");
                    });
            });

            if ui.button("Add tool").clicked() {
                if state.new_tool_name.trim().is_empty() {
                    state.error_msg = Some("Tool name cannot be empty".to_string());
                } else if state.new_tool_dirs.trim().is_empty() {
                    state.error_msg = Some("At least one skill directory is required".to_string());
                } else {
                    let dirs: Vec<String> = state.new_tool_dirs
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    state.config.custom_tools.push(crate::config::CustomToolConfig {
                        name: state.new_tool_name.trim().to_string(),
                        skill_dirs: dirs,
                        frontmatter_schema: Some(state.new_tool_schema.clone()),
                        file_pattern: "SKILL.md".to_string(),
                    });
                    state.new_tool_name.clear();
                    state.new_tool_dirs.clear();
                    state.new_tool_schema = "standard".to_string();
                    state.success_msg = Some("Custom tool added".to_string());
                    modified = true;
                }
            }
        });
    });

    ui.add_space(12.0);

    // ── Save button ──
    ui.separator();
    ui.horizontal(|ui| {
        if ui.button("💾 Save Config").clicked() {
            match state.config.save(config_path) {
                Ok(()) => {
                    state.success_msg = Some("Configuration saved successfully!".to_string());
                    state.error_msg = None;
                }
                Err(e) => {
                    state.error_msg = Some(format!("Failed to save: {}", e));
                    state.success_msg = None;
                }
            }
        }

        if ui.button("🔄 Reset to Defaults").clicked() {
            state.config = Config::default();
            modified = true;
            state.success_msg = Some("Reset to defaults (don't forget to save)".to_string());
        }
    });

    // ── Messages ──
    if let Some(msg) = &state.success_msg {
        ui.add_space(4.0);
        ui.colored_label(egui::Color32::GREEN, format!("✅ {}", msg));
    }
    if let Some(msg) = &state.error_msg {
        ui.add_space(4.0);
        ui.colored_label(egui::Color32::RED, format!("❌ {}", msg));
    }

    modified
}
