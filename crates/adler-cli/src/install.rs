//! The app in the person's menu while it's being made.

use std::{
    env, fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

use thermal_apps::{AppEnvironment, valid_app_id};
use thermal_package::launcher::{self, Launcher};

use crate::{project::Project, ui};

pub fn install(project: &Project) -> Result<(), String> {
    let package = &project.package;
    let id = development(&package.id);
    let data = data_home()?;
    let script = script(&data, &id);
    let name = format!("{} Dev", package.name);
    write_script(&script, project).map_err(|error| format!("{}: {error}", script.display()))?;
    let icon = launcher::install_icon(&data, &id, package.icon.as_deref())?;
    Launcher {
        id: &id,
        name: &name,
        program: &script,
        icon: icon.as_deref(),
        associations: &package.associations,
        listing: &package.listing,
    }
    .install(&data)?;
    ui::done(&format!("{name} is in the menu"));
    Ok(())
}

pub fn uninstall(app: &str) -> Result<(), String> {
    let folder = Path::new(app);
    let id = if folder.is_dir() {
        Project::find(folder)?.package.id
    } else if valid_app_id(app) {
        app.to_owned()
    } else {
        return Err(format!("{app} is neither a folder nor an app's id"));
    };
    let id = development(&id);
    let data = data_home()?;
    let script = script(&data, &id);
    if !script.is_file() {
        return Err(format!("{id} isn't in the menu"));
    }
    launcher::remove(&data, &id)?;
    fs::remove_file(&script).map_err(|error| format!("{}: {error}", script.display()))?;
    ui::done(&format!("{id} is out of the menu"));
    Ok(())
}

/// Shows a changed icon in the menu, when the app is in it.
pub fn refresh_icon(project: &Project) -> Result<(), String> {
    let id = development(&project.package.id);
    let data = data_home()?;
    if script(&data, &id).is_file() {
        launcher::install_icon(&data, &id, project.package.icon.as_deref())?;
    }
    Ok(())
}

fn development(id: &str) -> String {
    AppEnvironment::Development.app_id(id)
}

fn script(data: &Path, id: &str) -> PathBuf {
    data.join("adler/launchers").join(id)
}

/// Runs `adler dev` on the project with the tools found now, since a menu starts programs without
/// what a terminal adds to the path.
fn write_script(script: &Path, project: &Project) -> std::io::Result<()> {
    let adler = env::current_exe()?;
    let path = env::var("PATH").unwrap_or_default();
    fs::create_dir_all(script.parent().expect("the script is in a folder"))?;
    fs::write(
        script,
        format!(
            "#!/bin/sh\nexport PATH={}\nexec {} dev {} -- \"$@\"\n",
            quoted(&path),
            quoted(&adler.to_string_lossy()),
            quoted(&project.root.to_string_lossy()),
        ),
    )?;
    fs::set_permissions(script, fs::Permissions::from_mode(0o755))
}

fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

fn data_home() -> Result<PathBuf, String> {
    crate::home("XDG_DATA_HOME", ".local/share")
}
