use eframe::egui;

use super::super::app::GuiApp;

/// Render the skill list panel.
pub fn show(ui: &mut egui::Ui, app: &mut GuiApp) {
    // Summary line
    ui.horizontal(|ui| {
        ui.label(format!("{} skill(s)", app.filtered.len()));
        if let Some(tf) = &app.tool_filter {
            ui.colored_label(egui::Color32::YELLOW, format!("({})", tf));
        }
    });
    ui.separator();

    if app.filtered.is_empty() {
        ui.colored_label(egui::Color32::GRAY, "No matching skills.");
        return;
    }

    // Scrollable table header + rows
    egui::ScrollArea::vertical()
        .auto_shrink([false; 2])
        .show(ui, |ui| {
            // Header
            egui::Grid::new("skill_grid")
                .striped(true)
                .min_col_width(40.0)
                .show(ui, |ui| {
                    ui.strong("#");
                    ui.strong("Name");
                    ui.strong("Tool");
                    ui.strong("St");
                    ui.end_row();

                    // Rows
                    let selected = app.selected;
                    for (row_idx, &skill_idx) in app.filtered.iter().enumerate() {
                        let skill = &app.skills[skill_idx];
                        let is_selected = row_idx == selected;

                        // Highlight selected row
                        if is_selected {
                            let rect = ui.max_rect();
                            ui.painter()
                                .rect_filled(rect, 0.0, egui::Rgba::from_rgb(0.15, 0.25, 0.35));
                        }

                        let resp = ui.label(format!("{}", row_idx + 1));
                        ui.label(&skill.name);
                        ui.colored_label(
                            egui::Color32::YELLOW,
                            skill.source_tool.short_name(),
                        );
                        ui.label(if skill.enabled { "●" } else { "○" });

                        // Handle click
                        if resp.interact(egui::Sense::click()).clicked() {
                            app.selected = row_idx;
                            app.show_detail = true;
                        }

                        ui.end_row();
                    }
                });
        });
}
