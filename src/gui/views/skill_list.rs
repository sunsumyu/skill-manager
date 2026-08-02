use eframe::egui;

use super::super::app::GuiApp;
use crate::core::skill::ToolKind;

/// Render the skill list panel.
pub fn show(ui: &mut egui::Ui, app: &mut GuiApp) {
    // Summary line + batch actions
    ui.horizontal(|ui| {
        ui.label(format!("{} skill(s)", app.filtered.len()));
        if let Some(tf) = &app.tool_filter {
            ui.colored_label(egui::Color32::from_rgb(0, 80, 160), format!("({})", tf));
        }
        ui.separator();
        
        // Batch actions
        let selected_count = app.selected_skills.len();
        if selected_count > 0 {
            ui.label(format!("{} selected", selected_count));
            if ui.button("❌ Batch Uninstall").clicked() {
                app.confirm(
                    "Confirm Batch Uninstall",
                    &format!("Uninstall {} selected skills?", selected_count),
                    Box::new(|app: &mut GuiApp| {
                        app.batch_uninstall();
                    }),
                );
            }
            if ui.button("🔴 Batch Disable").clicked() {
                app.confirm(
                    "Confirm Batch Disable",
                    &format!("Disable {} selected skills?", selected_count),
                    Box::new(|app: &mut GuiApp| {
                        app.batch_disable();
                    }),
                );
            }
            if ui.button("Clear").clicked() {
                app.selected_skills.clear();
            }
        }
    });
    ui.separator();

    if app.filtered.is_empty() {
        ui.colored_label(egui::Color32::GRAY, "No matching skills.");
        return;
    }

    // Fixed header (outside scroll area)
    egui::Grid::new("skill_grid_header")
        .striped(false)
        .min_col_width(40.0)
        .show(ui, |ui| {
            ui.strong("");
            ui.strong("#");
            ui.strong("Name");
            ui.strong("Tool");
            ui.strong("St");
            ui.end_row();
        });
    ui.separator();

    // Scrollable rows only
    egui::ScrollArea::vertical()
        .auto_shrink([false; 2])
        .show(ui, |ui| {
            egui::Grid::new("skill_grid")
                .striped(true)
                .min_col_width(40.0)
                .show(ui, |ui| {
                    // Rows
                    let selected = app.selected;
                    // Collect skill data first to avoid borrow issues
                    let skill_data: Vec<(usize, String, ToolKind, bool)> = app.filtered.iter().enumerate().map(|(row_idx, &skill_idx)| {
                        let skill = &app.skills[skill_idx];
                        (row_idx, skill.name.clone(), skill.source_tool.clone(), skill.enabled)
                    }).collect();
                    
                    for (row_idx, skill_name, skill_tool, enabled) in skill_data {
                        let is_selected = row_idx == selected;

                        // Highlight selected row
                        if is_selected {
                            let rect = ui.max_rect();
                            ui.painter()
                                .rect_filled(rect, 0.0, egui::Rgba::from_rgb(0.15, 0.25, 0.35));
                        }

                        // Checkbox for batch selection
                        let mut checked = app.selected_skills.contains(&(skill_tool.clone(), skill_name.clone()));
                        if ui.checkbox(&mut checked, "").changed() {
                            if checked {
                                app.selected_skills.insert((skill_tool.clone(), skill_name.clone()));
                            } else {
                                app.selected_skills.remove(&(skill_tool.clone(), skill_name.clone()));
                            }
                        }

                        let resp = ui.label(format!("{}", row_idx + 1));
                        ui.label(&skill_name);
                        // Tool column - use distinct colors for each tool
                        let tool_color = match skill_tool {
                            ToolKind::ZCode => egui::Color32::from_rgb(0, 100, 200),      // Blue
                            ToolKind::Antigravity => egui::Color32::from_rgb(0, 150, 0), // Green
                            ToolKind::ClaudeCode => egui::Color32::from_rgb(180, 0, 180), // Purple
                            ToolKind::CodexCli => egui::Color32::from_rgb(200, 100, 0),   // Orange
                            ToolKind::Custom(_) => egui::Color32::DARK_GRAY,
                        };
                        ui.colored_label(tool_color, skill_tool.short_name());
                        
                        // Status toggle switch
                        let switch_size = egui::vec2(36.0, 20.0);
                        let (switch_rect, switch_resp) = ui.allocate_exact_size(switch_size, egui::Sense::click());
                        let is_on = enabled;
                        let bg_color = if is_on { egui::Color32::from_rgb(52, 199, 89) } else { egui::Color32::from_rgb(142, 142, 147) };
                        let circle_color = egui::Color32::WHITE;
                        let circle_radius = 8.0;
                        let circle_x = if is_on { switch_rect.max.x - circle_radius - 2.0 } else { switch_rect.min.x + circle_radius + 2.0 };
                        let circle_center = egui::pos2(circle_x, switch_rect.center().y);
                        
                        // Draw switch background
                        ui.painter().rect_filled(switch_rect, switch_size.y / 2.0, bg_color);
                        // Draw circle
                        ui.painter().circle_filled(circle_center, circle_radius, circle_color);
                        
                        if switch_resp.clicked() {
                            app.toggle_enabled_for_skill(&skill_name, &skill_tool);
                        }

                        // Handle click on row (for detail view) - only when clicking on the row number
                        if resp.interact(egui::Sense::click()).clicked() {
                            app.selected = row_idx;
                            app.show_detail = true;
                        }

                        ui.end_row();
                    }
                });
        });
}
