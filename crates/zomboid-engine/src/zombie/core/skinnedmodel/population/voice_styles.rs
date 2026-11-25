//! zombie.core.skinnedmodel.population.VoiceStyles and VoiceStyle: `media/voiceStyles/voiceStyles.xml`, the voices
//! character creation offers.
use std::path::Path;

use crate::zombie::util::pz_xml_util::{jaxb_parse_int, parse_xml, XmlElement};

/// zombie.core.skinnedmodel.population.VoiceStyle, with its field initialisers.
#[derive(Clone, Debug, PartialEq)]
pub struct VoiceStyle {
    pub name: String,
    pub prefix: String,
    pub voice_type: i32,
    pub body_type_default: i32,
}

impl Default for VoiceStyle {
    fn default() -> Self {
        VoiceStyle {
            name: String::new(),
            prefix: String::new(),
            voice_type: 0,
            body_type_default: 1,
        }
    }
}

impl VoiceStyle {
    /// JAXB's unmarshalling of a `style` element.
    fn from_xml(e: &XmlElement) -> Self {
        let mut s = VoiceStyle::default();
        for c in e.elements() {
            match c.name.as_str() {
                "name" => s.name = c.text(),
                "prefix" => s.prefix = c.text(),
                "voiceType" => s.voice_type = jaxb_parse_int(&c.text()).unwrap_or(s.voice_type),
                "bodyTypeDefault" => {
                    s.body_type_default = jaxb_parse_int(&c.text()).unwrap_or(s.body_type_default)
                }
                _ => {}
            }
        }
        s
    }
}

/// zombie.core.skinnedmodel.population.VoiceStyles
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VoiceStyles {
    pub styles: Vec<VoiceStyle>,
}

impl VoiceStyles {
    /// JAXB's unmarshalling of the root `voiceStyles`.
    pub fn from_xml(root: &XmlElement) -> Result<Self, String> {
        if root.name != "voiceStyles" {
            return Err(format!(
                "javax.xml.bind.UnmarshalException: unexpected element {}",
                root.name
            ));
        }
        Ok(VoiceStyles {
            styles: root
                .elements()
                .filter(|e| e.name == "style")
                .map(VoiceStyle::from_xml)
                .collect(),
        })
    }

    /// zombie.core.skinnedmodel.population.VoiceStyles.init for the game alone: `Parse` of
    /// `media/voiceStyles/voiceStyles.xml`, then `styles.add(0, new VoiceStyle())`. Mods are not ported.
    pub fn init(game_root: &Path) -> Option<Self> {
        let path = game_root.join("media/voiceStyles/voiceStyles.xml");
        if !path.is_file() {
            return None;
        }
        let mut v = parse_xml(&path)
            .and_then(|root| VoiceStyles::from_xml(&root))
            .ok()?;
        v.styles.insert(0, VoiceStyle::default());
        Some(v)
    }

    /// LuaManager.GlobalObject.getAllVoiceStyles' order: the indices of the styles sorted by `compare` (a stable
    /// sort, as List.sort; an unnamed style sorts first), the unnamed ones then left out.
    pub fn all_sorted(
        &self,
        mut compare: impl FnMut(&VoiceStyle, &VoiceStyle) -> std::cmp::Ordering,
    ) -> Vec<usize> {
        let mut idx: Vec<usize> = (0..self.styles.len()).collect();
        idx.sort_by(|&a, &b| {
            let (o1, o2) = (&self.styles[a], &self.styles[b]);
            if o1.name.is_empty() {
                std::cmp::Ordering::Less
            } else if o2.name.is_empty() {
                std::cmp::Ordering::Greater
            } else {
                compare(o1, o2)
            }
        });
        idx.retain(|&i| !self.styles[i].name.is_empty());
        idx
    }
}
