//! The Home screen: the framework start page with PhotoDroid's recent files, links and drop hint, and the Home rule
//! the options bar's button, the rail's Home link and `window.home` share.
//!
//! **The phone gets the old layout** (§6.14 of `docs/phone-ui-rebuild.md`), which is not the desktop page: a page margin,
//! then the numbered badge and the app's name (`01  PhotoDroid`), a rule under them, the empty page's rounded card with
//! the picture glyph and the community pill under it, then the rail's links stacked. The desktop page's rail, its
//! `PhotoCraft` title without the badge, and its full-width flat empty state were what the new build showed instead of the
//! screen the README's screenshot has.

use craft::behavior::IconId;
use craft::ui::contract::{Bind, Pad, Scroll, ShowContainer as _};
use craft::ui::layout_components::Stack;
use craft::ui::runtime::env::Label;
use craft::ui::runtime::overlay::{self, OpenFilter};
use craft::ui::shell::{RecentFile, StartAction, StartLink, StartScreen};

use super::PhotocraftApp;

/// Recent files listed on the Home screen.
const HOME_RECENT: usize = 11;

/// The recent cards keep one size, as many to a row as fit (six on a desktop window), instead of growing to fill it:
/// a factor on the card thumbnail.
const HOME_CARD_ZOOM: f32 = 1.65;

/// The Home screen in the document area. The recent list is empty on the web, which has no paths to reopen, and with
/// Show Home Recent Files off.
pub(super) fn start_screen(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    if crate::phone::active(app, ui.ctx()) {
        phone_start_screen(app, ui);
        return;
    }
    let ctx = ui.ctx().clone();
    let show_recent = !cfg!(target_arch = "wasm32") && app.session.prefs().interface.show_home_recent_files;
    let recent = if show_recent { crate::home_recent_ui::recent_files(app, HOME_RECENT) } else { Vec::new() };
    let thumbs = crate::home_recent_ui::thumbnails(&ctx);
    // The source reads the app, so the page binds copies of the view and the sort and they are written back after.
    let (mut view, mut sort) = (app.ui.chrome.home_recent_view, app.ui.chrome.home_recent_sort);
    let links = links();
    let footer = footer_links();
    let actions = {
        let source = crate::home_recent_ui::source(app, &ctx);
        StartScreen::new(Bind::bound(&mut view), Bind::bound(&mut sort), &recent)
            .thumbnails(&thumbs, &source)
            .links(&links[..])
            .home_layout(Label::from(crate::native_menu::APP_NAME), &footer[..])
            .max_recent(HOME_RECENT)
            .card_zoom(HOME_CARD_ZOOM)
            .drop_hint(Label::from(tl!("Drop an image or PSD anywhere to open it.")))
            .show(ui)
            .actions
    };
    app.ui.chrome.home_recent_view = view;
    app.ui.chrome.home_recent_sort = sort;
    for action in actions {
        // The recent list's own actions and Open; New is the New Document dialog's, Show in Folder the platform's.
        if let StartAction::RevealRecent(path) = &action {
            reveal(app, path);
            continue;
        }
        if crate::home_recent_ui::act(app, &action) {
            continue;
        }
        if action == StartAction::New {
            crate::new_doc_ui::open(app);
        }
    }
    if !app.session.documents().is_empty()
        && !app.dialog_open()
        && !ctx.any_popup_open()
        && !overlay::any_open(&ctx, OpenFilter::Keys)
        && crate::window_keys::take_escape(&ctx)
    {
        app.ui.chrome.home = None;
    }
}

/// The phone's Home screen, which is the old layout's page and not the desktop one (§6.14): New file and Open side by
/// side, then `01  PhotoDroid` over a rule, then the empty page's rounded card with the picture glyph and the community
/// pill under it, then the links stacked. A page deeper than its room scrolls by a finger's drag — through
/// `phone_scroll`, which needs the content to be a real scroll region of the framework for the wheel it makes to reach.
pub(crate) fn phone_start_screen(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let paper = ui.max_rect();
    let ctx = ui.ctx().clone();
    let tokens = crate::theme::Tokens::get(&ctx);
    let recent = crate::home_recent_ui::recent_files(app, HOME_RECENT);
    // What this pass asked for, carried out once the page is drawn: a page drawn again in a measuring pass must not open
    // two files.
    let mut asked: Option<StartAction> = None;
    let mut telegram = false;
    let mut open_card = false;
    let mut url: Option<&'static str> = None;
    let mut recent_asked: Option<std::path::PathBuf> = None;
    // The page's own paper: the dock's surface, as the old layout's start screen had.
    ui.painter().rect_filled(paper, 0.0, tokens.dock);
    let mut body = |ui: &mut egui::Ui| {
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
        // New file and Open…: the old page's pair at the top, each half the width, the primary on the left, with the
        // words the old page used ("New file", not the desktop page's "New…").
        ui.horizontal(|ui| {
            let half = (ui.available_width() - 12.0) * 0.5;
            if page_button(ui, &tokens, tl!("New file"), half, true).clicked() {
                asked = Some(StartAction::New);
            }
            ui.add_space(12.0);
            if page_button(ui, &tokens, tl!("Open..."), half, false).clicked() {
                asked = Some(StartAction::Open);
            }
        });
        ui.add_space(20.0);
        // The old page's head: `01  PhotoDroid`, the numbered tab badge beside the app's name.
        ui.horizontal(|ui| {
            let (badge, _) = ui.allocate_exact_size(egui::vec2(30.0, 22.0), egui::Sense::hover());
            ui.painter().rect_filled(badge, 3.0, tokens.accent);
            ui.painter().text(badge.center(), egui::Align2::CENTER_CENTER, "01", crate::theme::semibold(11.0), egui::Color32::WHITE);
            ui.add_space(12.0);
            let wordmark = ui.painter().layout_no_wrap(tl!("PhotoDroid").into(), crate::theme::semibold(20.0), tokens.text);
            let (at, _) = ui.allocate_exact_size(wordmark.size(), egui::Sense::hover());
            ui.painter().galley(at.min, wordmark, tokens.text);
        });
        ui.add_space(16.0);
        // The rule under the head, as the old page had one.
        let (rule, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
        ui.painter().hline(rule.x_range(), rule.center().y, egui::Stroke::new(1.0, tokens.separator));
        ui.add_space(20.0);
        if recent.is_empty() {
            empty_page(ui, &tokens, &mut telegram, &mut open_card);
        } else {
            // The recent files, as the old page listed them: a row a finger can tap, its thumbnail beside it.
            for file in recent.iter() {
                if phone_recent_row(ui, &tokens, file).clicked() {
                    recent_asked = Some(file.path.clone());
                }
            }
        }
        ui.add_space(24.0);
        // The rail's links, stacked, as the old page showed them under the content. Home is not one of them on the page
        // Home itself is: a row that goes where the reader already is is a row that does nothing.
        if phone_link_row(ui, &tokens, tl!("Learn"), "sparkles").clicked() {
            url = Some(crate::links::TUTORIALS);
        }
        if phone_link_row(ui, &tokens, tl!("Website"), "link").clicked() {
            url = Some(crate::links::APP_PAGE);
        }
        if phone_link_row(ui, &tokens, tl!("Discord"), "message-square").clicked() {
            url = Some(crate::links::DISCORD);
        }
        ui.add_space(12.0);
    };
    // The page is a **real scroll region** of the framework, and that is what makes a swipe move it (§6.15). The
    // framework's regions move by a wheel, a thumb or an edge-band drag — never by a finger dragged over their content —
    // so `phone_scroll` turns the finger's drag into the wheel they do take. That wheel is delivered to the layer under
    // the pointer and split among the takers registered **last** pass; a page that is only drawn is no taker at all, so
    // the wheel it was handed went nowhere and the page sat still however far a finger moved. The region fills the body's
    // room, so it registers the same rect the chrome records as scrollable and the two agree on where a swipe counts.
    Stack::new().fill().scroll(Scroll::vertical()).pad(Pad::None).show(ui, |ui, _| body(ui));
    if telegram {
        crate::links::open(app, &ctx, crate::links::TELEGRAM);
    }
    if let Some(url) = url {
        crate::links::open(app, &ctx, url);
    }
    if let Some(path) = recent_asked {
        // The recent file's path goes to the opener, and nowhere near the log: `act` keeps it out of the diagnostic file.
        crate::home_recent_ui::act(app, &StartAction::OpenRecent(path));
    }
    if open_card {
        // The empty card asks for a file, as the old page's did: the same door Open takes.
        crate::home_recent_ui::act(app, &StartAction::Open);
    }
    // A command's ask (the page's own row, a recent file) runs here, after the page: the same door every other ask takes.
    // One arm, so both doors' return values end here rather than as a match of two shapes.
    if let Some(action) = asked {
        run_page_ask(app, &action);
    }
    // Escape leaves Home, as the desktop page's does.
    if !app.session.documents().is_empty()
        && !app.dialog_open()
        && !ctx.any_popup_open()
        && !overlay::any_open(&ctx, OpenFilter::Keys)
        && crate::window_keys::take_escape(&ctx)
    {
        app.ui.chrome.home = None;
    }
}

/// Runs the page's ask: `New` is the new-document dialog, and everything else (`Open`, `OpenRecent`) the door the desktop
/// page's rows take, so the phone and the desktop answer a row with one behaviour.
fn run_page_ask(app: &mut PhotocraftApp, action: &StartAction) {
    if matches!(action, StartAction::New) {
        crate::new_doc_ui::open(app);
    } else {
        crate::home_recent_ui::act(app, action);
    }
}

/// One of the phone page's two wide buttons: the primary fill on the left, a bordered field on the right, as the old
/// page drew New file and Open….
fn page_button(ui: &mut egui::Ui, tokens: &crate::theme::Tokens, label: &str, width: f32, primary: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 44.0), egui::Sense::click());
    let fill = if primary {
        if response.is_pointer_button_down_on() { tokens.pressed } else { tokens.primary_bg }
    } else if response.is_pointer_button_down_on() {
        tokens.pressed
    } else if response.hovered() {
        tokens.hover
    } else {
        egui::Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, tokens.radius, fill);
    if !primary {
        ui.painter().rect_stroke(rect, tokens.radius, egui::Stroke::new(1.0, tokens.field_border), egui::StrokeKind::Inside);
    }
    let ink = if primary { tokens.primary_text } else { tokens.text };
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, label, crate::theme::medium(14.0), ink);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// One row of the phone page's links: an icon and its word, the whole row a finger's target.
fn phone_link_row(ui: &mut egui::Ui, tokens: &crate::theme::Tokens, label: &str, icon: &'static str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 44.0), egui::Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, tokens.radius, tokens.hover);
    }
    let ink = if response.hovered() { tokens.text } else { tokens.text_dim };
    let glyph = egui::Rect::from_center_size(egui::pos2(rect.left() + 20.0, rect.center().y), egui::vec2(18.0, 18.0));
    crate::icons::paint(ui, glyph, icon, ink);
    ui.painter().text(egui::pos2(rect.left() + 44.0, rect.center().y), egui::Align2::LEFT_CENTER, label, crate::theme::medium(14.0), ink);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A recent file on the phone page: its picture's place and the file's name, the whole row a finger's target. The name
/// is the person's, shown where they can read it — a log never keeps it (`photocraft_doc::diag::redact_name`).
fn phone_recent_row(ui: &mut egui::Ui, tokens: &crate::theme::Tokens, file: &RecentFile) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 56.0), egui::Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, tokens.radius, tokens.hover);
    }
    let picture = egui::Rect::from_center_size(egui::pos2(rect.left() + 28.0, rect.center().y), egui::vec2(40.0, 40.0));
    ui.painter().rect_filled(picture, tokens.radius_sm, tokens.field);
    crate::icons::paint(ui, picture.shrink(10.0), "image", tokens.text_dim);
    let name = egui::pos2(rect.left() + 56.0, rect.center().y);
    ui.painter().text(name, egui::Align2::LEFT_CENTER, file.name.to_string(), crate::theme::medium(13.0), tokens.text);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The empty page: the old layout's rounded, inset card with the picture glyph, and the community pill under it.
fn empty_page(ui: &mut egui::Ui, tokens: &crate::theme::Tokens, telegram: &mut bool, open_card: &mut bool) {
    let (width, tall) = (ui.available_width(), ui.available_height().max(190.0));
    let (card, response) = ui.allocate_exact_size(egui::vec2(width, 300.0f32.min(tall)), egui::Sense::click());
    let card = card.shrink2(egui::vec2(2.0, 2.0));
    let ink = if response.hovered() { tokens.text_dim } else { tokens.text_faint };
    ui.painter().rect_filled(card, 8.0, if response.hovered() { tokens.hover } else { egui::Color32::TRANSPARENT });
    ui.painter().rect_stroke(card, 8.0, egui::Stroke::new(1.0, tokens.separator), egui::StrokeKind::Inside);
    crate::icons::paint(ui, egui::Rect::from_center_size(card.center(), egui::vec2(38.0, 38.0)), "image", ink);
    if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        *open_card = true;
    }
    ui.add_space(16.0);
    // Join us on Telegram: the old page's pill, centred under the card.
    ui.horizontal(|ui| {
        let pill = 230.0f32.min(ui.available_width());
        ui.add_space(((ui.available_width() - pill) * 0.5).max(0.0));
        if page_button(ui, tokens, tl!("Join us on Telegram"), pill, true).clicked() {
            *telegram = true;
        }
    });
}

/// Shows a recent file selected in the system file manager; a failure goes to the status line, as the other open
/// errors do. The start screen offers Show in Folder only where the platform can reveal a file.
fn reveal(app: &mut PhotocraftApp, path: &std::path::Path) {
    #[cfg(not(target_arch = "wasm32"))]
    if let Err(e) = craft::platform::open::reveal(path) {
        app.ui.status = e;
        app.ui.status_error = true;
    }
    #[cfg(target_arch = "wasm32")]
    let _ = (app, path);
}

/// The navigation of the Home rail: Home (the page shown, so selected), which leaves Home for the open documents, then
/// Learn.
fn links() -> [StartLink; 2] {
    [
        StartLink::command(tl!("Home"), Some(IconId::new("home")), "window.home").selected(true),
        StartLink::url(tl!("Learn"), Some(IconId::new("sparkles")), crate::links::TUTORIALS),
    ]
}

/// The community pages, at the bottom of the Home rail.
fn footer_links() -> [StartLink; 3] {
    [
        StartLink::url(tl!("Website"), Some(IconId::new("link")), crate::links::APP_PAGE),
        // A speech bubble and a chain link, as the rail showed before the framework move (#15449).
        StartLink::url(tl!("Discord"), Some(IconId::new("note")), crate::links::DISCORD),
        StartLink::url(tl!("GitHub"), Some(IconId::new("link_layers")), crate::links::GITHUB),
    ]
}

/// Shows Home over the open documents, or leaves it for them: the rule of the options bar's Home button, the Home
/// rail's Home link and `window.home`. With no document open it reveals Home over the empty workspace; the selected
/// Home rail link stays on Home.
pub(crate) fn toggle_home(app: &mut PhotocraftApp) {
    let documents = app.session.documents().len();
    if documents == 0 {
        app.ui.chrome.reveal_home(0);
        return;
    }
    let auto = app.session.prefs().general.auto_show_home_screen;
    let up = app.ui.chrome.shows_home(documents, auto);
    app.ui.chrome.home = if up { None } else { Some(documents) };
}

/// What owned Escape before or after the UI ran. Checking both prevents a closing popup or surrendering field from
/// handing the same press to Home.
pub(crate) fn home_escape_blocked(app: &PhotocraftApp, ctx: &egui::Context) -> bool {
    app.dialog_open()
        || ctx.any_popup_open()
        || ctx.text_edit_focused()
        || craft::ui::runtime::focus::keyboard_in_menu(ctx)
        || crate::screen_picker::busy(app)
        || crate::jobs_ui::foreground_save(app).is_some()
}

/// Takes only an unowned Home Escape, after dialogs, menus and text fields had their turn.
pub(crate) fn escape_home(app: &mut PhotocraftApp, ctx: &egui::Context, blocked_before: bool) -> bool {
    if blocked_before || home_escape_blocked(app, ctx) || !app.home_screen_up() || !crate::window_keys::take_escape(ctx) {
        return false;
    }
    app.ui.chrome.dismiss_home(app.session.documents().len());
    ctx.request_repaint();
    true
}

#[cfg(test)]
#[path = "start_screen/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../home_screen_escape_tests.rs"]
mod home_screen_escape_tests;
