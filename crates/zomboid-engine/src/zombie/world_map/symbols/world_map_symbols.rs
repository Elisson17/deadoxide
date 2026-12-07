//! zombie.worldMap.symbols.WorldMapSymbols: the symbols (notes and stamps) a player draws on a map item, as a save stores them.
use crate::java_nio::{read_string, write_string, ByteBuffer, ByteBufferWriter};
use crate::zombie::core::math::pz_math;

/// zombie.worldMap.symbols.WorldMapBaseSymbol, the saved fields.
#[derive(Clone, Debug, PartialEq)]
pub struct WorldMapBaseSymbol {
    pub x: f32,
    pub y: f32,
    pub anchor_x: f32,
    pub anchor_y: f32,
    pub scale: f32,
    /// `setRotation`: wrapped into [0, 360).
    pub rotation: f32,
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
    pub collide: bool,
    pub match_perspective: bool,
    pub apply_zoom: bool,
    /// `None` keeps the field initialiser.
    pub min_zoom: Option<f32>,
    pub max_zoom: Option<f32>,
}

/// zombie.worldMap.symbols.WorldMapSymbols.WorldMapSymbolType: the text and texture symbol classes.
#[derive(Clone, Debug, PartialEq)]
pub enum WorldMapSymbol {
    /// zombie.worldMap.symbols.WorldMapTextSymbol
    Text {
        base: WorldMapBaseSymbol,
        text: String,
        translated: bool,
        /// `None` before symbols version 2 (the field initialiser stays).
        layer_id: Option<String>,
    },
    /// zombie.worldMap.symbols.WorldMapTextureSymbol
    Texture {
        base: WorldMapBaseSymbol,
        symbol_id: String,
    },
}

/// zombie.worldMap.symbols.WorldMapSymbols, the saved part.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorldMapSymbols {
    pub symbols: Vec<WorldMapSymbol>,
}

/// zombie.worldMap.symbols.SymbolSaveData: the font names that text symbols refer to by index.
struct SymbolSaveData {
    symbols_version: i16,
    index_to_font_name: Vec<String>,
}

impl SymbolSaveData {
    /// zombie.worldMap.symbols.SymbolSaveData.load: an unsigned byte count, then the names.
    fn load(&mut self, b: &mut ByteBuffer) -> Result<(), String> {
        let num_fonts = i32::from(b.get()?) & 255;
        for _ in 0..num_fonts {
            self.index_to_font_name.push(read_string(b)?);
        }
        Ok(())
    }
}

impl WorldMapBaseSymbol {
    /// zombie.worldMap.symbols.WorldMapBaseSymbol.load
    fn load(b: &mut ByteBuffer, save_data: &SymbolSaveData) -> Result<Self, String> {
        let x = b.get_float()?;
        let y = b.get_float()?;
        let anchor_x = b.get_float()?;
        let anchor_y = b.get_float()?;
        let scale = b.get_float()?;
        let rotation = if save_data.symbols_version >= 2 {
            pz_math::wrap(b.get_float()?, 0.0, 360.0)
        } else {
            0.0
        };
        let unit = |v: i8| (i32::from(v) & 255) as f32 / 255.0;
        let r = unit(b.get()?);
        let g = unit(b.get()?);
        let bl = unit(b.get()?);
        let a = unit(b.get()?);
        let collide = b.get()? != 0;
        let mut s = WorldMapBaseSymbol {
            x,
            y,
            anchor_x,
            anchor_y,
            scale,
            rotation,
            r,
            g,
            b: bl,
            a,
            collide,
            match_perspective: false,
            // field initialiser
            apply_zoom: true,
            min_zoom: None,
            max_zoom: None,
        };
        if save_data.symbols_version >= 2 {
            let flags = i32::from(b.get()?) & 255;
            s.match_perspective = flags & 1 != 0;
            s.apply_zoom = flags & 2 != 0;
            if flags & 4 != 0 {
                s.min_zoom = Some(pz_math::clamp(b.get_float()?, 0.0, 24.0));
            }
            if flags & 8 != 0 {
                s.max_zoom = Some(pz_math::clamp(b.get_float()?, 0.0, 24.0));
            }
        }
        Ok(s)
    }

    /// zombie.worldMap.symbols.WorldMapBaseSymbol.save
    fn save(&self, w: &mut ByteBufferWriter) {
        w.put_float(self.x);
        w.put_float(self.y);
        w.put_float(self.anchor_x);
        w.put_float(self.anchor_y);
        w.put_float(self.scale);
        w.put_float(self.rotation);
        w.put((self.r * 255.0f32) as i32 as i8);
        w.put((self.g * 255.0f32) as i32 as i8);
        w.put((self.b * 255.0f32) as i32 as i8);
        w.put((self.a * 255.0f32) as i32 as i8);
        w.put(i8::from(self.collide));
        let min_zoom = self.min_zoom.unwrap_or(0.0f32);
        let max_zoom = self.max_zoom.unwrap_or(24.0f32);
        let mut flags: i8 = 0;
        if self.match_perspective {
            flags |= 1;
        }
        if self.apply_zoom {
            flags |= 2;
        }
        if min_zoom != 0.0f32 {
            flags |= 4;
        }
        if max_zoom != 24.0f32 {
            flags |= 8;
        }
        w.put(flags);
        if min_zoom != 0.0f32 {
            w.put_float(min_zoom);
        }
        if max_zoom != 24.0f32 {
            w.put_float(max_zoom);
        }
    }
}

impl WorldMapSymbols {
    /// zombie.worldMap.symbols.WorldMapSymbols.load into a new list (a map item's own symbols).
    pub fn load(b: &mut ByteBuffer) -> Result<Self, String> {
        let mut out = WorldMapSymbols::default();
        out.load_into(b)?;
        Ok(out)
    }

    /// zombie.worldMap.symbols.WorldMapSymbols.save (version 2 + `SymbolSaveData.save` font table).
    pub fn save(&self, w: &mut ByteBufferWriter) {
        w.put_short(2);
        let mut unique_fonts: Vec<&str> = Vec::new();
        for sym in &self.symbols {
            if let WorldMapSymbol::Text { layer_id, .. } = sym {
                let id = layer_id.as_deref().unwrap_or("text-note");
                if !unique_fonts.contains(&id) {
                    unique_fonts.push(id);
                }
            }
        }
        let ordered_indices = crate::java::hash_map_order(&unique_fonts);
        let ordered_fonts: Vec<&str> = ordered_indices
            .iter()
            .map(|&i| unique_fonts[i])
            .collect();
        w.put(ordered_fonts.len() as i8);
        for &font in &ordered_fonts {
            write_string(w, Some(font));
        }
        w.put_int(self.symbols.len() as i32);
        for sym in &self.symbols {
            match sym {
                WorldMapSymbol::Text {
                    base,
                    text,
                    translated,
                    layer_id,
                } => {
                    w.put(0);
                    base.save(w);
                    write_string(w, Some(text.as_str()));
                    w.put(i8::from(*translated));
                    let lid = layer_id.as_deref().unwrap_or("text-note");
                    let idx = ordered_fonts
                        .iter()
                        .position(|&f| f == lid)
                        .unwrap_or(0);
                    w.put(idx as i8);
                }
                WorldMapSymbol::Texture { base, symbol_id } => {
                    w.put(1);
                    base.save(w);
                    write_string(w, Some(symbol_id.as_str()));
                }
            }
        }
    }

    /// zombie.worldMap.symbols.WorldMapSymbols.load: a version (1 or 2), the font table (version 2), then the
    /// symbols, each a type byte (0 text, 1 texture) and its fields. The symbols are appended to the ones the list
    /// has, one at a time: a failure part-way keeps the symbols read before it (the original adds a symbol only
    /// after its own `load` returned).
    pub fn load_into(&mut self, b: &mut ByteBuffer) -> Result<(), String> {
        let symbols_version = b.get_short()?;
        if !(1..=2).contains(&symbols_version) {
            return Err(format!(
                "java.io.IOException: unknown map symbols version {symbols_version}"
            ));
        }
        let mut save_data = SymbolSaveData {
            symbols_version,
            index_to_font_name: Vec::new(),
        };
        if symbols_version >= 2 {
            save_data.load(b)?;
        }
        let symbol_count = b.get_int()?;
        for _ in 0..symbol_count.max(0) {
            let symbol_type = b.get()?;
            let symbol = match symbol_type {
                // WorldMapTextSymbol.load
                0 => {
                    let base = WorldMapBaseSymbol::load(b, &save_data)?;
                    let text = read_string(b)?;
                    let translated = b.get()? != 0;
                    let layer_id = if symbols_version >= 2 {
                        let font_index = (i32::from(b.get()?) & 255) as usize;
                        Some(
                            save_data
                                .index_to_font_name
                                .get(font_index)
                                .cloned()
                                .unwrap_or_else(|| "text-note".to_string()),
                        )
                    } else {
                        None
                    };
                    WorldMapSymbol::Text {
                        base,
                        text,
                        translated,
                        layer_id,
                    }
                }
                // WorldMapTextureSymbol.load
                1 => {
                    let base = WorldMapBaseSymbol::load(b, &save_data)?;
                    WorldMapSymbol::Texture {
                        base,
                        symbol_id: read_string(b)?,
                    }
                }
                t => return Err(format!("java.io.IOException: unknown map symbol type {t}")),
            };
            self.symbols.push(symbol);
        }
        Ok(())
    }

    /// zombie.inventory.types.MapItem.LoadWorldMap over the bytes of `map_symbols.bin` (`None` is a missing file):
    /// the "WMSY" magic, the world version, then `load` into the world map's symbols. The original logs a failure
    /// and keeps what was loaded; this returns the error.
    pub fn load_world_map(&mut self, data: Option<&[u8]>) -> Result<(), String> {
        let Some(data) = data else {
            return Ok(());
        };
        // read into SliceY.SliceBuffer, limited to the file's length
        let mut b = ByteBuffer::wrap_slice_buffer(data);
        if b.get_bytes(4)? != b"WMSY" {
            return Err("java.io.IOException: does not appear to be map_symbols.bin".to_string());
        }
        let _world_version = b.get_int()?;
        self.load_into(&mut b)
    }
}
