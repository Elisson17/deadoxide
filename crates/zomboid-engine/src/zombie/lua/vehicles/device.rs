//! zombie.radio.devices.DeviceData of a vehicle's radio and of a Radio item, as far as `Vehicles.Create.Radio` and
//! `Vehicles.InstallComplete.Radio` use it, and its updates. NOT PORTED: signals, most sounds, media, headphones, the device window's
//! presets list.
#![allow(clippy::neg_cmp_op_on_partial_ord)] // the comparisons as written in Java: a NaN takes the same branch
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use super::part::{Item, VehiclePartObject};
use super::sounds::play_world_sound;
use super::Cx;
use crate::se::krka::kahlua::vm::object::{JavaClass, Userdata};
use crate::zombie::inventory::inventory_item::ItemKind;
use crate::zombie::inventory::item_picker_roll::{
    script_bool, script_float, script_int, script_str,
};
use crate::zombie::lua::container_items::with_script_and_all;
use crate::zombie::lua::exposed_game_time::with_game_time;
use crate::zombie::lua::exposed_inventory_item::write_item;
use crate::zombie::lua::exposed_methods::{
    bool_arg, float_arg, int_arg, npe, ret, ret_bool, ret_float, ret_int, ret_str, string_arg_nn,
    this, ud, want_args,
};
use crate::zombie::lua::exposer::{class_named, Fail, Imp};
use crate::zombie::lua::item_place::item_of;
use crate::zombie::radio::devices::device_data::DeviceData;

/// A DeviceData as a Lua value, with its `parent`.
pub struct DeviceObject {
    pub data: RefCell<DeviceData>,
    pub part: Weak<VehiclePartObject>,
    pub item: Option<Item>,
    /// DeviceData.lastMinuteStamp and listenCnt, not saved
    last_minute_stamp: Cell<i64>,
    listen_cnt: Cell<i32>,
}

impl Userdata for DeviceObject {
    fn class(&self) -> &'static JavaClass {
        class_named("zombie.radio.devices.DeviceData")
    }
    fn java_to_string(&self) -> String {
        super::java_name("zombie.radio.devices.DeviceData", self)
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

/// The order java.util.HashMap<Integer, V> walks its entries in: by bucket (the entries of one bucket by key here,
/// by insertion there).
fn java_order(map: &HashMap<i32, String>) -> Vec<(i32, String)> {
    let mut buckets = 16u32;
    while map.len() as u32 > buckets / 4 * 3 {
        buckets *= 2;
    }
    let mut all: Vec<_> = map.iter().map(|(k, v)| (*k, v.clone())).collect();
    all.sort_by_key(|(k, _)| {
        let h = *k as u32;
        ((h ^ (h >> 16)) & (buckets - 1), *k)
    });
    all
}

fn channels(cx: &Cx, category: &str) -> Vec<(i32, String)> {
    let r = cx.s.state.radio.borrow();
    r.radio
        .names
        .get_channel_list(category)
        .map_or_else(Vec::new, java_order)
}

/// zombie.radio.devices.DevicePresets.addPreset
fn add_preset(d: &mut DeviceData, name: String, frequency: i32) {
    if let Some(p) = d.presets.as_mut() {
        if (p.presets.len() as i32) < p.max_presets {
            p.presets.push((name, frequency));
        }
    }
}

/// zombie.radio.devices.DeviceData.generatePresets
fn generate_presets(cx: &mut Cx, d: &mut DeviceData) -> Result<(), Fail> {
    d.presets = match d.presets.take() {
        Some(mut p) => {
            p.presets.clear();
            Some(p)
        }
        None => DeviceData::new().presets,
    };
    let range = d.min_channel_range..=d.max_channel_range;
    if d.is_television {
        for (f, name) in channels(cx, "Television") {
            if range.contains(&f) {
                add_preset(d, name, f);
            }
        }
        return Ok(());
    }
    let mut chance = if d.two_way { 100 } else { 300 };
    if d.is_high_tier {
        chance = 800;
    }
    let mut lists = vec![("Emergency", chance)];
    let chance = if d.two_way { 100 } else { 800 };
    lists.push(("Radio", chance));
    if d.two_way {
        lists.push(("Amateur", chance));
    }
    if d.is_high_tier {
        lists.push(("Military", 10));
    }
    for (category, chance) in lists {
        for (f, name) in channels(cx, category) {
            if range.contains(&f) && cx.rand(|r| r.next(1000))? < chance {
                add_preset(d, name, f);
            }
        }
    }
    Ok(())
}

/// zombie.radio.devices.DeviceData.setRandomChannel
fn set_random_channel(cx: &mut Cx, d: &mut DeviceData) -> Result<(), Fail> {
    let presets = d.presets.as_ref().map_or(&[][..], |p| &p.presets);
    if presets.is_empty() {
        let (min, max) = (d.min_channel_range, d.max_channel_range);
        let c = cx.rand(|r| r.next_range(min, max))?;
        d.channel = c - c % 200;
    } else {
        let n = presets.len() as i32;
        let r = cx.rand(|r| r.next_range(0, n))?;
        d.channel = presets[r as usize].1;
    }
    Ok(())
}

fn use_delta(v: f32) -> f32 {
    v / 60.0
}
fn channel_range(v: i32, or: i32) -> i32 {
    if (200..=1_000_000).contains(&v) {
        v
    } else {
        or
    }
}

/// Radio.getDeviceData of an item: the saved one, or the one zombie.scripting.objects.Item.InstanceItem sets up.
/// PLACEHOLDER: InstanceItem draws the presets and the channel when the item is made, here when Lua first asks.
pub fn item_device(cx: &mut Cx, item: &Item) -> Result<Rc<DeviceObject>, Fail> {
    let (saved, fresh) = with_script_and_all(cx.s, item, |i, s, _| {
        let saved = match &i.kind {
            ItemKind::Radio(_, r) => Some(r.device_data.clone()),
            _ => None,
        };
        let mut d = DeviceData::new();
        if let Some(name) = script_str(s, "displayName") {
            d.device_name = name.to_owned();
        }
        d.two_way = script_bool(s, "twoWay");
        d.transmit_range = script_int(s, "transmitRange").max(0);
        d.mic_range = script_int(s, "micRange");
        d.base_volume_range = script_float(s, "baseVolumeRange");
        d.is_portable = script_bool(s, "isPortable");
        d.is_television = script_bool(s, "isTelevision");
        d.min_channel_range = channel_range(script_int(s, "minChannel"), 200);
        d.max_channel_range = channel_range(script_int(s, "maxChannel"), 1_000_000);
        d.is_battery_powered = script_bool(s, "usesBattery");
        d.is_high_tier = script_bool(s, "isHighTier");
        d.use_delta = use_delta(script_float(s, "useDelta"));
        d.media_type = script_int(s, "acceptMediaType") as i8;
        d.no_transmit = script_bool(s, "noTransmit");
        (saved, d)
    })?;
    let data = match saved.ok_or_else(npe)? {
        Some(d) => d,
        None => {
            let mut d = fresh;
            generate_presets(cx, &mut d)?;
            set_random_channel(cx, &mut d)?;
            d
        }
    };
    let o = Rc::new(DeviceObject {
        data: RefCell::new(data),
        part: Weak::new(),
        item: Some(item.clone()),
        last_minute_stamp: Cell::new(-1),
        listen_cnt: Cell::new(0),
    });
    o.keep()?;
    Ok(o)
}

impl DeviceObject {
    /// zombie.vehicles.VehiclePart.createSignalDevice's new DeviceData(this)
    pub fn of_part(part: &Rc<VehiclePartObject>, data: Option<DeviceData>) -> Rc<Self> {
        Rc::new(DeviceObject {
            data: RefCell::new(data.unwrap_or_default()),
            part: Rc::downgrade(part),
            item: None,
            last_minute_stamp: Cell::new(-1),
            listen_cnt: Cell::new(0),
        })
    }
    /// zombie.vehicles.VehiclePart.updateSignalDevice and zombie.radio.devices.DeviceData.update, of a vehicle's
    /// radio. The player is taken to be in range (BaseVehicle.playerWithinBounds is true at nearly any distance).
    /// NOT PORTED: the static noises and texts, IsoGenerator.updateGenerator.
    pub(super) fn update_signal_device(&self, cx: &mut Cx) -> Result<(), Fail> {
        let mut now = 0;
        with_game_time(cx.s, |g| now = g.minutes_stamp);
        if self.last_minute_stamp.get() == -1 {
            self.last_minute_stamp.set(now);
        }
        if now > self.last_minute_stamp.get() {
            let diff = now - self.last_minute_stamp.replace(now);
            let count = (i64::from(self.listen_cnt.get()) + diff) as i32;
            let count = if count >= 10 { 0 } else { count };
            self.listen_cnt.set(count);
            let mut d = self.data.borrow_mut();
            if d.is_turned_on && (count == 0 || count == 5) {
                let mut r = cx.s.state.radio.borrow_mut();
                r.radio
                    .player_listens_channel(d.channel, true, d.is_television);
            }
            if d.is_turned_on && d.is_battery_powered && d.power_delta > 0.0 {
                d.power_delta = (d.power_delta - d.use_delta * diff as f32).clamp(0.0, 1.0);
            }
        }
        let (on, flat) = {
            let d = self.data.borrow();
            let flat = d.is_battery_powered && d.power_delta <= 0.0;
            (d.is_turned_on, flat)
        };
        if on && (flat || !self.can_be_powered_here(cx)?) {
            self.data.borrow_mut().is_turned_on = false;
            self.last_minute_stamp.set(-1);
        }
        Ok(())
    }
    /// An item's state goes back to the item.
    pub fn keep(&self) -> Result<(), Fail> {
        let Some(item) = &self.item else {
            return Ok(());
        };
        let data = self.data.borrow().clone();
        write_item(&item_of(item)?.place(), |i| {
            if let ItemKind::Radio(_, r) = &mut i.kind {
                r.device_data = Some(data);
            }
        })
    }
    /// zombie.radio.devices.DeviceData.canBePoweredHere. NOT PORTED: a device in the world
    fn can_be_powered_here(&self, cx: &mut Cx) -> Result<bool, Fail> {
        if self.data.borrow().is_battery_powered {
            return Ok(true);
        }
        let Some(part) = self.part.upgrade() else {
            return Ok(false);
        };
        // VehiclePart.hasDevicePower: the vehicle's battery has charge
        Ok(!part.is_inventory_item_uninstalled() && part.owner()?.get_battery_charge(cx)? > 0.0)
    }
}

macro_rules! get {
    ($ret:ident, |$d:ident| $e:expr) => {{
        let f: Imp = |_, _, cf, n| {
            want_args(n, true, 0)?;
            let u = this::<DeviceObject>(cf)?;
            let o = u.as_any().downcast_ref::<DeviceObject>().ok_or_else(npe)?;
            let v = {
                let $d = o.data.borrow();
                $e
            };
            $ret(cf, v)
        };
        f
    }};
}
macro_rules! set {
    ($arg:ident, |$d:ident, $v:ident| $e:expr) => {{
        let f: Imp = |_, _, cf, n| {
            want_args(n, true, 1)?;
            let u = this::<DeviceObject>(cf)?;
            let o = u.as_any().downcast_ref::<DeviceObject>().ok_or_else(npe)?;
            let $v = $arg(cf, 1)?;
            {
                let mut $d = o.data.borrow_mut();
                $e;
            }
            o.keep()?;
            Ok(0)
        };
        f
    }};
}

macro_rules! draw {
    (|$cx:ident, $d:ident| $e:expr) => {{
        let f: Imp = |s, t, cf, n| {
            want_args(n, true, 0)?;
            let u = this::<DeviceObject>(cf)?;
            let o = u.as_any().downcast_ref::<DeviceObject>().ok_or_else(npe)?;
            let $cx = &mut Cx { s, t };
            let mut data = o.data.borrow().clone();
            {
                let $d = &mut data;
                $e
            }
            *o.data.borrow_mut() = data;
            o.keep()?;
            Ok(0)
        };
        f
    }};
}

pub fn method(name: &str) -> Option<Imp> {
    Some(match name {
        "getDeviceName" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let u = this::<DeviceObject>(cf)?;
            let o = u.as_any().downcast_ref::<DeviceObject>().ok_or_else(npe)?;
            let v = o.data.borrow().device_name.clone();
            ret_str(cf, Some(&v))
        },
        "getIsTwoWay" => get!(ret_bool, |d| d.two_way),
        "getTransmitRange" => get!(ret_int, |d| d.transmit_range),
        "getMicRange" => get!(ret_int, |d| d.mic_range),
        "getMicIsMuted" => get!(ret_bool, |d| d.mic_is_muted),
        "getBaseVolumeRange" => get!(ret_float, |d| d.base_volume_range),
        "getDeviceVolume" => get!(ret_float, |d| d.device_volume),
        "getIsPortable" => get!(ret_bool, |d| d.is_portable),
        "getIsTelevision" | "isTelevision" => get!(ret_bool, |d| d.is_television),
        "getIsHighTier" => get!(ret_bool, |d| d.is_high_tier),
        "getIsTurnedOn" => get!(ret_bool, |d| d.is_turned_on),
        "getChannel" => get!(ret_int, |d| d.channel),
        "getMinChannelRange" => get!(ret_int, |d| d.min_channel_range),
        "getMaxChannelRange" => get!(ret_int, |d| d.max_channel_range),
        "getIsBatteryPowered" => get!(ret_bool, |d| d.is_battery_powered),
        "getHasBattery" => get!(ret_bool, |d| d.has_battery),
        "getPower" => get!(ret_float, |d| d.power_delta),
        "getUseDelta" => get!(ret_float, |d| d.use_delta),
        "getHeadphoneType" => get!(ret_int, |d| d.headphone_type),
        "getMediaIndex" => get!(ret_int, |d| i32::from(d.media_index)),
        "getMediaType" => get!(ret_int, |d| i32::from(d.media_type)),
        "hasMedia" => get!(ret_bool, |d| d.media_index >= 0),
        "isNoTransmit" => get!(ret_bool, |d| d.no_transmit),
        // no media plays and no signal arrives: NOT PORTED
        "isPlayingMedia" | "isReceivingSignal" => get!(ret_bool, |_d| false),
        "isVehicleDevice" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let u = this::<DeviceObject>(cf)?;
            let o = u.as_any().downcast_ref::<DeviceObject>().ok_or_else(npe)?;
            ret_bool(cf, o.item.is_none())
        },
        "isInventoryDevice" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let u = this::<DeviceObject>(cf)?;
            let o = u.as_any().downcast_ref::<DeviceObject>().ok_or_else(npe)?;
            ret_bool(cf, o.item.is_some())
        },
        "isIsoDevice" => get!(ret_bool, |_d| false),
        "setDeviceName" => set!(string_arg_nn, |d, v| d.device_name = v),
        "setIsTwoWay" => set!(bool_arg, |d, v| d.two_way = v),
        "setTransmitRange" => set!(int_arg, |d, v| d.transmit_range = v.max(0)),
        "setMicRange" => set!(int_arg, |d, v| d.mic_range = v),
        "setMicIsMuted" => set!(bool_arg, |d, v| d.mic_is_muted = v),
        "setBaseVolumeRange" => set!(float_arg, |d, v| d.base_volume_range = v),
        "setDeviceVolume" => set!(float_arg, |d, v| d.device_volume = v.clamp(0.0, 1.0)),
        "setIsPortable" => set!(bool_arg, |d, v| d.is_portable = v),
        "setIsTelevision" => set!(bool_arg, |d, v| d.is_television = v),
        "setIsHighTier" => set!(bool_arg, |d, v| d.is_high_tier = v),
        "setMinChannelRange" => {
            set!(int_arg, |d, v| d.min_channel_range = channel_range(v, 200))
        }
        "setMaxChannelRange" => {
            set!(int_arg, |d, v| d.max_channel_range =
                channel_range(v, 1_000_000))
        }
        "setIsBatteryPowered" => set!(bool_arg, |d, v| d.is_battery_powered = v),
        "setPower" => set!(float_arg, |d, v| d.power_delta = v.clamp(0.0, 1.0)),
        "setUseDelta" => set!(float_arg, |d, v| d.use_delta = use_delta(v)),
        "setHeadphoneType" => set!(int_arg, |d, v| d.headphone_type = v),
        "setMediaType" => set!(int_arg, |d, v| d.media_type = v as i8),
        "setNoTransmit" => set!(bool_arg, |d, v| d.no_transmit = v),
        "setChannelRaw" => set!(int_arg, |d, v| d.channel = v),
        // DeviceData.setChannel(c, true): a vehicle radio zaps. NOT PORTED: the sound of the other devices
        "setChannel" => |s, t, cf, n| {
            want_args(n, true, 1)?;
            let u = this::<DeviceObject>(cf)?;
            let o = u.as_any().downcast_ref::<DeviceObject>().ok_or_else(npe)?;
            let v = int_arg(cf, 1)?;
            let (in_range, on, tv) = {
                let mut d = o.data.borrow_mut();
                let in_range = v >= d.min_channel_range && v <= d.max_channel_range;
                if in_range {
                    d.channel = v;
                }
                (in_range, d.is_turned_on, d.is_television)
            };
            if in_range {
                if let Some(part) = o.part.upgrade() {
                    let (x, y, z) = part.owner()?.xyz();
                    play_world_sound(&Cx { s, t }, "VehicleRadioZap", [x, y, z], None);
                }
                if on {
                    let mut r = s.state.radio.borrow_mut();
                    r.radio.player_listens_channel(v, true, tv);
                }
                o.keep()?;
            }
            Ok(0)
        },
        "generatePresets" => draw!(|cx, d| generate_presets(cx, d)?),
        "setRandomChannel" => draw!(|cx, d| set_random_channel(cx, d)?),
        "addEmergencyChannel" => draw!(|cx, d| {
            if !d.is_television {
                for (f, name) in channels(cx, "Emergency") {
                    add_preset(d, name, f);
                }
            }
        }),
        "transmitPresets" => |_, _, _, n| {
            want_args(n, true, 0)?;
            Ok(0)
        },
        "canBePoweredHere" => |s, t, cf, n| {
            want_args(n, true, 0)?;
            let u = this::<DeviceObject>(cf)?;
            let o = u.as_any().downcast_ref::<DeviceObject>().ok_or_else(npe)?;
            let v = o.can_be_powered_here(&mut Cx { s, t })?;
            ret_bool(cf, v)
        },
        "setIsTurnedOn" => |s, t, cf, n| {
            want_args(n, true, 1)?;
            let u = this::<DeviceObject>(cf)?;
            let o = u.as_any().downcast_ref::<DeviceObject>().ok_or_else(npe)?;
            let on = bool_arg(cf, 1)?;
            let powered = o.can_be_powered_here(&mut Cx { s, t })?;
            {
                let mut d = o.data.borrow_mut();
                let flat = d.is_battery_powered && !(d.power_delta > 0.0);
                d.is_turned_on = powered && !flat && on;
                if !d.is_turned_on {
                    o.last_minute_stamp.set(-1);
                }
            }
            o.keep()?;
            Ok(0)
        },
        "getParent" => |_, _, cf, n| {
            want_args(n, true, 0)?;
            let u = this::<DeviceObject>(cf)?;
            let o = u.as_any().downcast_ref::<DeviceObject>().ok_or_else(npe)?;
            let v = match &o.item {
                Some(i) => crate::se::krka::kahlua::vm::object::Object::Userdata(i.clone()),
                None => ud(o.part.upgrade().ok_or_else(npe)?),
            };
            ret(cf, v)
        },
        _ => return None,
    })
}
