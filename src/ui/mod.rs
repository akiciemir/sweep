//! The Sweep window: drive and folder picker on top, four views on the left, status below.
//! Scans, duplicate checks and removals run on worker threads and report through one channel.

mod dialogs;
mod views;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::SystemTime;

use egui::{Color32, Frame, Key, Margin, RichText, Ui};

use crate::clean::{self, Places, Suggestion};
use crate::config::{self, Config};
use crate::dupes::{self, Group};
use crate::format_size;
use crate::protect::Guard;
use crate::scan::{self, Scan};
use crate::shell::{self, Drive};

const ACCENT: Color32 = Color32::from_rgb(0x5a, 0xb0, 0xff);
const MUTED: Color32 = Color32::from_rgb(0x9a, 0x9a, 0xa2);
const GOOD: Color32 = Color32::from_rgb(0x6c, 0xcb, 0x7a);
const BAD: Color32 = Color32::from_rgb(0xff, 0x6b, 0x6b);
const WARN: Color32 = Color32::from_rgb(0xf0, 0xb4, 0x4c);
const BG: Color32 = Color32::from_rgb(0x1e, 0x1f, 0x22);
const SIDE: Color32 = Color32::from_rgb(0x25, 0x26, 0x2a);
const ROW: Color32 = Color32::from_rgb(0x2c, 0x2d, 0x32);

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Folders,
    Large,
    Duplicates,
    Cleanup,
}

enum Msg {
    ScanProgress {
        round: u64,
        files: u64,
        bytes: u64,
        at: String,
    },
    ScanDone {
        round: u64,
        scan: Box<Scan>,
    },
    DupProgress {
        round: u64,
        done: u64,
        total: u64,
    },
    DupDone {
        round: u64,
        groups: Vec<Group>,
    },
    Suggestions(Vec<Suggestion>),
    Removed {
        ok: Vec<(PathBuf, u64)>,
        failed: Vec<(PathBuf, String)>,
    },
    BinEmptied(Result<(), String>),
}

/// Something the user asked to remove, waiting for a yes.
enum Confirm {
    Recycle(Vec<(PathBuf, u64)>),
    EmptyBin(u64),
}

/// One row of the folder view: a scanned folder, or a file read when the folder is opened.
struct Entry {
    name: String,
    path: PathBuf,
    size: u64,
    dir: Option<u32>,
}

pub struct SweepApp {
    cfg: Config,
    cfg_dir: PathBuf,
    cfg_error: Option<String>,
    guard: Guard,
    drives: Vec<Drive>,
    root: Option<PathBuf>,

    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    ctx: egui::Context,
    round: u64,

    scan: Option<Scan>,
    scanning: Option<Arc<AtomicBool>>,
    progress: (u64, u64, String),

    tab: Tab,
    current: u32,
    entries: Vec<Entry>,
    entries_for: Option<u32>,
    selected: Option<PathBuf>,
    picked: HashSet<PathBuf>,

    dupes: Option<Vec<Group>>,
    dup_job: Option<Arc<AtomicBool>>,
    dup_progress: (u64, u64),

    suggestions: Vec<Suggestion>,
    build: Option<Suggestion>,
    suggesting: bool,

    confirm: Option<Confirm>,
    busy: Option<String>,
    status: Option<(String, Color32)>,
}

impl SweepApp {
    pub fn new(ctx: &egui::Context) -> Self {
        apply_style(ctx);
        let cfg_dir = config::dir();
        let (cfg, cfg_error) = config::load(&cfg_dir);
        let (tx, rx) = channel();
        let mut app = Self {
            root: cfg.last_root.clone().filter(|p| p.is_dir()),
            cfg,
            cfg_dir,
            cfg_error,
            guard: Guard::from_env(),
            drives: shell::drives(),
            tx,
            rx,
            ctx: ctx.clone(),
            round: 0,
            scan: None,
            scanning: None,
            progress: (0, 0, String::new()),
            tab: Tab::Folders,
            current: 0,
            entries: Vec::new(),
            entries_for: None,
            selected: None,
            picked: HashSet::new(),
            dupes: None,
            dup_job: None,
            dup_progress: (0, 0),
            suggestions: Vec::new(),
            build: None,
            suggesting: false,
            confirm: None,
            busy: None,
            status: None,
        };
        app.refresh_suggestions();
        if app.root.is_some() {
            app.start_scan();
        }
        app
    }

    fn send(tx: &Sender<Msg>, ctx: &egui::Context, msg: Msg) {
        let _ = tx.send(msg);
        ctx.request_repaint();
    }

    fn set_root(&mut self, root: PathBuf) {
        self.root = Some(root.clone());
        self.cfg.last_root = Some(root);
        // A broken config file is shown, never overwritten.
        if self.cfg_error.is_none()
            && let Err(e) = config::save(&self.cfg_dir, &self.cfg)
        {
            self.status = Some((format!("Could not save settings: {e}"), BAD));
        }
        self.start_scan();
    }

    fn start_scan(&mut self) {
        let Some(root) = self.root.clone() else {
            return;
        };
        if let Some(c) = self.scanning.take() {
            c.store(true, Ordering::Relaxed);
        }
        if let Some(c) = self.dup_job.take() {
            c.store(true, Ordering::Relaxed);
        }
        self.round += 1;
        let round = self.round;
        let cancel = Arc::new(AtomicBool::new(false));
        self.scanning = Some(cancel.clone());
        self.progress = (0, 0, root.display().to_string());
        self.dupes = None;
        self.picked.clear();
        self.selected = None;
        self.status = None;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        let top = self.cfg.top_files;
        let min = self.cfg.duplicate_min_kb.saturating_mul(1024).max(1);
        let exclude = self.cfg.exclude.clone();
        std::thread::spawn(move || {
            let guard = Guard::from_env();
            let opts = scan::Options {
                top_files: top,
                duplicate_min: min,
                exclude: &exclude,
                guard: &guard,
            };
            let s = scan::run(&root, &opts, &cancel, |files, bytes, at| {
                let at = at.display().to_string();
                Self::send(
                    &tx,
                    &ctx,
                    Msg::ScanProgress {
                        round,
                        files,
                        bytes,
                        at,
                    },
                );
            });
            Self::send(
                &tx,
                &ctx,
                Msg::ScanDone {
                    round,
                    scan: Box::new(s),
                },
            );
        });
    }

    fn cancel_scan(&mut self) {
        if let Some(c) = &self.scanning {
            c.store(true, Ordering::Relaxed);
        }
    }

    fn start_dupes(&mut self) {
        let Some(scan) = &self.scan else { return };
        let candidates = scan.candidates.clone();
        let round = self.round;
        let cancel = Arc::new(AtomicBool::new(false));
        self.dup_job = Some(cancel.clone());
        self.dup_progress = (0, 0);
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let groups = dupes::find(&candidates, &cancel, |done, total| {
                Self::send(&tx, &ctx, Msg::DupProgress { round, done, total });
            });
            if !cancel.load(Ordering::Relaxed) {
                Self::send(&tx, &ctx, Msg::DupDone { round, groups });
            }
        });
    }

    fn cancel_dupes(&mut self) {
        if let Some(c) = self.dup_job.take() {
            c.store(true, Ordering::Relaxed);
        }
    }

    fn refresh_suggestions(&mut self) {
        if self.suggesting {
            return;
        }
        self.suggesting = true;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        let age = self.cfg.installer_age_days;
        std::thread::spawn(move || {
            let places = Places::from_env();
            let mut s = clean::known(&places, age, SystemTime::now(), &Guard::from_env());
            let (size, count) = shell::recycle_bin();
            s.extend(clean::recycle_bin(size, count));
            Self::send(&tx, &ctx, Msg::Suggestions(s));
        });
    }

    /// Asks before sending these to the Recycle Bin; protected paths are dropped here too.
    fn ask_recycle(&mut self, items: Vec<(PathBuf, u64)>) {
        let items: Vec<_> = items
            .into_iter()
            .filter(|(p, _)| !self.guard.is_protected(p))
            .collect();
        if !items.is_empty() && self.busy.is_none() {
            self.confirm = Some(Confirm::Recycle(items));
        }
    }

    fn recycle(&mut self, items: Vec<(PathBuf, u64)>) {
        let total: u64 = items.iter().map(|i| i.1).sum();
        self.busy = Some(format!(
            "Moving {} ({}) to the Recycle Bin…",
            self::items(items.len()),
            format_size(total)
        ));
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let (mut ok, mut failed) = (Vec::new(), Vec::new());
            for (path, size) in items {
                match shell::recycle(&path) {
                    Ok(()) if !path.exists() => ok.push((path, size)),
                    Ok(()) => failed.push((path, "some files inside are in use".to_string())),
                    Err(e) => failed.push((path, e.to_string())),
                }
            }
            Self::send(&tx, &ctx, Msg::Removed { ok, failed });
        });
    }

    fn empty_bin(&mut self) {
        self.busy = Some("Emptying the Recycle Bin…".into());
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let r = shell::empty_recycle_bin().map_err(|e| e.to_string());
            Self::send(&tx, &ctx, Msg::BinEmptied(r));
        });
    }

    fn poll(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::ScanProgress {
                    round,
                    files,
                    bytes,
                    at,
                } if round == self.round => {
                    self.progress = (files, bytes, at);
                }
                Msg::ScanDone { round, scan } if round == self.round => {
                    self.scanning = None;
                    self.current = 0;
                    self.entries_for = None;
                    self.build = clean::build_output(&scan.tree, &self.guard);
                    self.scan = Some(*scan);
                    self.drives = shell::drives();
                }
                Msg::DupProgress { round, done, total } if round == self.round => {
                    self.dup_progress = (done, total);
                }
                Msg::DupDone { round, groups } if round == self.round => {
                    self.dup_job = None;
                    self.dupes = Some(groups);
                }
                Msg::Suggestions(s) => {
                    self.suggesting = false;
                    self.suggestions = s;
                }
                Msg::Removed { ok, failed } => self.removed(ok, failed),
                Msg::BinEmptied(r) => {
                    self.busy = None;
                    self.status = Some(match r {
                        Ok(()) => ("Recycle Bin emptied.".into(), GOOD),
                        Err(e) => (format!("Could not empty the Recycle Bin: {e}"), BAD),
                    });
                    self.drives = shell::drives();
                    self.refresh_suggestions();
                }
                _ => {}
            }
        }
    }

    /// Takes removed paths out of every view without scanning again.
    fn removed(&mut self, ok: Vec<(PathBuf, u64)>, failed: Vec<(PathBuf, String)>) {
        self.busy = None;
        let gone: HashSet<&Path> = ok.iter().map(|(p, _)| p.as_path()).collect();
        let under_gone = |p: &Path| p.ancestors().any(|a| gone.contains(a));
        if let Some(scan) = &mut self.scan {
            let current = scan.tree.path(self.current);
            for (p, size) in &ok {
                scan.tree.forget(p, *size);
            }
            scan.largest.retain(|f| !under_gone(&f.path));
            scan.candidates.retain(|c| !under_gone(&c.1));
            self.build = clean::build_output(&scan.tree, &self.guard);
            // The folder on screen may be gone; show the nearest one still there.
            self.current = current
                .ancestors()
                .find_map(|a| scan.tree.find(a))
                .unwrap_or(0);
        }
        if let Some(groups) = &mut self.dupes {
            for g in groups.iter_mut() {
                g.paths.retain(|p| !under_gone(p));
            }
            groups.retain(|g| g.paths.len() > 1);
        }
        for s in &mut self.suggestions {
            s.items.retain(|i| !under_gone(&i.path));
            s.size = s.items.iter().map(|i| i.size).sum();
        }
        self.suggestions
            .retain(|s| !s.items.is_empty() || s.kind == clean::Kind::RecycleBin);
        self.picked.retain(|p| !under_gone(p));
        if self.selected.as_deref().is_some_and(under_gone) {
            self.selected = None;
        }
        self.entries_for = None;
        self.drives = shell::drives();

        let freed: u64 = ok.iter().map(|i| i.1).sum();
        let mut msg = format!(
            "Moved {} ({}) to the Recycle Bin.",
            items(ok.len()),
            format_size(freed)
        );
        let color = if failed.is_empty() { GOOD } else { WARN };
        if let Some((p, e)) = failed.first() {
            msg += &format!(
                " {} could not be moved, for example {}: {e}",
                failed.len(),
                p.display()
            );
        }
        self.status = Some((msg, color));
        self.refresh_suggestions();
    }

    fn keys(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() || self.confirm.is_some() {
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::F5)) && self.scanning.is_none() {
            self.start_scan();
        }
        let delete = ctx.input(|i| i.key_pressed(Key::Delete));
        if self.tab == Tab::Folders {
            if ctx.input(|i| i.key_pressed(Key::Backspace)) {
                self.go_up();
            }
            if delete {
                let item = self
                    .selected
                    .as_ref()
                    .and_then(|s| self.entries.iter().find(|e| &e.path == s))
                    .map(|e| (e.path.clone(), e.size));
                if let Some(item) = item {
                    self.ask_recycle(vec![item]);
                }
            }
        } else if delete && !self.picked.is_empty() {
            let items = self.picked_items();
            self.ask_recycle(items);
        }
    }

    fn go_up(&mut self) {
        if let Some(scan) = &self.scan {
            let p = scan.tree.dirs[self.current as usize].parent;
            if p != scan::NONE {
                self.current = p;
                self.selected = None;
            }
        }
    }

    /// Sizes for the picked paths, from whichever view they came from.
    fn picked_items(&self) -> Vec<(PathBuf, u64)> {
        let mut sizes = std::collections::HashMap::new();
        if let Some(s) = &self.scan {
            sizes.extend(s.largest.iter().map(|f| (f.path.as_path(), f.size)));
        }
        if let Some(groups) = &self.dupes {
            for g in groups {
                sizes.extend(g.paths.iter().map(|p| (p.as_path(), g.size)));
            }
        }
        let mut v: Vec<_> = self
            .picked
            .iter()
            .map(|p| (p.clone(), sizes.get(p.as_path()).copied().unwrap_or(0)))
            .collect();
        v.sort();
        v
    }

    pub fn frame(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.poll();
        self.keys(&ctx);

        egui::Panel::top("top")
            .frame(
                Frame::new()
                    .fill(SIDE)
                    .inner_margin(Margin::symmetric(12, 10)),
            )
            .show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("status")
            .frame(
                Frame::new()
                    .fill(SIDE)
                    .inner_margin(Margin::symmetric(12, 6)),
            )
            .show(ui, |ui| self.status_bar(ui));
        egui::Panel::left("tabs")
            .exact_size(200.0)
            .resizable(false)
            .frame(Frame::new().fill(SIDE).inner_margin(Margin::same(10)))
            .show(ui, |ui| self.tabs(ui));
        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(Margin::same(16)))
            .show(ui, |ui| match self.tab {
                Tab::Folders => self.folders(ui),
                Tab::Large => self.large(ui),
                Tab::Duplicates => self.duplicates(ui),
                Tab::Cleanup => self.cleanup(ui),
            });

        self.confirm_dialog(&ctx);
    }

    fn top_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Sweep").strong().size(16.0));
            ui.add_space(10.0);
            let shown = self
                .root
                .as_ref()
                .map(|p| shorten(&p.display().to_string(), 36))
                .unwrap_or_else(|| "Pick a drive or folder".into());
            let mut pick = None;
            egui::ComboBox::from_id_salt("drives")
                .width(240.0)
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    for d in &self.drives {
                        let text = format!(
                            "{}   {} free of {}",
                            d.root.display(),
                            format_size(d.free),
                            format_size(d.total)
                        );
                        let on = self.root.as_ref() == Some(&d.root);
                        if ui.selectable_label(on, text).clicked() {
                            pick = Some(d.root.clone());
                        }
                    }
                });
            if ui
                .button("Folder…")
                .on_hover_text("Scan one folder")
                .clicked()
            {
                pick = rfd::FileDialog::new().pick_folder();
            }
            if let Some(p) = pick {
                self.set_root(p);
            }
            if self.scanning.is_some() {
                if ui.button("Stop").clicked() {
                    self.cancel_scan();
                }
            } else if ui
                .add_enabled(self.root.is_some(), egui::Button::new("Scan"))
                .on_hover_text("Scan again (F5)")
                .clicked()
            {
                self.start_scan();
            }

            if let Some((total, free)) = self.root.as_ref().and_then(|r| shell::space(r)) {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let used = total.saturating_sub(free);
                    ui.add(
                        egui::ProgressBar::new(used as f32 / total as f32)
                            .desired_width(200.0)
                            .text(format!(
                                "{} free of {}",
                                format_size(free),
                                format_size(total)
                            )),
                    );
                });
            }
        });
    }

    fn tabs(&mut self, ui: &mut Ui) {
        let scan = self.scan.as_ref();
        let large = scan.map(|s| {
            let bytes: u64 = s.largest.iter().map(|f| f.size).sum();
            format!("top {} · {}", s.largest.len(), format_size(bytes))
        });
        let dup = self.dupes.as_ref().map(|g| {
            let bytes: u64 = g.iter().map(Group::wasted).sum();
            format!("{} to free", format_size(bytes))
        });
        let clean: u64 = self
            .suggestions
            .iter()
            .chain(&self.build)
            .map(|s| s.size)
            .sum();
        let tabs = [
            (
                Tab::Folders,
                "Folders",
                scan.map(|s| format_size(s.tree.dirs[0].size)),
            ),
            (Tab::Large, "Large files", large),
            (Tab::Duplicates, "Duplicates", dup),
            (
                Tab::Cleanup,
                "Cleanup",
                (clean > 0).then(|| format!("{} to free", format_size(clean))),
            ),
        ];
        for (tab, name, sub) in tabs {
            let on = self.tab == tab;
            let size = egui::vec2(ui.available_width(), 46.0);
            let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
            let t = ui
                .ctx()
                .animate_bool_with_time(resp.id, resp.hovered(), 0.15);
            let fill = if on {
                ACCENT.gamma_multiply(0.22)
            } else {
                ROW.gamma_multiply(t)
            };
            let p = ui.painter();
            p.rect_filled(rect, 6, fill);
            if on {
                let bar = egui::Rect::from_min_size(
                    rect.min + egui::vec2(0.0, 12.0),
                    egui::vec2(3.0, rect.height() - 24.0),
                );
                p.rect_filled(bar, 2, ACCENT);
            }
            let color = if on {
                Color32::WHITE
            } else {
                Color32::from_gray(210)
            };
            p.text(
                rect.min + egui::vec2(14.0, 7.0),
                egui::Align2::LEFT_TOP,
                name,
                egui::FontId::proportional(14.0),
                color,
            );
            if let Some(sub) = sub {
                p.text(
                    rect.min + egui::vec2(14.0, 26.0),
                    egui::Align2::LEFT_TOP,
                    sub,
                    egui::FontId::proportional(11.5),
                    MUTED,
                );
            }
            if resp.clicked() && !on {
                self.tab = tab;
                self.picked.clear();
            }
            ui.add_space(2.0);
        }
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if let Some(e) = &self.cfg_error {
                ui.colored_label(BAD, format!("Settings not loaded, defaults in use. {e}"));
                ui.separator();
            }
            if self.scanning.is_some() {
                ui.spinner();
                let (files, bytes, at) = &self.progress;
                let text = format!(
                    "Scanning… {} files · {} · {at}",
                    group(*files),
                    format_size(*bytes)
                );
                ui.add(egui::Label::new(RichText::new(text).color(MUTED)).truncate());
            } else if let Some(b) = &self.busy {
                ui.spinner();
                ui.label(b);
            } else if let Some((s, c)) = &self.status {
                ui.add(egui::Label::new(RichText::new(s).color(*c)).truncate());
            } else if let Some(s) = &self.scan {
                let mut text = format!(
                    "{} files in {:.1} s",
                    group(s.tree.dirs[0].files),
                    s.took.as_secs_f32()
                );
                if s.cancelled {
                    text += " · stopped early, totals are partial";
                }
                if s.unreadable > 0 {
                    text += &format!(" · {} folders could not be read", group(s.unreadable));
                }
                ui.colored_label(MUTED, text);
            }
        });
    }
}

impl eframe::App for SweepApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.frame(ui);
    }
}

/// "1 item", "3 items".
pub fn items(n: usize) -> String {
    if n == 1 {
        "1 item".into()
    } else {
        format!("{} items", group(n as u64))
    }
}

/// Keeps the end of a long path, where the folder name is.
pub fn shorten(s: &str, max: usize) -> String {
    let n = s.chars().count();
    if n <= max {
        return s.to_string();
    }
    let tail: String = s.chars().skip(n - (max - 1)).collect();
    format!("…{tail}")
}

/// 812345 -> "812,345".
pub fn group(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A file time as YYYY-MM-DD in UTC.
pub fn date(t: SystemTime) -> String {
    let secs = t
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs()) as i64;
    // Days to civil date, from Howard Hinnant's date algorithms.
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

fn apply_style(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = SIDE;
    v.extreme_bg_color = Color32::from_rgb(0x16, 0x17, 0x19);
    v.selection.bg_fill = ACCENT.gamma_multiply(0.45);
    v.hyperlink_color = ACCENT;
    v.window_corner_radius = 10.into();
    for w in [
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
        &mut v.widgets.noninteractive,
    ] {
        w.corner_radius = 6.into();
    }
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(10.0, 5.0);
        s.animation_time = 0.18;
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn numbers_and_dates() {
        assert_eq!(group(0), "0");
        assert_eq!(group(999), "999");
        assert_eq!(group(1000), "1,000");
        assert_eq!(group(812_345), "812,345");
        assert_eq!(group(1_234_567), "1,234,567");
        assert_eq!(items(1), "1 item");
        assert_eq!(items(1200), "1,200 items");
        assert_eq!(shorten("C:/a", 36), "C:/a");
        assert_eq!(shorten("abcdef", 4), "…def");
        let at = |s| date(SystemTime::UNIX_EPOCH + Duration::from_secs(s));
        assert_eq!(at(0), "1970-01-01");
        assert_eq!(at(951_782_400), "2000-02-29");
        assert_eq!(at(1_797_033_600), "2026-12-12");
    }
}
