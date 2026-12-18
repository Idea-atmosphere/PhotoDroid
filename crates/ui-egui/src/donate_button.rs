//! Phone settings Donate button: a gradient capsule and a gently beating heart, and the donation dialog it opens
//! (the addresses a donation can go to, each with a copy button). No network access or payment data is involved.

use egui::{Align, Color32, CornerRadius, Frame, Layout, Margin, Mesh, Pos2, Response, RichText, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};

use craft::behavior::IconId;
use craft::ui::buttons::IconButton;
use craft::ui::contract::{Props as _, Show as _};

use crate::PhotocraftApp;
use crate::theme;

/// Both hearts use the same embedded, anti-aliased SVG rather than a concave triangle fan.
pub(crate) fn paint_heart(ui: &Ui, center: Pos2, size: f32) {
    let rect = egui::Rect::from_center_size(center, vec2(size, size));
    egui::Image::new(egui::include_image!("../../../assets/icons/donate-gradient-heart.svg"))
        .fit_to_exact_size(vec2(size, size))
        .paint_at(ui, rect);
}

fn paint_gradient_ring(painter: &egui::Painter, rect: egui::Rect) {
    paint_three_color_ring(painter, rect, false);
}

/// Ring for the popup's Copy button; the final stop is pink rather than purple.
pub(crate) fn paint_three_color_ring(painter: &egui::Painter, rect: egui::Rect, pink_end: bool) {
    use std::f32::consts::{FRAC_PI_2, PI};
    const STEPS: usize = 24;
    const WIDTH: f32 = 2.0;
    let radius = rect.height() / 2.0;
    let left_center = pos2(rect.left() + radius, rect.center().y);
    let right_center = pos2(rect.right() - radius, rect.center().y);
    let left = Color32::from_rgb(0x38, 0xbd, 0xf8);
    let right = Color32::from_rgb(0x63, 0x66, 0xf1);
    let mut ring = Vec::with_capacity((STEPS + 1) * 2);
    for i in 0..=STEPS {
        let a = -FRAC_PI_2 + PI * i as f32 / STEPS as f32;
        ring.push((right_center, vec2(a.cos(), a.sin())));
    }
    for i in 0..=STEPS {
        let a = FRAC_PI_2 + PI * i as f32 / STEPS as f32;
        ring.push((left_center, vec2(a.cos(), a.sin())));
    }
    let mut mesh = Mesh::default();
    for (center, direction) in &ring {
        let outer = *center + *direction * radius;
        let t = ((outer.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
        let color = if pink_end {
            let pink = Color32::from_rgb(0xec, 0x48, 0x99);
            if t < 0.55 { left.lerp_to_gamma(right, t / 0.55) } else { right.lerp_to_gamma(pink, (t - 0.55) / 0.45) }
        } else {
            left.lerp_to_gamma(right, t)
        };
        mesh.colored_vertex(outer, color);
        mesh.colored_vertex(*center + *direction * (radius - WIDTH), color);
    }
    for i in 0..ring.len() as u32 {
        let a = i * 2;
        let b = ((i + 1) % ring.len() as u32) * 2;
        mesh.add_triangle(a, a + 1, b);
        mesh.add_triangle(a + 1, b + 1, b);
    }
    painter.add(Shape::mesh(mesh));
}

pub(crate) fn heartbeat(time: f64) -> f32 {
    let phase = time.rem_euclid(1.4) as f32 / 1.4;
    let bump = |center: f32, width: f32| (-((phase - center) / width).powi(2)).exp();
    1.0 + 0.10 * bump(0.10, 0.045) + 0.07 * bump(0.30, 0.05)
}

/// A single accessible 48-point touch target, drawn only while settings are open.
pub(crate) fn button(ui: &mut Ui) -> Response {
    let text_color = Color32::from_rgb(0xe8, 0xee, 0xf7);
    let galley = ui.painter().layout_no_wrap(tl!("Donate").to_owned(), crate::theme::semibold(16.0), text_color);
    let (padding, gap, heart_size) = (22.0, 8.0, 20.0);
    let width = (padding * 2.0 + galley.size().x + gap + heart_size).max(136.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 48.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), tl!("Donate")));
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let fill =
            if response.hovered() || response.is_pointer_button_down_on() { Color32::from_rgb(0x14, 0x1d, 0x33) } else { Color32::from_rgb(0x0d, 0x14, 0x24) };
        painter.rect_filled(rect, CornerRadius::same(24), fill);
        paint_gradient_ring(painter, rect);
        if response.has_focus() {
            painter.rect_stroke(rect.expand(3.0), CornerRadius::same(27), Stroke::new(2.0, Color32::WHITE), StrokeKind::Outside);
        }
        let content_width = galley.size().x + gap + heart_size;
        let content_left = rect.center().x - content_width / 2.0;
        let text_y = rect.center().y - galley.size().y / 2.0;
        let heart_center = pos2(content_left + galley.size().x + gap + heart_size / 2.0, rect.center().y);
        painter.galley(pos2(content_left, text_y), galley, text_color);
        // Respect an egui style that disables animation; the Android system setting is not read here.
        let animate = ui.style().animation_time > 0.0;
        let scale = if animate { heartbeat(ui.input(|i| i.time)) } else { 1.0 };
        paint_heart(ui, heart_center, heart_size * scale);
        if animate {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
        }
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heartbeat_is_periodic_and_subtle() {
        assert!((heartbeat(0.14) - 1.10).abs() < 0.002);
        assert!((heartbeat(0.42) - 1.07).abs() < 0.002);
        assert!((heartbeat(0.14) - heartbeat(1.54)).abs() < 0.0001);
        for i in 0..140 {
            let scale = heartbeat(i as f64 / 100.0);
            assert!((1.0..=1.101).contains(&scale));
        }
    }

    #[test]
    fn embedded_heart_svg_rasterizes_with_gradient_and_a_complete_center() {
        let bytes = include_bytes!("../../../assets/icons/donate-gradient-heart.svg");
        let image = egui_extras::image::load_svg_bytes_with_size(
            bytes,
            egui::load::SizeHint::Size { width: 64, height: 64, maintain_aspect_ratio: true },
            &Default::default(),
        ).expect("donation heart SVG should render");
        let pixel = |x: usize, y: usize| image.pixels[y * image.size[0] + x];
        assert_eq!(pixel(0, 0).a(), 0, "outside the heart is transparent");
        assert!(pixel(32, 32).a() > 240, "the center of the heart is filled");
        assert!(pixel(32, 45).a() > 240, "the lower heart is filled");
        assert_ne!(pixel(32, 32), pixel(32, 45), "heart uses a vertical gradient");
    }

    #[test]
    fn gradient_ring_has_both_endpoint_colors() {
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(320.0, 240.0))), ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| {
            let _ = button(ui);
        });
        let meshes: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Mesh(mesh) => Some(mesh),
                _ => None,
            })
            .collect();
        assert!(!meshes.is_empty(), "gradient ring mesh was drawn");
        let ring = meshes[0];
        assert!(ring.vertices.iter().any(|v| v.color == Color32::from_rgb(0x38, 0xbd, 0xf8)));
        assert!(ring.vertices.iter().any(|v| v.color == Color32::from_rgb(0x63, 0x66, 0xf1)));
        output.textures_delta.clear();
    }
}

// --- The donation dialog ---------------------------------------------------------------------------------------------
//
// Opened from the phone's top bar and from Phone Settings: the addresses a donation can go to, each with a copy
// button, and the status of the last copy.


/// Each donation entry is independent, so more networks or addresses can be added later.
struct DonationAddress {
    label: &'static str,
    network: &'static str,
    address: &'static str,
}

const DONATION_ADDRESSES: &[DonationAddress] = &[
    DonationAddress {
        label: "Gram (TON)",
        network: "TON network",
        address: "UQDivGkSK4EpCBz3Vzs2fDqH8P4Kz2jr9XugYpeqzPrHaHUP",
    },
    DonationAddress {
        label: "Tron (TRX)",
        network: "TRON network",
        address: "TCT4KvunT4vuSZrk9cqQCASj1uff4zpiJV",
    },
    DonationAddress {
        label: "Ethereum (ETH)",
        network: "Ethereum network",
        address: "0x272c9eE3b77da2619cA374f771E867268021c756",
    },
];

fn is_set(ctx: &egui::Context, id: egui::Id) -> bool {
    ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false)
}

fn set_flag(ctx: &egui::Context, id: egui::Id, on: bool) {
    ctx.data_mut(|d| d.insert_temp(id, on));
}

/// The phone's normal touch target.
const TOUCH: f32 = 44.0;

pub(crate) fn donate_open_id() -> egui::Id {
    egui::Id::unique("phone-donate-open")
}

pub(crate) fn donate_status_id() -> egui::Id {
    egui::Id::unique("phone-donate-copy-status")
}

/// Copy the exact address, never the visually wrapped representation: egui's clipboard, which the platform host
/// forwards to the system's.
fn copy_donation_address(_app: &PhotocraftApp, ctx: &egui::Context, address: &str) -> Result<(), String> {
    ctx.copy_text(address.to_owned());
    Ok(())
}

/// The copy icon stays fixed beside the scrolling address and has a full-size touch target.
fn donate_copy_button(ui: &mut egui::Ui, entry: &DonationAddress) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(TOUCH, TOUCH), Sense::click());
    let accessible_label = format!("{}: {}", tl!("Copy address"), entry.label);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &accessible_label));
    if response.hovered() || response.is_pointer_button_down_on() {
        ui.painter().rect_filled(rect.shrink(4.0), egui::CornerRadius::same(8), egui::Color32::from_rgb(25, 34, 52));
    }
    if response.has_focus() {
        ui.painter().rect_stroke(rect.shrink(2.0), egui::CornerRadius::same(8), Stroke::new(1.0, egui::Color32::WHITE), egui::StrokeKind::Inside);
    }
    // Two overlapping outlines are the familiar copy symbol. They never change on copy.
    let c = rect.center();
    let stroke = Stroke::new(1.7, egui::Color32::from_rgb(125, 211, 252));
    let back = egui::Rect::from_min_size(c + vec2(-8.0, -9.0), vec2(12.0, 14.0));
    let front = egui::Rect::from_min_size(c + vec2(-4.0, -5.0), vec2(12.0, 14.0));
    ui.painter().rect_stroke(back, egui::CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
    ui.painter().rect_filled(front, egui::CornerRadius::same(2), egui::Color32::from_rgb(8, 11, 18));
    ui.painter().rect_stroke(front, egui::CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
    response
}

/// Blue-to-purple header strip, with a compact network badge on small screens.
fn donate_card_header(ui: &mut egui::Ui, entry: &DonationAddress) {
    let width = ui.available_width().max(80.0);
    let narrow = width < 220.0;
    let height = if narrow { 63.0 } else { 38.0 };
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let mut gradient = egui::Mesh::default();
    let left = egui::Color32::from_rgb(18, 38, 55);
    let right = egui::Color32::from_rgb(35, 26, 52);
    // A convex rounded outline avoids square gradient corners over the rounded card.
    let radius = 12.0_f32.min(rect.width() * 0.5).min(rect.height() * 0.5);
    let color_at = |x: f32| left.lerp_to_gamma(right, ((x - rect.left()) / rect.width()).clamp(0.0, 1.0));
    gradient.colored_vertex(rect.center(), color_at(rect.center().x));
    let corners = [
        (rect.right_top() + vec2(-radius, radius), -std::f32::consts::FRAC_PI_2),
        (rect.right_bottom() + vec2(-radius, -radius), 0.0),
        (rect.left_bottom() + vec2(radius, -radius), std::f32::consts::FRAC_PI_2),
        (rect.left_top() + vec2(radius, radius), std::f32::consts::PI),
    ];
    const SEGMENTS: usize = 6;
    for (center, start) in corners {
        for i in 0..=SEGMENTS {
            let angle = start + std::f32::consts::FRAC_PI_2 * i as f32 / SEGMENTS as f32;
            let p = center + vec2(angle.cos(), angle.sin()) * radius;
            gradient.colored_vertex(p, color_at(p.x));
        }
    }
    let count = (corners.len() * (SEGMENTS + 1)) as u32;
    for i in 0..count { gradient.add_triangle(0, 1 + i, 1 + (i + 1) % count); }
    ui.painter().add(egui::Shape::mesh(gradient));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(8.0, 4.0))));
    let tag = |ui: &mut egui::Ui| {
        Frame::NONE
            .fill(egui::Color32::from_rgb(49, 23, 43))
            .corner_radius(egui::CornerRadius::same(99))
            .stroke(Stroke::new(1.0, egui::Color32::from_rgb(134, 49, 99)))
            .inner_margin(Margin::symmetric(9, 3))
            .show(ui, |ui| {
                ui.label(RichText::new(entry.network).size(11.5).color(egui::Color32::from_rgb(244, 114, 182)));
            });
    };
    if narrow {
        child.label(RichText::new(entry.label).font(theme::semibold(16.0)).color(egui::Color32::WHITE));
        tag(&mut child);
    } else {
        child.horizontal_centered(|ui| {
            ui.label(RichText::new(entry.label).font(theme::semibold(16.0)).color(egui::Color32::WHITE));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| tag(ui));
        });
    }
}

/// Horizontal finger drags must still work inside the vertically scrolling donation list.
#[derive(Clone, Default)]
struct DonateAddressDrag {
    viewport: Option<egui::Rect>,
    offset: f32,
    max_offset: f32,
    press: Option<egui::Pos2>,
    press_offset: f32,
    dragging: bool,
}

fn donate_address_line(ui: &mut egui::Ui, index: usize, width: f32, address: &str) {
    let ctx = ui.ctx().clone();
    let id = egui::Id::unique(("donate-address-drag", index));
    let mut drag = ctx.data(|d| d.get_temp::<DonateAddressDrag>(id)).unwrap_or_default();
    let (pressed, down, released, pos) = ui.input(|i| (
        i.pointer.button_pressed(egui::PointerButton::Primary),
        i.pointer.button_down(egui::PointerButton::Primary),
        i.pointer.button_released(egui::PointerButton::Primary),
        i.pointer.interact_pos(),
    ));
    if pressed {
        drag.press = pos.filter(|p| drag.viewport.is_some_and(|r| r.contains(*p)));
        drag.press_offset = drag.offset;
        drag.dragging = false;
    }
    if let (Some(start), Some(current)) = (drag.press, pos) {
        let delta = current - start;
        if !drag.dragging && delta.x.abs() > 6.0 && delta.x.abs() > delta.y.abs() {
            drag.dragging = true;
        } else if !drag.dragging && delta.y.abs() > 6.0 && delta.y.abs() > delta.x.abs() {
            drag.press = None; // let the parent list handle a vertical gesture
        }
    }
    let mut scroll = egui::ScrollArea::horizontal()
        .id_salt("donate-address")
        .max_width(width)
        .max_height(24.0)
        .min_scrolled_height(0.0)
        .auto_shrink([false, true])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
        .scroll_source(egui::scroll_area::ScrollSource::ALL);
    if let (true, Some(start), Some(current)) = (drag.dragging, drag.press, pos) {
        scroll = scroll.horizontal_scroll_offset((drag.press_offset - (current.x - start.x)).clamp(0.0, drag.max_offset));
    }
    let result = scroll.show(ui, |ui| {
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            let text = RichText::new(address).monospace().size(12.0).color(egui::Color32::from_rgb(56, 189, 248));
            ui.add(egui::Label::new(text).extend());
        });
    });
    drag.viewport = Some(result.inner_rect);
    drag.offset = result.state.clamped_offset().x;
    drag.max_offset = (result.content_size.x - result.inner_rect.width()).max(0.0);
    if released || (!down && !pressed) {
        drag.press = None;
        drag.dragging = false;
    }
    #[cfg(test)]
    ctx.data_mut(|d| d.insert_temp(
        egui::Id::unique(("test-donate-address-scroll", index)),
        (result.inner_rect, result.state.clamped_offset().x, result.content_size.x),
    ));
    ctx.data_mut(|d| d.insert_temp(id, drag));
}

pub(crate) fn donate_dialog(app: &mut PhotocraftApp, ctx: &egui::Context) {
    if !is_set(ctx, donate_open_id()) {
        return;
    }
    let mut close = false;
    let mut copied: Option<(usize, bool)> = None;
    let now = ctx.input(|i| i.time);
    let status = ctx.data(|d| d.get_temp::<(usize, bool, f64)>(donate_status_id()));
    let frame = Frame::NONE
        .fill(egui::Color32::from_rgb(17, 22, 35))
        .corner_radius(egui::CornerRadius::same(22))
        .stroke(Stroke::new(1.0, egui::Color32::from_rgb(100, 71, 159)))
        .inner_margin(Margin::same(16));
    let modal = egui::Modal::new(egui::Id::unique("phone-donate-dialog")).frame(frame).show(ctx, |ui| {
        let width = (ctx.content_rect().width() - 64.0).clamp(120.0, 340.0);
        ui.set_width(width);
        ui.horizontal(|ui| {
            Frame::NONE
                .fill(egui::Color32::from_rgb(15, 23, 42))
                .corner_radius(egui::CornerRadius::same(99))
                .stroke(Stroke::new(1.0, egui::Color32::from_rgb(100, 55, 145)))
                .inner_margin(Margin::symmetric(12, 6))
                .show(ui, |ui| {
                    ui.horizontal_centered(|ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(18.0, 20.0), Sense::hover());
                        let animate = ui.style().animation_time > 0.0;
                        let scale = if animate { crate::donate_button::heartbeat(now) } else { 1.0 };
                        crate::donate_button::paint_heart(ui, rect.center(), 16.0 * scale);
                        if animate { ctx.request_repaint_after(std::time::Duration::from_millis(50)); }
                        ui.label(RichText::new(tl!("Donate")).font(theme::semibold(16.0)).color(egui::Color32::WHITE));
                    });
                });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let close_icon = IconButton::new(IconId::new("x")).label(tl!("Close").to_owned()).tooltip(tl!("Close").to_owned());
                if close_icon.show(ui).clicked() { close = true; }
            });
        });
        ui.add_space(6.0);
        ui.separator();
        ui.add_space(8.0);
        let _cards_scroll = egui::ScrollArea::vertical().id_salt("donate-cards").scroll_source(egui::scroll_area::ScrollSource::ALL).max_height((ctx.content_rect().height() - 140.0).max(90.0)).show(ui, |ui| {
            for (index, entry) in DONATION_ADDRESSES.iter().enumerate() {
                ui.push_id(index, |ui| {
                    Frame::NONE
                        .fill(egui::Color32::from_rgb(13, 18, 30))
                        .corner_radius(egui::CornerRadius::same(16))
                        .stroke(Stroke::new(1.0, egui::Color32::from_rgb(43, 57, 84)))
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            ui.set_width((width - 24.0).max(80.0));
                            donate_card_header(ui, entry);
                            ui.add_space(10.0);
                            ui.label(RichText::new(tl!("Wallet address")).size(11.0).color(egui::Color32::from_rgb(148, 163, 184)));
                            ui.add_space(4.0);
                            Frame::NONE
                                .fill(egui::Color32::from_rgb(8, 11, 18))
                                .corner_radius(egui::CornerRadius::same(8))
                                .stroke(Stroke::new(1.0, egui::Color32::from_rgb(33, 91, 116)))
                                .inner_margin(Margin::same(9))
                                .show(ui, |ui| {
                                    ui.set_width((width - 46.0).max(65.0));
                                    ui.allocate_ui_with_layout(vec2(ui.available_width(), TOUCH), Layout::left_to_right(Align::Center), |ui| {
                                        // Only the text scrolls: the copy icon remains visible at the right edge.
                                        let text_width = (ui.available_width() - TOUCH - ui.spacing().item_spacing.x).max(20.0);
                                        donate_address_line(ui, index, text_width, entry.address);
                                        if donate_copy_button(ui, entry).clicked() {
                                            copied = Some((index, copy_donation_address(app, ctx, entry.address).is_ok()));
                                        }
                                    });
                                });
                            let active_status = status.filter(|(which, _, until)| *which == index && now < *until);
                            if let Some((_, success, until)) = active_status {
                                ui.add_space(4.0);
                                let label = if success { tl!("Address copied") } else { tl!("Could not copy address") };
                                let color = if success { egui::Color32::from_rgb(134, 239, 172) } else { egui::Color32::from_rgb(252, 165, 165) };
                                ui.label(RichText::new(label).size(11.0).color(color));
                                ctx.request_repaint_after(std::time::Duration::from_secs_f64((until - now).max(0.0)));
                            }
                        });
                });
                ui.add_space(8.0);
            }
        });
        #[cfg(test)]
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("test-donate-cards-scroll"), (_cards_scroll.inner_rect, _cards_scroll.state.clamped_offset().y, _cards_scroll.content_size.y)));
    });
    if let Some((index, success)) = copied {
        ctx.data_mut(|d| d.insert_temp(donate_status_id(), (index, success, now + 1.8)));
        ctx.request_repaint();
    }
    if close || modal.should_close() {
        set_flag(ctx, donate_open_id(), false);
    }
}
