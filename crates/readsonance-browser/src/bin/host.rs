//! The native host. The browser starts it for our extension and closes it with the tab.
//!
//! It only passes messages between the browser and the app. It ends when one of them closes, so
//! each side always knows whether the other one is there.

use std::path::PathBuf;
use std::process::ExitCode;

use readsonance_browser::{EXTENSION_ORIGIN, FrameError, connect, read_frame, write_frame};
use tokio::io::{AsyncRead, AsyncWrite, split, stdin, stdout};

fn main() -> ExitCode {
    // The browser checks the origin too. This guards against a manifest that somebody changed.
    if std::env::args().nth(1).as_deref() != Some(EXTENSION_ORIGIN) {
        eprintln!("Only the extension of Readsonance can use this program.");
        return ExitCode::FAILURE;
    }
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("The host cannot start: {error}");
            return ExitCode::FAILURE;
        }
    };
    let result = runtime.block_on(run());
    // A thread can still wait for the browser, and the program must not wait for it.
    runtime.shutdown_background();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let (from_app, to_app) = split(connect(&folder()?).await?);
    tokio::select! {
        result = pass(stdin(), to_app) => result?,
        result = pass(from_app, stdout()) => result?,
    }
    Ok(())
}

/// The app puts this program in a folder inside `<folder of the link>/host`.
fn folder() -> Result<PathBuf, Box<dyn std::error::Error>> {
    let program = std::env::current_exe()?;
    let folder = program.ancestors().nth(3);
    Ok(folder.ok_or("the program is not in its folder")?.to_owned())
}

async fn pass(
    mut from: impl AsyncRead + Unpin,
    mut to: impl AsyncWrite + Unpin,
) -> Result<(), FrameError> {
    while let Some(message) = read_frame(&mut from).await? {
        write_frame(&mut to, &message).await?;
    }
    Ok(())
}
