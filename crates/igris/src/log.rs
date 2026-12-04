//! `igris log <id>`: print the events of a run (see `igris_core::events`), and with `--follow`
//! keep printing until the run ends or waits for the user.
use crate::print_line;
use igris_core::events;
use igris_core::orchestrate::{Status, load_report};
use std::error::Error;
use std::path::Path;
use std::time::Duration;

/// Passes of 300 ms with no new line, once the report is no longer `running`, before following
/// gives up on an event that was never written (an event write can fail; the report is saved).
const GRACE_PASSES: u32 = 10;

pub fn run(home: &Path, id: &str, follow: bool) -> Result<(), Box<dyn Error>> {
    // Checks the id (it becomes a path) and that the task exists.
    load_report(home, id)?;
    let mut printed = 0;
    let mut idle = 0;
    loop {
        let Some(text) = events::read(home, id) else {
            if !follow || load_report(home, id)?.status != Status::Running {
                say!("igris: {id} has no events: it was made by a build from before events.");
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(300));
            continue;
        };
        // A line still being written has no newline yet: leave it for the next pass.
        let lines: Vec<&str> = text
            .split_inclusive('\n')
            .filter(|l| l.ends_with('\n'))
            .collect();
        let new = &lines[printed.min(lines.len())..];
        for line in new {
            print_line(line.trim_end())?;
        }
        idle = if new.is_empty() { idle + 1 } else { 0 };
        printed = lines.len();
        if !follow {
            return Ok(());
        }
        // An old `blocked` or `done` is not the end while the run is running again.
        if load_report(home, id)?.status != Status::Running
            && (lines.last().is_some_and(|l| is_last(l)) || idle >= GRACE_PASSES)
        {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

fn is_last(line: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(line)
        .ok()
        .and_then(|v| v["event"].as_str().map(|e| events::LAST.contains(&e)))
        .unwrap_or(false)
}
