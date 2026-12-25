use std::collections::VecDeque;

use adler_scene::Region;

const KEPT_FRAMES: usize = 8;
const MOST_AREAS: usize = 4;
const WASTE_WORTH_A_PASS: u64 = 128 * 128;

#[derive(Default)]
struct Areas(Vec<Region>);

impl Areas {
    fn add(&mut self, mut region: Region) {
        while let Some(index) = self.0.iter().position(|&held| {
            !held.intersect(region).is_empty() || waste(held, region) <= WASTE_WORTH_A_PASS
        }) {
            region = region.union(self.0.swap_remove(index));
        }
        self.0.push(region);
        if self.0.len() > MOST_AREAS {
            self.join_closest();
        }
    }

    fn join_closest(&mut self) {
        let (first, second) = (1..self.0.len())
            .flat_map(|second| (0..second).map(move |first| (first, second)))
            .min_by_key(|&(first, second)| waste(self.0[first], self.0[second]))
            .expect("there are more areas than allowed");
        let joined = self.0.swap_remove(second).union(self.0.swap_remove(first));
        self.add(joined);
    }
}

fn area(region: Region) -> u64 {
    u64::from(region.width()) * u64::from(region.height())
}

fn waste(one: Region, other: Region) -> u64 {
    area(one.union(other)).saturating_sub(area(one) + area(other))
}

#[derive(Default)]
pub(crate) struct DamageHistory {
    frame: u64,
    recent: VecDeque<Areas>,
}

impl DamageHistory {
    pub(crate) fn record(&mut self, damage: &[Region]) -> u64 {
        self.frame += 1;
        self.recent.push_front(joined(damage.iter().copied()));
        self.recent.truncate(KEPT_FRAMES);
        self.frame
    }

    pub(crate) fn since(&self, rendered: Option<u64>, full: Region) -> Vec<Region> {
        let missed = rendered.map(|rendered| (self.frame - rendered) as usize);
        let Some(missed) = missed.filter(|&missed| missed <= self.recent.len()) else {
            return vec![full];
        };
        let missed = self.recent.iter().take(missed);
        joined(
            missed
                .flat_map(|areas| &areas.0)
                .map(|region| region.intersect(full))
                .filter(|region| !region.is_empty()),
        )
        .0
    }
}

fn joined(regions: impl Iterator<Item = Region>) -> Areas {
    let mut areas = Areas::default();
    for region in regions {
        areas.add(region);
    }
    areas
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: Region = Region::new(0, 0, 3840, 2160);

    fn covers(areas: &[Region], region: Region) -> bool {
        areas.iter().any(|area| area.intersect(region) == region)
    }

    #[test]
    fn changes_in_opposite_corners_are_drawn_apart() {
        let corners = [
            Region::new(0, 0, 200, 40),
            Region::new(3600, 2100, 3800, 2140),
        ];
        let mut history = DamageHistory::default();
        let seen = history.record(&[FULL]);
        history.record(&corners[..1]);
        history.record(&corners[1..]);
        let areas = history.since(Some(seen), FULL);
        assert_eq!(areas.len(), 2);
        assert!(corners.iter().all(|&corner| covers(&areas, corner)));
    }

    #[test]
    fn scattered_changes_are_all_covered_by_a_few_areas_that_never_overlap() {
        let scattered: Vec<Region> = (0..40)
            .map(|step| {
                let (x, y) = (step * 977 % 3700, step * 613 % 2100);
                Region::new(x, y, x + 20 + step * 3, y + 30)
            })
            .collect();
        let mut history = DamageHistory::default();
        let seen = history.record(&[FULL]);
        for changes in scattered.chunks(10) {
            history.record(changes);
        }
        let areas = history.since(Some(seen), FULL);
        assert!(areas.len() <= MOST_AREAS);
        assert!(
            scattered
                .iter()
                .all(|&region| covers(&areas, region.intersect(FULL)))
        );
        for (index, &area) in areas.iter().enumerate() {
            assert!(
                !areas[..index]
                    .iter()
                    .any(|other| !other.intersect(area).is_empty())
            );
        }
    }
}
