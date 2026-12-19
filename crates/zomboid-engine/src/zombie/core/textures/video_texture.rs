//! zombie.core.textures.VideoTexture over the port's Bink decoder (zomboid_engine::native::bink::video) instead of
//! the SDK's JNI natives: `getOrCreate`, `isValid`, `RenderFrame` and the texture it draws. The RGBA the natives hand
//! glTexImage2D is `rgba` (bit-exact with the SDK: `sh tools/oracle.sh bink`); a renderer uploads it as the TextureID
//! named by the texture's `data_path`.
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use crate::native::bink::video::{BinkTables, BinkVideo};
use crate::native::bink::{BinkFile, FramePacket};
use crate::zombie::core::textures::texture::{Texture, TextureRef};

pub struct VideoTexture {
    /// The Texture part: `Texture(width, height, 0)` with xStart/yStart 0 and xEnd/yEnd 1; `data_path` is the file.
    pub texture: TextureRef,
    video: BinkVideo,
    file: Vec<u8>,
    frames: Vec<FramePacket>,
    fps: (u32, u32),
    /// The next frame to decode (BinkNextFrame after the last one goes back to frame 0: measured, frames 1800-1802 of
    /// BinkProbe equal frames 0-2).
    next: usize,
    start_ms: Option<i64>,
    /// The RGBA of the last decoded frame (`getCurrentFrameData`) and a counter bumped when it changes.
    pub rgba: Vec<u8>,
    pub serial: u64,
    /// Not the original's: show this frame and stay on it (repeatable screenshots against a capture of the real menu).
    pub hold: Option<usize>,
}

impl std::fmt::Debug for VideoTexture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VideoTexture")
            .field("path", &self.texture.borrow().data_path)
            .field("next", &self.next)
            .finish()
    }
}

impl VideoTexture {
    /// zombie.core.textures.VideoTexture.getOrCreate(String, int, int): `<root>/media/videos/<filename>` opened
    /// (`LoadVideoFile`; the SDK's tables from `<root>/bink2w64.dll or natives/libbink64.so`); `None` where the original logs "Unable
    /// to load video texture" and remembers the failure (the caller keeps that).
    pub fn get_or_create(
        root: &Path,
        filename: &str,
        width: i32,
        height: i32,
    ) -> Option<VideoTexture> {
        let path = root.join("media/videos").join(filename);
        let file = std::fs::read(&path).ok()?;
        let lib = std::fs::read(root.join(crate::native::bink::video::SDK_PATH)).ok()?;
        let f = BinkFile::parse(&file).ok()?;
        let tables = BinkTables::from_sdk(&lib).ok()?;
        let video = BinkVideo::new(tables, f.header.width as usize, f.header.height as usize);
        let texture = Texture {
            name: path.to_string_lossy().into_owned(),
            width,
            height,
            split_x: -1,
            split_y: -1,
            split_w: 0,
            split_h: 0,
            offset_x: 0,
            offset_y: 0,
            width_orig: width,
            height_orig: height,
            data_path: path.to_string_lossy().into_owned(),
            ready: true,
            x_start: 0.0,
            y_start: 0.0,
            x_end: 1.0,
            y_end: 1.0,
            width_hw: width,
            height_hw: height,
        };
        Some(VideoTexture {
            texture: Rc::new(RefCell::new(texture)),
            video,
            file,
            frames: f.frames,
            fps: (f.header.fps_dividend, f.header.fps_divider.max(1)),
            next: 0,
            start_ms: None,
            rgba: Vec::new(),
            serial: 0,
            hold: None,
        })
    }

    /// zombie.core.textures.VideoTexture.isValid: `binkId >= 0`, always for an opened video.
    pub fn is_valid(&self) -> bool {
        !self.frames.is_empty()
    }

    /// zombie.core.textures.VideoTexture.RenderFrame. PLACEHOLDER: the SDK's pacing (isReadyForNewFrame,
    /// shouldSkipFrame, the async decode one frame ahead) is not measured; here the frames due by the host clock since
    /// the first call (`fps` of the header) are decoded, at most 4 a call, and the last one is shown.
    pub fn render_frame(&mut self, now_ms: i64) {
        if let Some(n) = self.hold {
            if self.serial as usize <= n {
                while self.serial as usize <= n {
                    let p = self.frames[self.next];
                    let Some(pkt) = self
                        .file
                        .get(p.offset as usize..(p.offset + p.len) as usize)
                    else {
                        return;
                    };
                    if self.video.decode_frame(pkt).is_err() {
                        return;
                    }
                    self.next = (self.next + 1) % self.frames.len();
                    self.serial += 1;
                }
                self.video.rgba_into(&mut self.rgba);
            }
            return;
        }
        let start = *self.start_ms.get_or_insert(now_ms);
        let due = ((now_ms - start).max(0) as u64 * self.fps.0 as u64 / (1000 * self.fps.1 as u64))
            as usize;
        let mut decoded = 0;
        while (self.serial as usize) <= due && decoded < 4 {
            let p = self.frames[self.next];
            let Some(pkt) = self
                .file
                .get(p.offset as usize..(p.offset + p.len) as usize)
            else {
                return;
            };
            if self.video.decode_frame(pkt).is_err() {
                return;
            }
            self.next = (self.next + 1) % self.frames.len();
            self.serial += 1;
            decoded += 1;
        }
        if decoded > 0 {
            self.video.rgba_into(&mut self.rgba);
        }
    }
}
