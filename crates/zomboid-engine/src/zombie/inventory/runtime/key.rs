//! zombie.inventory.types.Key: key/padlock state and serialization.
use crate::java::Random;
use crate::java_nio::{ByteBuffer, ByteBufferWriter};
use crate::zombie::core::random::rand_abstract::RandAbstract;

/// zombie.inventory.types.Key: the fields that class adds to `InventoryItem`.
#[derive(Clone, Debug)]
pub struct KeyData {
    /// `Key.keyId` (shadows `InventoryItem.keyId`).
    pub key_id: i32,
    pub padlock: bool,
    pub number_of_key: i32,
    pub digital_padlock: bool,
}

impl KeyData {
    /// zombie.inventory.types.Key.setKeyId
    pub fn set_key_id(&mut self, mut key_id: i32, rand: &mut RandAbstract<Random>) {
        if key_id == -1 {
            key_id = rand.next(10_000_000);
        }
        self.key_id = key_id;
    }

    /// zombie.inventory.types.Key.save (after `super.save`).
    pub fn save(&self, w: &mut ByteBufferWriter) {
        w.put_int(self.key_id);
        w.put(self.number_of_key as i8);
    }

    /// zombie.inventory.types.Key.load (after `super.load`).
    pub fn load(
        &mut self,
        b: &mut ByteBuffer,
        rand: &mut RandAbstract<Random>,
    ) -> Result<(), String> {
        let key_id = b.get_int()?;
        let number_of_key = i32::from(b.get()?);
        self.set_key_id(key_id, rand);
        self.number_of_key = number_of_key;
        Ok(())
    }
}
