use eframe::egui;

/// A simple modal confirm dialog.
///
/// Call `show` inside an `egui::Window` that is `modal(true)`.
/// `on_result` is called immediately with `true` (confirmed) or `false` (cancelled).
pub fn show(ui: &mut egui::Ui, msg: &str, on_result: impl FnOnce(bool)) {
    ui.label(msg);
    ui.add_space(10.0);

    let mut result: Option<bool> = None;
    ui.horizontal(|ui| {
        if ui.button("✅ Yes").clicked() {
            result = Some(true);
        }
        if ui.button("❌ No").clicked() {
            result = Some(false);
        }
    });

    if let Some(r) = result {
        on_result(r);
    }
}
