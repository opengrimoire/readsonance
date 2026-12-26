//! A false app for the tests of the extension in a real browser.
//!
//! It takes a home folder, the native host and the folder of the extension. It sets up the browser
//! of that home, reads one order from each line of its input, and writes what happens.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Mutex;

use readsonance_browser::{Addition, Browser, Kind, Order, Setup, System, Video};
use tokio::io::{AsyncBufReadExt, BufReader, stdin};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args_os().skip(1).map(PathBuf::from);
    let mut next = || arguments.next().ok_or("give three paths");
    let (home, host, extension) = (next()?, next()?, next()?);
    let system = System::Linux {
        config: home.join("config"),
        programs: vec![home.join("bin")],
        home: home.clone(),
    };
    let folder = home.join("data");
    let setup = Setup::prepare(system, &folder, &host, &extension)?;
    setup.connect(Kind::Chromium)?;
    let known = Mutex::new(BTreeSet::new());
    let add = move |addition: Addition| {
        println!("Add {} {}", addition.video.as_str(), addition.title);
        // A video with this name is one that the app cannot store.
        if addition.title != "Refused"
            && let Ok(mut known) = known.lock()
        {
            let is_new = known.insert(addition.video.as_str().to_owned());
            addition.stored(is_new);
        }
    };
    let browser = Browser::start(&folder, |report| println!("{report:?}"), add)?;
    let mut status = browser.status();
    tokio::spawn(async move {
        while status.changed().await.is_ok() {
            println!("Status {:?}", *status.borrow_and_update());
        }
    });
    println!("Ready");

    let mut lines = BufReader::new(stdin()).lines();
    while let Some(line) = lines.next_line().await? {
        let words: Vec<_> = line.split(' ').collect();
        let order = match words[..] {
            ["begin"] => {
                println!("Mark {}", browser.begin()?.as_str());
                continue;
            }
            ["end"] => {
                browser.end();
                continue;
            }
            ["play", play, video, from] => Order::Play {
                play: play.parse()?,
                video: Video::new(video).ok_or("this is not an ID")?,
                from: from.parse()?,
            },
            ["pause", play] => Order::Pause {
                play: play.parse()?,
            },
            ["resume", play] => Order::Resume {
                play: play.parse()?,
            },
            ["stop", play] => Order::Stop {
                play: play.parse()?,
            },
            ["volume", volume] => Order::Volume {
                volume: volume.parse()?,
            },
            _ => return Err(format!("unknown order: {line}").into()),
        };
        browser.order(order);
    }
    Ok(())
}
