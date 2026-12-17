use std::collections::VecDeque;

use super::Surface;
use crate::Error;
use crate::gpu::Gpu;

const MAX_BYTES: u64 = 32 * 1024 * 1024;
const MAX_POOLS: usize = 8;

#[derive(Default)]
pub(crate) struct WarmTargets {
    pools: VecDeque<Surface>,
}

impl WarmTargets {
    pub(crate) fn restore(&mut self, surface: &mut Surface) {
        if !surface.targets.is_empty() {
            return;
        }
        if let Some(index) = self
            .pools
            .iter()
            .rposition(|pool| pool.capacity == surface.capacity)
        {
            let pool = self.pools.remove(index).expect("matching pool");
            surface.targets = pool.targets;
            for target in &mut surface.targets {
                target.rendered = None;
            }
        }
    }

    pub(crate) fn release(
        &mut self,
        mut surface: Surface,
        reusable: bool,
        gpu: &Gpu,
        retired: &mut Vec<u32>,
    ) -> Result<(), Error> {
        if surface.targets.is_empty() {
            return Ok(());
        }
        if !reusable || bytes(&surface) > MAX_BYTES {
            unsafe { gpu.device.device_wait_idle()? };
            retired.extend(surface.destroy(gpu));
            return Ok(());
        }
        self.pools.push_back(surface);
        let mut used: u64 = self.pools.iter().map(bytes).sum();
        if self.pools.len() <= MAX_POOLS && used <= MAX_BYTES {
            return Ok(());
        }
        unsafe { gpu.device.device_wait_idle()? };
        while self.pools.len() > MAX_POOLS || used > MAX_BYTES {
            let mut old = self.pools.pop_front().expect("over budget");
            used -= bytes(&old);
            retired.extend(old.destroy(gpu));
        }
        Ok(())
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
