//! What lies on the ground of a chunk between its floor and what stands on it: the blood (`FBORenderCell.renderOneLevel_Blood`).
//! It is painted into the chunk's own picture, so it costs nothing in a frame that does not repaint the chunk.
//!
//! Its sprites have one small texture of their own: the pack pages they come from are whole pages of tiles nothing else on
//! the screen may need.
//!
//! NOT PORTED: the blacked-out building, whose blood is black (`isBlackedOutBuildingSquare`), and the blood of a chunk the
//! renderer draws without its picture (`direct_fallback_groups`).
use crate::gpu_pages::PageHandle;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use zomboid_content::atlas::PackPageCatalog;
use zomboid_engine::zombie::iso::floor_blood::{self, FLOOR_BLOOD_TYPES};
use zomboid_scene::cutaway_view::{CutawayFrame, LightMap};
use zomboid_scene::scene::{iso, Scene};

const SIDE: u32 = 1024;

/// One quad on the ground, in the picture of its chunk
#[derive(Clone, Debug)]
pub(super) struct GroundQuad {
    pub rect: [f32; 4],
    pub uv: [f32; 4],
    /// The chunk and the level it is painted in
    pub square: [i32; 3],
    pub col: [u32; 4],
    pub alpha: f32,
}

#[derive(Clone, Copy)]
struct GroundSprite {
    uv: [f32; 4],
    size: [f32; 2],
    offset: [f32; 2],
}

struct Sheet {
    rgba: Vec<u8>,
    sprites: HashMap<String, GroundSprite>,
}

/// Packs the sprites in rows, with premultiplied alpha as `TextureID` uploads them; the blood once more by its alpha, for
/// `IsoSprite.renderBloodSplat` blends that premultiplied texture with GL_SRC_ALPHA (770) where the picture's blend is 1.
fn load_sheet(packs: &PackPageCatalog) -> Result<Sheet, String> {
    let mut wanted: Vec<_> = FLOOR_BLOOD_TYPES
        .iter()
        .filter_map(|n| Some((n.to_string(), packs.resolve(n)?.clone())))
        .collect();
    // by page: each is decoded once
    wanted.sort_by(|a, b| a.1.page.cmp(&b.1.page).then(a.1.tile.h.cmp(&b.1.tile.h)));
    let mut sheet = Sheet {
        rgba: vec![0; (SIDE * SIDE * 4) as usize],
        sprites: HashMap::new(),
    };
    let (mut x, mut y, mut row) = (0u32, 0u32, 0u32);
    let mut page = None;
    for (name, s) in wanted {
        if page.as_ref().is_none_or(|(id, _)| *id != s.page) {
            page = Some((s.page.clone(), packs.decode(&s.page)?));
        }
        let Some((_, pixels)) = &page else { continue };
        s.uv(pixels.width, pixels.height)?;
        let t = &s.tile;
        let (w, h) = (t.w as u32, t.h as u32);
        if x + w > SIDE {
            (x, y, row) = (0, y + row + 1, 0);
        }
        if w > SIDE || y + h > SIDE {
            return Err("the ground's sprites do not fit their texture".into());
        }
        for line in 0..h {
            let from = ((t.y as u32 + line) * pixels.width + t.x as u32) as usize * 4;
            let to = ((y + line) * SIDE + x) as usize * 4;
            let from = &pixels.rgba[from..from + w as usize * 4];
            for (p, q) in from
                .chunks_exact(4)
                .zip(sheet.rgba[to..].chunks_exact_mut(4))
            {
                let a = u32::from(p[3]);
                for i in 0..3 {
                    q[i] = (u32::from(p[i]) * a / 255 * a / 255) as u8;
                }
                q[3] = p[3];
            }
        }
        let side = SIDE as f32;
        sheet.sprites.insert(
            name,
            GroundSprite {
                uv: [
                    x as f32 / side,
                    y as f32 / side,
                    (x + w) as f32 / side,
                    (y + h) as f32 / side,
                ],
                size: [w as f32, h as f32],
                offset: [t.off_x as f32, t.off_y as f32],
            },
        );
        x += w + 1;
        row = row.max(h);
    }
    Ok(sheet)
}

pub(super) struct Ground {
    loading: Option<Receiver<Result<Sheet, String>>>,
    sprites: HashMap<String, GroundSprite>,
    texture: Option<wgpu::Texture>,
    handle: Option<PageHandle>,
    /// `Core.getOptionBloodDecals`
    decals: i32,
    world_age: f32,
}

impl Ground {
    /// The sprites are read on a thread of their own; there is no blood on the picture until they are here.
    pub(super) fn new(packs: Arc<PackPageCatalog>) -> Self {
        // no page of the packs has this generation, so the handle is no other texture's
        let handle = packs.resolve(FLOOR_BLOOD_TYPES[0]).map(|s| PageHandle {
            id: s.page.clone(),
            generation: u64::MAX,
        });
        let (send, loading) = channel();
        let started = std::thread::Builder::new()
            .name("ground sprites".into())
            .spawn(move || send.send(load_sheet(&packs)));
        if let Err(e) = &started {
            log::error!("the blood on the ground: {e}");
        }
        Ground {
            loading: Some(loading),
            sprites: HashMap::new(),
            texture: None,
            handle,
            decals: 10,
            world_age: 0.0,
        }
    }

    pub(super) fn texture(&self) -> Option<(&PageHandle, &wgpu::Texture)> {
        self.handle.as_ref().zip(self.texture.as_ref())
    }

    /// Takes the sprites when they are read, the option and the time; true: every chunk with something on its ground is to
    /// be painted again.
    pub(super) fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        decals: i32,
        world_age: f32,
    ) -> bool {
        self.world_age = world_age;
        let mut again = self.decals != decals;
        self.decals = decals;
        let answer = self.loading.as_ref().map(Receiver::try_recv);
        match answer {
            None | Some(Err(TryRecvError::Empty)) => {}
            Some(Err(TryRecvError::Disconnected)) => self.loading = None,
            Some(Ok(Err(e))) => {
                self.loading = None;
                log::error!("the blood on the ground: {e}");
            }
            Some(Ok(Ok(sheet))) => {
                self.loading = None;
                self.texture = Some(upload(device, queue, &sheet.rgba));
                self.sprites = sheet.sprites;
                again = true;
            }
        }
        again && self.texture.is_some()
    }

    /// FBORenderCell.renderOneLevel_Blood of the chunks: each one's own, then what reaches in from its neighbours.
    pub(super) fn quads(
        &self,
        scene: &Scene,
        chunks: &HashSet<(i32, i32)>,
        cut: &CutawayFrame,
        light: Option<&LightMap>,
    ) -> Vec<GroundQuad> {
        const AROUND: [(i32, i32); 9] = [
            (0, 0),
            (-1, -1),
            (0, -1),
            (1, -1),
            (-1, 0),
            (1, 0),
            (-1, 1),
            (0, 1),
            (1, 1),
        ];
        let mut out = Vec::new();
        let Some(state) = scene.state.as_ref().filter(|_| self.texture.is_some()) else {
            return out;
        };
        for &(wx, wy) in chunks {
            let near = AROUND.map(|(dx, dy)| {
                let c = state.chunk_at(wx + dx, wy + dy);
                c.filter(|c| !c.blood().is_empty())
            });
            if near.iter().all(Option::is_none) {
                continue;
            }
            let Some(own) = state.chunk_at(wx, wy) else {
                continue;
            };
            for level in own.get_min_level()..=own.get_max_level() {
                for (i, chunk) in near.iter().enumerate() {
                    let Some(chunk) = chunk else { continue };
                    let by = i32::from(i > 0);
                    let area = [
                        wx * 8 - by,
                        wy * 8 - by,
                        (wx + 1) * 8 + by,
                        (wy + 1) * 8 + by,
                    ];
                    for b in floor_blood::drawn(chunk, level, area, self.decals) {
                        let square = (
                            chunk.wx * 8 + b.x.floor() as i32,
                            chunk.wy * 8 + b.y.floor() as i32,
                            level,
                        );
                        if cut.hidden.contains(&square) {
                            continue;
                        }
                        let name = FLOOR_BLOOD_TYPES[b.r#type as usize];
                        let Some(sprite) = self.sprites.get(name) else {
                            continue;
                        };
                        let c = floor_blood::colour(b, self.world_age);
                        let lit = light.and_then(|l| l.get(&square));
                        let channel = |i: usize| {
                            let by = lit.map_or(1.0, |l| {
                                let of = |v: &u32| (*v >> (8 * i) & 255) as f32 / 255.0;
                                l.verts[..4].iter().map(of).sum::<f32>() / 4.0
                            });
                            ((c[i] * by).clamp(0.0, 1.0) * 255.0) as u32
                        };
                        let col = channel(0) | channel(1) << 8 | channel(2) << 16 | 255 << 24;
                        // the screen place is cut to whole pixels from the painted chunk's corner
                        let corner = iso((wx * 8) as f32, (wy * 8) as f32, 0);
                        let x = ((chunk.wx - wx) * 8) as f32 + b.x;
                        let y = ((chunk.wy - wy) * 8) as f32 + b.y;
                        let at = iso(x, y, 0);
                        let sy = (at[1] - b.z * zomboid_scene::scene::LEVEL_PX as f32).trunc();
                        let [w, h] = sprite.size;
                        out.push(GroundQuad {
                            rect: [
                                corner[0] + at[0].trunc() - w + sprite.offset[0],
                                corner[1] + sy - h + sprite.offset[1],
                                w,
                                h,
                            ],
                            uv: sprite.uv,
                            square: [wx * 8, wy * 8, level],
                            col: [col; 4],
                            alpha: c[3],
                        });
                    }
                }
            }
        }
        out
    }
}

fn upload(device: &wgpu::Device, queue: &wgpu::Queue, rgba: &[u8]) -> wgpu::Texture {
    use wgpu::util::DeviceExt;
    device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("ground sprites"),
            size: wgpu::Extent3d {
                width: SIDE,
                height: SIDE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        rgba,
    )
}
