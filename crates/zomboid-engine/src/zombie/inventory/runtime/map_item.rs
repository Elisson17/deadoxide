//! zombie.inventory.types.MapItem: map id and saved `WorldMapSymbols`.
use crate::java_nio::{read_string, write_string, ByteBuffer, ByteBufferWriter};
use crate::zombie::world_map::symbols::world_map_symbols::SymbolsRef;

/// zombie.inventory.types.MapItem: the fields that class adds to `InventoryItem`.
#[derive(Clone, Debug, Default)]
pub struct MapItemData {
    pub map_id: Option<String>,
    pub symbols: SymbolsRef,
}

impl MapItemData {
    /// zombie.inventory.types.MapItem.save (after `super.save`).
    pub fn save(&self, w: &mut ByteBufferWriter) {
        write_string(w, self.map_id.as_deref());
        self.symbols.borrow().save(w);
    }

    /// zombie.inventory.types.MapItem.load (after `super.load`).
    pub fn load(&mut self, b: &mut ByteBuffer) -> Result<(), String> {
        self.map_id = Some(read_string(b)?);
        let mut symbols = self.symbols.borrow_mut();
        symbols.symbols.clear();
        symbols.load_into(b)
    }
}
