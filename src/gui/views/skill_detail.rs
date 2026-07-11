use eframe::egui;

use crate::core::skill::Skill;
use crate::gui::app::{GuiApp, GuiStatus};

/// Render the skill detail panel.
pub fn show(ui: &mut egui::Ui, skill: &Skill, app: &mut GuiApp) {
    egui::ScrollArea::vertical()
        .auto_shrink([false; 2])
        .show(ui, |ui| {
            // Title
            ui.heading(&skill.name);
            ui.label(
                egui::RichText::new(skill.source_tool.display_name())
                    .color(egui::Color32::YELLOW)
                    .size(12.0),
            );
            ui.separator();

            // Status
            ui.horizontal(|ui| {
                if skill.enabled {
                    ui.colored_label(egui::Color32::GREEN, "● Enabled");
                } else {
                    ui.colored_label(egui::Color32::RED, "○ Disabled");
                }
                ui.label(format!("| Path: {}", skill.source_path.display()));
            });

            // Description
            ui.label("");
            ui.colored_label(egui::Color32::LIGHT_BLUE, "Description");
            ui.label(if skill.description.is_empty() {
                "(none)"
            } else {
                &skill.description
            });

            // Frontmatter metadata
            ui.label("");
            ui.colored_label(egui::Color32::LIGHT_BLUE, "Metadata");

            let mut has_meta = false;
            if let Some(cat) = &skill.frontmatter.category {
                ui.label(format!("Category: {}", cat));
                has_meta = true;
            }
            if let Some(risk) = &skill.frontmatter.risk {
                ui.label(format!("Risk: {}", risk));
                has_meta = true;
            }
            if let Some(src) = &skill.frontmatter.source {
                ui.label(format!("Source: {}", src));
                has_meta = true;
            }
            if let Some(date) = &skill.frontmatter.date_added {
                ui.label(format!("Added: {}", date));
                has_meta = true;
            }
            if let Some(author) = &skill.frontmatter.author {
                ui.label(format!("Author: {}", author));
                has_meta = true;
            }
            if !skill.tags.is_empty() {
                ui.label(format!("Tags: {}", skill.tags.join(", ")));
                has_meta = true;
            }
            if !has_meta {
                ui.colored_label(egui::Color32::DARK_GRAY, "(no metadata)");
            }

            // Body preview
            if !skill.body.is_empty() {
                ui.label("");
                ui.colored_label(egui::Color32::LIGHT_BLUE, "Content Preview");
                ui.separator();

                for line in skill.body.lines().take(30) {
                    let truncated = if line.len() > 120 {
                        &line[..117]
                    } else {
                        line
                    };
                    ui.label(truncated);
                }
                if skill.body.lines().count() > 30 {
                    ui.colored_label(egui::Color32::DARK_GRAY, "... (more content below)");
                }
            }

            // ── Action buttons ──
            ui.add_space(10.0);
            ui.separator();
            ui.horizontal(|ui| {
                // Toggle enable/disable
                let toggle_label = if skill.enabled {
                    "🔴 Disable"
                } else {
                    "🟢 Enable"
                };
                if ui.button(toggle_label).clicked() {
                    app.toggle_enabled_current();
                }

                // Install to other tools — capture tools list upfront to avoid
                // borrowing `app` both immutably (for .tools) and mutably (for .discover)
                let other_tools: Vec<_> = app
                    .tools
                    .iter()
                    .filter(|t| *t != &skill.source_tool)
                    .cloned()
                    .collect();

                if !other_tools.is_empty() {
                    ui.menu_button("📦 Install to…", |ui| {
                        for t in other_tools {
                            let s = skill.clone();
                            let t_for_async = t.clone();
                            let t_label_for_install = t.display_name().to_string();
                            if ui.button(t.display_name()).clicked() {
                                let name = s.name.clone();
                                let manager_clone = app.manager.clone();
                                let result = app.runtime.block_on(async move {
                                    manager_clone.install_to(&s, &t_for_async).await
                                });
                                match result {
                                    Ok(()) => {
                                        app.status = GuiStatus::Success(format!(
                                            "Installed '{}' to {}",
                                            name, t_label_for_install
                                        ));
                                        app.discover();
                                    }
                                    Err(e) => {
                                        app.status = GuiStatus::Error(format!(
                                            "Install failed: {}",
                                            e
                                        ));
                                    }
                                }
                            }
                        }
                    });
                }

                // Uninstall
                if ui.button("🗑 Uninstall").clicked() {
                    let name = skill.name.clone();
                    let tool = skill.source_tool.clone();
                    let path = skill.source_path.clone();
                    app.confirm(
                        "Confirm Uninstall",
                        &format!(
                            "Remove '{}' from {}?\n\nPath: {}",
                            name,
                            tool.display_name(),
                            path.display()
                        ),
                        Box::new(move |a: &mut GuiApp| {
                            let n = name.clone();
                            let t = tool.clone();
                            let n_display = n.clone();
                            let t_display = t.clone();
                            let mgr = a.manager.clone();
                            let result = a.runtime.block_on(async move {
                                mgr.uninstall_from(&n, &t).await
                            });
                            match result {
                                Ok(()) => {
                                    a.status = GuiStatus::Success(format!(
                                        "Uninstalled '{}' from {}",
                                        n_display,
                                        t_display.display_name()
                                    ));
                                    a.discover();
                                }
                                Err(e) => {
                                    a.status = GuiStatus::Error(format!(
                                        "Uninstall failed: {}",
                                        e
                                    ));
                                }
                            }
                        }),
                    );
                }
            });
        });
}
