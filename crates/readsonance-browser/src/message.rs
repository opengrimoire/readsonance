//! What the app and the extension say to each other. `extensions/chromium/src/messages.ts` has the
//! same types.

use serde::{Deserialize, Serialize};

/// The version of the messages. The extension and the app must have the same one.
pub const PROTOCOL: u32 = 2;

/// The characters in the ID of a video.
const VIDEO_LENGTH: usize = 11;
/// The largest whole number that JavaScript keeps exactly.
const LARGEST_NUMBER: u64 = (1 << 53) - 1;
/// The most characters in the title of a page. The extension cuts it before.
const LONGEST_TITLE: usize = 300;

/// The ID of a YouTube video. It has only letters, digits, `-` and `_`, so it cannot name another
/// address.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct Video(String);

impl TryFrom<String> for Video {
    type Error = &'static str;

    fn try_from(id: String) -> Result<Self, Self::Error> {
        Self::new(&id).ok_or("this is not the ID of a video")
    }
}

impl Video {
    /// Checks an ID.
    pub fn new(id: &str) -> Option<Self> {
        let is_valid = id.len() == VIDEO_LENGTH
            && id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_');
        is_valid.then(|| Self(id.to_owned()))
    }

    /// The ID as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// What the tab must do.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Order {
    /// Fade out what plays, and open this video.
    Play {
        /// The number of this play.
        play: u64,
        /// The video.
        video: Video,
        /// Where it starts, in seconds.
        from: f64,
    },
    /// Pause the video.
    Pause {
        /// The play.
        play: u64,
    },
    /// Continue the video.
    Resume {
        /// The play.
        play: u64,
    },
    /// Fade out and pause.
    Stop {
        /// The play.
        play: u64,
    },
    /// Use this part of the volume of the page, from 0 to 1.
    Volume {
        /// The part.
        volume: f32,
    },
}

/// Why the app does not do what the extension asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Refusal {
    /// The app did not ask for this tab.
    Mark,
    /// The extension has another version.
    Version,
    /// The app could not store the video.
    Failed,
}

/// A message to the extension.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum ToExtension {
    /// The answer to the first message.
    Answer(Answer),
    /// Something to do.
    Order(Order),
}

/// The answer to the first message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Answer {
    /// The tab with the mark is the tab of the session.
    Welcome,
    /// The app has the video now.
    Added,
    /// The app already had the video.
    Known,
    /// The app does not do it.
    Refused {
        /// Why.
        reason: Refusal,
    },
}

/// What happened to a video.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Signal {
    /// It sounds.
    Sounding,
    /// It waits for an ad or for the network.
    Holding,
    /// The browser needs a click in the page before it plays sound.
    Blocked,
    /// It ended.
    Ended,
    /// YouTube says that this video cannot play.
    Unavailable,
    /// It does not start, and nobody knows why.
    Failed,
    /// The person paused it in the page.
    Paused,
    /// The person continued it in the page.
    Resumed,
    /// The person uses the tab for something else, or closed it. The session is over.
    Taken,
}

/// A message from the extension.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum ToApp {
    /// The first message of a session.
    Hello {
        /// The version of the messages.
        protocol: u32,
        /// The mark in the address of the tab.
        mark: String,
    },
    /// The only message of a connection: the person pressed the button to add this video.
    Add {
        /// The version of the messages.
        protocol: u32,
        /// The video.
        video: Video,
        /// The title of the page.
        title: String,
    },
    /// Something happened to a video.
    Signal {
        /// The play.
        play: u64,
        /// What happened.
        signal: Signal,
    },
    /// The page does not look as the extension expects. The session is over.
    Strange,
}

impl ToApp {
    /// Reads and checks a message.
    ///
    /// # Errors
    ///
    /// The message is not in the list, or a value is out of its range.
    pub fn read(bytes: &[u8]) -> Result<Self, MessageError> {
        let message: Self = serde_json::from_slice(bytes)?;
        match &message {
            Self::Signal { play, .. } if *play > LARGEST_NUMBER => Err(MessageError::Range),
            Self::Add { title, .. } if title.chars().count() > LONGEST_TITLE => {
                Err(MessageError::Range)
            }
            _ => Ok(message),
        }
    }
}

/// A message that the app does not accept.
#[derive(Debug, thiserror::Error)]
pub enum MessageError {
    /// It is not in the list.
    #[error("the message is not known: {0}")]
    Unknown(#[from] serde_json::Error),
    /// A value is out of its range.
    #[error("a value in the message is too large")]
    Range,
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "a test stops at the first surprise")]
mod tests {
    use super::*;

    fn read(text: &str) -> Result<ToApp, MessageError> {
        ToApp::read(text.as_bytes())
    }

    #[test]
    fn reads_the_messages_of_the_extension() {
        assert_eq!(
            read(r#"{"type":"hello","protocol":2,"mark":"ab"}"#).unwrap(),
            ToApp::Hello {
                protocol: 2,
                mark: "ab".to_owned()
            }
        );
        assert_eq!(
            read(r#"{"type":"signal","play":7,"signal":"sounding"}"#).unwrap(),
            ToApp::Signal {
                play: 7,
                signal: Signal::Sounding
            }
        );
        assert_eq!(read(r#"{"type":"strange"}"#).unwrap(), ToApp::Strange);
        assert_eq!(
            read(r#"{"type":"add","protocol":2,"video":"AAAAAAAAAAA","title":"The sea"}"#).unwrap(),
            ToApp::Add {
                protocol: 2,
                video: Video::new("AAAAAAAAAAA").unwrap(),
                title: "The sea".to_owned()
            }
        );
    }

    #[test]
    fn refuses_damaged_and_hostile_messages() {
        for text in [
            "",
            "null",
            "[]",
            "{}",
            r#"{"type":"open","url":"https://example.org"}"#,
            r#"{"type":"signal","play":7,"signal":"other"}"#,
            r#"{"type":"signal","play":-1,"signal":"ended"}"#,
            r#"{"type":"signal","play":1.5,"signal":"ended"}"#,
            r#"{"type":"signal","play":"7","signal":"ended"}"#,
            r#"{"type":"signal","play":9007199254740992,"signal":"ended"}"#,
            r#"{"type":"signal","play":7,"signal":"ended","more":1}"#,
            r#"{"type":"signal","play":7,"play":8,"signal":"ended"}"#,
            r#"{"type":"hello","protocol":2}"#,
            r#"{"type":"add","protocol":2,"video":"../../../etc","title":"The sea"}"#,
            r#"{"type":"add","protocol":2,"video":"AAAAAAAAAAA"}"#,
            r#"{"type":"strange"} {"type":"strange"}"#,
        ] {
            assert!(read(text).is_err(), "{text}");
        }
        let title = "a".repeat(LONGEST_TITLE + 1);
        let long =
            format!(r#"{{"type":"add","protocol":2,"video":"AAAAAAAAAAA","title":"{title}"}}"#);
        assert!(read(&long).is_err());
        let deep = "[".repeat(3000);
        assert!(read(&deep).is_err());
        assert!(ToApp::read(&[0xff, 0xfe, 0x00]).is_err());
    }

    #[test]
    fn an_id_cannot_name_another_address() {
        assert!(Video::new("AAAAAAA-_09").is_some());
        for id in [
            "",
            "AAAAAAAAAA",
            "AAAAAAAAAAAA",
            "AAAAAAAAA/.",
            "AAAAAAAAA&t",
            "AAAAAAAAAé",
            "AAAAA AAAAA",
        ] {
            assert_eq!(Video::new(id), None, "{id}");
        }
    }

    #[test]
    fn writes_the_messages_of_the_app() {
        let write = |message: ToExtension| serde_json::to_string(&message).unwrap();
        assert_eq!(
            write(ToExtension::Answer(Answer::Welcome)),
            r#"{"type":"welcome"}"#
        );
        assert_eq!(
            write(ToExtension::Answer(Answer::Refused {
                reason: Refusal::Mark
            })),
            r#"{"type":"refused","reason":"mark"}"#
        );
        assert_eq!(
            write(ToExtension::Order(Order::Play {
                play: 3,
                video: Video::new("AAAAAAAAAAA").unwrap(),
                from: 12.5
            })),
            r#"{"type":"play","play":3,"video":"AAAAAAAAAAA","from":12.5}"#
        );
    }
}
