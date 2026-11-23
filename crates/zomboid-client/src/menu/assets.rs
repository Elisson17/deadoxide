use super::model::{Model, Page};
use anyhow::{bail, Context, Result};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};
use zomboid_content::atlas::{self, Atlas, Sprite};
use zomboid_scene::scene::{Instance, Scene};

const W: u32 = 1920;
const H: u32 = 1080;
#[derive(Clone, Copy)]
struct Glyph {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    dx: f32,
    dy: f32,
    advance: f32,
}
pub struct Assets {
    pub scene: Scene,
    glyphs: HashMap<char, Glyph>,
    logo: Sprite,
    en: HashMap<String, String>,
    pt: HashMap<String, String>,
}
fn png(path: &Path) -> Result<(Vec<u8>, u32, u32)> {
    atlas::decode_png(
        &std::fs::read(path).with_context(|| format!("Cannot read {}", path.display()))?,
    )
    .map_err(anyhow::Error::msg)
    .with_context(|| format!("Invalid PNG: {}", path.display()))
}
fn field(line: &str, key: &str) -> Result<i32> {
    line.split_whitespace()
        .find_map(|p| p.strip_prefix(&format!("{key}=")))
        .with_context(|| format!("Missing BMFont field {key}"))?
        .parse()
        .map_err(Into::into)
}
fn paste(dst: &mut [u8], src: &[u8], w: u32, h: u32, x: u32, y: u32) -> Result<()> {
    if x + w > W || y + h > H {
        bail!("Menu image exceeds the atlas size");
    }
    for row in 0..h as usize {
        let d = ((y as usize + row) * W as usize + x as usize) * 4;
        let s = row * w as usize * 4;
        dst[d..d + w as usize * 4].copy_from_slice(&src[s..s + w as usize * 4]);
    }
    Ok(())
}
impl Assets {
    pub fn load(root: &Path) -> Result<Self> {
        if !root.join("projectzomboid.jar").is_file() {
            bail!("Project Zomboid installation not found at {}. Pass the game folder or set PZ_ROOT.",root.display());
        }
        let mut background = vec![0; (W * H * 4) as usize];
        for (file, x, y) in [
            ("Title.png", 0, 0),
            ("Title2.png", 1024, 0),
            ("Title3.png", 0, 1024),
            ("Title4.png", 1024, 1024),
        ] {
            let (p, w, h) = png(&root.join("media/ui").join(file))?;
            paste(&mut background, &p, w, h, x, y)?;
        }
        let wanted = HashSet::from(["PZ_Logo_New".to_string()]);
        let mut packs = ["UI.pack", "UI2.pack"].into_iter().map(|n| {
            std::fs::read(root.join("media/texturepacks").join(n))
                .map(|b| (n.to_string(), b))
                .map_err(|e| e.to_string())
        });
        let packed =
            atlas::build_atlas_from(&mut packs, &wanted, W, H).map_err(anyhow::Error::msg)?;
        let source = *packed
            .sprites
            .get("PZ_Logo_New")
            .context("PZ_Logo_New is missing from the UI packs")?;
        let mut logo_pixels = vec![0; (W * H * 4) as usize];
        for y in 0..source.h as u32 {
            let s = (((source.layer * packed.height + source.ay + y) * packed.width + source.ax)
                * 4) as usize;
            let d = (y * W * 4) as usize;
            logo_pixels[d..d + source.w as usize * 4]
                .copy_from_slice(&packed.rgba[s..s + source.w as usize * 4]);
        }
        let logo = Sprite {
            layer: 1,
            ax: 0,
            ay: 0,
            ..source
        };
        let fonts = root.join("media/fonts/EN/1x");
        let descriptor = std::fs::read_to_string(fonts.join("zomboidLarge.fnt"))?;
        let common = descriptor
            .lines()
            .find(|l| l.starts_with("common "))
            .context("Missing BMFont common header")?;
        if field(common, "pages")? != 1 {
            bail!("Expected a single-page menu font");
        }
        let (font, fw, fh) = png(&fonts.join("zomboidLarge_0.png"))?;
        let mut glyphs = HashMap::new();
        for l in descriptor.lines().filter(|l| l.starts_with("char ")) {
            let id = field(l, "id")?;
            let x = field(l, "x")?;
            let y = field(l, "y")?;
            let w = field(l, "width")?;
            let h = field(l, "height")?;
            if x < 0
                || y < 0
                || w < 0
                || h < 0
                || x + w > fw as i32
                || y + h > fh as i32
                || field(l, "page")? != 0
            {
                bail!("Invalid BMFont glyph bounds");
            }
            if let Some(c) = char::from_u32(id as u32) {
                glyphs.insert(
                    c,
                    Glyph {
                        x: x as f32,
                        y: y as f32,
                        w: w as f32,
                        h: h as f32,
                        dx: field(l, "xoffset")? as f32,
                        dy: field(l, "yoffset")? as f32,
                        advance: field(l, "xadvance")? as f32,
                    },
                );
            }
        }
        let mut rgba = background;
        rgba.extend(logo_pixels);
        for color in [[235u8, 235, 230], [230, 157, 94], [112, 112, 112]] {
            let mut pixels = font.clone();
            for p in pixels.as_chunks_mut::<4>().0 {
                p[..3].copy_from_slice(&color);
            }
            let mut layer = vec![0; (W * H * 4) as usize];
            paste(&mut layer, &pixels, fw, fh, 0, 0)?;
            rgba.extend(layer);
        }
        let read_text = |lang: &str| -> Result<HashMap<String, String>> {
            let p = root
                .join("media/lua/shared/Translate")
                .join(lang)
                .join("UI.json");
            let s = std::fs::read_to_string(&p)?;
            serde_json::from_str(s.trim_start_matches('\u{feff}'))
                .with_context(|| format!("Invalid translations: {}", p.display()))
        };
        let en = read_text("EN")?;
        let pt = read_text("PTBR").unwrap_or_default();
        let scene = Scene {
            atlas: Atlas {
                rgba,
                width: W,
                height: H,
                layers: 5,
                sprites: HashMap::new(),
            },
            instances: vec![],
            level_ranges: vec![0, 0],
            min_level: 0,
            unresolved: 0,
            collision: Default::default(),
            meta: vec![],
            rooms: Default::default(),
            clear: [0.0; 3],
            state: None,
        };
        Ok(Self {
            scene,
            glyphs,
            logo,
            en,
            pt,
        })
    }
    pub fn label(&self, key: &str, pt: bool) -> String {
        let custom = match key {
            "port_credits" => Some(("ABOUT THIS PORT", "SOBRE ESTE PORT")),
            "port_explore" => Some(("EXPLORE MAP (EXPERIMENTAL)", "EXPLORAR MAPA (EXPERIMENTAL)")),
            "port_language" => Some(("LANGUAGE: ENGLISH", "IDIOMA: PORTUGUÊS")),
            "port_fullscreen" => Some(("TOGGLE FULLSCREEN", "ALTERNAR TELA CHEIA")),
            "port_back" => Some(("BACK", "VOLTAR")),
            "port_cancel" => Some(("CANCEL", "CANCELAR")),
            "port_quit" => Some(("QUIT TO DESKTOP", "SAIR PARA A ÁREA DE TRABALHO")),
            _ => None,
        };
        if let Some((en, br)) = custom {
            return if pt { br } else { en }.into();
        }
        (if pt { self.pt.get(key) } else { None })
            .or_else(|| self.en.get(key))
            .cloned()
            .unwrap_or_else(|| key.into())
    }
    fn text_width(&self, text: &str) -> f32 {
        text.chars()
            .filter_map(|c| self.glyphs.get(&c).or_else(|| self.glyphs.get(&'?')))
            .map(|g| g.advance)
            .sum()
    }
    fn text(&self, out: &mut Vec<Instance>, text: &str, x: f32, y: f32, scale: f32, layer: f32) {
        let mut pen = x;
        for c in text.chars() {
            if let Some(g) = self.glyphs.get(&c).or_else(|| self.glyphs.get(&'?')) {
                out.push(Instance {
                    rect: [
                        pen + g.dx * scale,
                        y + g.dy * scale,
                        g.w * scale,
                        g.h * scale,
                    ],
                    uv: [
                        g.x / W as f32,
                        g.y / H as f32,
                        (g.x + g.w) / W as f32,
                        (g.y + g.h) / H as f32,
                    ],
                    layer,
                });
                pen += g.advance * scale;
            }
        }
    }
    pub fn compose(&mut self, model: &Model, pt: bool, status: &str) {
        let mut out = vec![Instance {
            rect: [0.0, 0.0, 1920.0, 1080.0],
            uv: [0.0, 0.0, 1.0, 1.0],
            layer: 0.0,
        }];
        let l = self.logo;
        let scale = (500.0 / l.orig_w as f32).min(1.0);
        let logo_x = 50.0 + l.off_x as f32 * scale;
        let logo_w = l.w as f32 * scale;
        let logo_bottom = 50.0 + (l.off_y + l.h) as f32 * scale;
        out.push(Instance {
            rect: [
                logo_x,
                50.0 + l.off_y as f32 * scale,
                logo_w,
                l.h as f32 * scale,
            ],
            uv: [0.0, 0.0, l.w as f32 / W as f32, l.h as f32 / H as f32],
            layer: 1.0,
        });
        // Port caption, centred under the logo (never drawn over it).
        const CAPTION: &str = "R U S T   E D I T I O N";
        const CAPTION_SCALE: f32 = 1.3;
        let caption_w = self.text_width(CAPTION) * CAPTION_SCALE;
        let caption_x = (logo_x + (logo_w - caption_w) / 2.0).max(logo_x);
        self.text(
            &mut out,
            CAPTION,
            caption_x,
            logo_bottom + 6.0,
            CAPTION_SCALE,
            3.0,
        );
        for (i, row) in model.rows().iter().enumerate() {
            let layer = if !row.enabled {
                4.0
            } else if model.selected == Some(i) {
                3.0
            } else {
                2.0
            };
            self.text(
                &mut out,
                &self.label(row.key, pt),
                100.0,
                model.row_y() + i as f32 * 48.0,
                0.88,
                layer,
            );
        }
        if model.page == Page::Credits {
            for (i, line) in [
                "Project Zomboid — The Indie Stone",
                "DeadOxide — Rust community port",
                if pt {
                    "Projeto independente, não oficial."
                } else {
                    "Independent, unofficial project."
                },
                if pt {
                    "Recursos lidos da sua cópia original."
                } else {
                    "Assets read from your own original copy."
                },
            ]
            .iter()
            .enumerate()
            {
                self.text(&mut out, line, 100.0, 420.0 + i as f32 * 52.0, 0.85, 2.0);
            }
        }
        if model.page == Page::Quit {
            self.text(
                &mut out,
                if pt {
                    "Deseja sair?"
                } else {
                    "Quit to desktop?"
                },
                100.0,
                420.0,
                0.8,
                2.0,
            );
        }
        if model.page == Page::Options {
            self.text(
                &mut out,
                if pt {
                    "Ajustes desta sessão"
                } else {
                    "Settings for this session"
                },
                100.0,
                420.0,
                0.7,
                2.0,
            );
        }
        let unavailable = model
            .selected
            .and_then(|i| model.rows().get(i).map(|r| !r.enabled))
            .unwrap_or(false);
        let message = if unavailable {
            if pt {
                "Ainda não disponível neste port."
            } else {
                "Not available in this port yet."
            }
        } else {
            status
        };
        self.text(&mut out, message, 100.0, 940.0, 0.65, 3.0);
        self.text(
            &mut out,
            if pt {
                "Setas / Tab: navegar     Enter: selecionar     Esc: voltar"
            } else {
                "Arrows / Tab: navigate     Enter: select     Esc: back"
            },
            100.0,
            995.0,
            0.6,
            2.0,
        );
        self.text(
            &mut out,
            "DeadOxide  •  42.21  •  Experimental",
            100.0,
            1035.0,
            0.55,
            4.0,
        );
        self.scene.level_ranges = vec![0, out.len() as u32];
        self.scene.instances = out;
    }
}
