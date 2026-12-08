//! `zombie.randomizedWorld`: randomized building, zone, vehicle, dead survivor,
//! and table stories (all 149 classes with extracted constructor metadata and
//! eligibility filters).
pub mod stories;

pub use stories::{
    RandomizedStoryKind, RandomizedStorySpec, StoryCategory, RANDOMIZED_STORIES,
};

/// Query parameters for filtering eligible randomized world stories.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StoryEligibilityQuery<'a> {
    pub category: Option<StoryCategory>,
    pub days_survived: i32,
    pub room_count: i32,
    pub zone_width: i32,
    pub zone_height: i32,
    pub zone_type: Option<&'a str>,
}

/// Filter `RANDOMIZED_STORIES` matching the original `RandomizedWorldBase` /
/// `RandomizedBuildingBase` / `RandomizedZoneStoryBase` day, room, and zone rules.
pub fn eligible_stories<'a>(q: &StoryEligibilityQuery<'a>) -> Vec<&'static RandomizedStorySpec> {
    RANDOMIZED_STORIES
        .iter()
        .filter(|s| {
            if let Some(cat) = q.category {
                if s.category != cat {
                    return false;
                }
            }
            if s.chance <= 0 && !s.always_do {
                return false;
            }
            if q.days_survived < s.minimum_days {
                return false;
            }
            if s.maximum_days > 0 && q.days_survived > s.maximum_days {
                return false;
            }
            if s.minimum_rooms > 0 && q.room_count < s.minimum_rooms {
                return false;
            }
            if s.min_zone_width > 0 && q.zone_width < s.min_zone_width {
                return false;
            }
            if s.min_zone_height > 0 && q.zone_height < s.min_zone_height {
                return false;
            }
            if let Some(zt) = q.zone_type {
                if !s.zones.is_empty() && !s.zones.iter().any(|z| z.eq_ignore_ascii_case(zt)) {
                    return false;
                }
            }
            true
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn randomized_world_story_catalog_and_eligibility() {
        assert_eq!(RANDOMIZED_STORIES.len(), 149);
        let building_stories = eligible_stories(&StoryEligibilityQuery {
            category: Some(StoryCategory::Building),
            days_survived: 10,
            room_count: 6,
            ..Default::default()
        });
        assert!(!building_stories.is_empty());

        let zone_stories = eligible_stories(&StoryEligibilityQuery {
            category: Some(StoryCategory::Zone),
            days_survived: 5,
            zone_width: 20,
            zone_height: 20,
            zone_type: Some("Forest"),
            ..Default::default()
        });
        assert!(!zone_stories.is_empty());
    }
}
