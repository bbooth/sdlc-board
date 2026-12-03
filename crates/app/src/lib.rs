//! What the app draws, kept apart from the window so tests can render it.
//! What it says comes from `board_core::words` and its colors from
//! `board_core::palette`, shared with the other clients.

use board_api::{Snapshot, Ticket};
use board_core::palette::{self, Pair};
use board_core::{state, words};
use eframe::egui::{self, text::LayoutJob, Color32, RichText};

const CARD: f32 = 270.0;
/// Needs you and Stuck wrap at this width rather than run across the board.
const LIST: f32 = 760.0;
/// An empty stage shows only its name and 0.
const EMPTY: f32 = 72.0;
const STRIPE: f32 = 4.0;

/// The pair's color for the theme `ui` is drawn in.
pub fn color(ui: &egui::Ui, p: Pair) -> Color32 {
    let c = p.pick(ui.visuals().dark_mode);
    Color32::from_rgb(c.0, c.1, c.2)
}

/// A card's stripe and background, from its state; `None` before the
/// server has worked one out.
pub fn card_colors(ui: &egui::Ui, t: &Ticket) -> Option<(Color32, Color32)> {
    let c = palette::state(&t.state.as_ref()?.kind);
    Some((color(ui, c.ink), color(ui, c.tint)))
}

/// How old each source's data is, each stale source with its last good read
/// and error, a count of tickets in each state, what needs the owner and
/// what is stuck, then a column per stage of cards. `now` is Unix seconds.
pub fn board(ui: &mut egui::Ui, snap: &Snapshot, now: i64) {
    ui.small(words::refreshed(&snap.sources, now));
    for line in snap.sources.iter().filter_map(|s| words::stale(s, now)) {
        ui.add(egui::Label::new(RichText::new(line).color(ui.visuals().warn_fg_color)).wrap());
    }
    // Before every source has read, states would call tickets idle that aren't.
    // An older server sends no states: then there's nothing to count.
    let settled = state::settled(snap) && state::known(snap);
    if settled {
        summary(ui, snap);
    } else if state::known(snap) {
        ui.label(RichText::new(words::unsettled(snap)).italics());
    }
    if !snap.needs_you.is_empty() {
        list(ui, palette::state("needs_you").ink, |ui| {
            ui.strong(words::needs_you_heading(&snap.needs_you));
            for n in &snap.needs_you {
                ui.hyperlink_to(words::needs_you(n), &n.url);
            }
        });
    }
    let stuck = if settled { state::stuck(snap) } else { Vec::new() };
    if !stuck.is_empty() {
        list(ui, palette::state("stuck").ink, |ui| {
            ui.strong(words::stuck_heading(stuck.len()));
            for t in &stuck {
                ui.hyperlink_to(words::stuck_item(t, now), &t.url);
            }
        });
    }
    egui::ScrollArea::both().show(ui, |ui| {
        ui.horizontal_top(|ui| {
            for col in &snap.columns {
                ui.vertical(|ui| {
                    ui.set_width(if col.tickets.is_empty() { EMPTY } else { CARD });
                    let ink = color(ui, palette::stage(&col.stage));
                    let label = egui::Label::new(
                        RichText::new(words::column(&col.stage, col.tickets.len())).color(ink).strong(),
                    );
                    ui.add(label.wrap());
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 3.0), egui::Sense::hover());
                    ui.painter().rect_filled(rect, 1.0, ink);
                    for t in &col.tickets {
                        card(ui, t, now, settled);
                    }
                });
            }
        });
    });
}

/// "2 need you · 3 working · 1 stuck · 4 waiting", each count in its state's color.
fn summary(ui: &mut egui::Ui, snap: &Snapshot) {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let mut job = LayoutJob::default();
    for (i, (kind, part)) in words::summary_parts(snap).into_iter().enumerate() {
        if i > 0 {
            job.append(" · ", 0.0, egui::TextFormat::simple(font.clone(), ui.visuals().text_color()));
        }
        let ink = color(ui, palette::state(kind).ink);
        job.append(&part, 0.0, egui::TextFormat::simple(font.clone(), ink));
    }
    ui.label(job);
}

/// A list above the columns, framed with a stripe in `ink`.
fn list(ui: &mut egui::Ui, ink: Pair, add: impl FnOnce(&mut egui::Ui)) {
    let ink = color(ui, ink);
    let shown = egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_max_width(LIST);
        add(ui)
    });
    stripe(ui, shown.response.rect, ink);
}

fn stripe(ui: &egui::Ui, rect: egui::Rect, ink: Color32) {
    let bar = egui::Rect::from_min_size(rect.min, egui::vec2(STRIPE, rect.height()));
    ui.painter().rect_filled(bar, 2.0, ink);
}

/// A card in at most five lines: id, Type, priority, assignee and repo;
/// title; state and last activity; gate and PR; sub-tickets, folded. Then
/// any rollouts in flight. No line wraps: what doesn't fit is cut short.
fn card(ui: &mut egui::Ui, t: &Ticket, now: i64, settled: bool) {
    let colors = card_colors(ui, t).filter(|_| settled);
    let mut frame = egui::Frame::group(ui.style()).inner_margin(egui::Margin { left: 10, right: 6, top: 4, bottom: 4 });
    if let Some((_, tint)) = colors {
        frame = frame.fill(tint);
    }
    let shown = frame.show(ui, |ui| {
        ui.set_width(CARD - 18.0);
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.horizontal(|ui| {
            // In the text color: the link blue reads too faintly on the red and blue tints.
            ui.hyperlink_to(RichText::new(&t.id).strong().color(ui.visuals().strong_text_color()), &t.url);
            if let Some(kind) = &t.type_label {
                let ink = color(ui, palette::type_label(kind));
                egui::Frame::new()
                    .stroke(egui::Stroke::new(1.0, ink))
                    .corner_radius(6)
                    .inner_margin(egui::Margin::symmetric(4, 0))
                    .show(ui, |ui| {
                        ui.label(RichText::new(kind).small().strong().color(ink));
                    });
            }
            if let Some(p) = words::priority(t.priority) {
                ui.small(p);
            }
            if let Some(a) = &t.assignee {
                ui.small(a);
            }
            ui.add(egui::Label::new(RichText::new(words::repo_name(&t.repo)).small()).truncate());
        });
        ui.add(egui::Label::new(&t.title).truncate());
        if let (Some(line), Some((ink, _))) = (words::state_line(t, now), colors) {
            ui.add(egui::Label::new(RichText::new(line).small().strong().color(ink)).truncate());
        }
        if t.gate.is_some() || t.pr.is_some() {
            ui.horizontal(|ui| {
                let half = ui.available_width() * 0.55;
                if let Some(g) = &t.gate {
                    ui.scope(|ui| {
                        ui.set_max_width(if t.pr.is_some() { half } else { ui.available_width() });
                        ui.add(egui::Label::new(gate(ui, g)).truncate());
                    });
                }
                if let Some(pr) = &t.pr {
                    let link = ui.add(egui::Label::new(pr_text(ui, pr)).truncate().sense(egui::Sense::click()));
                    if link.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(&pr.url));
                    }
                }
            });
        }
        rollouts(ui, t);
        if let Some(count) = words::sub_tickets(t) {
            egui::CollapsingHeader::new(RichText::new(count).small()).id_salt(("subs", &t.id)).show(ui, |ui| {
                children(ui, t, 0, now, settled);
            });
        }
    });
    if let Some((ink, _)) = colors {
        stripe(ui, shown.response.rect, ink);
    }
}

fn children(ui: &mut egui::Ui, t: &Ticket, depth: usize, now: i64, settled: bool) {
    for c in &t.children {
        ui.horizontal_wrapped(|ui| {
            ui.add_space(12.0 * depth as f32);
            ui.hyperlink_to(&c.id, &c.url);
            ui.small(format!("· {}", c.stage));
            // Repos share a Linear team, so a sub-ticket elsewhere says where.
            if c.repo != t.repo {
                ui.small(&c.repo);
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.add_space(12.0 * (depth + 1) as f32);
            if let (Some(line), Some((ink, _))) = (words::state_line(c, now), card_colors(ui, c).filter(|_| settled)) {
                ui.label(RichText::new(line).small().color(ink));
            }
            details(ui, c);
        });
        rollouts(ui, c);
        children(ui, c, depth + 1, now, settled);
    }
}

/// The ticket's latest gate in green or red, and its PR colored by its checks.
fn details(ui: &mut egui::Ui, t: &Ticket) {
    if let Some(g) = &t.gate {
        ui.label(gate(ui, g));
    }
    if let Some(pr) = &t.pr {
        ui.hyperlink_to(pr_text(ui, pr), &pr.url);
    }
}

/// "Plan round 1: pass" in green, or red for a fail.
fn gate(ui: &egui::Ui, g: &board_api::Gate) -> RichText {
    RichText::new(words::gate(g)).small().color(color(ui, palette::gate(g.pass)))
}

/// "PR #4 checks pending" in its checks' color.
fn pr_text(ui: &egui::Ui, pr: &board_api::Pr) -> RichText {
    RichText::new(words::pr(pr)).small().color(color(ui, palette::pr(pr)))
}

/// Its rollouts in flight, a failing one in red.
fn rollouts(ui: &mut egui::Ui, t: &Ticket) {
    for r in &t.rollouts {
        let ink =
            if words::rollout_failing(r) { color(ui, palette::state("stuck").ink) } else { ui.visuals().text_color() };
        ui.add(egui::Label::new(RichText::new(words::rollout(r)).small().color(ink)).wrap());
    }
}
