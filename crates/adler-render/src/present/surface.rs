use adler_scene::Region;

use crate::Error;
use crate::gpu::Gpu;
use crate::present::{DamageHistory, Target};

pub(super) const MAX_TARGETS: usize = 4;

pub(crate) struct Surface {
    pub(crate) targets: Vec<Target>,
    pub(crate) history: DamageHistory,
    pub(crate) size: (u32, u32),
    pub(crate) capacity: (u32, u32),
    pub(crate) resized: bool,
}

impl Surface {
    pub(crate) fn new(size: (u32, u32)) -> Self {
        Self {
            targets: Vec::new(),
            history: DamageHistory::default(),
            size,
            capacity: size,
            resized: true,
        }
    }

    pub(crate) fn full(&self) -> Region {
        Region::new(0, 0, self.size.0 as i32, self.size.1 as i32)
    }

    pub(crate) fn resize(&mut self, size: (u32, u32)) -> Vec<Target> {
        if self.size == size {
            return Vec::new();
        }
        self.size = size;
        self.resized = true;
        self.reserve(size)
    }

    pub(crate) fn reserve(&mut self, size: (u32, u32)) -> Vec<Target> {
        if size.0 <= self.capacity.0 && size.1 <= self.capacity.1 {
            return Vec::new();
        }
        let grow = |current: u32, wanted: u32| {
            if wanted <= current {
                current
            } else {
                wanted.next_multiple_of(64)
            }
        };
        self.capacity = (grow(self.capacity.0, size.0), grow(self.capacity.1, size.1));
        self.resized = true;
        std::mem::take(&mut self.targets)
    }

    pub(crate) fn destroy(&mut self, gpu: &Gpu) {
        for mut target in self.targets.drain(..) {
            target.destroy(gpu);
        }
    }

    fn newest_free(&self, gpu: &Gpu) -> Result<Option<usize>, Error> {
        let mut newest: Option<usize> = None;
        for (index, target) in self.targets.iter().enumerate() {
            if target.is_free(gpu)?
                && newest.is_none_or(|best| target.rendered > self.targets[best].rendered)
            {
                newest = Some(index);
            }
        }
        Ok(newest)
    }

    pub(crate) fn next_target(&self, gpu: &Gpu) -> Result<Option<usize>, Error> {
        let newest = self.newest_free(gpu)?;
        Ok(newest.or((self.targets.len() < MAX_TARGETS).then_some(self.targets.len())))
    }
}
