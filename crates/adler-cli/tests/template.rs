//! Makes apps with `adler new` and checks them the way their authors would, against this checkout.

use std::{
    fs,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    process::Command,
};

fn repository() -> PathBuf {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    crates.parent().unwrap().to_owned()
}

fn adler(folder: &Path, arguments: &[&str]) {
    let output = Command::new(env!("CARGO_BIN_EXE_adler"))
        .args(arguments)
        .current_dir(folder)
        .env("CARGO_TARGET_DIR", repository().join("target"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "adler {}\n{}",
        arguments.join(" "),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Makes the project take Adler from this checkout. What Adler needs comes from where the checkout
/// has it, since the project is inside.
fn use_checkout(project: &Path) {
    let root = repository();
    let crates = root.join("crates");
    let settings = format!(
        "[patch.\"https://github.com/Lantharos/Adler\"]\nadler.path = {:?}\nadler-build.path = {:?}\n",
        crates.join("adler"),
        crates.join("adler-build"),
    );
    fs::create_dir_all(project.join(".cargo")).unwrap();
    fs::write(project.join(".cargo/config.toml"), settings).unwrap();
    fs::copy(root.join("Cargo.lock"), project.join("Cargo.lock")).unwrap();

    let packages = project.join("node_modules");
    fs::create_dir_all(packages.join("@lantharos")).unwrap();
    fs::create_dir_all(packages.join(".bin")).unwrap();
    symlink(&root, packages.join("@lantharos/adler")).unwrap();
    symlink(
        root.join("node_modules/typescript/bin/tsc"),
        packages.join(".bin/tsc"),
    )
    .unwrap();
}

/// Takes Kontur from the folder beside this checkout. Its package is copied, so that it finds the
/// app's Adler as an installed one does.
fn install_kontur(project: &Path) {
    let kontur = repository().parent().unwrap().join("kontur");
    let manifest = project.join("Cargo.toml");
    let text = fs::read_to_string(&manifest).unwrap().replace(
        "git = \"https://github.com/Lantharos/Kontur\"",
        &format!("path = {:?}", kontur.join("crates/kontur")),
    );
    fs::write(manifest, text).unwrap();
    let packages = project.join("node_modules");
    let installed = packages.join("@lantharos/kontur");
    fs::create_dir_all(&installed).unwrap();
    let copied = Command::new("cp")
        .arg("-r")
        .args(["package.json", "src", "plugin", "icons", "locales"])
        .arg(&installed)
        .current_dir(&kontur)
        .status()
        .unwrap();
    assert!(copied.success());
    symlink(
        kontur.join("node_modules/@fluent"),
        packages.join("@fluent"),
    )
    .unwrap();
}

#[test]
fn a_new_app_passes_its_checks() {
    let folder = tempfile::tempdir_in(repository().join("target")).unwrap();
    adler(folder.path(), &["new", "--no-install", "with-kontur"]);
    adler(folder.path(), &["new", "--no-install", "--plain", "plain"]);
    let kontur = folder.path().join("with-kontur");
    let plain = folder.path().join("plain");
    use_checkout(&kontur);
    install_kontur(&kontur);
    use_checkout(&plain);
    adler(&kontur, &["check"]);
    adler(&plain, &["check"]);
}

/// Packs a package with only the files it publishes.
fn pack(package: &Path, name: &str, into: &Path) -> String {
    let archive = into.join(name);
    let packed = Command::new("bun")
        .args(["pm", "pack", "--quiet", "--filename"])
        .arg(&archive)
        .current_dir(package)
        .output()
        .unwrap();
    assert!(
        packed.status.success(),
        "{}",
        String::from_utf8_lossy(&packed.stderr)
    );
    format!("file:{}", archive.display())
}

/// The app is outside this checkout, so it has only the types that its packages bring.
#[test]
fn a_new_app_has_every_type_it_needs() {
    let folder = tempfile::tempdir().unwrap();
    let root = repository();
    let adler_package = pack(&root, "adler.tgz", folder.path());
    let kontur = root.parent().unwrap().join("kontur");
    let kontur_package = pack(&kontur, "kontur.tgz", folder.path());
    adler(folder.path(), &["new", "--no-install", "app"]);
    let project = folder.path().join("app");
    let manifest = project.join("package.json");
    let text = fs::read_to_string(&manifest)
        .unwrap()
        .replace("github:Lantharos/Adler", &adler_package)
        .replace("github:Lantharos/Kontur", &kontur_package);
    fs::write(manifest, text).unwrap();
    for arguments in [&["install"][..], &["x", "tsc", "--noEmit", "-p", "."]] {
        let output = Command::new("bun")
            .args(arguments)
            .current_dir(&project)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "bun {}\n{}",
            arguments.join(" "),
            String::from_utf8_lossy(&output.stdout)
        );
    }
}
