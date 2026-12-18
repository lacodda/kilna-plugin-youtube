//! What everyone sees of a video, read from its own page by yt-dlp: the way
//! round when YouTube's API refuses - the day's quota is spent, the space is
//! not signed in, the project is cut off. Only the public counts are there;
//! watch time and subscribers are the channel owner's, and need the API.
//! The comments are there too (v0.228), with the days they were written as
//! near as the page says them: "3 weeks ago".

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};

use serde_json::Value;

use crate::youtube::{Counts, Thread};

/// What yt-dlp prints for each video: its id and its three counts, `NA` for
/// a count the page does not say.
const LINE: &str = "%(id)s\t%(view_count)s\t%(like_count)s\t%(comment_count)s";

/// The counts of `videos`, by id, read by the yt-dlp at `program` - a path,
/// or a name on PATH - in one run; `each` is told how many are read so far.
/// A video yt-dlp cannot read is not there; yt-dlp not found is an error.
pub fn read(
    program: &str,
    videos: &[String],
    each: &dyn Fn(usize),
) -> Result<BTreeMap<String, Counts>, String> {
    let mut command = Command::new(program);
    command
        .args([
            "--skip-download",
            "--ignore-errors",
            "--no-warnings",
            "--no-progress",
            "--print",
            LINE,
        ])
        .args(
            videos
                .iter()
                .map(|id| format!("https://www.youtube.com/watch?v={id}")),
        )
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window flashes up beside kilna for the run.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().map_err(|cause| cause.to_string())?;
    let mut found = BTreeMap::new();
    if let Some(out) = child.stdout.take() {
        for line in BufReader::new(out).lines() {
            let Ok(line) = line else {
                break;
            };
            if let Some((id, counts)) = counts_of(&line) {
                found.insert(id, counts);
                each(found.len());
            }
        }
    }
    // A video it could not read makes its exit an error; what it read stands.
    let _ = child.wait();
    Ok(found)
}

/// What yt-dlp prints for each video when reading its comments: its id, its
/// channel's name and every comment, both as JSON, the newest first.
const COMMENTS_LINE: &str = "%(id)s\t%(channel)j\t%(comments)j";

/// The comment threads under `videos`, read by the yt-dlp at `program` in
/// one run, the channel's own answers under them; `each` is told how many
/// videos are read so far. A video yt-dlp cannot read, or whose comments are
/// off, has none; yt-dlp not found is an error.
pub fn comments(
    program: &str,
    videos: &[String],
    each: &dyn Fn(usize),
) -> Result<Vec<Thread>, String> {
    let mut command = Command::new(program);
    command
        .args([
            "--skip-download",
            "--ignore-errors",
            "--no-warnings",
            "--no-progress",
            "--get-comments",
            "--extractor-args",
            // The newest thousand a video: enough back to any day a read
            // stopped at, and a run that ends on a video thousands wrote under.
            "youtube:comment_sort=new;max_comments=1000",
            "--print",
            COMMENTS_LINE,
        ])
        .args(
            videos
                .iter()
                .map(|id| format!("https://www.youtube.com/watch?v={id}")),
        )
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().map_err(|cause| cause.to_string())?;
    let mut found = Vec::new();
    let mut read = 0;
    if let Some(out) = child.stdout.take() {
        for line in BufReader::new(out).lines() {
            let Ok(line) = line else {
                break;
            };
            if let Some(threads) = threads_of(&line) {
                found.extend(threads);
                read += 1;
                each(read);
            }
        }
    }
    let _ = child.wait();
    Ok(found)
}

/// One printed line of comments, read into threads: none for a line that is
/// not one of ours. A video whose comments are off prints none.
pub fn threads_of(line: &str) -> Option<Vec<Thread>> {
    let (video, rest) = line.trim_end_matches(['\r', '\n']).split_once('\t')?;
    let video = video.trim();
    if video.len() != 11 {
        return None;
    }
    // JSON escapes a tab: the channel's name holds none of its own.
    let (channel, json) = rest.split_once('\t')?;
    let channel = serde_json::from_str::<String>(channel)
        .ok()
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty());
    let comments: Vec<Value> = serde_json::from_str::<Value>(json)
        .ok()
        .and_then(|value| value.as_array().cloned())
        .unwrap_or_default();
    let at = |comment: &Value| -> Option<String> {
        let second = comment["timestamp"].as_i64()?;
        Some(jiff::Timestamp::from_second(second).ok()?.to_string())
    };
    // The channel's latest answer under each thread, by the thread's id.
    let mut answers: BTreeMap<&str, (i64, &str)> = BTreeMap::new();
    for reply in &comments {
        let (Some(parent), Some(text)) = (reply["parent"].as_str(), reply["text"].as_str()) else {
            continue;
        };
        if parent == "root" || reply["author_is_uploader"].as_bool() != Some(true) {
            continue;
        }
        let when = reply["timestamp"].as_i64().unwrap_or(i64::MIN);
        if answers
            .get(parent)
            .is_none_or(|(before, _)| when >= *before)
        {
            answers.insert(parent, (when, text));
        }
    }
    Some(
        comments
            .iter()
            .filter(|comment| comment["parent"].as_str() == Some("root"))
            .filter_map(|comment| {
                let id = comment["id"].as_str()?;
                Some(Thread {
                    id: id.to_owned(),
                    video: Some(video.to_owned()),
                    author: comment["author"].as_str().map(str::to_owned),
                    by_channel: comment["author_is_uploader"].as_bool() == Some(true),
                    body: comment["text"].as_str().unwrap_or("").to_owned(),
                    at: at(comment),
                    answer: answers
                        .get(id)
                        .map(|(_, text)| text.trim().to_owned())
                        .filter(|text| !text.is_empty()),
                    more: false,
                    channel: channel.clone(),
                    // A page says "3 weeks ago", and yt-dlp counts back from now.
                    rough: true,
                })
            })
            .collect(),
    )
}

/// One printed line, read: none for a line that is not one of ours.
pub fn counts_of(line: &str) -> Option<(String, Counts)> {
    let mut cells = line.trim_end_matches(['\r', '\n']).split('\t');
    let id = cells.next()?.trim();
    if id.len() != 11 {
        return None;
    }
    let mut count = || -> Option<u64> { cells.next()?.trim().parse().ok() };
    let views = count();
    let likes = count();
    let comments = count();
    Some((
        id.to_owned(),
        Counts {
            views,
            likes,
            comments,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_printed_line_is_read_and_a_count_not_said_is_none() {
        assert_eq!(
            counts_of("dQw4w9WgXcQ\t1520\tNA\t7\r\n"),
            Some((
                "dQw4w9WgXcQ".to_owned(),
                Counts {
                    views: Some(1520),
                    likes: None,
                    comments: Some(7),
                }
            ))
        );
        assert_eq!(counts_of("ERROR: [youtube] gone"), None);
    }

    #[test]
    fn a_printed_line_of_comments_is_threads_with_the_channels_answer() {
        let line = serde_json::json!([
            { "id": "UgA", "parent": "root", "text": "Love it", "author": "@ann",
              "author_is_uploader": false, "timestamp": 1_767_225_600 },
            { "id": "UgA.r1", "parent": "UgA", "text": "Thanks!", "author": "@chan",
              "author_is_uploader": true, "timestamp": 1_767_229_200 },
            { "id": "UgA.r2", "parent": "UgA", "text": "Thanks again", "author": "@chan",
              "author_is_uploader": true, "timestamp": 1_767_232_800 },
            { "id": "UgA.r3", "parent": "UgA", "text": "Me too", "author": "@bob",
              "author_is_uploader": false, "timestamp": 1_767_236_400 },
            { "id": "UgB", "parent": "root", "text": "Pinned words", "author": "@chan",
              "author_is_uploader": true }
        ]);
        let threads =
            threads_of(&format!("dQw4w9WgXcQ\t\"Example\\tChannel\"\t{line}\r\n")).unwrap();

        assert_eq!(threads.len(), 2);
        assert_eq!(threads[0].id, "UgA");
        assert_eq!(threads[0].video.as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(
            threads[0].answer.as_deref(),
            Some("Thanks again"),
            "the latest"
        );
        assert_eq!(threads[0].day(), Some("2026-01-01"));
        assert!(threads[0].rough, "a page's day is its reckoning");
        assert_eq!(
            threads[0].channel.as_deref(),
            Some("Example\tChannel"),
            "a tab in the name comes escaped"
        );
        assert!(!threads[0].by_channel);
        assert!(threads[1].by_channel, "the channel's own comment");
        assert_eq!(threads[1].at, None);
        assert_eq!(
            threads_of("dQw4w9WgXcQ\tNA\tNA"),
            Some(Vec::new()),
            "comments off, and no channel said"
        );
        assert_eq!(threads_of("dQw4w9WgXcQ\t[]"), None, "not a line of ours");
        assert_eq!(threads_of("ERROR: [youtube] gone"), None);
    }

    #[test]
    fn a_program_that_is_not_there_is_said() {
        assert!(read("kilna-no-such-yt-dlp", &["dQw4w9WgXcQ".to_owned()], &|_| {}).is_err());
    }
}
