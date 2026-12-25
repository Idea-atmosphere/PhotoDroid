//! The phone loupe's picture of the document, composited on the CPU.
//!
//! The loupe used to draw the GPU canvas's picture a second time, which did not work on a tester's phone. It now
//! composites the few document pixels under it itself and shows them as an ordinary egui texture, so it does not
//! depend on the GPU canvas at all.

use std::sync::{Arc, Mutex};

use craft::behavior::CanvasView;
use egui::{Color32, Context, Pos2, Rect, TextureHandle, TextureOptions, pos2};
use photocraft_compose::Buffer;
use photocraft_engine::display_color::CanvasDisplay;
use photocraft_geom::Rect as DRect;

use super::display::{canvas_display, display_doc_live, display_image};
use super::{Document, PhotocraftApp};

/// The most texels across the loupe's picture.
const MAX_SIDE: usize = 384;
/// Document regions up to this many pixels are composited in the pass that shows them; larger ones (a view zoomed far
/// out) go to a worker, and the loupe keeps the last picture meanwhile.
const SYNC_PIXELS: u64 = 640 * 640;

/// Where each texel of the picture lies in the document: texel `(i, j)` samples `origin + i * dx + j * dy`.
#[derive(Clone, Copy, PartialEq)]
struct Mapping {
    side: usize,
    origin: [f64; 2],
    dx: [f64; 2],
    dy: [f64; 2],
}

#[derive(Clone, Copy, PartialEq)]
struct Key {
    doc: usize,
    raw_key: u64,
    revision: u64,
    mapping: Mapping,
}

struct Picture {
    image: egui::ColorImage,
    /// The composite colour under the loupe's centre.
    centre: Option<[f32; 4]>,
}

#[derive(Default)]
struct State {
    asked: Option<Key>,
    shown: Option<Key>,
    ready: Option<Picture>,
    busy: bool,
    texture: Option<TextureHandle>,
    centre: Option<[f32; 4]>,
}

fn state(ctx: &Context) -> Arc<Mutex<State>> {
    let id = egui::Id::unique("photodroid-loupe-picture");
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Arc<Mutex<State>>>(id).clone())
}

/// Forgets the picture: the next loupe starts clean.
pub(super) fn clear(ctx: &Context) {
    let state = state(ctx);
    let mut s = state.lock().unwrap_or_else(|e| e.into_inner());
    s.asked = None;
    s.shown = None;
    s.ready = None;
    s.texture = None;
    s.centre = None;
}

/// Brings the picture of the screen square `sample` of document `idx`, seen through `view`, up to date and hands it to
/// the loupe.
pub(super) fn update(app: &mut PhotocraftApp, ctx: &Context, idx: usize, view: CanvasView, sample: Rect) {
    let Some(revision) = app.session.documents().get(idx).map(|st| st.revision) else { return };
    let (doc, raw_key) = display_doc_live(app, idx, None);
    let side = ((sample.width() * crate::virtual_mouse::MAGNIFY * ctx.pixels_per_point()).round() as usize).clamp(1, MAX_SIDE);
    let step = sample.width() / side as f32;
    let at = |p: Pos2| {
        let q = view.to_doc(p);
        [q.x, q.y]
    };
    let first = sample.min + egui::Vec2::splat(step / 2.0);
    let origin = at(first);
    let along = at(pos2(first.x + sample.width(), first.y));
    let down = at(pos2(first.x, first.y + sample.height()));
    let per = |to: [f64; 2]| [(to[0] - origin[0]) / side as f64, (to[1] - origin[1]) / side as f64];
    let mapping = Mapping { side, origin, dx: per(along), dy: per(down) };
    let key = Key { doc: Arc::as_ptr(&doc) as usize, raw_key, revision, mapping };

    let shared = state(ctx);
    let mut s = shared.lock().unwrap_or_else(|e| e.into_inner());
    if s.asked != Some(key) && !s.busy {
        s.asked = Some(key);
        let display = canvas_display(app, &doc, None).0;
        let region = region(&mapping, doc.bounds());
        if cfg!(target_arch = "wasm32") || u64::from(region.width()) * u64::from(region.height()) <= SYNC_PIXELS {
            s.ready = Some(composite(&doc, display.as_deref(), mapping, region));
            s.shown = Some(key);
        } else {
            s.busy = true;
            let worker = shared.clone();
            let worker_ctx = ctx.clone();
            let spawned = std::thread::Builder::new().name("loupe-picture".into()).spawn(move || {
                let picture = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| composite(&doc, display.as_deref(), mapping, region)));
                let mut s = worker.lock().unwrap_or_else(|e| e.into_inner());
                s.busy = false;
                s.shown = Some(key);
                s.ready = picture.ok();
                drop(s);
                worker_ctx.request_repaint();
            });
            if spawned.is_err() {
                s.busy = false;
                s.asked = None;
            }
        }
    }
    if let Some(picture) = s.ready.take() {
        s.centre = picture.centre;
        match s.texture.as_mut() {
            Some(texture) => texture.set(picture.image, TextureOptions::NEAREST),
            None => s.texture = Some(ctx.load_texture("loupe-picture", picture.image, TextureOptions::NEAREST)),
        }
    }
    crate::virtual_mouse::set_loupe_picture(ctx, s.texture.as_ref().map(TextureHandle::id));
    crate::virtual_mouse::set_loupe_marker_pixel(ctx, s.centre);
}

/// The document pixels the mapping's texels fall on.
fn region(m: &Mapping, bounds: DRect) -> DRect {
    let n = m.side.saturating_sub(1) as f64;
    let corner = |i: f64, j: f64| [m.origin[0] + i * m.dx[0] + j * m.dy[0], m.origin[1] + i * m.dx[1] + j * m.dy[1]];
    let corners = [corner(0.0, 0.0), corner(n, 0.0), corner(0.0, n), corner(n, n)];
    let low = |axis: usize| corners.iter().map(|c| c[axis]).fold(f64::INFINITY, f64::min).floor() as i32;
    let high = |axis: usize| (corners.iter().map(|c| c[axis]).fold(f64::NEG_INFINITY, f64::max).floor() as i32).saturating_add(1);
    DRect::new(low(0), low(1), high(0), high(1)).intersect(&bounds)
}

/// Composites `region` and picks each texel's nearest document pixel; texels off the document are transparent.
fn composite(doc: &Document, display: Option<&CanvasDisplay>, m: Mapping, region: DRect) -> Picture {
    let side = m.side as i32;
    let mut picked = Buffer::transparent(DRect::new(0, 0, side, side));
    if !region.is_empty() {
        let source = photocraft_compose::render(doc, region);
        for (j, row) in picked.px.chunks_mut(m.side).enumerate() {
            for (i, out) in row.iter_mut().enumerate() {
                let x = (m.origin[0] + i as f64 * m.dx[0] + j as f64 * m.dy[0]).floor() as i32;
                let y = (m.origin[1] + i as f64 * m.dx[1] + j as f64 * m.dy[1]).floor() as i32;
                if region.contains(x, y) {
                    *out = source.get(x, y);
                }
            }
        }
    }
    let centre = picked.px.get((m.side / 2) * m.side + m.side / 2).copied();
    let mut image = display_image(display, &picked);
    // Off the document the checkerboard drawn under the picture stays clear.
    for (texel, source) in image.pixels.iter_mut().zip(&picked.px) {
        if source[3] <= 0.0 {
            *texel = Color32::TRANSPARENT;
        }
    }
    Picture { image, centre }
}
