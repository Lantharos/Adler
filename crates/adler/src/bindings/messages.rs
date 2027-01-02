use std::collections::BTreeMap;

/// What each message of a Fluent source takes, by its id. An attribute is one of its own, such as `delete.tooltip`.
fn read(source: &str) -> BTreeMap<String, Vec<String>> {
    let mut entries: BTreeMap<String, String> = BTreeMap::new();
    let mut current: Option<String> = None;
    for line in source.lines() {
        if line.starts_with(|first: char| first.is_ascii_alphabetic() || first == '-')
            && let Some((id, text)) = line.split_once('=')
        {
            let id = id.trim().to_owned();
            entries.insert(id.clone(), text.to_owned());
            current = Some(id);
        } else if let Some((attribute, text)) = line
            .trim_start()
            .strip_prefix('.')
            .and_then(|line| line.split_once('='))
            && let Some(id) = current.as_ref().and_then(|id| id.split('.').next())
        {
            let id = format!("{id}.{}", attribute.trim());
            entries.insert(id.clone(), text.to_owned());
            current = Some(id);
        } else if line.starts_with('#') {
            current = None;
        } else if let Some(entry) = current.as_ref().and_then(|id| entries.get_mut(id)) {
            entry.push('\n');
            entry.push_str(line);
        }
    }
    entries
        .keys()
        .filter(|id| !id.starts_with('-'))
        .map(|id| {
            let mut takes = Vec::new();
            collect(id, &entries, &mut Vec::new(), &mut takes);
            (id.clone(), takes)
        })
        .collect()
}

/// Gathers the variables of a message and of the ones it mentions.
fn collect<'a>(
    id: &'a str,
    entries: &'a BTreeMap<String, String>,
    visited: &mut Vec<&'a str>,
    takes: &mut Vec<String>,
) {
    let Some((id, text)) = entries.get_key_value(id).filter(|_| !visited.contains(&id)) else {
        return;
    };
    visited.push(id);
    for placed in text.split('{').skip(1) {
        let name_of = |text: &'a str| {
            let end = text
                .find(|letter: char| {
                    !letter.is_ascii_alphanumeric() && !matches!(letter, '-' | '_' | '.')
                })
                .unwrap_or(text.len());
            &text[..end]
        };
        for variable in placed.split('$').skip(1).map(name_of) {
            if !takes.iter().any(|known| known == variable) {
                takes.push(variable.to_owned());
            }
        }
        collect(name_of(placed.trim_start()), entries, visited, takes);
    }
}

/// Declares the messages of an app, so that whoever looks one up can only name one that exists.
pub(super) fn declare(source: &str) -> String {
    let messages = read(source);
    if messages.is_empty() {
        return String::new();
    }
    let mut declared =
        String::from("\ndeclare module \"@lantharos/adler\" {\n  interface AppMessages {\n");
    for (id, takes) in messages {
        let takes: Vec<String> = takes
            .iter()
            .map(|name| format!("{name:?}: MessageValue"))
            .collect();
        let takes = match &takes[..] {
            [] => "{}".to_owned(),
            takes => format!("{{ {} }}", takes.join("; ")),
        };
        declared.push_str(&format!("    {id:?}: {takes};\n"));
    }
    declared.push_str("  }\n}\n");
    declared
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_say_what_they_take() {
        let messages = read(
            "### Notes\n-brand = Notes\nempty = Nothing here\n# How many\ncount = { $count ->\n    [one] One note\n   *[other] { $count } notes\n}\nfull = { count } of { $most }, in { -brand }\n    .label = { $name }\n    .hint =\n        Also { empty }\n",
        );
        assert_eq!(messages.len(), 5);
        assert_eq!(messages["empty"], [""; 0]);
        assert_eq!(messages["count"], ["count"]);
        assert_eq!(messages["full"], ["count", "most"]);
        assert_eq!(messages["full.label"], ["name"]);
        assert_eq!(messages["full.hint"], [""; 0]);
    }
}
