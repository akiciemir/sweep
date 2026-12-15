use egui::{Key, RichText};

use super::{Confirm, MUTED, SweepApp, WARN};
use crate::format_size;

const LISTED: usize = 6;

impl SweepApp {
    pub(super) fn confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(confirm) = &self.confirm else { return };
        let mut answer = None;
        let modal = egui::Modal::new(egui::Id::unique("confirm")).show(ctx, |ui| {
            ui.set_width(480.0);
            let (yes, enter) = match confirm {
                Confirm::Recycle(items) => {
                    let total: u64 = items.iter().map(|i| i.1).sum();
                    ui.heading("Move to the Recycle Bin?");
                    ui.add_space(4.0);
                    ui.label(format!(
                        "{}, {}. You can restore them from the Recycle Bin.",
                        super::items(items.len()),
                        format_size(total)
                    ));
                    ui.add_space(6.0);
                    // Largest first, so the list shows what matters most.
                    let mut shown: Vec<_> = items.iter().collect();
                    shown.sort_by_key(|i| std::cmp::Reverse(i.1));
                    for (p, size) in shown.into_iter().take(LISTED) {
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                [72.0, 18.0],
                                egui::Label::new(RichText::new(format_size(*size)).color(MUTED)),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(p.display().to_string())
                                        .monospace()
                                        .size(12.0),
                                )
                                .truncate(),
                            )
                            .on_hover_text(p.display().to_string());
                        });
                    }
                    if items.len() > LISTED {
                        ui.colored_label(MUTED, format!("and {} more", items.len() - LISTED));
                    }
                    ("Move to Recycle Bin", true)
                }
                Confirm::EmptyBin(size) => {
                    ui.heading("Empty the Recycle Bin?");
                    ui.add_space(4.0);
                    ui.colored_label(
                        WARN,
                        format!(
                            "This deletes {} for good, on every drive. It cannot be undone.",
                            format_size(*size)
                        ),
                    );
                    // No Enter shortcut for what cannot be undone.
                    ("Empty Recycle Bin", false)
                }
            };
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui.button(yes).clicked() || (enter && ui.input(|i| i.key_pressed(Key::Enter))) {
                    answer = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    answer = Some(false);
                }
            });
        });
        if modal.should_close() && answer.is_none() {
            answer = Some(false);
        }
        match answer {
            Some(true) => match self.confirm.take() {
                Some(Confirm::Recycle(items)) => self.recycle(items),
                Some(Confirm::EmptyBin(_)) => self.empty_bin(),
                None => {}
            },
            Some(false) => self.confirm = None,
            None => {}
        }
    }
}
