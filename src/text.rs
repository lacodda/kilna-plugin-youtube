//! The words a release goes out with, read the way YouTube takes them.

use serde_json::Value;

/// How many characters of tags YouTube takes.
const TAGS_LIMIT: usize = 500;

/// A title as a match key: case, dashes, spaces and characters a file name
/// cannot hold do not count. A video put up by hand under the release's
/// title is the release's video.
pub fn title_key(text: &str) -> String {
    let folded = text.to_lowercase().replace(['\u{2013}', '\u{2014}'], "-");
    let kept: String = folded
        .chars()
        .filter(|ch| !matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'))
        .collect();
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A playlist name as a viewer reads it: emoji and marks dropped, case
/// folded, `&` and `and` alike - a release names `Deep Work` where the
/// channel shows `🖤 Deep Work`.
pub fn playlist_key(name: &str) -> String {
    let kept: String = name
        .chars()
        .filter(|ch| ch.is_alphanumeric() || matches!(ch, ' ' | '&' | '-' | '/'))
        .collect();
    kept.to_lowercase()
        .replace('&', " and ")
        .replace(['-', '/'], " ")
        .split_whitespace()
        .collect()
}

/// A list a field holds: an array, or text with commas between.
pub fn list_of(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|item| match item {
                Value::String(text) => Some(text.trim().to_owned()),
                Value::Null => None,
                other => Some(other.to_string()),
            })
            .filter(|item| !item.is_empty())
            .collect(),
        Some(Value::String(text)) => text
            .split(',')
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    }
}

/// The tags a release goes out with: its own, else the hashtags its
/// description carries, cut to the 500 characters YouTube takes - a tag
/// with a space in it counts its quotes.
pub fn tags_of(tags: &[String], description: &str) -> Vec<String> {
    let found: Vec<String> = if tags.is_empty() {
        description
            .split_whitespace()
            .filter_map(|word| word.strip_prefix('#'))
            .map(|tag| {
                tag.trim_end_matches(|ch: char| !ch.is_alphanumeric() && ch != '_')
                    .to_owned()
            })
            .filter(|tag| !tag.is_empty())
            .collect()
    } else {
        tags.iter()
            .map(|tag| tag.trim_start_matches('#').to_owned())
            .collect()
    };
    let mut out = Vec::new();
    let mut used = 0;
    for tag in found {
        let cost = tag.chars().count()
            + if tag.contains(' ') { 2 } else { 0 }
            + usize::from(!out.is_empty());
        if used + cost > TAGS_LIMIT {
            break;
        }
        used += cost;
        out.push(tag);
    }
    out
}

/// What YouTube would refuse in a release's words, each said as a key the
/// words of the window turn into a sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    NoTitle,
    TitleTooLong(usize),
    AngleBrackets,
    DescriptionTooLong(usize),
}

pub fn problems(title: &str, description: &str) -> Vec<Problem> {
    let mut found = Vec::new();
    let length = title.chars().count();
    if title.trim().is_empty() {
        found.push(Problem::NoTitle);
    } else if length > 100 {
        found.push(Problem::TitleTooLong(length));
    }
    if title.contains(['<', '>']) || description.contains(['<', '>']) {
        found.push(Problem::AngleBrackets);
    }
    let length = description.chars().count();
    if length > 5000 {
        found.push(Problem::DescriptionTooLong(length));
    }
    found
}

/// Whether a door's links are a short's: by its own door's patterns, not
/// its place's, which take every form the platform hands back.
pub fn is_short(door_links: &[String]) -> bool {
    door_links
        .iter()
        .any(|link| link.contains("youtube.com/shorts/"))
}

/// The playlist a YouTube link names, by its `list=`.
pub fn playlist_of_link(url: &str) -> Option<String> {
    if !url.contains("youtube.com/") && !url.contains("youtu.be/") {
        return None;
    }
    url.split(['?', '&', '#'])
        .find_map(|part| part.strip_prefix("list="))
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
}

/// The video a YouTube link names: `watch?v=`, `youtu.be/`, `shorts/`,
/// `live/` or `embed/`.
pub fn video_of_link(url: &str) -> Option<String> {
    let after = |marker: &str| url.find(marker).map(|at| &url[at + marker.len()..]);
    let rest = if url.contains("youtube.com/watch") {
        url.split(['?', '&'])
            .find_map(|part| part.strip_prefix("v="))
    } else {
        ["youtu.be/", "/shorts/", "/live/", "/embed/"]
            .into_iter()
            .find_map(after)
    }?;
    let id: String = rest
        .chars()
        .take_while(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_'))
        .collect();
    (!id.is_empty()).then_some(id)
}

/// The link a video is known by, in its door's form.
pub fn link_for(short: bool, video: &str) -> String {
    if short {
        format!("https://youtube.com/shorts/{video}")
    } else {
        format!("https://www.youtube.com/watch?v={video}")
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_playlist_is_read_off_its_page_and_off_a_video_opened_in_it() {
        for url in [
            "https://www.youtube.com/playlist?list=PLabc",
            "https://youtube.com/playlist?list=PLabc&si=share",
            "https://www.youtube.com/watch?v=abcdefghijk&list=PLabc&index=2",
        ] {
            assert_eq!(playlist_of_link(url).as_deref(), Some("PLabc"), "{url}");
        }
        for url in [
            "https://www.youtube.com/@channel",
            "https://www.youtube.com/playlist?list=",
            "https://example.com/?list=PLabc",
        ] {
            assert_eq!(playlist_of_link(url), None, "{url}");
        }
    }

    #[test]
    fn a_link_names_its_video_in_every_form_youtube_gives() {
        for link in [
            "https://www.youtube.com/watch?v=abc_12-XYZ0",
            "https://youtube.com/watch?feature=share&v=abc_12-XYZ0&t=3",
            "https://youtu.be/abc_12-XYZ0?si=x",
            "https://youtube.com/shorts/abc_12-XYZ0",
            "https://www.youtube.com/live/abc_12-XYZ0",
        ] {
            assert_eq!(
                video_of_link(link).as_deref(),
                Some("abc_12-XYZ0"),
                "{link}"
            );
        }
        assert_eq!(video_of_link("https://vimeo.com/123"), None);
        assert_eq!(video_of_link("https://youtube.com/watch?list=x"), None);
    }

    #[test]
    fn a_title_is_matched_whatever_its_case_dashes_and_spaces() {
        assert_eq!(
            title_key("Dawn  Chorus – Live"),
            title_key("dawn chorus - live")
        );
        assert_eq!(title_key("What? Now: Yes"), "what now yes");
    }

    #[test]
    fn a_playlist_is_matched_by_what_a_viewer_reads() {
        assert_eq!(playlist_key("🖤 Deep Work"), playlist_key("deep work"));
        assert_eq!(playlist_key("Rock & Roll"), playlist_key("rock and roll"));
        assert_ne!(playlist_key("Evening Walks"), playlist_key("Evening Walk"));
    }

    #[test]
    fn a_list_is_an_array_or_commas() {
        assert_eq!(list_of(Some(&json!("a, b ,,c"))), ["a", "b", "c"]);
        assert_eq!(list_of(Some(&json!(["x", " ", "y"]))), ["x", "y"]);
        assert!(list_of(None).is_empty());
    }

    #[test]
    fn tags_come_from_the_description_when_none_are_named_and_stop_at_500() {
        assert_eq!(
            tags_of(&[], "Listen. #dawn #night_drive, more"),
            ["dawn", "night_drive"]
        );
        let many: Vec<String> = (0..100).map(|n| format!("tag number {n}")).collect();
        let kept = tags_of(&many, "");
        let length: usize = kept.iter().map(|tag| tag.len() + 2).sum::<usize>() + kept.len() - 1;
        assert!(length <= 500 && kept.len() < many.len());
    }

    #[test]
    fn what_youtube_refuses_is_said_before_anything_goes() {
        assert_eq!(problems("", "ok"), [Problem::NoTitle]);
        assert_eq!(
            problems(&"x".repeat(101), "a < b"),
            [Problem::TitleTooLong(101), Problem::AngleBrackets]
        );
        assert!(problems("Dawn", "fine").is_empty());
    }

    #[test]
    fn a_short_is_linked_as_one() {
        let doors = vec!["youtube.com/shorts/".to_owned()];
        assert!(is_short(&doors));
        assert_eq!(
            link_for(true, "abcdefghijk"),
            "https://youtube.com/shorts/abcdefghijk"
        );
        assert_eq!(
            link_for(false, "abcdefghijk"),
            "https://www.youtube.com/watch?v=abcdefghijk"
        );
    }
}
