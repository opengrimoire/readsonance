//! Plays files one after another through the output of the system: `play SECONDS FILE...`.

use std::path::PathBuf;
use std::thread::sleep;
use std::time::Duration;

use readsonance_director::{Change, PlayId};
use readsonance_playback::{FilePlayer, Request, SystemOutput};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args_os().skip(1);
    let seconds = arguments
        .next()
        .and_then(|text| text.to_str()?.parse().ok())
        .ok_or("the first argument is a number of seconds")?;
    let player = FilePlayer::start(SystemOutput, |report| println!("{report:?}"))?;
    for (id, path) in (1..).zip(arguments) {
        player.play(Request {
            play: PlayId(id),
            path: PathBuf::from(path),
            from: Duration::ZERO,
            volume: None,
            change: Change::Scene,
        });
        sleep(Duration::from_secs_f64(seconds));
    }
    Ok(())
}
