//! A piece of glass: backdrop, tint, rim, shadow and content that all follow one shape.
//!
//! The shape is five numbers in one property set. Springs run on those numbers inside the
//! compositor, and everything else is an expression of them, so no part can lag behind another.
use crate::effect::Effect;
use crate::gfx::Gfx;
use smooth_motion::{Animated, Spring};
use smooth_shapes::color::{Color, Palette};
use smooth_shapes::{rect, Rect};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Foundation::{IReference, PropertyValue, TimeSpan};
use windows::Graphics::Effects::IGraphicsEffectSource;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

pub fn ui_color(c: Color) -> windows::UI::Color {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    windows::UI::Color { A: q(c.a), R: q(c.r), G: q(c.g), B: q(c.b) }
}
pub fn single(v: f32) -> Result<IReference<f32>> {
    PropertyValue::CreateSingle(v)?.cast()
}
pub fn span(d: Duration) -> TimeSpan {
    TimeSpan { Duration: (d.as_nanos() / 100) as i64 }
}

/// How the glass is made; shared by all pieces on one screen.
#[derive(Clone)]
pub enum Backdrop {
    /// What is behind the window, blurred live by the compositor.
    Live,
    /// The wallpaper, blurred once. Placed at the origin of the overlay.
    Wallpaper(CompositionBrush),
    Solid,
}

/// Appearance values that affect every surface on a screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LookSpec {
    /// Already multiplied by the light/dark base; zero switches the shadow off.
    pub shadow_strength: f32,
    /// 1.0 is the original soft reach.
    pub shadow_softness: f32,
    /// 1.0 is the original blur for frosted wallpaper and live detail.
    pub blur: f32,
    /// Neutralizes backdrop and image colour.
    pub mono: bool,
    /// Native Liquid Glass intensity (0.0 – 2.0) when enabled; `None` when off.
    pub liquid: Option<f32>,
}
impl Default for LookSpec {
    fn default() -> Self {
        Self { shadow_strength: 1.0, shadow_softness: 1.0, blur: 1.0, mono: false, liquid: None }
    }
}

pub struct GlassStyle {
    pub backdrop: Backdrop,
    pub shadow: CompositionNineGridBrush,
    pub shadow_reach: f32,
    /// Blur of glass lying over other glass at blur strength 1.0.
    frost_reach: f32,
    /// Four directional bevel alpha masks `(top, bottom, left, right)` for live edge refraction.
    edge_masks: Option<[CompositionNineGridBrush; 4]>,
    liquid_rim: Option<CompositionNineGridBrush>,
    spec: LookSpec,
}

impl GlassStyle {
    pub fn new(gfx: &Rc<Gfx>, backdrop: Backdrop, scale: f32, spec: LookSpec) -> Result<GlassStyle> {
        let softness = if spec.shadow_softness.is_finite() { spec.shadow_softness.clamp(0.25, 2.0) } else { 1.0 };
        let strength = if spec.shadow_strength.is_finite() { spec.shadow_strength.clamp(0.0, 2.0) } else { 1.0 };
        let frost_reach = (34.0 * scale).round();
        let (reach, corner) = ((34.0 * scale * softness).round(), (22.0 * scale).round());
        let inset = reach + corner;
        let n = (inset * 2.0) as u32 + 2;
        let px = shadow_pixels(n, reach, corner, strength, spec.liquid);
        let layer = gfx.layer()?;
        layer.paint(n as f32, n as f32, 1.0, |p| p.raw(n, n, &px))?;
        layer.stretch()?;
        let nine = gfx.compositor.CreateNineGridBrush()?;
        nine.SetInsets(inset)?;
        nine.SetSource(layer.brush())?;
        let (edge_masks, liquid_rim) = if let Some(k) = spec.liquid {
            let bn = 96u32;
            let bi = 32.0f32;
            let make_mask = |dir: usize| -> Result<CompositionNineGridBrush> {
                let mpx = edge_mask_pixels(bn, bi, dir, k);
                let ml = gfx.layer()?;
                ml.paint(bn as f32, bn as f32, 1.0, |p| p.raw(bn, bn, &mpx))?;
                ml.stretch()?;
                let mn = gfx.compositor.CreateNineGridBrush()?;
                mn.SetInsets(bi)?;
                mn.SetSource(ml.brush())?;
                Ok(mn)
            };
            let masks = [make_mask(0)?, make_mask(1)?, make_mask(2)?, make_mask(3)?];

            let rpx = liquid_rim_pixels(bn, bi, k);
            let rl = gfx.layer()?;
            rl.paint(bn as f32, bn as f32, 1.0, |p| p.raw(bn, bn, &rpx))?;
            rl.stretch()?;
            let rnine = gfx.compositor.CreateNineGridBrush()?;
            rnine.SetInsets(bi)?;
            rnine.SetSource(rl.brush())?;
            (Some(masks), Some(rnine))
        } else {
            (None, None)
        };
        Ok(GlassStyle {
            backdrop,
            shadow: nine,
            shadow_reach: reach,
            frost_reach,
            edge_masks,
            liquid_rim,
            spec: LookSpec { shadow_strength: strength, shadow_softness: softness, ..spec },
        })
    }
}

fn bevel_curve(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - (1.0 - u * u).max(0.0).sqrt()
}

/// Squircle SDF distance & outward normal inside an `n x n` patch of corner radius `corner`.
fn patch_sdf(x: u32, y: u32, n: u32, corner: f32) -> (f32, f32, f32) {
    let half = n as f32 * 0.5;
    let edge = half;
    let rx = (x as f32 + 0.5 - half).abs();
    let ry = (y as f32 + 0.5 - half).abs();
    let qx = rx - (edge - corner);
    let qy = ry - (edge - corner);
    let (ox, oy) = (qx.max(0.0), qy.max(0.0));
    let len = ox.hypot(oy);
    let d = len + qx.max(qy).min(0.0) - corner;
    let (nx, ny) = if len > 1e-4 {
        (ox / len, oy / len)
    } else if qx > qy {
        (1.0, 0.0)
    } else {
        (0.0, 1.0)
    };
    let sx = if x as f32 + 0.5 < half { -1.0 } else { 1.0 };
    let sy = if y as f32 + 0.5 < half { -1.0 } else { 1.0 };
    (d, nx * sx, ny * sy)
}

/// Cardinal curved-bevel mask (`0: top, 1: bottom, 2: left, 3: right`) ported from `rust-glass`'s
/// `bevel(depth / inner_height)`: 1.0 along the edge shoulder, fading to 0 in the flat center (`BGRA`).
fn edge_mask_pixels(n: u32, corner: f32, dir: usize, intensity: f32) -> Vec<u8> {
    let mut out = Vec::with_capacity((n * n * 4) as usize);
    let inner_h = (18.0 * intensity.clamp(0.4, 1.6)).clamp(8.0, 28.0);
    for y in 0..n {
        for x in 0..n {
            let (d, nx, ny) = patch_sdf(x, y, n, corner);
            let a = if d <= 0.5 {
                let depth = (-d).max(0.0);
                let b = bevel_curve(depth / inner_h).powf(0.75);
                let w = match dir {
                    0 => (-ny).max(0.0),
                    1 => ny.max(0.0),
                    2 => (-nx).max(0.0),
                    _ => nx.max(0.0),
                };
                (b * w).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let v = (a * 255.0).round() as u8;
            out.extend_from_slice(&[v, v, v, v]);
        }
    }
    out
}

/// Crisp Apple `Material::REGULAR` optical rim ported from `rust-glass` (`glass.wgsl`):
/// soft specular highlight concentrated on top/bottom edges (`ny * ny`), subtle dark side depth (`nx * nx`),
/// and micro-chromatic corner catch. Premultiplied `BGRA`.
fn liquid_rim_pixels(n: u32, corner: f32, intensity: f32) -> Vec<u8> {
    let k = intensity.clamp(0.0, 2.0);
    let mut out = Vec::with_capacity((n * n * 4) as usize);
    let (lx, ly) = (-0.55f32, -0.835f32);
    for y in 0..n {
        for x in 0..n {
            let (d, nx, ny) = patch_sdf(x, y, n, corner);
            if d > 0.5 {
                out.extend_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            let depth = (-d).max(0.0);
            let facing = nx * lx + ny * ly;
            let near = facing.max(0.0);
            let far = (-facing).max(0.0);
            let line = (-(depth / 0.90).powi(2)).exp();
            let dir = (0.35 * near.powf(1.6) + far.powf(1.2)).min(1.0);
            // Concentrate bright glass rim along top/bottom (`ny * ny`), keeping left/right ends sleek.
            let level = ny * ny;
            let halo = (-depth / 2.7).exp() * (0.28 * level + 0.14 * dir);
            let a = ((level * (0.48 * line) + halo + 0.10 * line * dir) * (0.72 * k).clamp(0.0, 0.95)).clamp(0.0, 0.85);
            // Dark edge tint along left/right capsule shoulders (matches `rust-glass` `dark_edge` on sides).
            let side_dark = (nx * nx) * (-(depth / 1.4).powi(2)).exp() * 0.22 * k;
            // Subtle prism chromatic glint on curved corners.
            let glint = (nx * ny) * (-depth / 4.0).exp() * 0.20 * k;
            let r = ((1.0 + glint) * (1.0 - side_dark)).clamp(0.0, 1.0);
            let g = (1.0 * (1.0 - side_dark)).clamp(0.0, 1.0);
            let b = ((1.0 - glint) * (1.0 - side_dark)).clamp(0.0, 1.0);
            let pm = |ch: f32| (ch * (a + side_dark * 0.35).min(0.92) * 255.0).round().clamp(0.0, 255.0) as u8;
            out.extend_from_slice(&[pm(b), pm(g), pm(r), ((a + side_dark * 0.35).min(0.92) * 255.0).round().clamp(0.0, 255.0) as u8]);
        }
    }
    out
}

#[inline]
fn sample_bgra(bg: &[u8], bw: i32, bh: i32, fx: f32, fy: f32) -> [f32; 3] {
    let x = fx.clamp(0.0, (bw - 1) as f32);
    let y = fy.clamp(0.0, (bh - 1) as f32);
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let x1 = (x0 + 1).min(bw - 1);
    let y1 = (y0 + 1).min(bh - 1);
    let tx = x - x0 as f32;
    let ty = y - y0 as f32;
    let at = |xx: i32, yy: i32| -> [f32; 3] {
        let i = ((yy * bw + xx) * 4) as usize;
        [bg[i + 2] as f32 / 255.0, bg[i + 1] as f32 / 255.0, bg[i] as f32 / 255.0]
    };
    let c00 = at(x0, y0);
    let c10 = at(x1, y0);
    let c01 = at(x0, y1);
    let c11 = at(x1, y1);
    let mut rgb = [0.0f32; 3];
    for c in 0..3 {
        let a = c00[c] + (c10[c] - c00[c]) * tx;
        let b = c01[c] + (c11[c] - c01[c]) * tx;
        rgb[c] = a + (b - a) * ty;
    }
    rgb
}

#[inline]
fn tone_map(l: f32, lo: f32, hi: f32, slope: f32) -> f32 {
    let range = (hi - lo).max(0.001);
    if slope < range {
        lo + slope * l + (range - slope) * l * l
    } else {
        let r = slope / range;
        lo + slope * l / (1.0 + (r * r * r - 1.0) * l * l * l).powf(1.0 / 3.0)
    }
}

/// 1-to-1 port of `MasterKPG/rust-glass`'s `glass.wgsl` `shade()` function:
/// exact squircle SDF, radial `bevel()` + `outer` lens compression, R/G/B chromatic dispersion,
/// Apple luminance `tone()`, vibrance, `inner_ring()`, `dark_edge`, and directional `rim`.
fn shade_liquid_rect(
    bg: &[u8],
    bg_w: u32,
    bg_h: u32,
    box_x: i32,
    box_y: i32,
    w: u32,
    h: u32,
    radius: f32,
    intensity: f32,
    dark: bool,
) -> Vec<u8> {
    let k = intensity.clamp(0.0, 2.0);
    let mut out = vec![0u8; (w * h * 4) as usize];
    let (bw, bh) = (bg_w as i32, bg_h as i32);
    let (hw, hh) = (w as f32 * 0.5, h as f32 * 0.5);
    let rad = radius.min(hw).min(hh).max(1.0);
    let inner_amt = 24.0 * k;
    let inner_h = 20.0f32;
    let outer_amt = 3.5 * k;
    let outer_h = 4.5f32;
    let disp = 0.20 * k;
    let sat = 1.18 + 0.10 * k;
    let (lo, hi, slope) = if dark {
        (0.06 * k.min(1.3), (0.88 - 0.20 * k.min(1.2)).max(0.55), 0.92)
    } else {
        (0.14 * k.min(1.3), 0.992, 0.34)
    };

    for y in 0..h {
        let py = y as f32 + 0.5;
        let dy = py - hh;
        for x in 0..w {
            let px = x as f32 + 0.5;
            let dx = px - hw;
            let (rx, ry) = (dx.abs(), dy.abs());
            let qx = rx - (hw - rad);
            let qy = ry - (hh - rad);
            let (ox, oy) = (qx.max(0.0), qy.max(0.0));
            let len = ox.hypot(oy);
            let d = len + qx.max(qy).min(0.0) - rad;
            if d > 1.0 {
                continue;
            }
            let (nx0, ny0) = if len > 1e-4 {
                (ox / len, oy / len)
            } else if qx > qy {
                (1.0, 0.0)
            } else {
                (0.0, 1.0)
            };
            let nx = nx0 * dx.signum();
            let ny = ny0 * dy.signum();
            let depth = (-d).max(0.0);

            // Smooth `lens()` displacement along outward normal `n`
            let shift = outer_amt * bevel_curve(depth / outer_h) - inner_amt * bevel_curve(depth / inner_h).powf(0.85);
            let sx = box_x as f32 + px;
            let sy = box_y as f32 + py;
            let spread = (shift * disp).abs();
            let mut rgb = if spread > 0.25 {
                // 2-tap subpixel smoothing per channel so curved refraction never aliases.
                let sample_smooth = |s: f32, ch: usize| -> f32 {
                    let a = sample_bgra(bg, bw, bh, sx + nx * (s - 0.35), sy + ny * (s - 0.35))[ch];
                    let b = sample_bgra(bg, bw, bh, sx + nx * (s + 0.35), sy + ny * (s + 0.35))[ch];
                    0.5 * (a + b)
                };
                [sample_smooth(shift * (1.0 + disp), 0), sample_smooth(shift, 1), sample_smooth(shift * (1.0 - disp), 2)]
            } else {
                sample_bgra(bg, bw, bh, sx + nx * shift, sy + ny * shift)
            };

            // `tone()` + `vibrance()` (pure borderless liquid refraction, zero top/bottom/side outline)
            let lum = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
            let t = tone_map(lum, lo, hi, slope);
            for ch in &mut rgb {
                *ch = (t + (*ch - lum) * sat).clamp(0.0, 1.0);
            }

            let cov = (1.0 - d.max(0.0)).clamp(0.0, 1.0);
            let i = ((y * w + x) * 4) as usize;
            out[i] = (rgb[2] * cov * 255.0).round() as u8;
            out[i + 1] = (rgb[1] * cov * 255.0).round() as u8;
            out[i + 2] = (rgb[0] * cov * 255.0).round() as u8;
            out[i + 3] = (cov * 255.0).round() as u8;
        }
    }
    out
}

fn shadow_pixels(n: u32, reach: f32, corner: f32, strength: f32, liquid: Option<f32>) -> Vec<u8> {
    let half = n as f32 / 2.0;
    let edge = half - reach;
    let mut out = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n {
        for x in 0..n {
            let (px, py) = ((x as f32 + 0.5 - half).abs(), (y as f32 + 0.5 - half).abs());
            let (qx, qy) = (px - edge + corner, py - edge + corner);
            let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - corner;
            let a = if let Some(k) = liquid {
                // Liquid Glass dual outer depth shadow: 0 6px 6px rgba(0,0,0,0.2) + 0 0 20px rgba(0,0,0,0.1).
                let ambient = (1.0 - (d / reach).clamp(0.0, 1.0)).powi(2) * 0.14;
                let tight = (1.0 - (d / (reach * 0.25)).clamp(0.0, 1.0)).powi(2) * 0.22;
                ((ambient + tight) * strength * k.clamp(0.3, 1.5)).clamp(0.0, 1.0)
            } else {
                // A wide soft fall-off plus a tight contact shadow.
                let soft = (1.0 - (d / reach + 0.12).clamp(0.0, 1.0)).powi(3) * 0.62;
                let tight = (1.0 - (d / (reach * 0.22)).clamp(0.0, 1.0)).powi(2) * 0.30;
                ((soft + tight) * strength).clamp(0.0, 1.0)
            };
            out.extend_from_slice(&[0, 0, 0, (a * 255.0).round() as u8]);
        }
    }
    out
}

/// Where a piece of glass is, in physical pixels of its overlay. `ax`/`ay` say which point of it
/// stays put while it grows: `(0.5, 1.0)` is the middle of the bottom edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub rect: Rect,
    pub radius: f32,
}

pub struct Glass {
    gfx: Rc<Gfx>,
    pub root: ContainerVisual,
    props: CompositionPropertySet,
    backdrop: SpriteVisual,
    edges: [SpriteVisual; 4],
    tint: SpriteVisual,
    shine: SpriteVisual,
    shadow: SpriteVisual,
    rim: ShapeVisual,
    /// Clipped to the shape; its origin is the overlay's origin.
    pub content: ContainerVisual,
    /// Not clipped; its origin is the overlay's origin too.
    pub above: ContainerVisual,
    anchor: Cell<(f32, f32)>,
    values: RefCell<[Animated; 5]>,
    visible: Cell<bool>,
    pressed: Cell<bool>,
    lifted: Cell<f32>,
    fade_until: Cell<Option<Instant>>,
    /// Blurs what other glass of the same window shows underneath.
    frost: RefCell<Option<SpriteVisual>>,
    liquid_layer: RefCell<Option<crate::Layer>>,
    liquid_hash: Cell<u64>,
}

const NAMES: [&HSTRING; 5] = [h!("px"), h!("py"), h!("w"), h!("h"), h!("r")];

impl Glass {
    pub fn new(gfx: &Rc<Gfx>, overlay: (f32, f32)) -> Result<Glass> {
        let c = &gfx.compositor;
        let props = c.CreatePropertySet()?;
        for n in NAMES.iter().chain(&[h!("ax"), h!("ay")]) {
            props.InsertScalar(n, 0.0)?;
        }
        let expr = |e: &HSTRING| -> Result<ExpressionAnimation> {
            let x = c.CreateExpressionAnimationWithExpression(e)?;
            x.SetReferenceParameter(h!("g"), &props)?;
            Ok(x)
        };
        const POS: &str = "Vector2(g.px - g.w * g.ax, g.py - g.h * g.ay)";
        let pos2 = expr(&HSTRING::from(POS))?;
        let pos3 = expr(&HSTRING::from("Vector3(g.px - g.w * g.ax, g.py - g.h * g.ay, 0)"))?;
        let size = expr(h!("Vector2(g.w, g.h)"))?;
        let radius = expr(h!("Vector2(Min(g.r, g.h / 2), Min(g.r, g.h / 2))"))?;

        let geo = c.CreateRoundedRectangleGeometry()?;
        geo.StartAnimation(h!("Offset"), &pos2)?;
        geo.StartAnimation(h!("Size"), &size)?;
        geo.StartAnimation(h!("CornerRadius"), &radius)?;

        let root = c.CreateContainerVisual()?;
        let shadow = c.CreateSpriteVisual()?;
        let body = c.CreateContainerVisual()?;
        body.SetSize(Vector2 { X: overlay.0, Y: overlay.1 })?;
        body.SetClip(&c.CreateGeometricClipWithGeometry(&geo)?)?;
        let (backdrop, tint, shine) = (c.CreateSpriteVisual()?, c.CreateSpriteVisual()?, c.CreateSpriteVisual()?);
        let edges = [c.CreateSpriteVisual()?, c.CreateSpriteVisual()?, c.CreateSpriteVisual()?, c.CreateSpriteVisual()?];
        backdrop.StartAnimation(h!("Offset"), &pos3)?;
        backdrop.StartAnimation(h!("Size"), &size)?;
        body.Children()?.InsertAtTop(&backdrop)?;
        for v in edges.iter().chain([&tint, &shine]) {
            v.StartAnimation(h!("Offset"), &pos3)?;
            v.StartAnimation(h!("Size"), &size)?;
            body.Children()?.InsertAtTop(v)?;
        }
        for v in &edges {
            v.SetIsVisible(false)?;
        }
        shine.SetIsVisible(false)?;
        let content = c.CreateContainerVisual()?;
        body.Children()?.InsertAtTop(&content)?;
        let above = c.CreateContainerVisual()?;

        let rim = c.CreateShapeVisual()?;
        rim.SetSize(Vector2 { X: overlay.0, Y: overlay.1 })?;
        let line = c.CreateRoundedRectangleGeometry()?;
        line.StartAnimation(h!("Offset"), &expr(h!("Vector2(g.px - g.w * g.ax + 0.5, g.py - g.h * g.ay + 0.5)"))?)?;
        line.StartAnimation(h!("Size"), &expr(h!("Vector2(Max(g.w - 1, 0), Max(g.h - 1, 0))"))?)?;
        line.StartAnimation(h!("CornerRadius"), &expr(h!("Vector2(Min(g.r, g.h / 2) - 0.5, Min(g.r, g.h / 2) - 0.5)"))?)?;
        let shape = c.CreateSpriteShapeWithGeometry(&line)?;
        shape.SetStrokeThickness(1.0)?;
        rim.Shapes()?.Append(&shape)?;

        let kids = root.Children()?;
        kids.InsertAtTop(&shadow)?;
        kids.InsertAtTop(&body)?;
        kids.InsertAtTop(&rim)?;
        kids.InsertAtTop(&above)?;
        root.SetIsVisible(false)?;
        Ok(Glass {
            gfx: gfx.clone(),
            root,
            props,
            backdrop,
            edges,
            tint,
            shine,
            shadow,
            rim,
            content,
            above,
            anchor: Cell::new((0.0, 0.0)),
            values: RefCell::new([Animated::new(0.0); 5]),
            visible: Cell::new(false),
            pressed: Cell::new(false),
            lifted: Cell::new(0.0),
            fade_until: Cell::new(None),
            frost: RefCell::new(None),
            liquid_layer: RefCell::new(None),
            liquid_hash: Cell::new(0),
        })
    }

    /// For glass that lies on other glass. The live backdrop only knows what is behind the window, so
    /// without this the text underneath would shine through. Call it before `style`.
    pub fn over(&self) -> Result<()> {
        let v = self.gfx.compositor.CreateSpriteVisual()?;
        v.StartAnimation(h!("Offset"), &self.expr(h!("Vector3(g.px - g.w * g.ax, g.py - g.h * g.ay, 0)"))?)?;
        v.StartAnimation(h!("Size"), &self.expr(h!("Vector2(g.w, g.h)"))?)?;
        self.backdrop.Parent()?.Children()?.InsertAbove(&v, &self.backdrop)?;
        self.frost.replace(Some(v));
        Ok(())
    }
    /// A formula in which `g` is the shape.
    fn expr(&self, e: &HSTRING) -> Result<ExpressionAnimation> {
        let x = self.gfx.compositor.CreateExpressionAnimationWithExpression(e)?;
        x.SetReferenceParameter(h!("g"), &self.props)?;
        Ok(x)
    }

    pub fn current_radius(&self) -> f32 {
        self.values.borrow()[4].target()
    }
    /// Full `rust-glass` (`glass.wgsl`) optical shader rendered into `backdrop` from crisp live screen pixels:
    /// squircle SDF + radial edge lens compression + R/G/B chromatic dispersion + Apple tone curve + rim.
    pub fn paint_liquid_shader(
        &self,
        bg: &[u8],
        bg_w: u32,
        bg_h: u32,
        box_x: i32,
        box_y: i32,
        w: u32,
        h: u32,
        radius: f32,
        intensity: f32,
        dark: bool,
    ) -> Result<()> {
        if w == 0 || h == 0 || bg_w == 0 || bg_h == 0 || bg.len() < (bg_w * bg_h * 4) as usize {
            return Ok(());
        }
        // Fast FNV-1a dirty check over shape + sampled background pixels so static frames never re-upload or flicker.
        let mut hash: u64 = 0xcbf29ce484222325;
        let mix = |h: &mut u64, v: u64| {
            *h ^= v;
            *h = h.wrapping_mul(0x100000001b3);
        };
        mix(&mut hash, w as u64);
        mix(&mut hash, h as u64);
        mix(&mut hash, radius.to_bits() as u64);
        mix(&mut hash, intensity.to_bits() as u64);
        mix(&mut hash, dark as u64);
        let step_y = (h / 12).max(1) as i32;
        let step_x = (w / 16).max(1) as i32;
        for sy in (0..h as i32).step_by(step_y as usize) {
            let cy = (box_y + sy).clamp(0, bg_h as i32 - 1);
            for sx in (0..w as i32).step_by(step_x as usize) {
                let cx = (box_x + sx).clamp(0, bg_w as i32 - 1);
                let idx = ((cy * bg_w as i32 + cx) * 4) as usize;
                let word = u32::from_le_bytes([bg[idx], bg[idx + 1], bg[idx + 2], bg[idx + 3]]);
                mix(&mut hash, word as u64);
            }
        }
        if self.liquid_hash.get() == hash && self.liquid_layer.borrow().is_some() {
            return Ok(());
        }
        let px = shade_liquid_rect(bg, bg_w, bg_h, box_x, box_y, w, h, radius, intensity, dark);
        let mut slot = self.liquid_layer.borrow_mut();
        if let Some(layer) = slot.as_ref() {
            layer.paint(w as f32, h as f32, 1.0, |p| p.raw(w, h, &px))?;
            layer.stretch()?;
        } else {
            let layer = self.gfx.layer()?;
            layer.paint(w as f32, h as f32, 1.0, |p| p.raw(w, h, &px))?;
            layer.stretch()?;
            for e in &self.edges {
                e.SetIsVisible(false)?;
            }
            self.tint.SetIsVisible(false)?;
            self.shine.SetIsVisible(false)?;
            self.rim.SetIsVisible(false)?;
            self.backdrop.SetBrush(layer.brush())?;
            *slot = Some(layer);
        }
        self.liquid_hash.set(hash);
        Ok(())
    }

    pub fn style(&self, s: &GlassStyle, p: &Palette) -> Result<()> {
        *self.liquid_layer.borrow_mut() = None;
        self.liquid_hash.set(0);
        self.tint.SetIsVisible(true)?;
        let c = &self.gfx.compositor;
        match &s.backdrop {
            Backdrop::Live => {
                if let Ok(behind) = c.CreateHostBackdropBrush() {
                    // Raw blur washes colours out; put some life back. Monochrome keeps it neutral.
                    let src = CompositionEffectSourceParameter::Create(h!("behind"))?;
                    let intensity = s.spec.liquid.map(|v| v.clamp(0.0, 2.0));
                    let amount = if s.spec.mono {
                        0.0
                    } else if let Some(k) = intensity {
                        let base = if p.dark { 1.65 } else { 1.45 };
                        1.0 + (base - 1.0) * k.min(1.5)
                    } else {
                        let base = if p.dark { 1.55 } else { 1.35 };
                        // Below full blur, keep more of the detail instead of over-saturating it.
                        if s.spec.blur < 1.0 {
                            1.0 + (base - 1.0) * s.spec.blur.clamp(0.25, 1.0)
                        } else {
                            base
                        }
                    };
                    let source = src.cast::<IGraphicsEffectSource>()?;
                    let mut live_refract = false;
                    let brush = if let Some(k) = intensity {
                        live_refract = true;
                        let fx = Effect::liquid_tone_blur(source.clone(), k, p.dark);
                        c.CreateEffectFactory(&fx).and_then(|f| f.CreateBrush()).unwrap_or_else(|_| {
                            let sat = Effect::saturation(source, amount);
                            let crisp = Effect::blur(sat.cast::<IGraphicsEffectSource>().unwrap(), (0.45 * k).clamp(0.0, 1.2));
                            c.CreateEffectFactory(&crisp).unwrap().CreateBrush().unwrap()
                        })
                    } else {
                        let fx = if s.spec.blur > 1.0 {
                            let sat = Effect::saturation(source, amount);
                            Effect::blur(sat.cast::<IGraphicsEffectSource>()?, ((s.spec.blur - 1.0) * 12.0).min(18.0))
                        } else {
                            Effect::saturation(source, amount)
                        };
                        c.CreateEffectFactory(&fx)?.CreateBrush()?
                    };
                    brush.SetSourceParameter(h!("behind"), &behind)?;
                    self.backdrop.SetBrush(&brush)?;

                    if live_refract {
                        if let (Some(k), Some(masks)) = (intensity, &s.edge_masks) {
                            let v = self.values.borrow();
                            let cx = (v[2].target() * 0.5).max(40.0);
                            let cy = (v[3].target() * 0.5).max(20.0);
                            let sx = 1.0 + 0.05 * k;
                            let sy = 1.0 + 0.09 * k;
                            let shift = (18.0 * k).clamp(4.0, 34.0);
                            let deltas = [(0.0, shift), (0.0, -shift), (shift, 0.0), (-shift, 0.0)];
                            for (i, ((dx, dy), mask_brush)) in deltas.into_iter().zip(masks.iter()).enumerate() {
                                let esrc = CompositionEffectSourceParameter::Create(h!("behind"))?;
                                let efx = Effect::liquid_edge_bend(esrc.cast()?, sx, sy, cx, cy, dx, dy, k, p.dark);
                                if let (Ok(eb), Ok(mb)) = (c.CreateEffectFactory(&efx).and_then(|f| f.CreateBrush()), c.CreateMaskBrush()) {
                                    let _ = eb.SetSourceParameter(h!("behind"), &behind);
                                    let _ = mb.SetSource(&eb);
                                    let _ = mb.SetMask(mask_brush);
                                    self.edges[i].SetBrush(&mb)?;
                                    self.edges[i].SetIsVisible(true)?;
                                } else {
                                    self.edges[i].SetIsVisible(false)?;
                                }
                            }
                        }
                    } else {
                        for e in &self.edges {
                            e.SetIsVisible(false)?;
                        }
                    }
                } else {
                    for e in &self.edges {
                        e.SetIsVisible(false)?;
                    }
                    self.backdrop.SetBrush(&c.CreateColorBrushWithColor(ui_color(p.solid))?)?;
                }
            }
            Backdrop::Wallpaper(b) => {
                for e in &self.edges {
                    e.SetIsVisible(false)?;
                }
                if s.spec.mono {
                    let src = CompositionEffectSourceParameter::Create(h!("wall"))?;
                    let fx = Effect::saturation(src.cast::<IGraphicsEffectSource>()?, 0.0);
                    let brush = c.CreateEffectFactory(&fx)?.CreateBrush()?;
                    brush.SetSourceParameter(h!("wall"), b)?;
                    self.backdrop.SetBrush(&brush)?;
                } else {
                    self.backdrop.SetBrush(b)?;
                }
            }
            Backdrop::Solid => {
                for e in &self.edges {
                    e.SetIsVisible(false)?;
                }
                self.backdrop.SetBrush(&c.CreateColorBrushWithColor(ui_color(p.solid))?)?;
            }
        }
        if let Some(f) = &*self.frost.borrow() {
            let live = matches!(s.backdrop, Backdrop::Live);
            if live {
                let src = CompositionEffectSourceParameter::Create(h!("below"))?;
                let fx = if let Some(k) = s.spec.liquid {
                    Effect::liquid_tone_blur(src.cast::<IGraphicsEffectSource>()?, k, p.dark)
                } else {
                    let sigma = s.frost_reach * 0.6 * s.spec.blur.clamp(0.25, 2.0);
                    Effect::blur(src.cast::<IGraphicsEffectSource>()?, sigma)
                };
                let brush = c.CreateEffectFactory(&fx)?.CreateBrush()?;
                brush.SetSourceParameter(h!("below"), &c.CreateBackdropBrush()?)?;
                f.SetBrush(&brush)?;
            }
            f.SetIsVisible(live)?;
        }
        // The wallpaper is drawn as if the sprite were the whole screen.
        let expr = |e: &HSTRING| self.expr(e);
        if let Backdrop::Wallpaper(_) = s.backdrop {
            self.backdrop.StopAnimation(h!("Offset"))?;
            self.backdrop.StopAnimation(h!("Size"))?;
            self.backdrop.SetOffset(Vector3::default())?;
            self.backdrop.SetSize(self.rim.Size()?)?;
        } else {
            self.backdrop.StartAnimation(h!("Offset"), &expr(h!("Vector3(g.px - g.w * g.ax, g.py - g.h * g.ay, 0)"))?)?;
            self.backdrop.StartAnimation(h!("Size"), &expr(h!("Vector2(g.w, g.h)"))?)?;
        }
        let tint = c.CreateLinearGradientBrush()?;
        tint.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
        tint.SetEndPoint(Vector2 { X: if s.spec.liquid.is_some() { 1.0 } else { 0.0 }, Y: 1.0 })?;
        if let Some(k) = s.spec.liquid {
            let (top, bot) = if p.dark {
                (Color::WHITE.alpha((0.08 * k).clamp(0.0, 0.25)), p.tint.1.alpha((0.14 * k).clamp(0.0, 0.35)))
            } else {
                // Keep Apple's crystal-clear backdrop brightness with a very delicate luminous sheen.
                (Color::WHITE.alpha((0.16 * k).clamp(0.0, 0.35)), Color::WHITE.alpha((0.06 * k).clamp(0.0, 0.20)))
            };
            tint.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(0.0, ui_color(top))?)?;
            tint.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(1.0, ui_color(bot))?)?;
        } else {
            tint.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(0.0, ui_color(p.tint.0))?)?;
            tint.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(1.0, ui_color(p.tint.1))?)?;
        }
        self.tint.SetBrush(&tint)?;

        if let Some(rim_brush) = &s.liquid_rim {
            self.shine.SetBrush(rim_brush)?;
            self.shine.SetIsVisible(true)?;
            self.rim.SetIsVisible(false)?;
        } else {
            self.shine.SetIsVisible(false)?;
            self.rim.SetIsVisible(true)?;
            let rim = c.CreateLinearGradientBrush()?;
            rim.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
            rim.SetEndPoint(Vector2 { X: 0.0, Y: 1.0 })?;
            let stroke = self.rim.Shapes()?.GetAt(0)?.cast::<CompositionSpriteShape>()?;
            rim.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(0.0, ui_color(p.rim))?)?;
            rim.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(1.0, ui_color(p.rim.alpha(p.rim.a * 0.3)))?)?;
            stroke.SetStrokeThickness(1.0)?;
            stroke.SetStrokeBrush(&rim)?;
        }

        let shadow = s.spec.shadow_strength > 0.0;
        self.shadow.SetIsVisible(shadow)?;
        if !shadow {
            self.shadow.StopAnimation(h!("Offset"))?;
            self.shadow.StopAnimation(h!("Size"))?;
        }
        self.shadow.SetBrush(&s.shadow)?;
        if shadow {
            let r = s.shadow_reach;
            self.shadow.StartAnimation(h!("Offset"), &expr(&HSTRING::from(format!("Vector3(g.px - g.w * g.ax - {r}, g.py - g.h * g.ay - {r} + {}, 0)", (r * 0.18).round())))?)?;
            self.shadow.StartAnimation(h!("Size"), &expr(&HSTRING::from(format!("Vector2(g.w + {}, g.h + {})", r * 2.0, r * 2.0)))?)?;
        }
        Ok(())
    }

    pub fn resize_overlay(&self, w: f32, h: f32) -> Result<()> {
        let s = Vector2 { X: w, Y: h };
        self.rim.SetSize(s)?;
        self.content.Parent()?.cast::<Visual>()?.SetSize(s)
    }

    /// Tie content of size `w`×`h` to the resting point: while the glass grows from its bottom
    /// edge the content stays on that edge and is only uncovered.
    pub fn pin(&self, v: &ContainerVisual, w: f32, h: f32) -> Result<()> {
        v.SetSize(Vector2 { X: w, Y: h })?;
        let x = self.gfx.compositor.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("Vector3(g.px - {w} * g.ax, g.py - {h} * g.ay, 0)")))?;
        x.SetReferenceParameter(h!("g"), &self.props)?;
        v.StartAnimation(h!("Offset"), &x)
    }

    fn numbers(&self, s: Shape) -> [f32; 5] {
        let (ax, ay) = self.anchor.get();
        [s.rect.x + s.rect.w * ax, s.rect.y + s.rect.h * ay, s.rect.w, s.rect.h, s.radius]
    }

    /// Change the resting point without moving anything.
    pub fn set_anchor(&self, ax: f32, ay: f32) -> Result<()> {
        if self.anchor.get() == (ax, ay) {
            return Ok(());
        }
        let now = Instant::now();
        let shape = self.shape(now);
        self.anchor.set((ax, ay));
        self.props.InsertScalar(h!("ax"), ax)?;
        self.props.InsertScalar(h!("ay"), ay)?;
        self.move_to(shape, None)
    }

    /// Head for a shape. `None` jumps there.
    pub fn move_to(&self, s: Shape, spring: Option<Spring>) -> Result<()> {
        let now = Instant::now();
        let target = self.numbers(s);
        let mut vals = self.values.borrow_mut();
        for (i, a) in vals.iter_mut().enumerate() {
            if a.target() == target[i] && (spring.is_some() || a.settled(now)) {
                continue;
            }
            drive(&self.gfx.compositor, &self.props, NAMES[i], a, target[i], spring, now)?;
        }
        Ok(())
    }
    /// Where it is on screen right now.
    pub fn shape(&self, now: Instant) -> Shape {
        let v = self.values.borrow();
        let [px, py, w, h, r] = [0, 1, 2, 3, 4].map(|i| v[i].value(now));
        let (ax, ay) = self.anchor.get();
        Shape { rect: rect(px - w * ax, py - h * ay, w, h), radius: r }
    }
    pub fn target(&self) -> Shape {
        let v = self.values.borrow();
        let [px, py, w, h, r] = [0, 1, 2, 3, 4].map(|i| v[i].target());
        let (ax, ay) = self.anchor.get();
        Shape { rect: rect(px - w * ax, py - h * ay, w, h), radius: r }
    }
    /// How long until nothing of it is more than a pixel from where it belongs.
    pub fn left(&self, now: Instant) -> Duration {
        self.values.borrow().iter().map(|v| v.left(now, 1.0)).max().unwrap_or_default()
    }
    pub fn settled(&self, now: Instant) -> bool {
        self.values.borrow().iter().all(|v| v.settled(now))
    }
    pub fn visible(&self) -> bool {
        self.visible.get()
    }
    pub fn show(&self) -> Result<()> {
        self.visible.set(true);
        self.fade_until.set(None);
        self.root.SetIsVisible(true)?;
        fade(&self.root, None, 1.0, Duration::ZERO, Duration::ZERO)?;
        scale(&self.root, None, 1.0, None, Duration::ZERO)
    }
    pub fn hide(&self) -> Result<()> {
        self.visible.set(false);
        self.fade_until.set(None);
        self.root.SetIsVisible(false)
    }
    /// Give way a little under the finger.
    pub fn press(&self, down: bool, on: Option<Spring>) -> Result<()> {
        if self.pressed.replace(down) == down {
            return Ok(());
        }
        let r = self.target().rect;
        self.root.SetCenterPoint(Vector3 { X: r.cx(), Y: r.cy(), Z: 0.0 })?;
        scale(&self.root, None, if down { 0.955 } else { 1.0 }, on, Duration::ZERO)
    }
    /// Rise towards the pointer by `dy` pixels; 0 to lie down again.
    pub fn lift(&self, dy: f32, on: Option<Spring>) -> Result<()> {
        if self.lifted.replace(dy) == dy {
            return Ok(());
        }
        go(&self.root, h!("Offset.Y"), None, dy, on, Duration::ZERO)
    }
    /// The point that stays while the glass grows, for expressions about it.
    pub(crate) fn rest(&self, v: &Visual) -> Result<()> {
        let x = self.gfx.compositor.CreateExpressionAnimationWithExpression(h!("Vector3(g.px, g.py, 0)"))?;
        x.SetReferenceParameter(h!("g"), &self.props)?;
        v.StartAnimation(h!("CenterPoint"), &x)
    }
    pub fn anchor(&self) -> (f32, f32) {
        self.anchor.get()
    }
    /// Fade and scale in from the point nearest its owner.
    pub fn pop_in(&self, from: (f32, f32), time: Duration) -> Result<()> {
        self.show()?;
        if time.is_zero() {
            return Ok(());
        }
        self.root.SetCenterPoint(Vector3 { X: from.0, Y: from.1, Z: 0.0 })?;
        fade(&self.root, Some(0.0), 1.0, time, Duration::ZERO)?;
        zoom(&self.root, Some(0.93), 1.0, time)
    }
    pub fn pop_out(&self, time: Duration) -> Result<()> {
        if time.is_zero() || !self.visible() {
            return self.hide();
        }
        self.visible.set(false);
        self.fade_until.set(Some(Instant::now() + time));
        fade(&self.root, None, 0.0, time, Duration::ZERO)?;
        zoom(&self.root, None, 0.96, time)
    }
    /// On its way out, but still to be seen.
    pub fn leaving(&self) -> bool {
        self.fade_until.get().is_some()
    }
    /// Finish a `pop_out`. Returns when to call again.
    pub fn tick(&self, now: Instant) -> Result<Option<Instant>> {
        match self.fade_until.get() {
            Some(t) if now >= t => self.hide().map(|_| None),
            other => Ok(other),
        }
    }
}

/// Run one number on a spring in the compositor, starting from where it is and how fast it moves.
pub fn drive(c: &Compositor, props: &CompositionPropertySet, name: &HSTRING, a: &mut Animated, target: f32, spring: Option<Spring>, now: Instant) -> Result<()> {
    let from = a.value(now);
    let v = a.go(now, target, spring);
    match spring {
        Some(s) if !a.settled(now) => {
            let x = c.CreateSpringScalarAnimation()?;
            x.SetDampingRatio(s.zeta)?;
            x.SetPeriod(span(s.period()))?;
            x.SetInitialValue(&single(from)?)?;
            x.SetInitialVelocity(v)?;
            x.SetFinalValue(&single(target)?)?;
            props.StartAnimation(name, &x)
        }
        _ => {
            props.InsertScalar(name, target)?;
            put(props, name, target)
        }
    }
}

pub fn fade(v: &impl Interface, from: Option<f32>, to: f32, time: Duration, delay: Duration) -> Result<()> {
    let v: Visual = v.cast()?;
    if time.is_zero() {
        v.SetOpacity(to)?;
        return put(&v, h!("Opacity"), to);
    }
    let c = v.Compositor()?;
    let a = c.CreateScalarKeyFrameAnimation()?;
    if let Some(f) = from {
        a.InsertKeyFrame(0.0, f)?;
    }
    a.InsertKeyFrameWithEasingFunction(1.0, to, &ease(&c)?)?;
    a.SetDuration(span(time))?;
    if !delay.is_zero() {
        a.SetDelayTime(span(delay))?;
        a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
    }
    v.StartAnimation(h!("Opacity"), &a)
}

/// Both sides of a visual's size, each animated on its own: other movements touch only one of them.
const SIDES: [&HSTRING; 2] = [h!("Scale.X"), h!("Scale.Y")];

pub fn zoom(v: &impl Interface, from: Option<f32>, to: f32, time: Duration) -> Result<()> {
    let v: Visual = v.cast()?;
    let c = v.Compositor()?;
    let a = c.CreateScalarKeyFrameAnimation()?;
    if let Some(f) = from {
        a.InsertKeyFrame(0.0, f)?;
    }
    a.InsertKeyFrameWithEasingFunction(1.0, to, &ease(&c)?)?;
    a.SetDuration(span(time.max(Duration::from_millis(1))))?;
    SIDES.iter().try_for_each(|n| v.StartAnimation(n, &a))
}

/// Set one number of something that may be moving, at once. An animation surely takes the place of
/// the one before. A value set after stopping that one can get lost, because the compositor skips
/// what it believes to be there already and does not know where the animation has got to.
pub fn put(o: &impl Interface, name: &HSTRING, v: f32) -> Result<()> {
    let o: CompositionObject = o.cast()?;
    let a = o.Compositor()?.CreateScalarKeyFrameAnimation()?;
    a.InsertKeyFrame(0.0, v)?;
    a.InsertKeyFrame(1.0, v)?;
    a.SetDuration(span(Duration::from_millis(1)))?;
    o.StartAnimation(name, &a)
}

/// Send one number of something to a value: on a spring that starts from where it is, as fast as it
/// moves, or from `from`; without a spring at once. It sets out `after` a while.
pub fn go(o: &impl Interface, name: &HSTRING, from: Option<f32>, to: f32, on: Option<Spring>, after: Duration) -> Result<()> {
    let o: CompositionObject = o.cast()?;
    let c = o.Compositor()?;
    // A spring without a way to go would not even start, and leave everything as it is.
    let Some(s) = on.filter(|_| from != Some(to)) else {
        return put(&o, name, to);
    };
    let a = c.CreateSpringScalarAnimation()?;
    a.SetDampingRatio(s.zeta)?;
    a.SetPeriod(span(s.period()))?;
    a.SetFinalValue(&single(to)?)?;
    if let Some(f) = from {
        a.SetInitialValue(&single(f)?)?;
    }
    if !after.is_zero() {
        a.SetDelayTime(span(after))?;
        a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
    }
    o.StartAnimation(name, &a)
}
pub fn scale(v: &impl Interface, from: Option<f32>, to: f32, on: Option<Spring>, after: Duration) -> Result<()> {
    SIDES.iter().try_for_each(|n| go(v, n, from, to, on, after))
}

/// Quick start, long soft landing.
pub fn ease(c: &Compositor) -> Result<CubicBezierEasingFunction> {
    c.CreateCubicBezierEasingFunction(Vector2 { X: 0.16, Y: 1.0 }, Vector2 { X: 0.3, Y: 1.0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_shadow_shape_and_alpha_are_unchanged_and_can_turn_off() {
        let (reach, corner) = (34.0, 22.0);
        let n = ((reach + corner) * 2.0) as u32 + 2;
        let on = shadow_pixels(n, reach, corner, 1.0, None);
        assert!(on.chunks_exact(4).any(|p| p[3] > 0));
        let center = ((n / 2) * n + n / 2) as usize * 4;
        assert!(on[center + 3] > 0);
        let off = shadow_pixels(n, reach, corner, 0.0, None);
        assert!(off.chunks_exact(4).all(|p| p[3] == 0));
        let soft = shadow_pixels(n, reach, corner, 0.5, None);
        let liq = shadow_pixels(n, reach, corner, 1.0, Some(1.0));
        assert!(liq.chunks_exact(4).any(|p| p[3] > 0));
        assert!(soft.chunks_exact(4).zip(on.chunks_exact(4)).all(|(a, b)| a[3] <= b[3]));
        assert_eq!(LookSpec::default(), LookSpec { shadow_strength: 1.0, shadow_softness: 1.0, blur: 1.0, mono: false, liquid: None });
    }

    #[test]
    fn liquid_bevel_and_rim_optics() {
        let (n, corner) = (96u32, 32.0f32);
        let b = bevel_curve(0.5);
        assert!(b > 0.0 && b < 1.0);
        let m = edge_mask_pixels(n, corner, 0, 1.0);
        let mid = ((n / 2) * n + (n / 2)) as usize * 4;
        // Center of cardinal bevel mask must be 0 (crystal clear interior).
        assert_eq!(m[mid + 3], 0);
        // Top bevel edge must have strong refraction mask alpha.
        let top = (n / 2) as usize * 4;
        assert!(m[top + 3] > 128);
        let r = liquid_rim_pixels(n, corner, 1.0);
        // Edge highlight has high alpha; center interior stays clear.
        assert!(r[(n + (n / 2)) as usize * 4 + 3] > r[mid + 3]);
    }

    #[test]
    fn liquid_shader_renders_refraction_and_rim() {
        let (bw, bh) = (120u32, 60u32);
        let mut bg = vec![0u8; (bw * bh * 4) as usize];
        for y in 0..bh {
            for x in 0..bw {
                let at = ((y * bw + x) * 4) as usize;
                bg[at] = if x > 60 { 240 } else { 20 };
                bg[at + 1] = if y > 30 { 200 } else { 40 };
                bg[at + 2] = 180;
                bg[at + 3] = 255;
            }
        }
        let px = shade_liquid_rect(&bg, bw, bh, 10, 8, 100, 44, 22.0, 1.0, true);
        assert_eq!(px.len(), (100 * 44 * 4) as usize);
        assert!(px.chunks_exact(4).any(|c| c[3] > 200));
    }
}
