//! zombie.inventory.types.Moveable: world sprite and light fields.
use crate::java_nio::{read_string, write_string, ByteBuffer, ByteBufferWriter};

/// zombie.inventory.types.Moveable: the fields that class adds to `InventoryItem`.
#[derive(Clone, Debug)]
pub struct MoveableData {
    pub world_sprite: String,
    pub is_light: bool,
    pub light_use_battery: bool,
    pub light_has_battery: bool,
    pub light_bulb_item: Option<String>,
    pub light_power: f32,
    pub light_delta: f32,
    pub light_r: f32,
    pub light_g: f32,
    pub light_b: f32,
    pub custom_item: Option<String>,
}

impl Default for MoveableData {
    fn default() -> Self {
        Self {
            world_sprite: String::new(),
            is_light: false,
            light_use_battery: false,
            light_has_battery: false,
            light_bulb_item: Some("Base.LightBulb".to_string()),
            light_power: 0.0,
            light_delta: 2.5e-4,
            light_r: 1.0,
            light_g: 1.0,
            light_b: 1.0,
            custom_item: None,
        }
    }
}

impl MoveableData {
    /// zombie.inventory.types.Moveable.save (after `super.save`).
    pub fn save(&self, w: &mut ByteBufferWriter) {
        write_string(w, Some(&self.world_sprite));
        w.put(i8::from(self.is_light));
        if self.is_light {
            w.put(i8::from(self.light_use_battery));
            w.put(i8::from(self.light_has_battery));
            w.put(i8::from(self.light_bulb_item.is_some()));
            if let Some(s) = &self.light_bulb_item {
                write_string(w, Some(s));
            }
            w.put_float(self.light_power);
            w.put_float(self.light_delta);
            w.put_float(self.light_r);
            w.put_float(self.light_g);
            w.put_float(self.light_b);
        }
    }

    /// zombie.inventory.types.Moveable.load (after `super.load`).
    pub fn load(&mut self, b: &mut ByteBuffer) -> Result<(), String> {
        self.world_sprite = read_string(b)?;
        self.is_light = b.get()? != 0;
        if self.is_light {
            self.light_use_battery = b.get()? != 0;
            self.light_has_battery = b.get()? != 0;
            if b.get()? != 0 {
                self.light_bulb_item = Some(read_string(b)?);
            }
            self.light_power = b.get_float()?;
            self.light_delta = b.get_float()?;
            self.light_r = b.get_float()?;
            self.light_g = b.get_float()?;
            self.light_b = b.get_float()?;
        }
        Ok(())
    }
}
