//! The tool that makes AppImages.

use std::path::{Path, PathBuf};

use super::pinned::Pinned;
use crate::ui::Step;

const TOOL: [Pinned; 2] = [
    Pinned {
        name: "appimagetool-1.9.1-x86_64.AppImage",
        url: "https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage",
        sha256: "ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0",
    },
    Pinned {
        name: "appimagetool-1.9.1-aarch64.AppImage",
        url: "https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-aarch64.AppImage",
        sha256: "f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158",
    },
];
/// What every AppImage starts with: the program that mounts the rest of it.
const RUNTIME: [Pinned; 2] = [
    Pinned {
        name: "runtime-20251108-x86_64",
        url: "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64",
        sha256: "2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d",
    },
    Pinned {
        name: "runtime-20251108-aarch64",
        url: "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-aarch64",
        sha256: "00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444",
    },
];
const MACHINES: [&str; 2] = ["x86_64", "aarch64"];

pub struct AppImageTool {
    /// The tool, for the processor of this computer.
    pub program: PathBuf,
    /// The start of an AppImage, for the processor of the app.
    pub runtime: PathBuf,
}

impl AppImageTool {
    /// The tool and the runtime for apps on `machine`, fetched into `cache` if they aren't there.
    pub fn get(machine: &str, cache: &Path, step: &Step) -> Result<Self, String> {
        Ok(Self {
            program: pinned(&TOOL, std::env::consts::ARCH)?.get(cache, step)?,
            runtime: pinned(&RUNTIME, machine)?.get(cache, step)?,
        })
    }
}

fn pinned(files: &'static [Pinned; 2], machine: &str) -> Result<&'static Pinned, String> {
    MACHINES
        .iter()
        .position(|known| *known == machine)
        .map(|index| &files[index])
        .ok_or_else(|| format!("AppImages can't be made for {machine}"))
}
