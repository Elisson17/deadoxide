//! zombie.scripting.objects.Fixing: what repairs an item, a `fixing` script.
use crate::java::{self, parse_float, parse_int};

/// zombie.scripting.objects.Fixing.FixerSkill
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FixerSkill {
    pub skill_name: String,
    pub skill_level: i32,
}

/// zombie.scripting.objects.Fixing.Fixer
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fixer {
    pub fixer_name: String,
    /// null for a fixer without skills
    pub skills: Option<Vec<FixerSkill>>,
    pub number_of_use: i32,
}

/// zombie.scripting.objects.Fixing
#[derive(Clone, Debug, PartialEq)]
pub struct Fixing {
    pub module: String,
    pub name: String,
    /// `require`: null until an item is added
    pub require: Option<Vec<String>>,
    pub fixers: Vec<Fixer>,
    pub global_item: Option<Fixer>,
    pub condition_modifier: f32,
}

/// java.lang.String.split of one character: without the empty strings at the end
fn split(s: &str, by: char) -> Vec<&str> {
    let mut all: Vec<&str> = s.split(by).collect();
    while all.len() > 1 && all.last() == Some(&"") {
        all.pop();
    }
    if all.iter().all(|p| p.is_empty()) && !s.is_empty() {
        all.clear();
    }
    all
}

fn at<'a>(parts: &[&'a str], i: usize) -> Result<&'a str, String> {
    let out = || format!("java.lang.ArrayIndexOutOfBoundsException: Index {i}");
    parts.get(i).copied().ok_or_else(out)
}

/// `name` or `name=uses`
fn fixer(value: &str, skills: Option<Vec<FixerSkill>>) -> Result<Fixer, String> {
    if !value.contains('=') {
        return Ok(Fixer {
            fixer_name: value.into(),
            skills,
            number_of_use: 1,
        });
    }
    let parts = split(value, '=');
    Ok(Fixer {
        fixer_name: at(&parts, 0)?.into(),
        skills,
        number_of_use: parse_int(at(&parts, 1)?).ok_or("java.lang.NumberFormatException")?,
    })
}

impl Fixing {
    pub fn new(module: &str) -> Self {
        Fixing {
            module: module.into(),
            name: String::new(),
            require: None,
            fixers: Vec::new(),
            global_item: None,
            condition_modifier: 1.0,
        }
    }

    /// zombie.scripting.objects.Fixing.Load (String, String): a later body of the same name adds to the first.
    pub fn load(&mut self, name: &str, body: &str) -> Result<(), String> {
        let blocks: Vec<&str> = body.split(['{', '}']).collect();
        self.name = name.into();
        for line in split(at(&blocks, 1)?, ',') {
            if java::trim(line).is_empty() {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let (key, value) = (java::trim(key), java::trim(value));
            match key {
                "Require" => {
                    let all = self.require.get_or_insert_default();
                    all.extend(split(value, ';').iter().map(|i| java::trim(i).to_string()));
                }
                "GlobalItem" => self.global_item = Some(fixer(value, None)?),
                "ConditionModifier" => {
                    let v = parse_float(value).ok_or("java.lang.NumberFormatException")?;
                    self.condition_modifier = v;
                }
                "Fixer" if !value.contains(';') => self.fixers.push(fixer(value, None)?),
                "Fixer" => {
                    let parts = split(value, ';');
                    let mut skills = Vec::new();
                    for skill in parts.iter().skip(1) {
                        let ss = split(java::trim(skill), '=');
                        let level = parse_int(java::trim(at(&ss, 1)?));
                        skills.push(FixerSkill {
                            skill_name: java::trim(at(&ss, 0)?).into(),
                            skill_level: level.ok_or("java.lang.NumberFormatException")?,
                        });
                    }
                    self.fixers
                        .push(fixer(java::trim(at(&parts, 0)?), Some(skills))?);
                }
                _ => {}
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shape of the game's `Fix Gas Tank Welding`.
    #[test]
    fn a_fixing_reads_its_fixers_and_skills() {
        let mut f = Fixing::new("Base");
        let body = "fixing Fix A { Require = Base.A1; Base.A2, GlobalItem = Base.BlowTorch=2,\
                    ConditionModifier = 1.2, Fixer = Base.SheetMetal; MetalWelding=3;Mechanics=2,\
                    Fixer = Base.DuctTape=4, }";
        f.load("Fix A", body).expect("a fixing");
        assert_eq!(
            f.require.as_deref(),
            Some(&["Base.A1".into(), "Base.A2".into()][..])
        );
        assert_eq!(f.global_item.as_ref().map(|g| g.number_of_use), Some(2));
        assert_eq!(f.condition_modifier, 1.2);
        assert_eq!(f.fixers.len(), 2);
        assert_eq!(f.fixers[0].fixer_name, "Base.SheetMetal");
        let skills = f.fixers[0].skills.as_ref().expect("skills");
        assert_eq!(
            (skills[1].skill_name.as_str(), skills[1].skill_level),
            ("Mechanics", 2)
        );
        assert_eq!((f.fixers[1].number_of_use, &f.fixers[1].skills), (4, &None));
        assert!(f
            .load("Fix A", "fixing Fix A { Fixer = Base.X=two, }")
            .is_err());
    }
}
