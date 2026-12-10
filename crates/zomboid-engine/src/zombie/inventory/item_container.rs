//! zombie.inventory.ItemContainer: a container of an object, corpse or bag, as a save stores it.
use super::compress_identical_items;
use super::inventory_item::{InventoryItem, ItemFactory};
use crate::java_nio::{read_string, ByteBuffer};

/// zombie.inventory.ItemContainer, the loaded part.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ItemContainer {
    pub id: i32,
    pub r#type: String,
    pub explored: bool,
    /// zombie.inventory.ItemContainer.items: the items that could be created, in save order.
    pub items: Vec<InventoryItem>,
    pub has_been_looted: bool,
    pub capacity: i32,
    /// `!drawDirty`: the field starts true (so this false) and setDrawDirty(false) is the only writer the port has;
    /// the original's add/remove paths that set it again are not ported.
    pub draw_clean: bool,
    /// The bytes `load` read (the type through the capacity), kept so that a writer can be compared with the save the
    /// game wrote. Empty for a container that was not loaded.
    pub raw: Vec<u8>,
}

impl ItemContainer {
    /// zombie.inventory.ItemContainer.load: also returns `savedItems` (with the uncreatable ones as `None`), which
    /// worn and attached item indexes refer to.
    pub fn load(
        &mut self,
        b: &mut ByteBuffer,
        world_version: i32,
        factory: &dyn ItemFactory,
    ) -> Result<Vec<Option<InventoryItem>>, String> {
        let raw_start = b.position();
        self.r#type = read_string(b)?;
        self.explored = b.get()? != 0;
        let saved = compress_identical_items::load(b, world_version, factory)?;
        self.items = saved.iter().flatten().cloned().collect();
        self.has_been_looted = b.get()? != 0;
        self.capacity = b.get_int()?;
        self.raw = b.array()[raw_start..b.position()].to_vec();
        Ok(saved)
    }
}
