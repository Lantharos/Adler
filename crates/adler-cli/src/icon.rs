use std::path::Path;

use thermal_package::icons;

use crate::{project::Project, ui};

pub fn run(project: &Project, image: Option<&Path>, out: &Path) -> Result<(), String> {
    let image = image
        .or(project.package.icon.as_deref())
        .ok_or("App.toml has no icon. Name a picture: `adler icon picture.svg`")?;
    icons::write_set(&project.package.id, image, out)?;
    ui::done(&format!("Wrote the icons to {}", ui::shown(out)));
    Ok(())
}
