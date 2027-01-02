//! What ICU needs to write dates and numbers and to sort in every language. V8 only has it for the
//! more common ones, and few systems have the ICU that fits.

use std::{
    fs::{self, File},
    io::Read,
    path::Path,
};

use zip::ZipArchive;

use super::pinned::Pinned;
use crate::ui::Step;

/// All of ICU's data, of the version V8 is built with.
const RELEASE: Pinned = Pinned {
    name: "icu4c-78.3-data-bin-l.zip",
    url: "https://github.com/unicode-org/icu/releases/download/release-78.3/icu4c-78.3-data-bin-l.zip",
    sha256: "982619632b78887f1895b063e96e8c3cc7f99283337c8abbd05aa71635de613c",
};
const DATA: &str = "icudt78l.dat";
const LICENSE: &str = "LICENSE";
/// Where items start, counted from the table that lists them.
const ALIGNMENT: usize = 16;

/// Puts the data into the folder with the app's resources, where the app looks for it.
pub fn place(resources: &Path, cache: &Path, step: &Step) -> Result<(), String> {
    let release = RELEASE.get(cache, step)?;
    step.note("");
    let failed = |error: &dyn std::fmt::Display| format!("{}: {error}", release.display());
    let mut archive = File::open(&release)
        .map_err(|error| failed(&error))
        .and_then(|file| ZipArchive::new(file).map_err(|error| failed(&error)))?;
    let mut read = |name: &str| {
        let mut bytes = Vec::new();
        archive
            .by_name(name)
            .map_err(|error| failed(&error))?
            .read_to_end(&mut bytes)
            .map_err(|error| failed(&error))?;
        Ok::<_, String>(bytes)
    };
    let data = keep(&read(DATA)?, needed);
    let license = read(LICENSE)?;
    fs::write(resources.join(DATA), data)
        .and_then(|()| fs::write(resources.join(format!("{DATA}.license")), license))
        .map_err(|error| format!("couldn't write the languages' data: {error}"))
}

/// Whether an item is about dates, numbers, plurals or sorting. Each of the two groups is kept whole,
/// since the files in one refer to each other.
fn needed(item: &str) -> bool {
    match item.split_once('/') {
        Some((group, _)) => group == "coll",
        None => item.ends_with(".res"),
    }
}

/// Makes a smaller package out of an ICU data package. Both have a header, a sorted table with the
/// place of each item's name and contents, the names, and the contents.
fn keep(package: &[u8], wanted: impl Fn(&str) -> bool) -> Vec<u8> {
    let header = usize::from(u16::from_le_bytes([package[0], package[1]]));
    let (header, table) = package.split_at(header);
    let number = |at: usize| {
        let bytes = table[at..at + 4].try_into().expect("four bytes");
        u32::from_le_bytes(bytes) as usize
    };
    let count = number(0);
    let place = |index: usize| number(8 + index * 8);
    let items: Vec<(&[u8], &[u8])> = (0..count)
        .map(|index| {
            let name = &table[number(4 + index * 8)..];
            let length = name.iter().position(|byte| *byte == 0);
            let end = if index + 1 < count {
                place(index + 1)
            } else {
                table.len()
            };
            (
                &name[..length.expect("names end")],
                &table[place(index)..end],
            )
        })
        .filter(|(name, _)| {
            let name = std::str::from_utf8(name).expect("names are ASCII");
            name.split_once('/').is_some_and(|(_, item)| wanted(item))
        })
        .collect();

    let mut names = 4 + items.len() * 8;
    let mut contents = names + items.iter().map(|(name, _)| name.len() + 1).sum::<usize>();
    contents = contents.next_multiple_of(ALIGNMENT);
    let first = contents;
    let mut kept = header.to_vec();
    let mut write = |number: usize| {
        let number = u32::try_from(number).expect("packages are small");
        kept.extend(number.to_le_bytes());
    };
    write(items.len());
    for (name, content) in &items {
        write(names);
        write(contents);
        names += name.len() + 1;
        contents += content.len().next_multiple_of(ALIGNMENT);
    }
    for (name, _) in &items {
        kept.extend(*name);
        kept.push(0);
    }
    kept.resize(header.len() + first, 0);
    for (_, content) in &items {
        kept.extend(*content);
        kept.resize(
            header.len() + (kept.len() - header.len()).next_multiple_of(ALIGNMENT),
            0,
        );
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A package with a header of 32 bytes, and each item's name as its contents too.
    fn package(items: &[&str]) -> Vec<u8> {
        let mut package = vec![0; 32];
        package[0] = 32;
        package.extend((items.len() as u32).to_le_bytes());
        let names = 4 + items.len() * 8;
        let contents = (names + items.iter().map(|item| item.len() + 1).sum::<usize>())
            .next_multiple_of(ALIGNMENT);
        let mut name = names;
        for (index, item) in items.iter().enumerate() {
            package.extend((name as u32).to_le_bytes());
            package.extend(((contents + index * 32) as u32).to_le_bytes());
            name += item.len() + 1;
        }
        for item in items {
            package.extend(item.as_bytes());
            package.push(0);
        }
        package.resize(32 + contents, 0);
        for item in items {
            let end = package.len() + 32;
            package.extend(item.as_bytes());
            package.resize(end, 0);
        }
        package
    }

    #[test]
    fn a_smaller_package_reads_like_any_other() {
        let all = package(&[
            "icu/brkitr/de.res",
            "icu/coll/sq.res",
            "icu/nfc.nrm",
            "icu/sq.res",
        ]);
        assert_eq!(
            keep(&all, needed),
            package(&["icu/coll/sq.res", "icu/sq.res"])
        );
    }

    #[test]
    fn apps_look_for_the_file_that_is_made() {
        let engine = include_str!("../../../adler-engine/src/icu.rs");
        assert!(engine.contains(&format!("\"resources/{DATA}\"")));
    }
}
