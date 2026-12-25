//! The new character in the same world after death: `ISPostDeathUI` runs the creation screens again
//! (`CoopCharacterCreation`), which end in `setPlayerMouse(nil)`. The session's Lua and world stay; the host takes the
//! dead character's corpse and the new character's start (`take_respawn`), saves the old world scene without the old
//! player and makes one at the new place.
//! NOT PORTED: a second player (`setPlayerJoypad`), the rooms of the new spawn marked explored in the new scene.
use super::client_boot::MenuSession;
use super::exposed_player::{object, square_object, IsoPlayerObject};
use super::floor_items::with_factory;
use super::world_init_host::WorldStart;
use crate::se::krka::kahlua::vm::object::Object;
use crate::zombie::characters::iso_player::IsoPlayer;
use crate::zombie::game_states::game_loading_state::GameLoadingHost;
use crate::zombie::iso::iso_moving_object::IsoMovingObject;
use crate::zombie::iso::objects::iso_dead_body::{IsoDeadBody, ItemPlace};
use crate::zombie::scripting::objects::resource_location::ResourceLocation;

/// What the host does after `setPlayerMouse(nil)`.
pub struct Respawn {
    /// The new character on the square the spawn screen chose, in the same save
    pub start: WorldStart,
    /// The dead character, for `staticMovingObjects` of its square (the host sets `angle`)
    pub corpse: Option<((i32, i32, i32), IsoDeadBody)>,
}

impl MenuSession {
    /// zombie.Lua.LuaManager.GlobalObject.setPlayerMouse / addPlayerToWorld, with what
    /// zombie.util.AddCoopPlayer's AddToWorld does. None until the Lua asked for it.
    pub fn take_respawn(&mut self) -> Result<Option<Respawn>, String> {
        let asked = std::mem::take(&mut self.lm.statics.state.character_spawn.borrow_mut().respawn);
        if !asked {
            return Ok(None);
        }
        let old = self.world_load.player0.clone();
        let corpse = match &old {
            Some(p) => self.dead_body_of(p)?,
            None => None,
        };
        super::character_spawn::select_character(self)?;
        let (at, character) = {
            let pending = self.lm.statics.state.character_spawn.borrow();
            let [Some(x), Some(y), Some(z)] = pending.position else {
                return Err("setPlayerMouse: no spawn square".into());
            };
            let character = pending.selected.clone();
            ((x, y, z), character.ok_or("setPlayerMouse: no character")?)
        };
        let (x, y, z) = at;

        // new IsoPlayer(cell, getLuaPlayerDesc(), x, y, z); playerIndex 0, sqlId 1
        let desc = character.descriptor.clone();
        let visual = (&desc.human_visual).into();
        let player = IsoPlayer::new_local(x as f32, y as f32, z as f32, desc, visual);
        let now = self.lm.statics.platform.current_time_millis.get();
        let p = IsoPlayerObject::new(player, now);
        let load = &mut self.world_load;
        load.player0 = Some(p.clone());
        load.player = None;
        load.spawn_square = Some(at);
        load.inventory_given = None;
        load.follow = Default::default();
        let state = &self.lm.statics.state;
        let me = object(&p);
        *state.iso_player_instance.borrow_mut() = Some(me.clone());
        state.iso_players.borrow_mut()[0] = Some(me.clone());
        let square = square_object(state, x, y, z);
        p.set_current(Some(square.clone()));

        // addPlayerToWorld of a new player: traits, granted recipes, dir SE, OnNewGame
        let traits = super::character_spawn::lua_traits(self)?;
        let statics = self.lm.statics.clone();
        super::new_game_player::apply_traits(&statics, &mut self.lm.thread, &p, &traits)
            .map_err(|e| format!("applyTraits: {e:?}"))?;
        super::new_game_player::add_profession_recipes(&statics, &p)
            .map_err(|e| format!("granted recipes: {e:?}"))?;
        add_trait_recipes(self, &p, &traits)?;
        // IsoDirections.SE
        p.player.borrow_mut().character.moving.dir = 5;
        // createKeyRing looks for the building the player stands in
        statics.state.map_zones.borrow_mut().grid = self.world_load.meta_grid.take();
        let fired = self.fire("OnNewGame", &[me.clone(), Object::Userdata(square)]);
        self.world_load.meta_grid = statics.state.map_zones.borrow_mut().grid.take();
        fired?;
        self.fire("OnCreatePlayer", &[Object::Number(0.0), me])?;
        super::sound_host::stop_music(&statics, "PlayerDied")
            .map_err(|e| format!("stopMusic: {e:?}"))?;
        statics.state.character_spawn.borrow_mut().selected = None;

        let start = WorldStart {
            save_dir: std::path::PathBuf::from(GameLoadingHost::current_save_dir(self)),
            game_map: statics.state.game.borrow().game_map.clone(),
            game_time: self.game_time(),
            x: x as f32 + 0.5,
            y: y as f32 + 0.5,
            z: z as f32,
            character: Some(character),
            sandbox_bin: None,
        };
        Ok(Some(Respawn { start, corpse }))
    }

    /// zombie.iso.objects.IsoDeadBody(IsoGameCharacter) of the player: what it copies off the dead character. NOT PORTED:
    /// reanimation, blood and dirt, attached items. None without a square.
    fn dead_body_of(
        &self,
        p: &IsoPlayerObject,
    ) -> Result<Option<((i32, i32, i32), IsoDeadBody)>, String> {
        let Some(at) = p.current.borrow().as_ref().map(|q| (q.x, q.y, q.z)) else {
            return Ok(None);
        };
        let ip = p.player.borrow();
        let c = &ip.character;
        // `worn_items` indexes the loaded items; `items` is those without the ones that could not be made
        let id_of = |i: usize| {
            let item = match c.saved_items.get(..i) {
                Some(before) if !c.saved_items.is_empty() => {
                    c.saved_items.get(i)?.as_ref()?;
                    before.iter().filter(|o| o.is_some()).count()
                }
                _ => i,
            };
            Some(c.inventory.items.get(item)?.id)
        };
        let worn: Vec<ItemPlace> = ip
            .worn_items
            .iter()
            .filter_map(|(l, i)| Some((l.to_string(), id_of(*i)?)))
            .collect();
        let m = &c.moving;
        let mut moving = IsoMovingObject::at(m.x, m.y, m.z);
        moving.dir = m.dir;
        let mut body = IsoDeadBody {
            moving,
            female: c.descriptor.as_ref().is_some_and(|d| d.female),
            was_zombie: false,
            object_id: (0, 0),
            server: false,
            persistent_outfit_id: 0,
            outfit: None,
            desc: c.descriptor.clone(),
            zombie_rot_stage_at_death: c.visual.zombie_rot_stage,
            human_visual: c.visual.clone(),
            container: Some(Default::default()),
            worn_items: Vec::new(),
            attached_items: Vec::new(),
            death_time: self.game_time().get_world_age_hours() as f32,
            reanimate_time: 0.0,
            fall_on_front: false,
            killed_by_fall: false,
            was_skeleton: false,
            angle: 0.0,
            animal_rot_stage_at_death: 0,
            rotten_texture: None,
            skel_inv_icon: None,
            crawling: false,
            fake_dead: false,
            ragdoll_fall: false,
            died_bone_transforms: Vec::new(),
        };
        let mut not_written = Vec::new();
        with_factory(&self.lm.statics, |factory| {
            body.set_container(&c.inventory, &worn, &[], factory, &mut not_written)
        })
        .map_err(|e| format!("the corpse's inventory: {e:?}"))?;
        for e in not_written {
            eprintln!("an item of the corpse is saved without its last changes: {e}");
        }
        Ok(Some((at, body)))
    }
}

/// addPlayerToWorld: `getKnownRecipes().add` of every trait's granted recipes.
fn add_trait_recipes(
    m: &MenuSession,
    p: &IsoPlayerObject,
    traits: &[ResourceLocation],
) -> Result<(), String> {
    let client = m.lm.statics.state.client.borrow().clone();
    let client = client.ok_or("no client startup")?;
    let shared = client.shared.get().ok_or("no trait definitions")?;
    let mut player = p.player.borrow_mut();
    for t in traits {
        if let Some(i) = shared.traits.get(t) {
            let recipes = &shared.traits.definitions[i].granted_recipes;
            player
                .character
                .known_recipes
                .extend(recipes.iter().cloned());
        }
    }
    Ok(())
}
