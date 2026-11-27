#![forbid(unsafe_code)]

use std::path::PathBuf;

use egui::{Color32, RichText, ScrollArea, Ui};
use egui_extras::{Column, TableBuilder};

use auditcraft_core::bus::{Command, dispatch};
use auditcraft_core::model::{
    AuditEvent, CostSummary, EventQuery, IntegrityReport, LoopAlert, ProviderType, TraceSummary,
    WaterfallNode,
};
use auditcraft_core::store::AuditStore;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Waterfall,
    Events,
    Loops,
    Costs,
}

/// High-contrast semantic palette for both Dark and Light modes (CRAFT_FLEET_RULES section 6).
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub text_primary: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub danger: Color32,
    pub ok: Color32,
    pub local_badge: Color32,
    pub cloud_badge: Color32,
}

impl Palette {
    pub fn for_theme(dark: bool) -> Self {
        if dark {
            Self {
                text_primary: Color32::from_rgb(235, 240, 248),
                text_muted: Color32::from_rgb(165, 178, 198),
                accent: Color32::from_rgb(96, 165, 250),
                danger: Color32::from_rgb(248, 113, 113),
                ok: Color32::from_rgb(74, 222, 128),
                local_badge: Color32::from_rgb(56, 189, 248),
                cloud_badge: Color32::from_rgb(251, 191, 36),
            }
        } else {
            // Strictly high-contrast on white background (never light grey on white)
            Self {
                text_primary: Color32::from_rgb(17, 24, 39),
                text_muted: Color32::from_rgb(55, 65, 81),
                accent: Color32::from_rgb(29, 78, 216),
                danger: Color32::from_rgb(185, 28, 28),
                ok: Color32::from_rgb(21, 128, 61),
                local_badge: Color32::from_rgb(3, 105, 161),
                cloud_badge: Color32::from_rgb(161, 98, 7),
            }
        }
    }
}

/// Embeddable `egui::Ui` widget surface for standalone `auditcraft` and host apps (`devcraft`, `aicraft`).
pub struct AuditCraftView {
    store: AuditStore,
    pub db_label: String,
    pub active_tab: ActiveTab,
    pub dark_mode: bool,
    pub zoom: f32,
    pub fts_query: String,
    pub flagged_only: bool,
    pub selected_trace: Option<String>,
    pub selected_event: Option<AuditEvent>,
    pub traces: Vec<TraceSummary>,
    pub waterfall: Vec<WaterfallNode>,
    pub events: Vec<AuditEvent>,
    pub loops: Vec<LoopAlert>,
    pub costs: Option<CostSummary>,
    pub integrity: Option<IntegrityReport>,
    pub status_line: String,
}

impl AuditCraftView {
    pub fn from_db_path(path: PathBuf) -> Result<Self, String> {
        let label = path.display().to_string();
        let store = AuditStore::open(&path).map_err(|e| format!("open db failed: {e}"))?;
        let mut view = Self::new_with_store(store, label);
        view.refresh();
        Ok(view)
    }

    pub fn new_in_memory() -> Result<Self, String> {
        let store = AuditStore::open_in_memory().map_err(|e| format!("open memory db: {e}"))?;
        let mut view = Self::new_with_store(store, ":memory:".to_string());
        view.refresh();
        Ok(view)
    }

    fn new_with_store(store: AuditStore, db_label: String) -> Self {
        Self {
            store,
            db_label,
            active_tab: ActiveTab::Waterfall,
            dark_mode: true,
            zoom: 1.0,
            fts_query: String::new(),
            flagged_only: false,
            selected_trace: None,
            selected_event: None,
            traces: Vec::new(),
            waterfall: Vec::new(),
            events: Vec::new(),
            loops: Vec::new(),
            costs: None,
            integrity: None,
            status_line: "Ready".to_string(),
        }
    }

    pub fn seed_demo(&mut self) {
        let val = dispatch(&mut self.store, Command::SeedDemo);
        let inserted = val.get("inserted").and_then(|v| v.as_u64()).unwrap_or(0);
        self.status_line = format!("Seeded {inserted} demo events");
        self.refresh();
    }

    pub fn verify_integrity(&mut self) {
        match self.store.verify_integrity() {
            Ok(rep) => {
                self.status_line = rep.detail.clone();
                self.integrity = Some(rep);
            }
            Err(e) => {
                self.status_line = format!("Integrity check error: {e}");
            }
        }
    }

    pub fn refresh(&mut self) {
        self.traces = self.store.list_traces(100).unwrap_or_default();
        if self.selected_trace.is_none()
            && let Some(first) = self.traces.first()
        {
            self.selected_trace = Some(first.trace_id.clone());
        }
        if let Some(ref tid) = self.selected_trace {
            self.waterfall = self.store.get_trace_waterfall(tid).unwrap_or_default();
        } else {
            self.waterfall.clear();
        }

        let query = EventQuery {
            trace_id: None,
            source_agent: None,
            provider_type: None,
            flagged_only: self.flagged_only,
            fts_query: if self.fts_query.trim().is_empty() {
                None
            } else {
                Some(self.fts_query.clone())
            },
            limit: Some(500),
        };
        self.events = self.store.query_events(&query).unwrap_or_default();
        self.loops = self.store.list_loops().unwrap_or_default();
        self.costs = self.store.cost_summary().ok();
    }

    pub fn show(&mut self, ui: &mut Ui) {
        let pal = Palette::for_theme(self.dark_mode);

        // Top KPI and action bar
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(
                &mut self.active_tab,
                ActiveTab::Waterfall,
                "Causal Waterfall",
            );
            ui.selectable_value(&mut self.active_tab, ActiveTab::Events, "FTS5 Events");
            ui.selectable_value(
                &mut self.active_tab,
                ActiveTab::Loops,
                format!("Loop Alerts ({})", self.loops.len()),
            );
            ui.selectable_value(
                &mut self.active_tab,
                ActiveTab::Costs,
                "Local vs Cloud Cost",
            );

            ui.separator();
            if ui.button("Refresh").clicked() {
                self.refresh();
            }
            if ui.button("Seed Demo").clicked() {
                self.seed_demo();
            }
            if ui.button("Verify Chain").clicked() {
                self.verify_integrity();
            }
            ui.separator();
            ui.label(
                RichText::new(format!("Zoom: {}%", (self.zoom * 100.0).round() as i32))
                    .color(pal.text_muted),
            );
        });

        ui.separator();

        // KPI strip
        if let Some(ref c) = self.costs {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!("Events: {}", c.total_events))
                        .strong()
                        .color(pal.text_primary),
                );
                ui.separator();
                ui.label(
                    RichText::new(format!("Local GPU: {}", c.local_gpu_events))
                        .color(pal.local_badge),
                );
                ui.separator();
                ui.label(
                    RichText::new(format!("Cloud API: {}", c.cloud_api_events))
                        .color(pal.cloud_badge),
                );
                ui.separator();
                let usd = c.total_cost_micro_usd as f64 / 1_000_000.0;
                ui.label(
                    RichText::new(format!("Cloud Spend: ${usd:.4}"))
                        .strong()
                        .color(pal.text_primary),
                );
                ui.separator();
                let flag_color = if c.total_flagged > 0 {
                    pal.danger
                } else {
                    pal.ok
                };
                ui.label(
                    RichText::new(format!("Flagged Loops: {}", c.total_flagged))
                        .strong()
                        .color(flag_color),
                );
            });
            ui.separator();
        }

        match self.active_tab {
            ActiveTab::Waterfall => self.show_waterfall(ui, pal),
            ActiveTab::Events => self.show_events(ui, pal),
            ActiveTab::Loops => self.show_loops(ui, pal),
            ActiveTab::Costs => self.show_costs(ui, pal),
        }

        ui.separator();
        ui.horizontal(|ui| {
            ui.label(RichText::new(&self.status_line).color(pal.text_muted));
            ui.separator();
            ui.label(RichText::new(format!("DB: {}", self.db_label)).color(pal.text_muted));
        });
    }

    fn show_waterfall(&mut self, ui: &mut Ui, pal: Palette) {
        ui.columns(2, |cols| {
            cols[0].heading("Traces");
            ScrollArea::vertical()
                .id_salt("trace_list")
                .max_height(380.0)
                .show(&mut cols[0], |ui| {
                    if self.traces.is_empty() {
                        ui.label(
                            RichText::new("No traces yet. Click 'Seed Demo' to populate.")
                                .color(pal.text_muted),
                        );
                    }
                    let traces_snapshot = self.traces.clone();
                    for t in traces_snapshot {
                        let is_sel = self.selected_trace.as_deref() == Some(t.trace_id.as_str());
                        let label = format!(
                            "{} [{}] ({} ev, {} flagged)",
                            t.trace_id, t.root_agent, t.event_count, t.flagged_count
                        );
                        if ui.selectable_label(is_sel, label).clicked() {
                            self.selected_trace = Some(t.trace_id.clone());
                            self.waterfall = self
                                .store
                                .get_trace_waterfall(&t.trace_id)
                                .unwrap_or_default();
                        }
                    }
                });

            cols[1].heading("Causal Execution Waterfall");
            ScrollArea::vertical()
                .id_salt("waterfall_list")
                .max_height(380.0)
                .show(&mut cols[1], |ui| {
                    let nodes = self.waterfall.clone();
                    for node in nodes {
                        let indent = "  ".repeat(node.depth);
                        let badge = match node.event.provider_type {
                            ProviderType::LocalGpu => "[LOCAL_GPU]",
                            ProviderType::CloudApi => "[CLOUD_API]",
                            ProviderType::McpStdio => "[MCP]",
                            ProviderType::System => "[SYS]",
                        };
                        let flag = if node.event.is_flagged {
                            " !! LOOP_DETECTED"
                        } else {
                            ""
                        };
                        let color = if node.event.is_flagged {
                            pal.danger
                        } else {
                            pal.text_primary
                        };
                        let line = format!(
                            "{indent}+- {badge} {} :: {} ({} ms){flag}",
                            node.event.source_agent, node.event.tool_name, node.event.latency_ms
                        );
                        if ui
                            .selectable_label(
                                self.selected_event
                                    .as_ref()
                                    .is_some_and(|e| e.event_id == node.event.event_id),
                                RichText::new(line).color(color),
                            )
                            .clicked()
                        {
                            self.selected_event = Some(node.event);
                        }
                    }
                });
        });

        if let Some(ref ev) = self.selected_event {
            ui.separator();
            ui.label(
                RichText::new(format!(
                    "Selected Event {} | fp: {} | chain: {}",
                    ev.event_id,
                    ev.blake3_fp.chars().take(16).collect::<String>(),
                    ev.chain_hash.chars().take(16).collect::<String>()
                ))
                .color(pal.accent),
            );
            ui.code(&ev.payload_json);
        }
    }

    fn show_events(&mut self, ui: &mut Ui, pal: Palette) {
        ui.horizontal(|ui| {
            ui.label("FTS5 Search:");
            let resp = ui.text_edit_singleline(&mut self.fts_query);
            ui.checkbox(&mut self.flagged_only, "Flagged only");
            if resp.changed() || ui.button("Search").clicked() {
                self.refresh();
            }
        });
        ui.separator();

        TableBuilder::new(ui)
            .striped(true)
            .resizable(true)
            .column(Column::auto().at_least(50.0))
            .column(Column::initial(150.0))
            .column(Column::initial(130.0))
            .column(Column::initial(150.0))
            .column(Column::initial(80.0))
            .column(Column::remainder())
            .header(22.0, |mut header| {
                header.col(|ui| {
                    ui.strong("Seq");
                });
                header.col(|ui| {
                    ui.strong("Trace");
                });
                header.col(|ui| {
                    ui.strong("Agent");
                });
                header.col(|ui| {
                    ui.strong("Tool");
                });
                header.col(|ui| {
                    ui.strong("Provider");
                });
                header.col(|ui| {
                    ui.strong("Flag / Payload");
                });
            })
            .body(|mut body| {
                for ev in &self.events {
                    body.row(20.0, |mut row| {
                        row.col(|ui| {
                            ui.label(ev.seq.to_string());
                        });
                        row.col(|ui| {
                            ui.label(&ev.trace_id);
                        });
                        row.col(|ui| {
                            ui.label(&ev.source_agent);
                        });
                        row.col(|ui| {
                            ui.label(&ev.tool_name);
                        });
                        row.col(|ui| {
                            ui.label(ev.provider_type.as_str());
                        });
                        row.col(|ui| {
                            if let Some(ref reason) = ev.flag_reason {
                                ui.label(RichText::new(reason).strong().color(pal.danger));
                            } else {
                                ui.label(ev.payload_json.chars().take(80).collect::<String>());
                            }
                        });
                    });
                }
            });
    }

    fn show_loops(&self, ui: &mut Ui, pal: Palette) {
        if self.loops.is_empty() {
            ui.label(
                RichText::new("No BLAKE3 retry loops detected (threshold: 3 identical calls).")
                    .color(pal.ok),
            );
            return;
        }
        for l in &self.loops {
            ui.group(|ui| {
                ui.label(
                    RichText::new(format!(
                        "LOOP ALERT: {} :: {} repeated {} times in trace {}",
                        l.source_agent, l.tool_name, l.hit_count, l.trace_id
                    ))
                    .strong()
                    .color(pal.danger),
                );
                ui.label(
                    RichText::new(format!("BLAKE3 fingerprint: {}", l.blake3_fp))
                        .color(pal.text_muted),
                );
            });
        }
    }

    fn show_costs(&self, ui: &mut Ui, pal: Palette) {
        let Some(ref c) = self.costs else {
            ui.label("No cost data.");
            return;
        };
        ui.heading("By Provider (Local GPU vs Cloud API)");
        for p in &c.by_provider {
            let usd = p.total_cost_micro_usd as f64 / 1_000_000.0;
            ui.label(
                RichText::new(format!(
                    "{:<10} | events: {:>4} | in: {:>7} tok | out: {:>7} tok | latency: {:>6} ms | spend: ${usd:.4}",
                    p.provider_type.as_str(),
                    p.event_count,
                    p.total_tokens_in,
                    p.total_tokens_out,
                    p.total_latency_ms
                ))
                .color(pal.text_primary),
            );
        }
        ui.separator();
        ui.heading("By Agent");
        for a in &c.by_agent {
            let usd = a.total_cost_micro_usd as f64 / 1_000_000.0;
            ui.label(
                RichText::new(format!(
                    "{:<20} | events: {:>4} | flagged: {:>2} | spend: ${usd:.4}",
                    a.source_agent, a.event_count, a.flagged_count
                ))
                .color(pal.text_primary),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_view_in_process_parity_with_core_dispatch() {
        let mut view = AuditCraftView::new_in_memory()
            .ok()
            .unwrap_or_else(|| std::process::abort());
        assert!(view.traces.is_empty());
        view.seed_demo();
        assert_eq!(view.traces.len(), 2);
        assert_eq!(view.loops.len(), 1);
        view.verify_integrity();
        assert!(
            view.integrity
                .as_ref()
                .is_some_and(|r| r.ok && r.rows_checked == 9)
        );
    }

    #[test]
    fn light_and_dark_palettes_maintain_high_contrast() {
        let light = Palette::for_theme(false);
        let dark = Palette::for_theme(true);
        // Light mode text must be dark (low RGB sum), never light grey on white
        let light_sum: u16 = u16::from(light.text_primary.r())
            + u16::from(light.text_primary.g())
            + u16::from(light.text_primary.b());
        assert!(light_sum < 150);
        // Dark mode text must be bright
        let dark_sum: u16 = u16::from(dark.text_primary.r())
            + u16::from(dark.text_primary.g())
            + u16::from(dark.text_primary.b());
        assert!(dark_sum > 600);
    }
}
