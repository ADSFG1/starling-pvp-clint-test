//! Starling's part of extras.rs: Starling's own switches in `sunrise-extras.txt`. Extras keeps
//! them as lines no setting of Sunrise's reads (`unknown`), so a sync with Sunrise meets only
//! the `mod` line.

use super::Extras;

/// Bedrock Inventory: the creative screen with the inventory and a crafting grid beside it, as
/// Bedrock's. On unless its line says otherwise.
const BEDROCK_INVENTORY: &str = "bedrockInventory";

impl Extras {
    /// Bedrock Inventory, on by default.
    pub fn bedrock_inventory(&self) -> bool {
        self.starling_flag(BEDROCK_INVENTORY).unwrap_or(true)
    }
    pub fn set_bedrock_inventory(&mut self, on: bool) {
        self.set_starling_flag(BEDROCK_INVENTORY, on);
    }
    /// The value of one of Starling's switches, when its last line says `true` or `false`.
    fn starling_flag(&self, key: &str) -> Option<bool> {
        let (_, raw) = self.unknown.iter().rev().find(|(k, _)| k == key)?;
        match raw.split_once(':')?.1.trim() {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        }
    }
    /// Writes one of Starling's switches: one line for it, where its first line was.
    fn set_starling_flag(&mut self, key: &str, on: bool) {
        let line = format!("{key}:{on}\n");
        match self.unknown.iter().position(|(k, _)| k == key) {
            Some(at) => {
                self.unknown[at].1 = line;
                let mut seen = 0;
                self.unknown.retain(|(k, _)| {
                    k != key || {
                        seen += 1;
                        seen == 1
                    }
                });
            }
            None => {
                // The file's last record may lack its line end: this line starts on its own.
                if let Some((_, last)) = self.unknown.last_mut()
                    && !last.ends_with('\n')
                {
                    last.push('\n');
                }
                self.unknown.push((key.to_owned(), line));
            }
        }
    }
}

impl Extras {
    fn starling_text(&self, key: &str) -> Option<&str> {
        let (_, raw) = self.unknown.iter().rev().find(|(k, _)| k == key)?;
        Some(raw.split_once(':')?.1.trim())
    }

    fn set_starling_text(&mut self, key: &str, value: &str) {
        let line = format!("{key}:{value}\n");
        match self.unknown.iter().position(|(k, _)| k == key) {
            Some(at) => {
                self.unknown[at].1 = line;
                let mut seen = 0;
                self.unknown.retain(|(k, _)| {
                    k != key || {
                        seen += 1;
                        seen == 1
                    }
                });
            }
            None => {
                if let Some((_, last)) = self.unknown.last_mut()
                    && !last.ends_with('\n')
                {
                    last.push('\n');
                }
                self.unknown.push((key.to_owned(), line));
            }
        }
    }

    /// Independent text colours for the thirteen PvP HUD widgets, in stable widget order.
    /// A stored zero means inherit the shared HUD text colour.
    pub fn pvp_hud_colour(&self, widget: usize) -> Option<u32> {
        const KEYS: [&str; 13] = [
            "pvpHudColourArmour",
            "pvpHudColourEffects",
            "pvpHudColourHeld",
            "pvpHudColourPing",
            "pvpHudColourCoords",
            "pvpHudColourServer",
            "pvpHudColourCombo",
            "pvpHudColourFps",
            "pvpHudColourCps",
            "pvpHudColourKeys",
            "pvpHudColourClock",
            "pvpHudColourReach",
            "pvpHudColourSpeed",
        ];
        let key = *KEYS.get(widget)?;
        let value = self.starling_text(key)?;
        if value == "off" {
            return Some(0);
        }
        u32::from_str_radix(value.trim_start_matches("0x"), 16).ok()
    }

    /// Sets one widget's independent text colour; zero restores the shared HUD text colour.
    pub fn set_pvp_hud_colour(&mut self, widget: usize, colour: u32) -> bool {
        const KEYS: [&str; 13] = [
            "pvpHudColourArmour",
            "pvpHudColourEffects",
            "pvpHudColourHeld",
            "pvpHudColourPing",
            "pvpHudColourCoords",
            "pvpHudColourServer",
            "pvpHudColourCombo",
            "pvpHudColourFps",
            "pvpHudColourCps",
            "pvpHudColourKeys",
            "pvpHudColourClock",
            "pvpHudColourReach",
            "pvpHudColourSpeed",
        ];
        let Some(key) = KEYS.get(widget) else {
            return false;
        };
        let value = if colour == 0 {
            "off".to_owned()
        } else {
            format!("{colour:08X}")
        };
        self.set_starling_text(key, &value);
        true
    }

    /// Whether one of the thirteen PvP HUD sections is enabled.
    pub fn pvp_hud_enabled(&self, widget: usize) -> Option<bool> {
        const KEYS: [&str; 13] = [
            "pvpHudArmour",
            "pvpHudEffects",
            "pvpHudHeld",
            "pvpHudPing",
            "pvpHudCoords",
            "pvpHudServer",
            "pvpHudCombo",
            "pvpHudFps",
            "pvpHudCps",
            "pvpHudKeys",
            "pvpHudClock",
            "pvpHudReach",
            "pvpHudSpeed",
        ];
        self.starling_flag(*KEYS.get(widget)?)
    }

    /// Enables or disables one PvP HUD section; false for an unknown section.
    pub fn set_pvp_hud_enabled(&mut self, widget: usize, enabled: bool) -> bool {
        const KEYS: [&str; 13] = [
            "pvpHudArmour",
            "pvpHudEffects",
            "pvpHudHeld",
            "pvpHudPing",
            "pvpHudCoords",
            "pvpHudServer",
            "pvpHudCombo",
            "pvpHudFps",
            "pvpHudCps",
            "pvpHudKeys",
            "pvpHudClock",
            "pvpHudReach",
            "pvpHudSpeed",
        ];
        let Some(key) = KEYS.get(widget) else {
            return false;
        };
        self.set_starling_flag(key, enabled);
        true
    }

    /// PvP entity hitboxes, off until enabled in the player's settings.
    pub fn hitboxes_enabled(&self) -> bool {
        self.starling_flag("pvpHitboxesEnabled").unwrap_or(false)
    }

    pub fn set_hitboxes_enabled(&mut self, enabled: bool) {
        self.set_starling_flag("pvpHitboxesEnabled", enabled);
    }

    /// Ordinary entity-hitbox colour in ARGB format.
    pub fn hitbox_colour(&self) -> u32 {
        self.starling_text("pvpHitboxColour")
            .and_then(|value| u32::from_str_radix(value.trim_start_matches("0x"), 16).ok())
            .unwrap_or(0xFFFF_FFFF)
    }

    pub fn set_hitbox_colour(&mut self, colour: u32) {
        self.set_starling_text("pvpHitboxColour", &format!("{colour:08X}"));
    }

    /// Highlight colour for a mob or player inside attack reach and not occluded by a block.
    pub fn hitbox_target_colour(&self) -> u32 {
        self.starling_text("pvpHitboxTargetColour")
            .and_then(|value| u32::from_str_radix(value.trim_start_matches("0x"), 16).ok())
            .unwrap_or(0xFFFF_0000)
    }

    pub fn set_hitbox_target_colour(&mut self, colour: u32) {
        self.set_starling_text("pvpHitboxTargetColour", &format!("{colour:08X}"));
    }
}

#[cfg(test)]
mod tests {
    use super::super::FILE;
    use super::*;

    #[test]
    fn all_pvp_hud_sections_default_off_and_persist_independently() {
        let mut extras = Extras::default();
        for widget in 0..13 {
            assert_eq!(extras.pvp_hud_enabled(widget), None);
        }
        assert!(!extras.set_pvp_hud_enabled(13, true));
        for widget in [0, 7, 8, 12] {
            assert!(extras.set_pvp_hud_enabled(widget, true));
        }
        let loaded = Extras::parse(&extras.serialize());
        for widget in 0..13 {
            assert_eq!(
                loaded.pvp_hud_enabled(widget).unwrap_or(false),
                [0, 7, 8, 12].contains(&widget),
                "widget {widget}"
            );
        }
    }

    #[test]
    fn pvp_hitbox_settings_default_and_persist_independently() {
        let mut extras = Extras::default();
        assert!(!extras.hitboxes_enabled());
        assert_eq!(extras.hitbox_colour(), 0xFFFF_FFFF);
        assert_eq!(extras.hitbox_target_colour(), 0xFFFF_0000);

        extras.set_hitboxes_enabled(true);
        extras.set_hitbox_colour(0xFF12_34AB);
        extras.set_hitbox_target_colour(0xFF00_FF80);
        let serialized = extras.serialize();
        let loaded = Extras::parse(&serialized);
        assert!(loaded.hitboxes_enabled());
        assert_eq!(loaded.hitbox_colour(), 0xFF12_34AB);
        assert_eq!(loaded.hitbox_target_colour(), 0xFF00_FF80);
    }

    #[test]
    fn all_pvp_hud_colours_round_trip_independently() {
        let mut extras = Extras::default();
        let colours = [
            0xFF11_2233,
            0xFF22_3344,
            0xFF33_4455,
            0xFF44_5566,
            0xFF55_6677,
            0xFF66_7788,
            0xFF77_8899,
            0xFF88_99AA,
            0xFF99_AABB,
            0xFFAA_BBCC,
            0xFFBB_CCDD,
            0xFFCC_DDEE,
            0xFFDD_EEFF,
        ];
        for (index, colour) in colours.into_iter().enumerate() {
            assert!(extras.set_pvp_hud_colour(index, colour));
            assert_eq!(extras.pvp_hud_colour(index), Some(colour));
        }
        assert!(!extras.set_pvp_hud_colour(13, 0xFFFF_FFFF));
        assert_eq!(extras.pvp_hud_colour(13), None);
        assert!(extras.set_pvp_hud_colour(0, 0));
        assert_eq!(extras.pvp_hud_colour(0), Some(0));
        let loaded = Extras::parse(&extras.serialize());
        assert_eq!(loaded.pvp_hud_colour(0), Some(0));
        assert_eq!(loaded.pvp_hud_colour(1), Some(0xFF22_3344));
        assert_eq!(loaded.pvp_hud_colour(12), Some(0xFFDD_EEFF));
    }

    #[test]
    fn pvp_hud_colours_keep_unrelated_starling_settings() {
        let mut extras = Extras::parse("bedrockInventory:false\nfutureSetting:7\n");
        extras.set_pvp_hud_colour(7, 0xFF12_34AB);
        let text = extras.serialize();
        assert!(text.contains("bedrockInventory:false\n"), "{text}");
        assert!(text.contains("futureSetting:7\n"), "{text}");
        assert_eq!(Extras::parse(&text).pvp_hud_colour(7), Some(0xFF12_34AB));
    }

    #[test]
    fn bedrock_inventory_is_on_until_turned_off() {
        assert!(Extras::default().bedrock_inventory());
        assert!(Extras::parse("").bedrock_inventory());
        assert!(Extras::parse("bedrockInventory:maybe\n").bedrock_inventory());
        assert!(!Extras::parse("bedrockInventory:false\n").bedrock_inventory());
    }

    #[test]
    fn bedrock_inventory_off_survives_a_save_and_a_load() {
        let dir = std::env::temp_dir().join(format!("extras-starling-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = Extras::load(&dir);
        e.set_bedrock_inventory(false);
        e.save(&dir);
        let read = Extras::load(&dir);
        assert!(!read.bedrock_inventory());
        let mut on = read.clone();
        on.set_bedrock_inventory(true);
        on.save(&dir);
        let text = std::fs::read_to_string(dir.join(FILE)).unwrap();
        assert_eq!(text.matches("bedrockInventory:").count(), 1, "{text}");
        assert!(Extras::load(&dir).bedrock_inventory());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_switch_keeps_the_other_lines_and_has_one_line() {
        let mut e = Extras::parse("bedrockInventory:true\nfutureKey:7\nbedrockInventory:true\n");
        e.set_bedrock_inventory(false);
        let out = e.serialize();
        assert!(
            out.ends_with("bedrockInventory:false\nfutureKey:7\n"),
            "{out}"
        );
        // After a last line without its line end, the switch starts a line of its own.
        let mut e = Extras::parse("ownNameTag:true\nlast:x");
        e.set_bedrock_inventory(false);
        let out = e.serialize();
        assert!(
            out.ends_with("\nlast:x\nbedrockInventory:false\n"),
            "{out:?}"
        );
        assert!(!Extras::parse(&out).bedrock_inventory());
        assert!(Extras::parse(&out).own_name_tag);
    }
}
