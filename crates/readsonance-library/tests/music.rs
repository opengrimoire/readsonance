//! Scans real folders with the sounds of the fixtures.

#![allow(clippy::unwrap_used, reason = "a test stops at the first surprise")]

use std::fs::{copy, create_dir_all, remove_dir_all, remove_file, rename, write};
use std::path::{Path, PathBuf};

use readsonance_book::Limits;
use readsonance_library::{Correction, Library, Scan, SystemTime, Twin};
use readsonance_music::catalog::{Name, TrackId, VideoId};
use readsonance_music::folder::FileProblem;
use readsonance_music::sound::{SoundId, listen};
use readsonance_music::vocabulary::{Function, Vocals};
use readsonance_music::{SoundVector, TrackAnalysis};
use sqlx::Row;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePool};

const NOTHING: Scan = Scan {
    changed: false,
    complete: true,
};
const CHANGED: Scan = Scan {
    changed: true,
    complete: true,
};

struct Home {
    root: PathBuf,
    library: Library,
}

impl Home {
    async fn new(name: &str) -> Self {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("music-{name}"));
        let _ = remove_dir_all(&root);
        create_dir_all(root.join("music")).unwrap();
        let library = Library::open(&root.join("library"), Limits::default(), SystemTime)
            .await
            .unwrap();
        Self { root, library }
    }

    fn music(&self, path: &str) -> PathBuf {
        let path = self.root.join("music").join(path);
        create_dir_all(path.parent().unwrap()).unwrap();
        path
    }

    fn put(&self, sound: &str, path: &str) {
        let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/sounds");
        copy(from.join(sound), self.music(path)).unwrap();
    }

    async fn scan(&self) -> Scan {
        self.library.scan_music(|_| {}).await.unwrap()
    }

    /// Path, track, missing and problem of each file, by path.
    async fn files(&self) -> Vec<(String, Option<String>, bool, Option<String>)> {
        let options = SqliteConnectOptions::new().filename(self.root.join("library/library.db"));
        let pool = SqlitePool::connect_with(options).await.unwrap();
        let rows =
            sqlx::query("SELECT path, track, missing, problem FROM music_files ORDER BY path")
                .fetch_all(&pool)
                .await
                .unwrap();
        pool.close().await;
        rows.iter()
            .map(|row| (row.get(0), row.get(1), row.get(2), row.get(3)))
            .collect()
    }
}

#[tokio::test]
async fn a_scan_opens_only_what_changed() {
    let home = Home::new("changes").await;
    home.put("flac.flac", "Album/one.flac");
    home.put("mp3.mp3", "Album/two.mp3");
    write(home.music("Album/broken.ogg"), "no sound").unwrap();
    home.library
        .add_music_folder(&home.root.join("music"))
        .await
        .unwrap();
    assert_eq!(home.scan().await, CHANGED);
    let first = home.files().await;
    assert_eq!(first.len(), 3);
    assert_eq!(first[0].3.as_deref(), Some("unsupported"));
    assert!(first[1].1.is_some() && first[2].1.is_some());
    assert_eq!(home.scan().await, NOTHING);

    rename(home.music("Album/one.flac"), home.music("Other/first.flac")).unwrap();
    remove_file(home.music("Album/two.mp3")).unwrap();
    assert_eq!(home.scan().await, CHANGED);
    let second = home.files().await;
    assert_eq!(second[2].0, "Other/first.flac");
    assert_eq!(second[2].1, first[1].1);
    assert!(second[1].2, "two.mp3 is missing");
    assert_eq!(second[1].1, first[2].1);
}

#[tokio::test]
async fn a_missing_folder_changes_nothing_for_ever() {
    let home = Home::new("away").await;
    home.put("flac.flac", "one.flac");
    let music = home.root.join("music");
    home.library.add_music_folder(&music).await.unwrap();
    home.scan().await;
    let before = home.files().await;
    rename(&music, home.root.join("away")).unwrap();
    assert_eq!(home.scan().await, NOTHING);
    rename(home.root.join("away"), &music).unwrap();
    assert_eq!(home.scan().await, NOTHING);
    assert_eq!(home.files().await, before);
}

#[tokio::test]
async fn folders_inside_each_other_are_one() {
    let home = Home::new("nested").await;
    home.put("flac.flac", "a/b/one.flac");
    let music = home.root.join("music");
    home.library
        .add_music_folder(&music.join("a/b"))
        .await
        .unwrap();
    home.scan().await;
    let before = home.files().await;
    home.library.add_music_folder(&music).await.unwrap();
    home.library
        .add_music_folder(&music.join("a"))
        .await
        .unwrap();
    let folders = home.library.music_folders().await.unwrap();
    assert_eq!(folders.len(), 1);
    assert_eq!(folders[0].path, music);
    assert_eq!(home.scan().await, NOTHING);
    let after = home.files().await;
    assert_eq!(after[0].0, "a/b/one.flac");
    assert_eq!(after[0].1, before[0].1);

    home.library
        .remove_music_folder(folders[0].id)
        .await
        .unwrap();
    assert!(home.files().await.is_empty());
    assert!(music.join("a/b/one.flac").exists());
}

#[tokio::test]
async fn a_changed_file_keeps_its_track_only_with_the_same_sound() {
    let home = Home::new("changed").await;
    home.put("flac.flac", "one.flac");
    home.library
        .add_music_folder(&home.root.join("music"))
        .await
        .unwrap();
    home.scan().await;
    let first = home.files().await[0].1.clone();
    // The sound of the first file is not known, so the place decides.
    home.put("pcm.wav", "one.flac");
    home.scan().await;
    assert_eq!(home.files().await[0].1, first);
    // Now it is known, and this is another one.
    home.put("vorbis.ogg", "one.flac");
    home.scan().await;
    let other = home.files().await[0].1.clone();
    assert!(other.is_some() && other != first);
}

#[tokio::test]
async fn refuses_a_folder_that_is_not_there() {
    let home = Home::new("refused").await;
    let missing = home.root.join("nothing");
    assert!(home.library.add_music_folder(&missing).await.is_err());
    assert!(home.library.music_folders().await.unwrap().is_empty());
}

#[tokio::test]
async fn copies_become_one_track_when_their_sound_is_known() {
    let home = Home::new("copies").await;
    // A WAV file has no texts, so only its sound can say that it is a copy.
    home.put("pcm.wav", "Battle themes/one.wav");
    home.put("pcm.wav", "Other/two.wav");
    home.library
        .add_music_folder(&home.root.join("music"))
        .await
        .unwrap();
    home.scan().await;
    let unheard = home.library.unheard_files().await.unwrap();
    assert_eq!(unheard.len(), 2);
    // The person says something about the second one, so that one stays.
    let tracks = home.library.local_tracks().await.unwrap();
    let kept = tracks[1].id.clone();
    let corrections = [
        Correction::Vocals(Some(Vocals::None)),
        Correction::Functions(Some([Function::Combat].into())),
        Correction::Mood(None),
        Correction::Blocked(true),
    ];
    home.library
        .correct_tracks(std::slice::from_ref(&kept), &corrections)
        .await
        .unwrap();
    let sound = SoundId::try_from("a".repeat(64)).unwrap();
    for file in &unheard {
        assert!(!home.library.save_sound(file.file, &sound).await.unwrap());
    }
    let tracks = home.library.local_tracks().await.unwrap();
    assert_eq!(tracks.len(), 1);
    assert_eq!((&tracks[0].id, tracks[0].files.len()), (&kept, 2));

    let choices = home.library.track_choices().await.unwrap();
    let choices = &choices[&kept];
    assert!(choices.blocked);
    assert_eq!(choices.claims.vocals, Some(Vocals::None));
    assert_eq!(choices.claims.tags.main_function(), Some(Function::Combat));
    let undone = [
        Correction::Vocals(None),
        Correction::Functions(None),
        Correction::Blocked(false),
    ];
    home.library.correct_tracks(&[kept], &undone).await.unwrap();
    assert!(home.library.track_choices().await.unwrap().is_empty());
}

#[tokio::test]
async fn keeps_what_the_analysis_heard() {
    let home = Home::new("heard").await;
    home.put(
        "pcm.wav",
        "The sea (Original Soundtrack)/03 Final battle.wav",
    );
    let music = home.root.join("music");
    home.library.add_music_folder(&music).await.unwrap();
    home.scan().await;
    let file = home.library.unheard_files().await.unwrap().remove(0);
    assert_eq!(file.vocals, Some(Vocals::None));
    assert_eq!(file.tags.main_function(), Some(Function::Combat));

    let heard = listen(&file.path, 1).unwrap();
    let analysis = TrackAnalysis {
        seconds: heard.seconds,
        volume: heard.volume,
        signal: heard.signal,
        vector: SoundVector::from_windows(&[vec![1.0; 512]]).unwrap(),
    };
    let sound = SoundId::try_from("b".repeat(64)).unwrap();
    assert!(!home.library.save_sound(file.file, &sound).await.unwrap());
    home.library
        .save_track_analysis(&sound, &analysis)
        .await
        .unwrap();
    assert!(home.library.unheard_files().await.unwrap().is_empty());
    let count = home.library.music_count().await.unwrap();
    assert_eq!((count.tracks, count.heard, count.failed), (1, 1, 0));
    let track = home.library.local_tracks().await.unwrap().remove(0);
    let volume = track.heard.unwrap().volume;
    assert!((volume - analysis.volume).abs() < 0.01);
    assert_eq!(
        home.library.music_file(track.files[0]).await.unwrap(),
        Some(file.path)
    );

    // The folder can leave and come back without another analysis of the same sound.
    let folder = home.library.music_folders().await.unwrap()[0].id;
    home.library.remove_music_folder(folder).await.unwrap();
    assert!(home.library.local_tracks().await.unwrap().is_empty());
    home.library.add_music_folder(&music).await.unwrap();
    home.scan().await;
    let again = home.library.unheard_files().await.unwrap().remove(0);
    assert!(home.library.save_sound(again.file, &sound).await.unwrap());
    assert!(home.library.unheard_files().await.unwrap().is_empty());
}

#[tokio::test]
async fn lists_the_files_that_it_cannot_use() {
    let home = Home::new("failed").await;
    write(home.music("old.wma"), "sound").unwrap();
    home.library
        .add_music_folder(&home.root.join("music"))
        .await
        .unwrap();
    home.scan().await;
    let failed = home.library.failed_music().await.unwrap();
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0].problem, FileProblem::Unsupported);
    assert_eq!(home.library.music_count().await.unwrap().failed, 1);
}

#[tokio::test]
async fn two_formats_of_one_recording_are_one_track() {
    let home = Home::new("formats").await;
    home.put("flac.flac", "flac/one.flac");
    home.put("mp3.mp3", "mp3/one.mp3");
    home.library
        .add_music_folder(&home.root.join("music"))
        .await
        .unwrap();
    home.scan().await;
    let tracks = home.library.local_tracks().await.unwrap();
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].files.len(), 2);
}

fn video(id: &str) -> VideoId {
    id.to_owned().try_into().unwrap()
}

fn name(text: &str) -> Name {
    Name::cleaned(text).unwrap()
}

#[tokio::test]
async fn keeps_the_videos_of_the_person() {
    let home = Home::new("videos").await;
    let (first, second) = (video("AAAAAAAAAAA"), video("BBBBBBBBBBB"));
    assert!(
        home.library
            .add_video(&first, &name("The sea"))
            .await
            .unwrap()
    );
    assert!(
        home.library
            .add_video(&second, &name("A storm"))
            .await
            .unwrap()
    );
    // The page gives the same video again with its own title.
    let again = home.library.add_video(&first, &name("Sea [4K]")).await;
    assert!(!again.unwrap());
    let videos = home.library.videos().await.unwrap();
    let names: Vec<&str> = videos.iter().map(|video| video.title.as_str()).collect();
    assert_eq!(names, ["A storm", "The sea"]);
    assert_eq!(videos[1].id, TrackId::of_video(&first));
    assert_eq!(home.library.away_tracks().await.unwrap(), []);

    let combat = Correction::Functions(Some([Function::Combat].into()));
    home.library
        .correct_tracks(&[videos[1].id.clone()], &[combat])
        .await
        .unwrap();
    home.library
        .rename_video(&first, &name("The north sea"))
        .await
        .unwrap();
    home.library.remove_video(&second).await.unwrap();
    let videos = home.library.videos().await.unwrap();
    assert_eq!(videos.len(), 1);
    assert_eq!(videos[0].title, name("The north sea"));

    // What the person said is still there when the video comes back.
    home.library.remove_video(&first).await.unwrap();
    assert!(home.library.videos().await.unwrap().is_empty());
    assert!(home.library.add_video(&first, &name("Sea")).await.unwrap());
    let choices = home.library.track_choices().await.unwrap();
    let choices = &choices[&TrackId::of_video(&first)];
    assert_eq!(choices.claims.tags.main_function(), Some(Function::Combat));
}

#[tokio::test]
async fn a_track_stays_while_a_video_has_the_same_recording() {
    let home = Home::new("twin").await;
    home.put("pcm.wav", "The sea/one.wav");
    let music = home.root.join("music");
    home.library.add_music_folder(&music).await.unwrap();
    home.scan().await;
    let track = home.library.local_tracks().await.unwrap().remove(0);
    let sea = video("AAAAAAAAAAA");
    home.library.add_video(&sea, &name("One")).await.unwrap();
    let twin = async || home.library.videos().await.unwrap().remove(0).twin;
    assert_eq!(twin().await, Twin::Unknown);
    home.library.set_twin(&sea, Some(&track.id)).await.unwrap();
    assert_eq!(twin().await, Twin::Track(track.id.clone()));

    // The file goes away and comes back.
    let file = home.music("The sea/one.wav");
    remove_file(&file).unwrap();
    home.scan().await;
    home.put("pcm.wav", "The sea/one.wav");
    home.scan().await;
    let tracks = home.library.local_tracks().await.unwrap();
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].id, track.id);

    home.library.set_twin(&sea, None).await.unwrap();
    assert_eq!(twin().await, Twin::Nobody);
}

#[cfg(unix)]
#[tokio::test]
async fn a_file_that_nobody_can_read_is_not_a_change_each_time() {
    use std::os::unix::fs::PermissionsExt as _;

    let home = Home::new("closed").await;
    home.put("flac.flac", "one.flac");
    let file = home.music("one.flac");
    let allow = |mode| std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode));
    allow(0o000).unwrap();
    home.library
        .add_music_folder(&home.root.join("music"))
        .await
        .unwrap();
    assert_eq!(home.scan().await, CHANGED);
    assert_eq!(home.scan().await, NOTHING);
    assert_eq!(home.files().await[0].3.as_deref(), Some("unreadable"));
    allow(0o600).unwrap();
    assert_eq!(home.scan().await, CHANGED);
    assert_eq!(home.files().await[0].3, None);
}
