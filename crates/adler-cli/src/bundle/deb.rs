use std::{path::Path, process::Command};

use thermal_package::{
    Package,
    linux::{self, Tree},
};

use super::links::{Links, VULKAN};
use crate::ui::tool;

/// The Debian packages of the libraries every Adler app uses, which carry these names on Ubuntu too.
const PACKAGES: [(&str, &str); 7] = [
    ("libfontconfig.so.1", "libfontconfig1"),
    ("libgcc_s.so.1", "libgcc-s1"),
    ("libstdc++.so.6", "libstdc++6"),
    (VULKAN, "libvulkan1"),
    ("libwayland-client.so.0", "libwayland-client0"),
    ("libxkbcommon.so.0", "libxkbcommon0"),
    ("libz.so.1", "zlib1g"),
];
/// Libraries that come with the C library, whose package is named with the version it needs.
const C_LIBRARY: [&str; 7] = [
    "libc.so.6",
    "libm.so.6",
    "libdl.so.2",
    "libpthread.so.0",
    "librt.so.1",
    "ld-linux-x86-64.so.2",
    "ld-linux-aarch64.so.1",
];

pub fn pack(package: &Package, tree: &Tree, links: &Links, artifact: &Path) -> Result<(), String> {
    linux::deb(package, tree, &dependencies(links)?, artifact, &tool)
}

fn dependencies(links: &Links) -> Result<String, String> {
    let mut needed = vec![format!("libc6 (>= {})", links.glibc)];
    let libraries = links.libraries.iter().map(String::as_str).chain([VULKAN]);
    for library in libraries.filter(|library| !C_LIBRARY.contains(library)) {
        let package = match PACKAGES.iter().find(|(name, _)| *name == library) {
            Some((_, package)) => (*package).to_owned(),
            None => installed(library)?,
        };
        if !needed.contains(&package) {
            needed.push(package);
        }
    }
    Ok(needed.join(", "))
}

/// The package this system has `library` from, which only Debian and its relatives can say.
fn installed(library: &str) -> Result<String, String> {
    Command::new("dpkg-query")
        .args(["--search", &format!("*/{library}")])
        .output()
        .ok()
        .filter(|found| found.status.success())
        .and_then(|found| package(&String::from_utf8_lossy(&found.stdout)))
        .ok_or_else(|| {
            format!(
                "the app links {library}, and only Debian or Ubuntu with its package installed knows what to call it, so build the deb there"
            )
        })
}

/// The package in what `dpkg-query --search` answers, such as
/// `libasound2t64:amd64: /usr/lib/x86_64-linux-gnu/libasound.so.2`.
fn package(found: &str) -> Option<String> {
    found.split(':').next().map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bundle::links::Version;

    #[test]
    fn names_each_library_once_as_debian_does() {
        let links = Links {
            libraries: [
                "libc.so.6",
                "libm.so.6",
                "libfontconfig.so.1",
                "libgcc_s.so.1",
            ]
            .map(str::to_owned)
            .to_vec(),
            glibc: Version::new(2, 39),
        };
        assert_eq!(
            dependencies(&links).unwrap(),
            "libc6 (>= 2.39), libfontconfig1, libgcc-s1, libvulkan1"
        );
    }

    #[test]
    fn reads_what_dpkg_query_answers() {
        let found = "libasound2t64:amd64: /usr/lib/x86_64-linux-gnu/libasound.so.2\n";
        assert_eq!(package(found).as_deref(), Some("libasound2t64"));
    }
}
