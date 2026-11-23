//! zombie.input.JoypadAxis2d: the controller's sticks, kept by constant name.

/// JoypadAxis2d.values, in declaration order (the axis suppliers need a controller: not ported).
pub const VALUES: [&str; 2] = ["LeftStick", "RightStick"];

/// zombie.input.JoypadAxis2d.getAxes: the static `values` array.
pub fn get_axes() -> &'static [&'static str] {
    &VALUES
}

#[cfg(test)]
mod tests {
    #[test]
    fn get_axes_is_values_in_ordinal_order() {
        let m = crate::zombie::input::joypad_button::tests::measured_constants(
            "zombie.input.JoypadAxis2d",
        );
        assert_eq!(super::get_axes(), m.as_slice());
    }
}
