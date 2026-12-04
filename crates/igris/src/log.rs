//! `igris log <id>`: print the events of a run (see `igris_core::events`), and with `--follow`
//! keep printing until the run ends or waits for the user.
use crate::print_line;
use igris_core::events;
use igris_core::orchestrate::{Status, load_report};
use std::error::Error;
use std::path::Path;
use std::time::Duration;

pub fn run(home: &Path, id: &str, follow: bool) -> Result<(), Box<dyn Error>> {
    // Checks the id (it becomes a path) and that the task exists.
    load_report(home, id)?;
    let mut printed = 0;
    loop {
        match events::read(home, id) {
            Some(text) => {
                // A line still being written has no newline yet: leave it for the next pass.
                let lines: Vec<&str> = text
                    .split_inclusive('\n')
                    .filter(|l| l.ends_with('\n'))
                    .collect();
                for line in &lines[printed.min(lines.len())..] {
                    print_line(line.trim_end())?;
                    if is_last(line) {
                        return Ok(());
                    }
                }
                printed = lines.len();
                if !follow {
                    return Ok(());
                }
            }
            None if !follow || load_report(home, id)?.status != Status::Running => {
                say!("igris: {id} has no events: it was made by a build from before events.");
                return Ok(());
            }
            None => {}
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
