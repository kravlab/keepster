//! The program in a daemon's definition: how its path is written into one, and read back out of it.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

#[cfg(test)]
mod tests;

/// `path` as one word of an `ExecStart=` line: double-quoted, with what would end the quoting escaped,
/// and `%` doubled so systemd expands no specifier inside it.
pub(super) fn systemd_quoted(path: &Path) -> String {
    let text = path.to_string_lossy();
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for character in text.chars() {
        match character {
            '"' | '\\' => {
                quoted.push('\\');
                quoted.push(character);
            }
            '%' => quoted.push_str("%%"),
            other => quoted.push(other),
        }
    }
    quoted.push('"');

    quoted
}

/// `text` as the content of an XML element of a plist or a task definition.
pub(super) fn xml_escaped(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            other => escaped.push(other),
        }
    }

    escaped
}

/// The program the systemd unit `unit` runs as the daemon: the inverse of
/// [`systemd_unit`](super::systemd_unit). `None` when that cannot be told for sure: the unit is not UTF-8,
/// holds a continued line or other than one `ExecStart=`, or that line is not an absolute path followed by
/// `daemon` and nothing else.
///
/// Drop-ins (`keepster.service.d/*.conf`) are not read: what one of them runs instead is not seen.
pub fn systemd_unit_program(unit: &[u8]) -> Option<PathBuf> {
    let unit = std::str::from_utf8(unit).ok()?;
    if unit.lines().any(|line| line.trim_end().ends_with('\\')) {
        return None;
    }
    let mut lines = unit.lines().filter_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == "ExecStart").then_some(value)
    });
    let (Some(line), None) = (lines.next(), lines.next()) else {
        return None;
    };

    match <[String; 2]>::try_from(systemd_words(line)?) {
        // Absolute, which no executable prefix (`-`, `@`, `:`, `+`, `!`) can be.
        Ok([program, daemon]) if daemon == "daemon" && program.starts_with('/') => {
            Some(PathBuf::from(program))
        }
        _ => None,
    }
}

/// The program the LaunchAgent in `plist` runs as the daemon: the inverse of
/// [`launch_agent`](super::launch_agent). `None` when that cannot be told for sure: the plist is binary or
/// not UTF-8, names a `Program` of its own, or has other than one `ProgramArguments` of an absolute path
/// followed by `daemon` and nothing else.
pub fn launch_agent_program(plist: &[u8]) -> Option<PathBuf> {
    let plist = without_comments(std::str::from_utf8(plist).ok()?)?;
    if plist.contains("<key>Program</key>") {
        return None;
    }
    let rest = past(
        after_only(&plist, "<key>ProgramArguments</key>")?,
        "<array>",
    )?;
    let (program, rest) = past(rest, "<string>")?.split_once("</string>")?;
    past(past(rest, "<string>daemon</string>")?, "</array>")?;

    xml_unescaped(program)
        .filter(|program| program.starts_with('/'))
        .map(PathBuf::from)
}

/// `xml` without its comments, or `None` when one of them is not closed.
fn without_comments(xml: &str) -> Option<String> {
    let mut parts = xml.split("<!--");
    let mut plain = parts.next()?.to_owned();
    for part in parts {
        plain.push_str(part.split_once("-->")?.1);
    }

    Some(plain)
}

/// What follows the only `tag` of `xml`, or `None` when it holds none or several.
fn after_only<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let (_, rest) = xml.split_once(tag)?;

    (!rest.contains(tag)).then_some(rest)
}

/// What follows `tag`, whitespace before it aside, or `None` when something else comes first.
fn past<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    xml.trim_start().strip_prefix(tag)
}

/// `text`, the content of an element, as it reads: the inverse of [`xml_escaped`]. `None` for markup
/// within it, or a reference that one does not write.
fn xml_unescaped(text: &str) -> Option<String> {
    if text.contains('<') {
        return None;
    }
    let mut parts = text.split('&');
    let mut plain = parts.next()?.to_owned();
    for part in parts {
        let (name, rest) = part.split_once(';')?;
        plain.push(match name {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => return None,
        });
        plain.push_str(rest);
    }

    Some(plain)
}

/// The program the Scheduled Task defined by `task` runs as the daemon: the inverse of
/// [`scheduled_task`](super::scheduled_task). `None` when that cannot be told for sure: the text cannot be
/// decoded, a comment is left open, there is other than one `<Command>`, its arguments are other than
/// `daemon`, or the path is not absolute or lost characters to a code page.
pub fn scheduled_task_program(task: &[u8]) -> Option<PathBuf> {
    let task = without_comments(&decoded(task)?)?;
    let (program, rest) = after_only(&task, "<Command>")?.split_once("</Command>")?;
    past(rest, "<Arguments>daemon</Arguments>")?;

    xml_unescaped(program)
        .filter(|program| is_whole_windows_path(program))
        .map(PathBuf::from)
}

/// Whether `path` is a full path of Windows that came through whole: a drive's or a share's, holding
/// neither `?` nor U+FFFD, which a console's code page leaves for the characters it lacks.
fn is_whole_windows_path(path: &str) -> bool {
    let full = match path.as_bytes() {
        [b'\\', b'\\', ..] => true,
        [drive, b':', b'\\' | b'/', ..] => drive.is_ascii_alphabetic(),
        _ => false,
    };

    full && !path.contains(['?', '\u{FFFD}'])
}

/// The text `bytes` hold: UTF-16 when they begin with its byte order mark, UTF-8 otherwise. `None` when
/// they are not what that says.
fn decoded(bytes: &[u8]) -> Option<Cow<'_, str>> {
    let utf_16 = |units: &[u8], unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = units
            .chunks(2)
            .map(|pair| <[u8; 2]>::try_from(pair).map(unit))
            .collect::<Result<_, _>>()
            .ok()?;
        String::from_utf16(&units).ok().map(Cow::Owned)
    };
    match bytes {
        [0xFF, 0xFE, units @ ..] => utf_16(units, u16::from_le_bytes),
        [0xFE, 0xFF, units @ ..] => utf_16(units, u16::from_be_bytes),
        _ => std::str::from_utf8(bytes).ok().map(Cow::Borrowed),
    }
}

/// The words of the command line `line`, each as systemd reads it, or `None` for a line written otherwise
/// than [`systemd_quoted`] writes one, save for a word left bare with nothing to quote or escape in it.
fn systemd_words(line: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut rest = line.trim();
    while !rest.is_empty() {
        let (word, after) = match rest.strip_prefix('"') {
            Some(quoted) => quoted_word(quoted)?,
            None => {
                let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                let (word, after) = rest.split_at(end);
                if word.contains(['"', '\'', '\\']) {
                    return None;
                }
                (word.to_owned(), after)
            }
        };
        // Text against a closing quote would be part of the same word.
        if !(after.is_empty() || after.starts_with(char::is_whitespace)) {
            return None;
        }
        words.push(without_specifiers(&word)?);
        rest = after.trim_start();
    }

    Some(words)
}

/// The word `quoted` begins with, its opening quote taken off already, and what follows its closing one.
fn quoted_word(quoted: &str) -> Option<(String, &str)> {
    let mut word = String::new();
    let mut characters = quoted.chars();
    loop {
        match characters.next()? {
            '"' => return Some((word, characters.as_str())),
            '\\' => match characters.next()? {
                escaped @ ('"' | '\\') => word.push(escaped),
                _ => return None,
            },
            other => word.push(other),
        }
    }
}

/// `word` with each `%%` read as the `%` it stands for, or `None` when it holds a specifier, which only
/// systemd can expand.
fn without_specifiers(word: &str) -> Option<String> {
    let parts: Vec<&str> = word.split("%%").collect();

    parts
        .iter()
        .all(|part| !part.contains('%'))
        .then(|| parts.join("%"))
}
