//! What everyone sees of a video, read from its own page by yt-dlp: the way
//! round when YouTube's API refuses - the day's quota is spent, the space is
//! not signed in, the project is cut off. Only the public counts are there;
//! watch time and subscribers are the channel owner's, and need the API.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};

use crate::youtube::Counts;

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
    fn a_program_that_is_not_there_is_said() {
        assert!(read("kilna-no-such-yt-dlp", &["dQw4w9WgXcQ".to_owned()], &|_| {}).is_err());
    }
}
