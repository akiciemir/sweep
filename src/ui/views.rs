//! The four views: folders with a treemap, largest files, duplicates and cleanup suggestions.

use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};

use egui::{Align2, Color32, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Ui, vec2};

use super::{ACCENT, BG, Confirm, Entry, GOOD, MUTED, ROW, SweepApp, WARN, date, group};
use crate::clean::Kind;
use crate::format_size;
use crate::scan::NONE;
use crate::shell;
use crate::treemap;

const PALETTE: [Color32; 8] = [
    Color32::from_rgb(0x4f, 0x8f, 0xd8),
    Color32::from_rgb(0x55, 0xb0, 0x8f),
    Color32::from_rgb(0xc9, 0x8b, 0x4a),
    Color32::from_rgb(0x9b, 0x7b, 0xd4),
    Color32::from_rgb(0xc8, 0x6a, 0x7d),
    Color32::from_rgb(0x5f, 0xa8, 0xb8),
    Color32::from_rgb(0xa8, 0xa4, 0x52),
    Color32::from_rgb(0x7f, 0x8f, 0xa8),
];
const FILE: Color32 = Color32::from_rgb(0x4a, 0x4d, 0x55);
const ROW_H: f32 = 28.0;
const MAX_TILES: usize = 400;
const MAX_GROUPS: usize = 500;
const MAX_ITEMS: usize = 300;

fn color(i: usize, dir: bool) -> Color32 {
    if dir {
        PALETTE[i % PALETTE.len()]
    } else {
        FILE
    }
}

/// What a click in a view asks for; applied once drawing is done.
enum Act {
    Go(u32),
    Select(PathBuf),
    Recycle(Vec<(PathBuf, u64)>),
    Toggle(PathBuf),
}

fn file_menu(ui: &mut Ui, path: &Path, protected: bool, size: u64, act: &mut Option<Act>) {
    if ui.button("Open").clicked() {
        shell::open(path);
        ui.close();
    }
    if ui.button("Show in Explorer").clicked() {
        shell::reveal(path);
        ui.close();
    }
    if ui.button("Copy path").clicked() {
        ui.ctx().copy_text(path.display().to_string());
        ui.close();
    }
    ui.separator();
    let b = ui.add_enabled(!protected, egui::Button::new("Move to Recycle Bin"));
    let b = if protected {
        b.on_disabled_hover_text("A Windows or program folder; Sweep leaves it alone.")
    } else {
        b
    };
    if b.clicked() {
        *act = Some(Act::Recycle(vec![(path.to_path_buf(), size)]));
        ui.close();
    }
}

/// A small checkbox drawn inside a row, so the whole row can toggle it.
fn tick(ui: &Ui, at: egui::Pos2, on: bool, enabled: bool) {
    let r = Rect::from_center_size(at, vec2(14.0, 14.0));
    let p = ui.painter();
    if on {
        p.rect_filled(r, 3, ACCENT);
        p.line_segment(
            [
                r.left_center() + vec2(3.0, 0.0),
                r.center_bottom() + vec2(-1.0, -3.5),
            ],
            Stroke::new(2.0, Color32::WHITE),
        );
        p.line_segment(
            [
                r.center_bottom() + vec2(-1.0, -3.5),
                r.right_top() + vec2(-3.0, 3.5),
            ],
            Stroke::new(2.0, Color32::WHITE),
        );
    } else {
        let c = if enabled {
            Color32::from_gray(140)
        } else {
            Color32::from_gray(70)
        };
        p.rect_stroke(r, 3, Stroke::new(1.2, c), StrokeKind::Inside);
    }
}

fn clipped_text(
    ui: &Ui,
    rect: Rect,
    pos: egui::Pos2,
    align: Align2,
    text: &str,
    size: f32,
    c: Color32,
) {
    ui.painter()
        .with_clip_rect(rect)
        .text(pos, align, text, FontId::proportional(size), c);
}

fn empty_state(ui: &mut Ui, title: &str, body: &str) {
    ui.add_space(ui.available_height() * 0.3);
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(title).size(18.0).strong());
        ui.add_space(4.0);
        ui.colored_label(MUTED, body);
    });
}

impl SweepApp {
    fn no_scan(&self, ui: &mut Ui) {
        if self.scanning.is_some() {
            let (files, bytes, at) = &self.progress;
            ui.add_space(ui.available_height() * 0.3);
            ui.vertical_centered(|ui| {
                ui.spinner();
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!("{} files · {}", group(*files), format_size(*bytes)))
                        .size(18.0)
                        .strong(),
                );
                ui.add(egui::Label::new(RichText::new(at).color(MUTED)).truncate());
            });
        } else {
            empty_state(
                ui,
                "Nothing scanned yet",
                "Pick a drive or a folder at the top. Sweep reads it once and shows where the space goes.",
            );
        }
    }

    fn load_entries(&mut self) {
        let Some(scan) = &self.scan else { return };
        let tree = &scan.tree;
        let id = self.current;
        let mut v: Vec<Entry> = tree.dirs[id as usize]
            .children
            .iter()
            .map(|&c| Entry {
                name: tree.dirs[c as usize].name.to_string(),
                path: tree.path(c),
                size: tree.dirs[c as usize].size,
                dir: Some(c),
            })
            .collect();
        for e in std::fs::read_dir(tree.path(id))
            .into_iter()
            .flatten()
            .flatten()
        {
            let Ok(m) = e.metadata() else { continue };
            if !m.is_dir() && m.file_attributes() & 0x400 == 0 {
                v.push(Entry {
                    name: e.file_name().to_string_lossy().into_owned(),
                    path: e.path(),
                    size: m.len(),
                    dir: None,
                });
            }
        }
        v.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
        self.entries = v;
        self.entries_for = Some(id);
    }

    pub(super) fn folders(&mut self, ui: &mut Ui) {
        if self.scan.is_none() {
            return self.no_scan(ui);
        }
        if self.entries_for != Some(self.current) {
            self.load_entries();
        }
        let scan = self.scan.as_ref().expect("checked above");
        let tree = &scan.tree;
        let mut act = None;

        // Breadcrumb from the scanned root down to the folder on screen.
        let mut chain = vec![self.current];
        while let Some(&last) = chain.last() {
            let p = tree.dirs[last as usize].parent;
            if p == NONE {
                break;
            }
            chain.push(p);
        }
        chain.reverse();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (i, &id) in chain.iter().enumerate() {
                let name = if id == 0 {
                    tree.root.display().to_string()
                } else {
                    tree.dirs[id as usize].name.to_string()
                };
                let last = i + 1 == chain.len();
                let text = if last {
                    RichText::new(name).strong()
                } else {
                    RichText::new(name).color(MUTED)
                };
                if ui.add(egui::Button::new(text).frame(false)).clicked() && !last {
                    act = Some(Act::Go(id));
                }
                if !last {
                    ui.colored_label(MUTED, "›");
                }
            }
        });
        let here = &tree.dirs[self.current as usize];
        ui.horizontal(|ui| {
            ui.label(RichText::new(format_size(here.size)).size(22.0).strong());
            ui.colored_label(MUTED, format!("{} files", group(here.files)));
            if here.denied {
                ui.colored_label(WARN, "· some folders could not be read")
                    .on_hover_text("Run Sweep as administrator to count them too.");
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(self.current != 0, egui::Button::new("Up"))
                    .on_hover_text("Backspace")
                    .clicked()
                {
                    act = Some(Act::Go(here.parent));
                }
            });
        });
        ui.add_space(6.0);

        let avail = ui.available_size();
        let list_w = (avail.x * 0.44).clamp(300.0, 520.0);
        let total = here.size.max(1);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                vec2(list_w, avail.y),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(list_w);
                    if self.entries.is_empty() {
                        ui.colored_label(MUTED, "This folder is empty.");
                    }
                    egui::ScrollArea::vertical()
                        .id_salt("list")
                        .auto_shrink([false; 2])
                        .show_rows(ui, ROW_H, self.entries.len(), |ui, range| {
                            for i in range {
                                let e = &self.entries[i];
                                let (rect, resp) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), ROW_H - 2.0),
                                    Sense::click(),
                                );
                                let selected = self.selected.as_ref() == Some(&e.path);
                                let p = ui.painter();
                                let fill = if selected {
                                    ACCENT.gamma_multiply(0.25)
                                } else if resp.hovered() {
                                    ROW
                                } else {
                                    Color32::TRANSPARENT
                                };
                                p.rect_filled(rect, 5, fill);
                                let frac = e.size as f32 / total as f32;
                                let bar = Rect::from_min_size(
                                    rect.min,
                                    vec2(rect.width() * frac, rect.height()),
                                );
                                p.rect_filled(
                                    bar,
                                    5,
                                    color(i, e.dir.is_some()).gamma_multiply(0.16),
                                );
                                let sw = Rect::from_center_size(
                                    rect.left_center() + vec2(12.0, 0.0),
                                    vec2(10.0, 10.0),
                                );
                                p.rect_filled(sw, 2, color(i, e.dir.is_some()));
                                let name_rect = Rect::from_min_max(
                                    rect.min + vec2(24.0, 0.0),
                                    rect.max - vec2(130.0, 0.0),
                                );
                                let name = if e.dir.is_some() {
                                    format!("{}\\", e.name)
                                } else {
                                    e.name.clone()
                                };
                                clipped_text(
                                    ui,
                                    name_rect,
                                    name_rect.left_center(),
                                    Align2::LEFT_CENTER,
                                    &name,
                                    13.5,
                                    Color32::from_gray(225),
                                );
                                p.text(
                                    rect.right_center() - vec2(56.0, 0.0),
                                    Align2::RIGHT_CENTER,
                                    format_size(e.size),
                                    FontId::proportional(13.0),
                                    Color32::from_gray(225),
                                );
                                p.text(
                                    rect.right_center() - vec2(8.0, 0.0),
                                    Align2::RIGHT_CENTER,
                                    format!("{:.0}%", frac * 100.0),
                                    FontId::proportional(12.0),
                                    MUTED,
                                );
                                if resp.double_clicked() {
                                    match e.dir {
                                        Some(id) => act = Some(Act::Go(id)),
                                        None => shell::open(&e.path),
                                    }
                                } else if resp.clicked() {
                                    act = Some(Act::Select(e.path.clone()));
                                }
                                let protected = self.guard.is_protected(&e.path);
                                resp.on_hover_text(e.path.display().to_string())
                                    .context_menu(|ui| {
                                        if let Some(id) = e.dir
                                            && ui.button("Open in Sweep").clicked()
                                        {
                                            act = Some(Act::Go(id));
                                            ui.close();
                                        }
                                        file_menu(ui, &e.path, protected, e.size, &mut act);
                                    });
                            }
                        });
                },
            );
            ui.add_space(8.0);
            let area = ui.available_rect_before_wrap();
            self.treemap(ui, area, &mut act);
        });

        match act {
            Some(Act::Go(id)) => {
                self.current = id;
                self.selected = None;
            }
            Some(Act::Select(p)) => self.selected = Some(p),
            Some(Act::Recycle(items)) => self.ask_recycle(items),
            Some(Act::Toggle(_)) | None => {}
        }
    }

    fn treemap(&self, ui: &mut Ui, area: Rect, act: &mut Option<Act>) {
        if area.width() < 40.0 || area.height() < 40.0 {
            return;
        }
        let shown = &self.entries[..self.entries.len().min(MAX_TILES)];
        let sizes: Vec<u64> = shown.iter().map(|e| e.size).collect();
        let rects = treemap::layout(&sizes, area);
        let resp = ui.allocate_rect(area, Sense::click());
        let hover = resp
            .hover_pos()
            .and_then(|p| rects.iter().position(|r| r.is_positive() && r.contains(p)));
        let p = ui.painter_at(area);
        p.rect_filled(area, 6, Color32::from_rgb(0x19, 0x1a, 0x1d));
        for (i, (e, r)) in shown.iter().zip(&rects).enumerate() {
            if !r.is_positive() || r.width() < 1.0 || r.height() < 1.0 {
                continue;
            }
            let mut c = color(i, e.dir.is_some());
            if hover == Some(i) {
                c = c.linear_multiply(1.35);
            }
            if self.selected.as_ref() == Some(&e.path) {
                c = ACCENT;
            }
            let r = r.shrink(0.5);
            p.rect_filled(r, 3, c.gamma_multiply(0.85));
            if r.width() > 56.0 && r.height() > 34.0 {
                let inner = r.shrink(6.0);
                let ip = ui.painter().with_clip_rect(inner.intersect(area));
                ip.text(
                    inner.left_top(),
                    Align2::LEFT_TOP,
                    &e.name,
                    FontId::proportional(12.5),
                    Color32::WHITE,
                );
                ip.text(
                    inner.left_top() + vec2(0.0, 16.0),
                    Align2::LEFT_TOP,
                    format_size(e.size),
                    FontId::proportional(11.5),
                    Color32::from_white_alpha(190),
                );
            }
        }
        if let Some(i) = hover {
            let e = &shown[i];
            let kind = if e.dir.is_some() {
                "Folder · double-click to open"
            } else {
                "File"
            };
            resp.clone().on_hover_text_at_pointer(format!(
                "{}\n{} · {kind}",
                e.name,
                format_size(e.size)
            ));
            if resp.double_clicked() {
                if let Some(id) = e.dir {
                    *act = Some(Act::Go(id));
                }
            } else if resp.clicked() {
                *act = Some(Act::Select(e.path.clone()));
            }
        }
        p.rect_stroke(area, 6, Stroke::new(1.0, BG), StrokeKind::Inside);
    }

    /// The bar above a pick list: what is picked and the button that removes it.
    fn picked_bar(&mut self, ui: &mut Ui, extra: impl FnOnce(&mut Self, &mut Ui)) {
        ui.horizontal(|ui| {
            let items = self.picked_items();
            let bytes: u64 = items.iter().map(|i| i.1).sum();
            let label = if items.is_empty() {
                "Move to Recycle Bin".to_string()
            } else {
                format!(
                    "Move {} to Recycle Bin ({})",
                    items.len(),
                    format_size(bytes)
                )
            };
            let b = egui::Button::new(RichText::new(label).color(Color32::WHITE)).fill(
                if items.is_empty() {
                    ROW
                } else {
                    ACCENT.gamma_multiply(0.7)
                },
            );
            if ui
                .add_enabled(!items.is_empty() && self.busy.is_none(), b)
                .on_hover_text("Del")
                .clicked()
            {
                self.ask_recycle(items);
            }
            if !self.picked.is_empty() && ui.button("Clear").clicked() {
                self.picked.clear();
            }
            extra(self, ui);
        });
        ui.add_space(6.0);
    }

    fn pick_row(
        &self,
        ui: &mut Ui,
        path: &Path,
        size: u64,
        sub: &str,
        locked: Option<&str>,
        act: &mut Option<Act>,
    ) {
        let (rect, resp) =
            ui.allocate_exact_size(vec2(ui.available_width(), ROW_H - 2.0), Sense::click());
        let protected = self.guard.is_protected(path);
        let on = self.picked.contains(path);
        let enabled = !protected && (on || locked.is_none());
        let p = ui.painter();
        p.rect_filled(
            rect,
            5,
            if on {
                ACCENT.gamma_multiply(0.18)
            } else if resp.hovered() {
                ROW
            } else {
                Color32::TRANSPARENT
            },
        );
        tick(ui, rect.left_center() + vec2(14.0, 0.0), on, enabled);
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy();
        let text_rect = Rect::from_min_max(rect.min + vec2(30.0, 0.0), rect.max - vec2(110.0, 0.0));
        let name_w = (text_rect.width() * 0.4).max(120.0);
        let name_rect = Rect::from_min_size(text_rect.min, vec2(name_w, text_rect.height()));
        let c = if protected {
            MUTED
        } else {
            Color32::from_gray(225)
        };
        clipped_text(
            ui,
            name_rect,
            name_rect.left_center(),
            Align2::LEFT_CENTER,
            &name,
            13.5,
            c,
        );
        let rest = Rect::from_min_max(text_rect.min + vec2(name_w + 10.0, 0.0), text_rect.max);
        let folder = path
            .parent()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let sub = if sub.is_empty() {
            folder
        } else {
            format!("{sub}   {folder}")
        };
        clipped_text(
            ui,
            rest,
            rest.left_center(),
            Align2::LEFT_CENTER,
            &sub,
            12.0,
            MUTED,
        );
        p.text(
            rect.right_center() - vec2(8.0, 0.0),
            Align2::RIGHT_CENTER,
            format_size(size),
            FontId::proportional(13.0),
            Color32::from_gray(225),
        );

        let resp = if protected {
            resp.on_hover_text("A Windows or program folder; Sweep leaves it alone.")
        } else if let Some(why) = locked.filter(|_| !on) {
            resp.on_hover_text(why)
        } else {
            resp.on_hover_text(path.display().to_string())
        };
        if resp.double_clicked() {
            shell::reveal(path);
        } else if resp.clicked() && enabled {
            *act = Some(Act::Toggle(path.to_path_buf()));
        }
        resp.context_menu(|ui| file_menu(ui, path, protected, size, act));
    }

    fn apply(&mut self, act: Option<Act>) {
        match act {
            Some(Act::Toggle(p)) => {
                if !self.picked.remove(&p) {
                    self.picked.insert(p);
                }
            }
            Some(Act::Recycle(items)) => self.ask_recycle(items),
            Some(Act::Go(_) | Act::Select(_)) | None => {}
        }
    }

    pub(super) fn large(&mut self, ui: &mut Ui) {
        let Some(scan) = &self.scan else {
            return self.no_scan(ui);
        };
        if scan.largest.is_empty() {
            return empty_state(ui, "No files found", "The scanned folder holds no files.");
        }
        let n = scan.largest.len();
        ui.label(
            RichText::new(format!("The {n} largest files"))
                .size(18.0)
                .strong(),
        );
        ui.colored_label(
            MUTED,
            "Click to pick, double-click to show in Explorer, right-click for more.",
        );
        ui.add_space(6.0);
        self.picked_bar(ui, |_, _| {});
        let mut act = None;
        let scan = self.scan.as_ref().expect("checked above");
        egui::ScrollArea::vertical()
            .id_salt("large")
            .auto_shrink([false; 2])
            .show_rows(ui, ROW_H, n, |ui, range| {
                for f in &scan.largest[range] {
                    let when = f.modified.map(date).unwrap_or_default();
                    self.pick_row(ui, &f.path, f.size, &when, None, &mut act);
                }
            });
        self.apply(act);
    }

    pub(super) fn duplicates(&mut self, ui: &mut Ui) {
        let Some(scan) = &self.scan else {
            return self.no_scan(ui);
        };
        let candidates = scan.candidates.len();
        ui.label(RichText::new("Duplicate files").size(18.0).strong());
        let min = format_size(self.cfg.duplicate_min_kb * 1024);
        if self.dup_job.is_some() {
            let (done, total) = self.dup_progress;
            ui.colored_label(
                MUTED,
                format!("Comparing files of {min} or more by content…"),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let f = if total == 0 {
                    0.0
                } else {
                    done as f32 / total as f32
                };
                ui.add(
                    egui::ProgressBar::new(f)
                        .desired_width(360.0)
                        .show_percentage()
                        .animate(true),
                );
                if ui.button("Stop").clicked() {
                    self.cancel_dupes();
                }
            });
            return;
        }
        let Some(groups) = &self.dupes else {
            ui.colored_label(MUTED, format!("{} files of {min} or more can be compared. Files are compared by content, not by name; hard links count as one file.", group(candidates as u64)));
            ui.add_space(10.0);
            if ui
                .add_enabled(candidates > 1, egui::Button::new("Find duplicates"))
                .clicked()
            {
                self.start_dupes();
            }
            return;
        };
        if groups.is_empty() {
            ui.colored_label(GOOD, "No duplicates found.");
            if ui.button("Search again").clicked() {
                self.start_dupes();
            }
            return;
        }
        let wasted: u64 = groups.iter().map(|g| g.wasted()).sum();
        ui.colored_label(
            MUTED,
            format!(
                "{} groups · {} can be freed by keeping one copy of each.",
                group(groups.len() as u64),
                format_size(wasted)
            ),
        );
        ui.add_space(6.0);
        self.picked_bar(ui, |app, ui| {
            if ui
                .button("Pick extra copies")
                .on_hover_text("Picks every copy but the first in each group")
                .clicked()
            {
                let extra: Vec<PathBuf> = app
                    .dupes
                    .iter()
                    .flatten()
                    .flat_map(|g| g.paths.iter().skip(1).cloned())
                    .filter(|p| !app.guard.is_protected(p))
                    .collect();
                app.picked.extend(extra);
            }
            if ui.button("Search again").clicked() {
                app.start_dupes();
            }
        });
        let mut act = None;
        let groups = self.dupes.as_ref().expect("checked above");
        egui::ScrollArea::vertical()
            .id_salt("dupes")
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                for g in groups.iter().take(MAX_GROUPS) {
                    ui.add_space(6.0);
                    ui.colored_label(
                        MUTED,
                        format!("{} copies · {} each", g.paths.len(), format_size(g.size)),
                    );
                    let left = g.paths.iter().filter(|p| !self.picked.contains(*p)).count();
                    let locked = (left <= 1).then_some("Keep at least one copy.");
                    for p in &g.paths {
                        self.pick_row(ui, p, g.size, "", locked, &mut act);
                    }
                }
                if groups.len() > MAX_GROUPS {
                    ui.colored_label(
                        MUTED,
                        format!(
                            "{} more groups are not shown; remove some and search again.",
                            groups.len() - MAX_GROUPS
                        ),
                    );
                }
            });
        self.apply(act);
    }

    pub(super) fn cleanup(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Cleanup").size(18.0).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.suggesting {
                    ui.spinner();
                } else if ui.button("Refresh").clicked() {
                    self.refresh_suggestions();
                }
            });
        });
        ui.colored_label(MUTED, "Places that only hold leftovers. Everything goes to the Recycle Bin, so it can be restored.");
        ui.add_space(8.0);
        let mut act = None;
        let mut empty = None;
        let list: Vec<_> = self.suggestions.iter().chain(&self.build).collect();
        egui::ScrollArea::vertical()
            .id_salt("clean")
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                if list.is_empty() && !self.suggesting {
                    ui.colored_label(GOOD, "Nothing to clean up right now.");
                }
                if self.build.is_none() && self.scan.is_none() {
                    ui.colored_label(MUTED, "Scan a drive or folder to find build output too.");
                }
                for s in list {
                    egui::Frame::new()
                        .fill(ROW)
                        .corner_radius(8)
                        .inner_margin(12)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(s.title).size(15.0).strong());
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let busy = self.busy.is_some();
                                        if s.kind == Kind::RecycleBin {
                                            if ui
                                                .add_enabled(
                                                    !busy,
                                                    egui::Button::new("Empty Recycle Bin"),
                                                )
                                                .clicked()
                                            {
                                                empty = Some(s.size);
                                            }
                                        } else if ui
                                            .add_enabled(
                                                !busy,
                                                egui::Button::new("Move to Recycle Bin"),
                                            )
                                            .clicked()
                                        {
                                            let items = s
                                                .items
                                                .iter()
                                                .map(|i| (i.path.clone(), i.size))
                                                .collect();
                                            act = Some(Act::Recycle(items));
                                        }
                                        ui.label(
                                            RichText::new(format_size(s.size))
                                                .size(15.0)
                                                .strong()
                                                .color(ACCENT),
                                        );
                                    },
                                );
                            });
                            ui.colored_label(MUTED, &s.why);
                            if !s.items.is_empty() {
                                egui::CollapsingHeader::new(format!(
                                    "{} items",
                                    group(s.items.len() as u64)
                                ))
                                .id_salt(s.title)
                                .show(ui, |ui| {
                                    for i in s.items.iter().take(MAX_ITEMS) {
                                        ui.horizontal(|ui| {
                                            let r = ui.add(
                                                egui::Label::new(
                                                    RichText::new(i.path.display().to_string())
                                                        .size(12.5),
                                                )
                                                .truncate()
                                                .sense(Sense::click()),
                                            );
                                            r.context_menu(|ui| {
                                                file_menu(ui, &i.path, false, i.size, &mut act)
                                            });
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    ui.colored_label(MUTED, format_size(i.size));
                                                },
                                            );
                                        });
                                    }
                                    if s.items.len() > MAX_ITEMS {
                                        ui.colored_label(
                                            MUTED,
                                            format!("and {} more", s.items.len() - MAX_ITEMS),
                                        );
                                    }
                                });
                            }
                        });
                    ui.add_space(8.0);
                }
            });
        if let Some(size) = empty {
            self.confirm = Some(Confirm::EmptyBin(size));
        }
        self.apply(act);
    }
}
