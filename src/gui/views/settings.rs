use eframe::egui;

/// Settings dialog — displays config info.
pub fn show(ui: &mut egui::Ui) {
    ui.heading("Settings");
    ui.separator();

    ui.label("Configuration is stored at:");
    ui.colored_label(egui::Color32::DARK_GRAY, "~/.skill-manager/config.yaml");
    ui.label("");

    ui.label("Sync repository:");
    ui.colored_label(egui::Color32::DARK_GRAY, "~/.skill-manager/repo/");
    ui.label("");

    ui.label("Database:");
    ui.colored_label(egui::Color32::DARK_GRAY, "~/.skill-manager/skills.db");
    ui.label("");

    ui.separator();
    ui.label("Built-in tool connectors:");
    ui.label("• ZCode (~/.agents/skills/)");
    ui.label("• Antigravity (~/.autohand/skills/)");
    ui.label("• Claude Code (~/.claude/skills/)");
    ui.label("• Codex CLI (~/.agents/skills/ + ~/.codex/skills/)");

    ui.separator();
    ui.label("Custom tools can be added via config.yaml:");
    ui.code(
        r#"custom_tools:
  - name: cursor
    skill_dirs: ["~/.cursor/skills/"]
    frontmatter_schema: standard"#,
    );

    ui.add_space(10.0);
    ui.colored_label(
        egui::Color32::DARK_GRAY,
        "Edit config.yaml directly to change settings.",
    );
}
