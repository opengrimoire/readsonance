//! The messages of one connection, in both directions at the same time.

use std::pin::pin;
use std::time::Duration;

use tokio::io::split;
use tokio::sync::mpsc;
use tokio::time::timeout;

use super::core::LineId;
use super::message::Message;
use crate::connection::{Channel, close};
use crate::wire::{LARGE, receive, send};

/// How long the other device can take to end the connection too. If this one closed it at once, the
/// last message could get lost.
const CLOSING: Duration = Duration::from_secs(3);

/// Runs a connection until one side ends it. The caller ends it when it drops the sender of
/// `waiting`, and what it said before still travels. `heard` gets every message, and then nothing.
pub(super) async fn run(
    line: LineId,
    channel: Channel,
    waiting: mpsc::UnboundedReceiver<Message>,
    heard: mpsc::Sender<(LineId, Option<Message>)>,
) {
    let (mut reader, mut writer) = split(channel);
    let read = async {
        // An error ends the connection, whatever it is. The device that reads calls again.
        while let Ok(message) = receive(&mut reader, LARGE).await {
            if heard.send((line, Some(message))).await.is_err() {
                break;
            }
        }
    };
    let mut read = pin!(read);
    let write = async {
        if say(&mut writer, waiting).await.is_ok() {
            close(&mut writer).await;
        }
    };
    tokio::select! {
        () = &mut read => {}
        () = write => {
            // The result does not matter: the connection is over in every case.
            let _ = timeout(CLOSING, read).await;
        }
    }
    // Nobody listens after the end of the app.
    let _ = heard.send((line, None)).await;
}

/// Sends what waits. While a message travels, a newer one takes the place of an older one of the
/// same kind, so a slow connection does not get behind the reader.
async fn say(
    writer: &mut (impl tokio::io::AsyncWrite + Unpin),
    mut waiting: mpsc::UnboundedReceiver<Message>,
) -> Result<(), crate::error::SyncError> {
    let mut messages: Vec<Message> = Vec::new();
    loop {
        if messages.is_empty() {
            match waiting.recv().await {
                Some(message) => messages.push(message),
                None => return Ok(()),
            }
        }
        while let Ok(message) = waiting.try_recv() {
            message.join(&mut messages);
        }
        send(writer, &messages.remove(0)).await?;
    }
}
