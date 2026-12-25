use std::collections::VecDeque;

use super::{Surface, Target};
use crate::Error;
use crate::gpu::Gpu;
use crate::present::surface::MAX_TARGETS;

const MAX_BYTES: u64 = 32 * 1024 * 1024;
const MAX_POOLS: usize = 8;

#[derive(Default)]
pub(crate) struct WarmTargets {
    pools: VecDeque<Surface>,
}

impl WarmTargets {
    pub(crate) fn restore(&mut self, gpu: &Gpu, surface: &mut Surface) -> Result<(), Error> {
        if !surface.targets.is_empty() {
            return Ok(());
        }
        for pool in self.pools.iter_mut().rev() {
            if pool.capacity != surface.capacity {
                continue;
            }
            let mut index = 0;
            while index < pool.targets.len() && surface.targets.len() < MAX_TARGETS {
                if pool.targets[index].is_free(gpu)? {
                    let mut target = pool.targets.swap_remove(index);
                    target.rendered = None;
                    surface.targets.push(target);
                } else {
                    index += 1;
                }
            }
        }
        self.pools.retain(|pool| !pool.targets.is_empty());
        Ok(())
    }

    pub(crate) fn release(
        &mut self,
        surface: Surface,
        reusable: bool,
        retired: &mut Vec<u32>,
        retiring: &mut Vec<Target>,
    ) {
        if surface.targets.is_empty() {
            return;
        }
        if !reusable || bytes(&surface) > MAX_BYTES {
            for target in surface.targets {
                retired.push(target.id);
                retiring.push(target);
            }
            return;
        }
        self.pools.push_back(surface);
        let mut used: u64 = self.pools.iter().map(bytes).sum();
        while self.pools.len() > MAX_POOLS || used > MAX_BYTES {
            let old = self.pools.pop_front().expect("over budget");
            used -= bytes(&old);
            for target in old.targets {
                retired.push(target.id);
                retiring.push(target);
            }
        }
    }

    pub(crate) fn destroy(&mut self, gpu: &Gpu) {
        for pool in &mut self.pools {
            pool.destroy(gpu);
        }
    }
}

fn bytes(surface: &Surface) -> u64 {
    surface.targets.iter().map(|target| target.bytes).sum()
}
