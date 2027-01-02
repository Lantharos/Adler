//! What a program needs from the system it runs on.

use std::{fs, path::Path};

use object::{
    Endianness,
    elf::{DT_NEEDED, FileHeader64},
    read::elf::FileHeader,
};

const GLIBC: &str = "GLIBC_";
/// Loaded while the app runs instead of linked, so packages have to name it themselves.
pub const VULKAN: &str = "libvulkan.so.1";

pub struct Links {
    /// The libraries it loads when it starts, such as `libfontconfig.so.1`.
    pub libraries: Vec<String>,
    /// The oldest C library it starts with.
    pub glibc: Version,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    major: u32,
    minor: u32,
}

impl Version {
    pub const fn new(major: u32, minor: u32) -> Self {
        Self { major, minor }
    }

    fn of_symbols(name: &str) -> Option<Self> {
        let (major, rest) = name.strip_prefix(GLIBC)?.split_once('.')?;
        let minor = rest.split('.').next()?;
        Some(Self::new(major.parse().ok()?, minor.parse().ok()?))
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "{}.{}", self.major, self.minor)
    }
}

impl Links {
    pub fn of(program: &Path) -> Result<Self, String> {
        let bytes = fs::read(program).map_err(|error| error.to_string())?;
        read(&bytes).map_err(|error| format!("couldn't read {}: {error}", program.display()))
    }
}

fn read(bytes: &[u8]) -> Result<Links, object::Error> {
    let header = FileHeader64::<Endianness>::parse(bytes)?;
    let endian = header.endian()?;
    let sections = header.sections(endian, bytes)?;
    let mut links = Links {
        libraries: Vec::new(),
        glibc: Version::default(),
    };
    let dynamic = sections.dynamic_table(endian, bytes)?;
    for entry in dynamic.iter().filter(|entry| entry.tag == DT_NEEDED) {
        links.libraries.push(text(dynamic.string(entry)?));
    }
    let Some((mut needed, strings)) = sections.gnu_verneed(endian, bytes)? else {
        return Ok(links);
    };
    let strings = sections.strings(endian, bytes, strings)?;
    while let Some((_, mut versions)) = needed.next()? {
        while let Some(version) = versions.next()? {
            let version = Version::of_symbols(&text(version.name(endian, strings)?));
            links.glibc = links.glibc.max(version.unwrap_or_default());
        }
    }
    Ok(links)
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbol_versions_compare_as_numbers() {
        assert!(Version::of_symbols("GLIBC_2.39") > Version::of_symbols("GLIBC_2.4"));
        assert_eq!(Version::of_symbols("GLIBC_2.2.5"), Some(Version::new(2, 2)));
        assert_eq!(Version::of_symbols("GCC_3.0"), None);
    }

    #[test]
    fn reads_the_libraries_of_this_test() {
        let links = Links::of(&std::env::current_exe().unwrap()).unwrap();
        assert!(links.libraries.contains(&"libc.so.6".to_owned()));
        assert!(links.glibc > Version::new(2, 30));
    }
}
