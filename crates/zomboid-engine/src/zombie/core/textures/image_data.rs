//! zombie.core.textures.ImageData: the part NinePatchTextureAssetManager.startLoading uses, `new ImageData(InputStream,
//! false)` (PNGDecoder decoding RGBA into a power-of-two buffer). Not ported: the NativeImage constructor, mipmaps,
//! masks, alpha padding, premultiplied alpha and animated PNGs (APNG frames).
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
}

impl ImageData {
    /// zombie.core.textures.ImageData.ImageData(InputStream, boolean) with bDoMask false, a still PNG: PNGDecoder.decode
    /// into `4 * widthHw` stride as RGBA (palette through PLTE and tRNS, alpha 0xFF where the file has none; the png
    /// crate's EXPAND does the same expansion). 16-bit samples are cut to their high byte (STRIP_16); an animated PNG
    /// is decoded as its default image only (the APNG branch is not ported).
    pub fn from_png(bytes: &[u8]) -> Result<ImageData, String> {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
        let mut raw = vec![0u8; reader.output_buffer_size()];
        let frame = reader.next_frame(&mut raw).map_err(|e| e.to_string())?;
        let width = i32::try_from(frame.width).map_err(|_| "png width overflow")?;
        let height = i32::try_from(frame.height).map_err(|_| "png height overflow")?;
        let width_hw = smallest_encompassing_power_of_two(width);
        let height_hw = smallest_encompassing_power_of_two(height);
        let mut data = vec![0u8; width_hw as usize * height_hw as usize * 4];
        let src = &raw[..frame.buffer_size()];
        let channels = match frame.color_type {
            png::ColorType::Rgba => 4,
            png::ColorType::Rgb => 3,
            png::ColorType::GrayscaleAlpha => 2,
            png::ColorType::Grayscale => 1,
            png::ColorType::Indexed => return Err("indexed png after EXPAND".into()),
        };
        let line = frame.line_size;
        for y in 0..height as usize {
            let row = &src[y * line..];
            for x in 0..width as usize {
                let p = &row[x * channels..x * channels + channels];
                let rgba = match channels {
                    4 => [p[0], p[1], p[2], p[3]],
                    3 => [p[0], p[1], p[2], 0xFF],
                    2 => [p[0], p[0], p[0], p[1]],
                    _ => [p[0], p[0], p[0], 0xFF],
                };
                let o = (y * width_hw as usize + x) * 4;
                data[o..o + 4].copy_from_slice(&rgba);
            }
        }
        Ok(ImageData {
            width,
            height,
            width_hw,
            height_hw,
            data,
        })
    }
}
