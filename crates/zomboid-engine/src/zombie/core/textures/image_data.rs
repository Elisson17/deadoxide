//! zombie.core.textures.ImageData: the part NinePatchTextureAssetManager.startLoading uses, `new ImageData(InputStream,
//! false)` (PNGDecoder decoding RGBA into a power-of-two buffer), and with `bDoMask` (FileTask_LoadPackImage,
//! FileTask_LoadImageData): PNGDecoder's `mask`. Not ported: the NativeImage constructor, mipmaps, alpha padding,
//! premultiplied alpha and animated PNGs (APNG frames).
use crate::zombie::core::textures::texture::smallest_encompassing_power_of_two;

/// zombie.core.textures.ImageData: `width`/`height`, their power-of-two sizes and `data` (MipMapLevel level 0:
/// `width_hw * height_hw` RGBA pixels, row stride `width_hw * 4`, the padding left zero).
#[derive(Clone, Debug)]
pub struct ImageData {
    pub width: i32,
    pub height: i32,
    pub width_hw: i32,
    pub height_hw: i32,
    pub data: Vec<u8>,
    /// zombie.core.textures.ImageData.mask (PNGDecoder.mask, a BooleanGrid `width x height`, index `x + y * width`):
    /// `None` unless decoded with `bDoMask`.
    pub mask: Option<Vec<bool>>,
}

impl ImageData {
    /// zombie.core.textures.ImageData.ImageData(InputStream, boolean) with bDoMask false, a still PNG: PNGDecoder.decode
    /// into `4 * widthHw` stride as RGBA (palette through PLTE and tRNS, alpha 0xFF where the file has none; the png
    /// crate's EXPAND does the same expansion). 16-bit samples are cut to their high byte (STRIP_16). An animated PNG
    /// (acTL) decodes into `frames` and leaves `data` null, so `getData()` hands out a fresh zeroed `widthHw x heightHw`
    /// buffer: `data` here is that buffer (the frames are not ported; measured on media/ui/Progress/*.png, oracle
    /// case `texturepacks`).
    pub fn from_png(bytes: &[u8]) -> Result<ImageData, String> {
        Self::from_png_mask(bytes, false)
    }

    /// zombie.core.textures.ImageData.ImageData(InputStream, boolean): `from_png` plus, with `do_mask`, PNGDecoder's
    /// mask as its copy functions set it: colour type 6 (`copy`) marks every pixel whose alpha byte `% 255 != 0`, i.e.
    /// not 0; colour type 2 with tRNS (`copyRGBtoRGBA`) marks the next index of a running counter (`maskId`, not the
    /// pixel's own index) for each transparent pixel; other colour types leave it all false. Grey with tRNS
    /// (`copyGREYtoRGBA`) is transparent where the grey byte equals the FIRST byte of the 2-byte tRNS value.
    pub fn from_png_mask(bytes: &[u8], do_mask: bool) -> Result<ImageData, String> {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
        let source_color = reader.info().color_type;
        let trns: Option<Vec<u8>> = reader.info().trns.as_ref().map(|t| t.to_vec());
        let mut raw = vec![0u8; reader.output_buffer_size()];
        let frame = reader.next_frame(&mut raw).map_err(|e| e.to_string())?;
        let width = i32::try_from(frame.width).map_err(|_| "png width overflow")?;
        let height = i32::try_from(frame.height).map_err(|_| "png height overflow")?;
        let width_hw = smallest_encompassing_power_of_two(width);
        let height_hw = smallest_encompassing_power_of_two(height);
        let mut data = vec![0u8; width_hw as usize * height_hw as usize * 4];
        let animated = reader.info().animation_control.is_some();
        let src = &raw[..frame.buffer_size()];
        let channels = match frame.color_type {
            png::ColorType::Rgba => 4,
            png::ColorType::Rgb => 3,
            png::ColorType::GrayscaleAlpha => 2,
            png::ColorType::Grayscale => 1,
            png::ColorType::Indexed => return Err("indexed png after EXPAND".into()),
        };
        if !animated {
            let line = frame.line_size;
            for y in 0..height as usize {
                let row = &src[y * line..];
                for x in 0..width as usize {
                    let p = &row[x * channels..x * channels + channels];
                    let rgba = match channels {
                        2 if source_color == png::ColorType::Grayscale => {
                            let t = trns.as_ref().and_then(|t| t.first().copied());
                            [p[0], p[0], p[0], if Some(p[0]) == t { 0 } else { 0xFF }]
                        }
                        4 => [p[0], p[1], p[2], p[3]],
                        3 => [p[0], p[1], p[2], 0xFF],
                        2 => [p[0], p[0], p[0], p[1]],
                        _ => [p[0], p[0], p[0], 0xFF],
                    };
                    let o = (y * width_hw as usize + x) * 4;
                    data[o..o + 4].copy_from_slice(&rgba);
                }
            }
        }
        let mask = do_mask.then(|| {
            let (w, h) = (width as usize, height as usize);
            let mut m = vec![false; w * h];
            let alpha = |i: usize| data[((i / w) * width_hw as usize + i % w) * 4 + 3];
            match source_color {
                png::ColorType::Rgba => {
                    for (i, v) in m.iter_mut().enumerate() {
                        *v = alpha(i) != 0;
                    }
                }
                png::ColorType::Rgb if trns.is_some() => {
                    let transparent = (0..w * h).filter(|&i| alpha(i) == 0).count();
                    for v in m.iter_mut().take(transparent) {
                        *v = true;
                    }
                }
                _ => {}
            }
            m
        });
        Ok(ImageData {
            width,
            height,
            width_hw,
            height_hw,
            data,
            mask,
        })
    }
}
