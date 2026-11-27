//! Rasterizes one frame of the ported sprite renderer (zomboid_engine::zombie::core::sprite_renderer) into RGBA, as
//! the original's GL does for UI sprites: each glDraw an axis-aligned quad, its texture sampled at the pixel centres
//! (nearest texel of the power-of-two TextureID its UVs refer to: UI quads are drawn 1:1, so nearest and linear
//! agree), times the vertex colour (ABGR), blended on black with the colour factors of the last glBlendFuncSeparate
//! entry (GL_ZERO, GL_ONE, GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA; GL_SRC_ALPHA/GL_ONE_MINUS_SRC_ALPHA before any) and
//! glEnable/glDisable(GL_BLEND). Every sprite of these frames has the TransparentStyle, whose setupState runs once, so
//! the entries decide the blending (zombie.core.SpriteRenderer.RingBuffer's render). Checked against the real game:
//! the Terms of Service frame (docs/COMPATIBILITY.md, `zomboid-ctl uidraw`). PLACEHOLDER for anything else the
//! renderer queues (rotated quads, stencils, other blend modes).
use std::collections::HashMap;

use zomboid_engine::zombie::core::sprite_renderer::GenericSpriteRenderState;
use zomboid_engine::zombie::core::textures::texture_draw::Type;

struct Image {
    rgba: Vec<u8>,
    w: usize,
    h: usize,
    whw: usize,
    hhw: usize,
    /// Sampled bilinear (GL_LINEAR, clamped at the edges) instead of nearest
    linear: bool,
}

/// The decoded texture files, by TextureID path (a missing file draws as transparent); a pack page
/// ("@pack@/<pack>/<page>") is read from `<root>/media/texturepacks/<pack>.pack`.
#[derive(Default)]
pub struct ImageCache {
    images: HashMap<String, Option<Image>>,
    root: std::path::PathBuf,
}

impl ImageCache {
    /// A cache whose pack pages come from the game folder `root`.
    pub fn with_root(root: &std::path::Path) -> ImageCache {
        ImageCache {
            images: HashMap::new(),
            root: root.to_path_buf(),
        }
    }

    /// Sets the pixels of a TextureID filled by glTexImage2D (VideoTexture.RenderFrame): `w x h` RGBA, its UVs 0..1
    /// over the whole image, sampled bilinear: RenderFrame asks for GL_NEAREST, but the real menu (1280x720, the
    /// 1920x1080 video) matches bilinear within 1 level and not nearest (docs/COMPATIBILITY.md).
    pub fn set_rgba(&mut self, path: &str, rgba: &[u8], w: usize, h: usize) {
        let im = self.images.entry(path.to_string()).or_insert(None);
        match im {
            Some(i) if i.w == w && i.h == h => i.rgba.copy_from_slice(&rgba[..w * h * 4]),
            _ => {
                *im = Some(Image {
                    rgba: rgba[..w * h * 4].to_vec(),
                    w,
                    h,
                    whw: w,
                    hhw: h,
                    linear: true,
                })
            }
        }
    }

    /// The PNG bytes of a TextureID path: the file, or the page inside its pack.
    fn png_bytes(root: &std::path::Path, path: &str) -> Option<Vec<u8>> {
        let Some(rest) = path.strip_prefix("@pack@/") else {
            return std::fs::read(path).ok();
        };
        let (pack, page) = rest.split_once('/')?;
        let file =
            std::fs::read(root.join("media/texturepacks").join(format!("{pack}.pack"))).ok()?;
        let pages = zomboid_content::pack::parse_pack(&file).ok()?;
        let p = pages.into_iter().find(|p| p.name == page)?;
        file.get(p.png).map(<[u8]>::to_vec)
    }

    fn get(&mut self, path: &str) -> Option<&Image> {
        let root = &self.root;
        self.images
            .entry(path.to_string())
            .or_insert_with(|| {
                let bytes = Self::png_bytes(root, path)?;
                let (px, w, h) = zomboid_content::atlas::decode_png(&bytes).ok()?;
                let (w, h) = (w as usize, h as usize);
                let ch = px.len() / (w * h).max(1);
                let mut rgba = Vec::with_capacity(w * h * 4);
                for p in px.chunks(ch.max(1)) {
                    match ch {
                        4 => rgba.extend_from_slice(p),
                        3 => rgba.extend_from_slice(&[p[0], p[1], p[2], 255]),
                        2 => rgba.extend_from_slice(&[p[0], p[0], p[0], p[1]]),
                        _ => rgba.extend_from_slice(&[p[0], p[0], p[0], 255]),
                    }
                }
                Some(Image {
                    rgba,
                    w,
                    h,
                    whw: w.max(1).next_power_of_two(),
                    hhw: h.max(1).next_power_of_two(),
                    linear: false,
                })
            })
            .as_ref()
    }
}

/// The texel at `(sx, sy)` (texel centres at integers) blended from its four neighbours, edges clamped.
fn bilinear(im: &Image, sx: f32, sy: f32) -> [u8; 4] {
    let (x0, y0) = (sx.floor(), sy.floor());
    let (fx, fy) = (sx - x0, sy - y0);
    let cx = |x: f32| (x.max(0.0) as usize).min(im.w - 1);
    let cy = |y: f32| (y.max(0.0) as usize).min(im.h - 1);
    let (xa, xb, ya, yb) = (cx(x0), cx(x0 + 1.0), cy(y0), cy(y0 + 1.0));
    let at = |x: usize, y: usize, i: usize| f32::from(im.rgba[(y * im.w + x) * 4 + i]);
    core::array::from_fn(|i| {
        let top = at(xa, ya, i) * (1.0 - fx) + at(xb, ya, i) * fx;
        let bot = at(xa, yb, i) * (1.0 - fx) + at(xb, yb, i) * fx;
        (top * (1.0 - fy) + bot * fy).round() as u8
    })
}

/// The frame's sprites drawn on a black `width` x `height` RGBA8 image (opaque).
pub fn rasterize(
    state: &GenericSpriteRenderState,
    width: usize,
    height: usize,
    cache: &mut ImageCache,
) -> Vec<u8> {
    let mut fb = vec![0f32; width * height * 3];
    let (mut src, mut dst, mut blend) = (770, 771, true);
    for d in &state.sprite[..state.num_sprites] {
        match d.r#type {
            Type::GlBlendFuncSeparate => {
                (src, dst) = (d.a, d.b);
                continue;
            }
            Type::GlEnable | Type::GlDisable if d.a == 3042 => {
                blend = d.r#type == Type::GlEnable;
                continue;
            }
            Type::GlDraw => {}
            _ => continue,
        }
        // the colour factor of a GL constant for this pixel's source alpha (PLACEHOLDER: other factors as SRC_ALPHA /
        // ONE_MINUS_SRC_ALPHA)
        let factor = |f: i32, sa: f32, is_src: bool| match f {
            0 => 0.0,
            1 => 1.0,
            770 => sa,
            771 => 1.0 - sa,
            _ if is_src => sa,
            _ => 1.0 - sa,
        };
        let (qw, qh) = (d.x1 - d.x0, d.y2 - d.y0);
        if qw <= 0.0 || qh <= 0.0 {
            continue;
        }
        let col = d.col0 as u32;
        let vc = [
            (col & 0xff) as f32 / 255.0,
            (col >> 8 & 0xff) as f32 / 255.0,
            (col >> 16 & 0xff) as f32 / 255.0,
            (col >> 24 & 0xff) as f32 / 255.0,
        ];
        let path = d.tex.as_ref().map(|t| t.borrow().data_path.clone());
        let img = path.as_deref().and_then(|p| cache.get(p));
        if path.is_some() && img.is_none() {
            continue;
        }
        let px0 = d.x0.max(0.0) as usize;
        let px1 = d.x1.min(width as f32).max(0.0) as usize;
        let py0 = d.y0.max(0.0) as usize;
        let py1 = d.y2.min(height as f32).max(0.0) as usize;
        for py in py0..py1 {
            for px in px0..px1 {
                let mut c = vc;
                if let Some(im) = img {
                    let u = d.u0 + (px as f32 + 0.5 - d.x0) / qw * (d.u1 - d.u0);
                    let v = d.v0 + (py as f32 + 0.5 - d.y0) / qh * (d.v2 - d.v0);
                    let tx = (u * im.whw as f32).floor() as isize;
                    let ty = (v * im.hhw as f32).floor() as isize;
                    let t = if im.linear {
                        bilinear(im, u * im.whw as f32 - 0.5, v * im.hhw as f32 - 0.5)
                    } else if tx >= 0 && ty >= 0 && (tx as usize) < im.w && (ty as usize) < im.h {
                        let k = (ty as usize * im.w + tx as usize) * 4;
                        [im.rgba[k], im.rgba[k + 1], im.rgba[k + 2], im.rgba[k + 3]]
                    } else {
                        [0; 4]
                    };
                    for i in 0..4 {
                        c[i] *= f32::from(t[i]) / 255.0;
                    }
                }
                let k = (py * width + px) * 3;
                let (fs, fd) = if blend {
                    (factor(src, c[3], true), factor(dst, c[3], false))
                } else {
                    (1.0, 0.0)
                };
                for i in 0..3 {
                    fb[k + i] = (c[i] * fs + fb[k + i] * fd).min(1.0);
                }
            }
        }
    }
    let mut out = Vec::with_capacity(width * height * 4);
    for p in fb.chunks(3) {
        for v in p {
            out.push((v * 255.0).round().clamp(0.0, 255.0) as u8);
        }
        out.push(255);
    }
    out
}
