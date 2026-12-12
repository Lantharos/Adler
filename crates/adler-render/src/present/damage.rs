use std::collections::VecDeque;

use adler_scene::Region;

const KEPT_FRAMES: usize = 8;

#[derive(Default)]
pub(crate) struct DamageHistory {
    frame: u64,
    recent: VecDeque<Region>,
}

impl DamageHistory {
    pub(crate) fn record(&mut self, damage: Region) -> u64 {
        self.frame += 1;
        self.recent.push_front(damage);
        self.recent.truncate(KEPT_FRAMES);
        self.frame
    }

    pub(crate) fn since(&self, rendered: Option<u64>, full: Region) -> Region {
        let Some(rendered) = rendered else {
            return full;
        };
        let missed = (self.frame - rendered) as usize;
        if missed > self.recent.len() {
            return full;
        }
        self.recent
            .iter()
            .take(missed)
            .fold(Region::default(), |damage, region| damage.union(*region))
            .intersect(full)
    }
}
