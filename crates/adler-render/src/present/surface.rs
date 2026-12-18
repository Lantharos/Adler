use adler_scene::Region;

use crate::Error;
use crate::gpu::Gpu;
use crate::present::{DamageHistory, Format, NewTarget, Target};

const MAX_TARGETS: usize = 4;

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

    pub(crate) fn free_target(
        &mut self,
        gpu: &Gpu,
        format: &Format,
        next_id: &mut u32,
    ) -> Result<(usize, Option<NewTarget>), Error> {
        let mut newest_free = None;
        for (index, target) in self.targets.iter().enumerate() {
            if target.is_free(gpu)?
                && newest_free
                    .is_none_or(|best: usize| target.rendered > self.targets[best].rendered)
            {
                newest_free = Some(index);
            }
        }
        if let Some(index) = newest_free {
            return Ok((index, None));
        }
        if self.targets.len() < MAX_TARGETS {
            let (target, shared) = Target::new(gpu, *next_id, self.capacity, format)?;
            *next_id += 1;
            self.targets.push(target);
            return Ok((self.targets.len() - 1, Some(shared)));
        }
        let oldest = (0..self.targets.len())
            .min_by_key(|&index| self.targets[index].point)
            .expect("the pool is full");
        self.targets[oldest].wait_until_free(gpu)?;
        Ok((oldest, None))
    }
}
