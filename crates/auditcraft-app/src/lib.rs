#![forbid(unsafe_code)]

pub mod help;
pub mod llm;
pub mod skins;

use std::path::PathBuf;

use egui::{RichText, ScrollArea, Ui};
use egui_extras::{Column, TableBuilder};

use auditcraft_core::bus::{Command, dispatch};
use auditcraft_core::model::{
    AuditEvent, CostSummary, EventQuery, IntegrityReport, LoopAlert, ProviderType, TraceSummary,
    WaterfallNode,
};
use auditcraft_core::skills;
use auditcraft_core::store::AuditStore;

use crate::llm::{ChatPersonality, ChatSession, LlmProvider, default_models_for_provider};
use crate::skins::{BackdropStyle, Palette, SkinId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Waterfall,
    Events,
    Loops,
    Costs,
    LlmSettings,
}

impl ActiveTab {
    pub const ALL: [(Self, &'static str); 5] = [
        (Self::Waterfall, "Causal Waterfall"),
        (Self::Events, "FTS5 Events"),
        (Self::Loops, "Loop Alerts"),
        (Self::Costs, "Local vs Cloud Cost"),
        (Self::LlmSettings, "LLM & Settings"),
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RightPaneTab {
    AiChat,
    Metadata,
}

/// Embeddable `egui::Ui` widget surface for standalone `auditcraft` and host apps (`devcraft`, `aicraft`).
pub struct AuditCraftView {
    store: AuditStore,
    pub db_label: String,
    pub active_tab: ActiveTab,
    pub right_tab: RightPaneTab,
    pub skin: SkinId,
    pub backdrop: BackdropStyle,
    pub last_dark_skin: SkinId,
    pub show_left_sidebar: bool,
    pub show_right_sidebar: bool,
    pub show_tab_bar: bool,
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
    pub chat: ChatSession,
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
            right_tab: RightPaneTab::AiChat,
            skin: SkinId::BattleConsole,
            backdrop: SkinId::BattleConsole.recommended_backdrop(),
            last_dark_skin: SkinId::BattleConsole,
            show_left_sidebar: true,
            show_right_sidebar: true,
            show_tab_bar: true,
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
            chat: ChatSession::new("AuditCraft"),
            status_line: "Ready".to_string(),
        }
    }

    pub fn toggle_light_dark(&mut self) {
        if self.skin.is_light() {
            self.skin = self.last_dark_skin;
        } else {
            self.last_dark_skin = self.skin;
            self.skin = SkinId::DaylightStudio;
        }
    }

    pub fn cycle_skin(&mut self) {
        self.skin = self.skin.next();
        if !self.skin.is_light() {
            self.last_dark_skin = self.skin;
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

    pub fn export_atomic_snapshot(&mut self) {
        let ts = chrono::Utc::now().format("%Y%m%d_%H%M%S");
        let dest = std::env::temp_dir().join(format!("auditcraft-snapshot-{ts}.db"));
        match self.store.backup_snapshot(&dest) {
            Ok(p) => self.status_line = format!("Atomic WAL snapshot written: {p}"),
            Err(e) => self.status_line = format!("Snapshot failed: {e}"),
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

    pub fn live_status_json(&self) -> String {
        serde_json::json!({
            "traces": self.traces.len(),
            "loops": self.loops.len(),
            "events_loaded": self.events.len(),
            "total_cost_micro_usd": self.costs.as_ref().map_or(0, |c| c.total_cost_micro_usd),
            "integrity_ok": self.integrity.as_ref().map(|r| r.ok),
        })
        .to_string()
    }

    pub fn show_left_sidebar(&mut self, ui: &mut Ui) {
        let pal = Palette::for_skin(self.skin);
        ui.heading(RichText::new("AuditCraft").color(pal.accent));
        ui.label(RichText::new("Causal Ledger").color(pal.text_muted));
        ui.separator();
        for (tab, label) in ActiveTab::ALL {
            let text = if tab == ActiveTab::Loops && !self.loops.is_empty() {
                format!("{label} ({})", self.loops.len())
            } else {
                label.to_string()
            };
            ui.selectable_value(&mut self.active_tab, tab, text);
        }
        ui.separator();
        ui.label(
            RichText::new("Quick Actions")
                .strong()
                .color(pal.text_muted),
        );
        if ui.button("Seed Demo").clicked() {
            self.seed_demo();
        }
        if ui.button("Verify Chain").clicked() {
            self.verify_integrity();
        }
        if ui.button("Atomic Snapshot").clicked() {
            self.export_atomic_snapshot();
        }
    }

    pub fn show_right_sidebar(&mut self, ui: &mut Ui) {
        let pal = Palette::for_skin(self.skin);
        self.chat.poll();

        ui.horizontal(|ui| {
            ui.selectable_value(
                &mut self.right_tab,
                RightPaneTab::AiChat,
                "AI Chat (Ctrl+J)",
            );
            ui.selectable_value(&mut self.right_tab, RightPaneTab::Metadata, "Metadata");
        });
        ui.separator();

        match self.right_tab {
            RightPaneTab::AiChat => {
                if !self
                    .chat
                    .settings
                    .provider
                    .is_local(&self.chat.settings.endpoint)
                {
                    ui.label(
                        RichText::new(format!(
                            "Cloud provider active: {}",
                            self.chat.settings.endpoint
                        ))
                        .strong()
                        .color(pal.warn),
                    );
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "{} / {}",
                            self.chat.settings.provider.label(),
                            self.chat.settings.model
                        ))
                        .color(pal.accent),
                    );
                    if ui.small_button("View Prompt").clicked() {
                        self.chat.show_prompt_modal = !self.chat.show_prompt_modal;
                    }
                    if ui.small_button("Clear").clicked() {
                        self.chat.messages.clear();
                    }
                });
                if self.chat.show_prompt_modal {
                    ui.group(|ui| {
                        ui.label(
                            RichText::new("Preprompt Preview")
                                .strong()
                                .color(pal.accent),
                        );
                        ScrollArea::vertical().max_height(120.0).show(ui, |ui| {
                            let preview = self.current_preprompt();
                            ui.code(preview);
                        });
                    });
                }
                ui.horizontal_wrapped(|ui| {
                    egui::ComboBox::from_id_salt("audit_chat_personality")
                        .selected_text(self.chat.settings.personality.label())
                        .width(148.0)
                        .show_ui(ui, |ui| {
                            for persona in ChatPersonality::ALL {
                                ui.selectable_value(
                                    &mut self.chat.settings.personality,
                                    persona,
                                    persona.label(),
                                );
                            }
                        });
                    if ui.small_button("Export .md").clicked() {
                        match self.chat.export_to_file("AuditCraft", "AuditCraft") {
                            Ok(p) => {
                                self.status_line = format!("Exported chat: {}", p.display());
                            }
                            Err(e) => self.status_line = format!("Export failed: {e}"),
                        }
                    }
                    if ui.small_button("Copy MD").clicked() {
                        ui.ctx().copy_text(self.chat.export_markdown("AuditCraft"));
                        self.status_line = "Copied chat Markdown to clipboard".to_string();
                    }
                });
                ui.separator();
                let mut copy_msg: Option<String> = None;
                let scroll_h = (ui.available_height() - 150.0).max(160.0);
                ScrollArea::vertical()
                    .id_salt("audit_chat_scroll")
                    .max_height(scroll_h)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        if self.chat.messages.is_empty() {
                            ui.label(
                                RichText::new(
                                    "Ask about loops, traces, or local-vs-cloud costs. Grounded in bundled SKILL.md + live status.",
                                )
                                .color(pal.text_muted),
                            );
                        }
                        for msg in &self.chat.messages {
                            let color = if msg.is_error {
                                pal.danger
                            } else if msg.role == "user" {
                                pal.accent
                            } else {
                                pal.text_primary
                            };
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("{}:", msg.role))
                                        .strong()
                                        .color(color),
                                );
                                if msg.role == "assistant"
                                    && !msg.is_error
                                    && ui.small_button("Copy").clicked()
                                {
                                    copy_msg = Some(msg.content.clone());
                                }
                            });
                            ui.label(RichText::new(&msg.content).color(color));
                            ui.add_space(4.0);
                        }
                        if self.chat.busy {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(RichText::new("Querying LLM...").color(pal.warn));
                            });
                        }
                    });
                if let Some(txt) = copy_msg {
                    ui.ctx().copy_text(txt);
                }
                ui.separator();
                let resp = ui.add(
                    egui::TextEdit::multiline(&mut self.chat.draft)
                        .desired_rows(3)
                        .hint_text("Ask AuditCraft (Ctrl+Enter to send)..."),
                );
                let ctrl_enter = resp.has_focus()
                    && ui
                        .ctx()
                        .input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Enter));
                ui.horizontal(|ui| {
                    let can_send = !self.chat.busy && !self.chat.draft.trim().is_empty();
                    if ui
                        .add_enabled(can_send, egui::Button::new("Send"))
                        .clicked()
                        || (ctrl_enter && can_send)
                    {
                        let pre = self.current_preprompt();
                        self.chat.send(pre);
                    }
                    let can_retry =
                        !self.chat.busy && self.chat.messages.iter().any(|m| m.role == "user");
                    if ui
                        .add_enabled(can_retry, egui::Button::new("Retry"))
                        .clicked()
                    {
                        let pre = self.current_preprompt();
                        self.chat.retry_last(pre);
                    }
                    if ui.button("LLM Settings").clicked() {
                        self.active_tab = ActiveTab::LlmSettings;
                    }
                });
            }
            RightPaneTab::Metadata => {
                if let Some(ref ev) = self.selected_event {
                    ui.label(
                        RichText::new("Selected Event Metadata")
                            .strong()
                            .color(pal.accent),
                    );
                    ui.label(format!("Event ID: {}", ev.event_id));
                    ui.label(format!("Trace ID: {}", ev.trace_id));
                    ui.label(format!("Agent: {}", ev.source_agent));
                    ui.label(format!("Tool: {}", ev.tool_name));
                    ui.label(format!("Provider: {}", ev.provider_type.as_str()));
                    ui.label(format!("Latency: {} ms", ev.latency_ms));
                    ui.label(format!(
                        "Tokens: {} in / {} out",
                        ev.tokens_in, ev.tokens_out
                    ));
                    ui.label(format!("Cost: {} uUSD", ev.cost_micro_usd));
                    ui.label(
                        RichText::new(format!("BLAKE3 FP: {}", ev.blake3_fp)).color(pal.text_muted),
                    );
                    ui.label(
                        RichText::new(format!("Chain Hash: {}", ev.chain_hash))
                            .color(pal.text_muted),
                    );
                    ui.separator();
                    ui.code(&ev.payload_json);
                } else {
                    ui.label(
                        RichText::new("Select an event in Causal Waterfall to inspect metadata.")
                            .color(pal.text_muted),
                    );
                }
            }
        }
    }

    fn current_preprompt(&self) -> String {
        let sel = self
            .selected_event
            .as_ref()
            .and_then(|e| serde_json::to_string_pretty(e).ok())
            .unwrap_or_default();
        self.chat.build_preprompt(
            "AuditCraft",
            &skills::combined_skills_prompt(),
            &self.live_status_json(),
            &sel,
        )
    }

    pub fn show(&mut self, ui: &mut Ui) {
        let pal = Palette::for_skin(self.skin);

        if self.show_tab_bar {
            ui.horizontal_wrapped(|ui| {
                for (tab, label) in ActiveTab::ALL {
                    ui.selectable_value(&mut self.active_tab, tab, label);
                }
                ui.separator();
                if ui.button(format!("Skin: {}", self.skin.label())).clicked() {
                    self.cycle_skin();
                }
                let mode_btn = if self.skin.is_light() {
                    "Dark"
                } else {
                    "Light"
                };
                if ui.button(mode_btn).clicked() {
                    self.toggle_light_dark();
                }
                if ui.button("Refresh").clicked() {
                    self.refresh();
                }
            });
            ui.separator();
        }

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
            ActiveTab::LlmSettings => self.show_llm_settings(ui, pal),
        }

        ui.separator();
        ui.horizontal(|ui| {
            ui.label(RichText::new(&self.status_line).color(pal.text_muted));
            ui.separator();
            ui.label(RichText::new(format!("DB: {}", self.db_label)).color(pal.text_muted));
            ui.separator();
            ui.label(
                RichText::new(format!("Zoom: {}%", (self.zoom * 100.0).round() as i32))
                    .color(pal.text_muted),
            );
        });
    }

    fn show_llm_settings(&mut self, ui: &mut Ui, pal: Palette) {
        ScrollArea::vertical().show(ui, |ui| {
            ui.heading("Appearance, Trade Dress & AI Chat Settings");
            ui.separator();
            ui.label(RichText::new("Studio Skin (9 DJCraft Presets)").strong());
            ui.horizontal_wrapped(|ui| {
                for skin in SkinId::ALL {
                    if ui
                        .selectable_label(self.skin == skin, skin.label())
                        .clicked()
                    {
                        self.skin = skin;
                        self.backdrop = skin.recommended_backdrop();
                        if !skin.is_light() {
                            self.last_dark_skin = skin;
                        }
                    }
                }
            });
            ui.add_space(4.0);
            ui.label(RichText::new("Backdrop Pattern (7 Procedural Patterns)").strong());
            ui.horizontal_wrapped(|ui| {
                for bg in BackdropStyle::ALL {
                    if ui
                        .selectable_label(self.backdrop == bg, bg.label())
                        .clicked()
                    {
                        self.backdrop = bg;
                    }
                }
            });
            ui.separator();
            ui.label(RichText::new("AI Chat Personality").strong());
            ui.horizontal_wrapped(|ui| {
                for persona in ChatPersonality::ALL {
                    if ui
                        .selectable_label(
                            self.chat.settings.personality == persona,
                            persona.label(),
                        )
                        .clicked()
                    {
                        self.chat.settings.personality = persona;
                    }
                }
            });
            ui.label(
                RichText::new(self.chat.settings.personality.prompt_directive())
                    .color(pal.text_muted),
            );
            ui.separator();
            ui.label(
                RichText::new("Local Ollama is default. API keys are read from environment variables and never saved to disk.")
                    .color(pal.text_muted),
            );
            ui.horizontal(|ui| {
                ui.label("Provider:");
                if ui
                    .selectable_value(
                        &mut self.chat.settings.provider,
                        LlmProvider::Ollama,
                        "Ollama (Local)",
                    )
                    .clicked()
                {
                    self.chat.available_models =
                        default_models_for_provider(LlmProvider::Ollama, &self.chat.settings.model);
                }
                if ui
                    .selectable_value(
                        &mut self.chat.settings.provider,
                        LlmProvider::OpenAiCompatible,
                        "OpenAI-Compatible",
                    )
                    .clicked()
                {
                    self.chat.available_models = default_models_for_provider(
                        LlmProvider::OpenAiCompatible,
                        &self.chat.settings.model,
                    );
                }
            });
            ui.horizontal(|ui| {
                ui.label("Endpoint URL:");
                ui.text_edit_singleline(&mut self.chat.settings.endpoint);
            });
            ui.horizontal(|ui| {
                ui.label("Model Selector:");
                egui::ComboBox::from_id_salt("audit_model_selector")
                    .selected_text(&self.chat.settings.model)
                    .width(240.0)
                    .show_ui(ui, |ui| {
                        for m in &self.chat.available_models {
                            ui.selectable_value(&mut self.chat.settings.model, m.clone(), m);
                        }
                    });
                if ui.button("Refresh Models").clicked() {
                    match self.chat.refresh_models() {
                        Ok(n) => self.status_line = format!("Loaded {n} models"),
                        Err(e) => self.status_line = e,
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label("Custom Model Override:");
                ui.text_edit_singleline(&mut self.chat.settings.model);
            });
            ui.horizontal(|ui| {
                ui.label("Temperature:");
                ui.add(egui::Slider::new(
                    &mut self.chat.settings.temperature,
                    0.0..=1.5,
                ));
            });
            ui.horizontal(|ui| {
                ui.label("Context (num_ctx):");
                ui.add(egui::DragValue::new(&mut self.chat.settings.num_ctx).range(2048..=131072));
            });
            ui.horizontal(|ui| {
                ui.label("API Key Env Var:");
                ui.text_edit_singleline(&mut self.chat.settings.api_key_env);
            });
            ui.label("Extra User Instructions:");
            ui.text_edit_multiline(&mut self.chat.settings.extra_instructions);
            if ui.button("Save LLM Settings").clicked() {
                match self.chat.settings.save("AuditCraft") {
                    Ok(()) => self.status_line = "Saved LLM settings".to_string(),
                    Err(e) => self.status_line = format!("Save failed: {e}"),
                }
            }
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
                            self.right_tab = RightPaneTab::Metadata;
                        }
                    }
                });
        });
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
    fn all_nine_trade_dress_skins_maintain_high_contrast() {
        let light = Palette::for_skin(SkinId::DaylightStudio);
        let light_sum: u16 = u16::from(light.text_primary.r())
            + u16::from(light.text_primary.g())
            + u16::from(light.text_primary.b());
        assert!(light_sum < 150);

        for skin in SkinId::ALL {
            if !skin.is_light() {
                let p = Palette::for_skin(skin);
                let sum: u16 = u16::from(p.text_primary.r())
                    + u16::from(p.text_primary.g())
                    + u16::from(p.text_primary.b());
                assert!(sum > 600);
            }
        }
    }
}
