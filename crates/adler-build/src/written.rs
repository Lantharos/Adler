use std::fmt::Write;
use std::fs;
use std::path::Path;

use crate::languages::Language;
use crate::manifest::Known;
use crate::{Error, development};

/// Writes `<name>.rs`, which `adler::app!` includes.
pub(crate) fn write(
    out: &Path,
    name: &str,
    app: &Known,
    languages: &[Language],
    declared: &str,
) -> Result<(), Error> {
    let file = |extension: &str| out.join(format!("{name}.{extension}"));
    let mut spoken = String::new();
    for Language { tag, source } in languages {
        let path = file(&format!("{tag}.ftl"));
        fs::write(&path, source)?;
        writeln!(
            spoken,
            "        ::adler::Language {{ tag: {tag:?}, source: include_str!({path:?}) }},"
        )?;
    }
    let map = Some(file("js.map")).filter(|path| path.is_file());
    let bindings = app.bindings.as_ref().filter(|_| development());
    let declared = bindings.map_or("", |_| declared);
    let Known {
        id,
        title,
        size: [width, height],
        min_size: [min_width, min_height],
        single_instance,
        sign_in_arguments,
        ..
    } = app;
    let manifest = format!(
        "::adler::Manifest {{
    id: {id:?},
    title: {title:?},
    size: ::adler::WindowSize {{
        width: {width},
        height: {height},
        min_width: {min_width},
        min_height: {min_height},
    }},
    single_instance: {single_instance},
    sign_in_arguments: &{sign_in_arguments:?},
    interface: ::adler::interop::Interface {{
        source: include_str!({:?}),
        code: include_bytes!({:?}),
        map: {map:?},
    }},
    languages: &[
{spoken}    ],
    messages: {declared:?},
    bindings: {bindings:?},
}}
",
        file("js"),
        file("code"),
    );
    fs::write(file("rs"), manifest)?;
    Ok(())
}
