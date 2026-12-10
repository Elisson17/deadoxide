//! Desktop rendering for the original main-menu `UI3DModel` avatar previews.
//! The Lua UI remains authoritative for placement and draw ordering.
use std::{collections::HashMap, path::Path, rc::Rc};

use zomboid_scene::ui_raster::UiRasterOverlay;

use zomboid_engine::zombie::{
    core::skinnedmodel::{
        animation::{
            animation_clips::AnimationClips, animation_track::AnimationTrack, pose::SkeletonPose,
        },
        model::{
            jassimp::{
                imported_skinned_mesh::ImportedSkinnedMesh,
                processed_ai_scene::{ProcessedAiScene, ProcessedAiSceneParams},
            },
            skinning_data::SkinningData,
        },
    },
    lua::client_boot::MenuSession,
    ui::ui_3d_model::MenuAvatar,
    zomboid_file_system::ZomboidFileSystem,
};

use crate::character_renderer::{
    fit_character_view, load_body_texture, CharacterRenderer, CharacterView,
};

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
struct FrameKey {
    appearance: (bool, String),
    viewport: [i32; 2],
    angle: [u32; 2],
    zoom: u32,
    offset: [u32; 2],
    direction: Option<&'static str>,
    isometric: bool,
}

impl From<&MenuAvatar> for FrameKey {
    fn from(a: &MenuAvatar) -> Self {
        Self {
            appearance: (a.female, a.skin_texture.clone()),
            viewport: [a.rect[2], a.rect[3]],
            angle: [a.angle.0.to_bits(), a.angle.1.to_bits()],
            zoom: a.zoom.to_bits(),
            offset: [a.offset.0.to_bits(), a.offset.1.to_bits()],
            direction: a.direction,
            isometric: a.isometric,
        }
    }
}

struct BodyAsset {
    mesh: Rc<ImportedSkinnedMesh>,
    skin: Rc<SkinningData>,
}

/// Long-lived renderer/assets plus pixel cache: unchanged Lua preview models do no import, skin upload or draw work.
struct MenuAvatarPreviews {
    clips: AnimationClips,
    bodies: HashMap<bool, BodyAsset>,
    renderers: HashMap<(bool, String), CharacterRenderer>,
    images: HashMap<FrameKey, Vec<u8>>,
    root: std::path::PathBuf,
}

pub struct MenuAvatarSystem {
    root: std::path::PathBuf,
    previews: Option<MenuAvatarPreviews>,
    headless_gpu: Option<(wgpu::Instance, wgpu::Device, wgpu::Queue)>,
}

impl MenuAvatarSystem {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_owned(),
            previews: None,
            headless_gpu: None,
        }
    }

    fn init_headless_gpu(&mut self) -> Result<(), String> {
        if self.headless_gpu.is_some() {
            return Ok(());
        }
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
                .map_err(|e| e.to_string())?;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
                .map_err(|e| e.to_string())?;
        self.headless_gpu = Some((instance, device, queue));
        Ok(())
    }

    pub fn render_headless<'a>(
        &'a mut self,
        session: &MenuSession,
    ) -> Result<Vec<UiRasterOverlay<'a>>, String> {
        let avatars = session.menu_avatars();
        if avatars.is_empty() {
            return Ok(Vec::new());
        }
        self.init_headless_gpu()?;
        if self.previews.is_none() {
            self.previews = Some(MenuAvatarPreviews::new(&self.root)?);
        }
        let (_, device, queue) = self
            .headless_gpu
            .as_ref()
            .ok_or("menu avatar GPU invariant")?;
        self.previews
            .as_mut()
            .ok_or("menu avatar preview initialization invariant")?
            .render(&avatars, device, queue)
    }

    pub fn render_with_device<'a>(
        &'a mut self,
        session: &MenuSession,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<Vec<UiRasterOverlay<'a>>, String> {
        let avatars = session.menu_avatars();
        if avatars.is_empty() {
            return Ok(Vec::new());
        }
        if self.previews.is_none() {
            self.previews = Some(MenuAvatarPreviews::new(&self.root)?);
        }
        self.previews
            .as_mut()
            .ok_or("menu avatar preview initialization invariant")?
            .render(&avatars, device, queue)
    }
}

impl MenuAvatarPreviews {
    pub fn new(root: &Path) -> Result<Self, String> {
        let fs = ZomboidFileSystem::init(root)?;
        let (clips, _) = AnimationClips::load_with_keyframes(&fs, "Human")?;
        Ok(Self {
            clips,
            bodies: HashMap::new(),
            renderers: HashMap::new(),
            images: HashMap::new(),
            root: root.to_owned(),
        })
    }

    fn render<'a>(
        &'a mut self,
        avatars: &[MenuAvatar],
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<Vec<UiRasterOverlay<'a>>, String> {
        let mut keys = Vec::with_capacity(avatars.len());
        for avatar in avatars {
            let key = FrameKey::from(avatar);
            if !self.images.contains_key(&key) {
                let rgba = self.render_one(avatar, device, queue)?;
                if self.images.len() >= 64 {
                    self.images.clear();
                }
                self.images.insert(key.clone(), rgba);
            }
            keys.push((key, avatar.draw_index, avatar.rect));
        }
        Ok(keys
            .into_iter()
            .filter_map(|(key, index, rect)| {
                self.images.get(&key).map(|rgba| UiRasterOverlay {
                    draw_index: index,
                    rect,
                    rgba,
                })
            })
            .collect())
    }

    fn body(&mut self, female: bool) -> Result<&BodyAsset, String> {
        if !self.bodies.contains_key(&female) {
            let name = if female { "FemaleBody" } else { "MaleBody" };
            let path = self
                .root
                .join("media/models_X/Skinned")
                .join(format!("{name}.x"));
            let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let imported = zomboid_engine::native::assimp::import_file(
                &path.to_string_lossy(),
                &bytes,
                "mesh",
            )?;
            let processed = ProcessedAiScene::process(&ProcessedAiSceneParams::create(&imported))?;
            let mesh = processed
                .skinned_mesh
                .ok_or_else(|| format!("missing original {name} mesh"))?;
            let skeleton = processed
                .skeleton
                .ok_or_else(|| format!("missing original {name} skeleton"))?;
            let skin = SkinningData::new(
                skeleton.clips,
                skeleton.bind_pose,
                skeleton.inv_bind_pose,
                &skeleton.skin_offset_matrices,
                skeleton.skeleton_hierarchy,
                skeleton.bone_indices,
            )?;
            self.bodies.insert(
                female,
                BodyAsset {
                    mesh: Rc::new(mesh),
                    skin: Rc::new(skin),
                },
            );
        }
        self.bodies
            .get(&female)
            .ok_or("menu avatar body cache invariant".into())
    }

    fn render_one(
        &mut self,
        a: &MenuAvatar,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<Vec<u8>, String> {
        let key = (a.female, a.skin_texture.clone());
        if !self.renderers.contains_key(&key) {
            let (rgba, w, h) = load_body_texture(&self.root, &a.skin_texture)?;
            let mesh = Rc::clone(&self.body(a.female)?.mesh);
            let renderer = CharacterRenderer::new(
                device,
                queue,
                wgpu::TextureFormat::Rgba8Unorm,
                &mesh,
                &rgba,
                (w, h),
            )?;
            self.renderers.insert(key.clone(), renderer);
        }
        self.body(a.female)?;
        let source = self
            .clips
            .skinning_data()
            .ok_or("menu avatar: missing Human animation skeleton")?;
        let target = Rc::clone(
            &self
                .bodies
                .get(&a.female)
                .ok_or("menu avatar body cache invariant")?
                .skin,
        );
        let clip = self
            .clips
            .get_full("Bob_Idle")?
            .ok_or("menu avatar: original Bob_Idle clip is missing")?;
        let mut idle = AnimationTrack::alloc(1);
        idle.start_clip(clip, true, 5.0);
        idle.set_blend_weight(1.0);
        idle.move_current_time_value_to_fraction(0.2);
        let pose = SkeletonPose::sample_bound_pose(source, &[idle], None, true, None)?;
        let palette = pose.skin_transforms(source, &target)?;
        let [_, _, rw, rh] = a.rect;
        if rw <= 0 || rh <= 0 {
            return Err("menu avatar: invalid UI3DModel rectangle".into());
        }
        let angle = if a.angle.0 == 0.0 && a.angle.1 == 0.0 {
            match a.direction {
                Some("N") => 0.0,
                Some("S") => std::f32::consts::PI,
                Some("W") => std::f32::consts::FRAC_PI_2,
                Some("E") => -std::f32::consts::FRAC_PI_2,
                _ => 0.0,
            }
        } else {
            a.angle.1.atan2(a.angle.0)
        };
        let original_size = if a.isometric { 22.0 } else { 25.0 };
        let ui_model_size = if a.zoom.is_finite() {
            (original_size - a.zoom).max(1.0)
        } else {
            original_size
        };
        let mut view = CharacterView {
            position: [0.0, 0.0, 0.0],
            rendered_angle: angle,
            camera_center: [0.0; 2],
            zoom: 1.0,
            viewport: (rw as u32, rh as u32),
            ambient: 1.0,
            square_depth: None,
        };
        let mesh = Rc::clone(
            &self
                .bodies
                .get(&a.female)
                .ok_or("menu avatar body cache invariant")?
                .mesh,
        );
        view = fit_character_view(&mesh, &palette, view, 0.08)?;
        // UI3DModel begins at 25 (male) or 22 (female) and subtracts its zoom field.
        // Fit establishes the maximum visible size; larger model-space sizes reduce it proportionally.
        view.zoom *= (11.0 / ui_model_size).clamp(0.35, 1.0);
        if view.zoom > 0.0 {
            view.camera_center[0] -= a.offset.0 * rw as f32 / (2.0 * view.zoom);
            view.camera_center[1] -= a.offset.1 * rh as f32 / (2.0 * view.zoom);
        }
        self.renderers
            .get_mut(&key)
            .ok_or("menu avatar renderer cache invariant")?
            .render_preview_rgba(device, queue, &palette, view, &pose, &target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires installed Project Zomboid 42.21 and a WGPU adapter (PZ_ROOT)"]
    fn headless_menu_human_skin_changes_are_visible() -> Result<(), String> {
        let root = std::path::PathBuf::from(std::env::var_os("PZ_ROOT").ok_or("PZ_ROOT")?);
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
                .map_err(|e| e.to_string())?;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
                .map_err(|e| e.to_string())?;
        let mut previews = MenuAvatarPreviews::new(&root)?;
        let avatar = |skin_texture: &str| MenuAvatar {
            rect: [0, 0, 256, 420],
            female: false,
            skin_texture: skin_texture.into(),
            angle: (0.0, 1.0),
            isometric: true,
            zoom: 14.0,
            offset: (0.0, 0.0),
            direction: Some("E"),
            draw_index: 0,
        };
        let first = previews.render_one(&avatar("MaleBody01"), &device, &queue)?;
        let fifth = previews.render_one(&avatar("MaleBody05"), &device, &queue)?;
        assert!(
            first.chunks_exact(4).any(|p| p[3] != 0),
            "MaleBody01 preview is fully transparent"
        );
        assert!(
            fifth.chunks_exact(4).any(|p| p[3] != 0),
            "MaleBody05 preview is fully transparent"
        );
        assert_ne!(
            first, fifth,
            "different installed body textures produced identical avatar images"
        );

        let female = MenuAvatar {
            female: true,
            isometric: false,
            zoom: -3.0,
            ..avatar("FemaleBody01")
        };
        let body = previews.render_one(&female, &device, &queue)?;
        assert!(
            body.chunks_exact(4).any(|p| p[3] != 0),
            "FemaleBody01 preview is fully transparent"
        );
        Ok(())
    }
}
