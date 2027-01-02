use std::{fs, path::Path};

use thermal_package::{
    Package,
    linux::{self, Architecture, Tree},
};

use super::appimagetool::AppImageTool;
use crate::{
    project::Updates,
    ui::{self, Step},
};

/// Starts the program from wherever the AppImage is mounted, without starting any other to find out.
const FOLDER: &str = "${APPDIR:-${0%/*}}";
/// Lets the tool, an AppImage too, run where nothing can be mounted, such as in a container.
const WITHOUT_MOUNTING: (&str, &str) = ("APPIMAGE_EXTRACT_AND_RUN", "1");
const SMALL: [&str; 8] = [
    "--mksquashfs-opt",
    "-Xcompression-level",
    "--mksquashfs-opt",
    "22",
    "--mksquashfs-opt",
    "-b",
    "--mksquashfs-opt",
    "256K",
];

pub fn pack(
    package: &Package,
    tree: &Tree,
    updates: Option<&Updates>,
    artifact: &Path,
    step: &Step,
) -> Result<(), String> {
    let machine = Architecture::of(&tree.program())?.machine;
    let tool = AppImageTool::get(machine, &crate::cache()?, step)?;
    step.note("");
    tree.make_appdir(package, &app_run(tree)?)?;
    let runtime = tool.runtime.to_string_lossy();
    let mut options = vec!["--no-appstream", "--runtime-file", &runtime];
    options.extend(SMALL);
    let information = updates.map(|updates| updates.information(tree.executable(), machine));
    if let Some(information) = &information {
        options.extend(["--updateinformation", information]);
    }
    let folder = artifact.parent().expect("artifacts are in a folder");
    fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    linux::appimage(tree, &tool.program, &options, artifact, &|command| {
        let (name, value) = WITHOUT_MOUNTING;
        ui::tool(command.env(name, value).current_dir(folder))
    })
}

fn app_run(tree: &Tree) -> Result<String, String> {
    let program = tree.program();
    let program = program
        .strip_prefix(tree.root())
        .expect("the program is in the tree");
    Ok(format!(
        "#!/bin/sh\nexec \"{FOLDER}/{}\" \"$@\"\n",
        program.display()
    ))
}
