#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::process::ExitCode;

use auditcraft_app::AuditCraftView;
use auditcraft_core::default_db_path;
use eframe::egui;

struct AuditCraftApp {
    view: AuditCraftView,
    show_about: bool,
    show_shortcuts: bool,
}

impl AuditCraftApp {
    fn new(view: AuditCraftView) -> Self {
        Self {
            view,
            show_about: false,
            show_shortcuts: false,
        }
    }
}

impl eframe::App for AuditCraftApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // Ctrl + mouse wheel zoom (CRAFT_FLEET_RULES section 6)
        let scroll_delta = ctx.input(|i| {
            if i.modifiers.ctrl {
                i.smooth_scroll_delta.y
            } else {
                0.0
            }
        });
        if scroll_delta.abs() > f32::EPSILON {
            let step = if scroll_delta > 0.0 { 0.1 } else { -0.1 };
            self.view.zoom = (self.view.zoom + step).clamp(0.7, 2.2);
        }
        ctx.set_pixels_per_point(self.view.zoom);

        if self.view.dark_mode {
            ctx.set_visuals(egui::Visuals::dark());
        } else {
            ctx.set_visuals(egui::Visuals::light());
        }

        // Standard ArtCraft top menu bar (File, View, Help)
        egui::Panel::top("menu_bar").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("File", |ui| {
                    if ui.button("Seed Demo Traces").clicked() {
                        self.view.seed_demo();
                        ui.close();
                    }
                    if ui.button("Verify Chain Integrity").clicked() {
                        self.view.verify_integrity();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Quit").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
                ui.menu_button("View", |ui| {
                    let theme_label = if self.view.dark_mode {
                        "Switch to Light Mode"
                    } else {
                        "Switch to Dark Mode"
                    };
                    if ui.button(theme_label).clicked() {
                        self.view.dark_mode = !self.view.dark_mode;
                        ui.close();
                    }
                    if ui.button("Reset Zoom (100%)").clicked() {
                        self.view.zoom = 1.0;
                        ui.close();
                    }
                });
                ui.menu_button("Help", |ui| {
                    if ui.button("Keyboard Shortcuts...").clicked() {
                        self.show_shortcuts = true;
                        ui.close();
                    }
                    if ui.button("About AuditCraft").clicked() {
                        self.show_about = true;
                        ui.close();
                    }
                });
            });
        });

        egui::CentralPanel::default().show(ui, |ui| {
            self.view.show(ui);
        });

        if self.show_about {
            egui::Window::new("About AuditCraft")
                .open(&mut self.show_about)
                .collapsible(false)
                .show(&ctx, |ui| {
                    ui.label(format!("AuditCraft v{}", env!("CARGO_PKG_VERSION")));
                    ui.label("Causal multi-agent telemetry & BLAKE3 loop detector.");
                    ui.label("License: MIT OR Apache-2.0");
                });
        }

        if self.show_shortcuts {
            egui::Window::new("Keyboard Shortcuts")
                .open(&mut self.show_shortcuts)
                .collapsible(false)
                .show(&ctx, |ui| {
                    ui.label("Ctrl + Mouse Wheel : Zoom UI in/out");
                });
        }
    }
}

fn parse_args() -> (bool, Option<PathBuf>) {
    let mut smoke = false;
    let mut db_path: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--smoke" => smoke = true,
            "--db" => {
                if let Some(p) = args.next() {
                    db_path = Some(PathBuf::from(p));
                }
            }
            _ => {}
        }
    }
    (smoke, db_path)
}

fn main() -> ExitCode {
    let (smoke, db_override) = parse_args();

    if smoke {
        match AuditCraftView::new_in_memory() {
            Ok(mut view) => {
                view.seed_demo();
                view.verify_integrity();
                eprintln!(
                    "[auditcraft] smoke ok: {} traces, {} loop alerts",
                    view.traces.len(),
                    view.loops.len()
                );
                return ExitCode::SUCCESS;
            }
            Err(e) => {
                eprintln!("[auditcraft] smoke failed: {e}");
                return ExitCode::FAILURE;
            }
        }
    }

    let db_path = db_override.unwrap_or_else(default_db_path);
    let view = match AuditCraftView::from_db_path(db_path) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("[auditcraft] failed to open ledger: {e}");
            return ExitCode::FAILURE;
        }
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1180.0, 740.0])
            .with_title("AuditCraft - Causal Agent Telemetry"),
        ..Default::default()
    };

    match eframe::run_native(
        "AuditCraft",
        options,
        Box::new(|_cc| Ok(Box::new(AuditCraftApp::new(view)))),
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("[auditcraft] eframe error: {e}");
            ExitCode::FAILURE
        }
    }
}
