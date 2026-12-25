pub(crate) fn command_words(exec: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    let mut escaped = false;
    let mut started = false;
    for character in exec.chars() {
        match character {
            _ if escaped => {
                word.push(character);
                escaped = false;
            }
            '\\' => {
                escaped = true;
                started = true;
            }
            '"' => {
                quoted = !quoted;
                started = true;
            }
            ' ' | '\t' if !quoted => {
                if started {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            _ => {
                word.push(character);
                started = true;
            }
        }
    }
    if started {
        words.push(word);
    }
    words
}

pub(crate) fn opens_files(exec: &str) -> bool {
    let bytes = exec.as_bytes();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b'%' {
            let next = bytes[i + 1];
            if matches!(next, b'f' | b'F' | b'u' | b'U') {
                return true;
            }
            i += 2;
        } else {
            i += 1;
        }
    }
    false
}

pub(crate) fn commands(exec: &str, uris: &[String]) -> Vec<Vec<String>> {
    let words = command_words(exec);
    let paths: Vec<String> = uris.iter().filter_map(|uri| local_path(uri)).collect();
    let has = |code: &str| words.iter().any(|word| word == code);
    let singles: &[String] = if has("%f") {
        &paths
    } else if has("%u") {
        uris
    } else {
        &[]
    };
    if singles.len() <= 1 {
        return vec![expand(&words, singles, uris, &paths)];
    }
    singles
        .chunks(1)
        .map(|one| expand(&words, one, uris, &paths))
        .collect()
}

fn expand(words: &[String], one: &[String], uris: &[String], paths: &[String]) -> Vec<String> {
    words
        .iter()
        .flat_map(|word| match word.as_str() {
            "%f" | "%u" => one.to_vec(),
            "%F" => paths.to_vec(),
            "%U" => uris.to_vec(),
            _ if word.len() == 2 && word.starts_with('%') && word != "%%" => Vec::new(),
            _ => vec![word.replace("%%", "%")],
        })
        .collect()
}

fn local_path(uri: &str) -> Option<String> {
    let encoded = uri.strip_prefix("file://")?;
    let slash = encoded.find('/')?;
    let authority = &encoded[..slash];
    if !authority.is_empty() && !authority.eq_ignore_ascii_case("localhost") {
        return None;
    }
    let encoded = &encoded[slash..];
    let encoded = encoded.split(['?', '#']).next().unwrap_or(encoded);
    let mut bytes = Vec::with_capacity(encoded.len());
    let mut rest = encoded.as_bytes();
    while let Some((&byte, tail)) = rest.split_first() {
        let decoded = (byte == b'%')
            .then(|| tail.get(..2))
            .flatten()
            .and_then(|hex| u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok());
        match decoded {
            Some(0) => return None,
            Some(decoded) => {
                bytes.push(decoded);
                rest = &tail[2..];
            }
            None => {
                if byte == 0 {
                    return None;
                }
                bytes.push(byte);
                rest = tail;
            }
        }
    }
    String::from_utf8(bytes).ok()
}
