//! The themes of the characters.

use readsonance_director::{Origin, Place, Reason, ThemeChoice, Version};
use readsonance_scenes::{Character, Mention, Role, Spelling};

use super::*;

const GRIEF: &str = r#"{"mood":-0.6,"energy":0.15,"tension":0.2,"functions":{"grief":1}}"#;

/// A story: who leads each scene, if anybody, and what the scene is like.
type Story<'a> = [(&'a str, &'a str)];

/// The characters of a story, in the order in which they come. Each scene names its leader from
/// its first page.
fn cast(story: &Story) -> Vec<Character> {
    let mut found: Vec<Character> = Vec::new();
    for (scene, (name, _)) in (0..).zip(story) {
        if name.is_empty() {
            continue;
        }
        let mentions = (0..6).map(|number| Mention {
            section: 0,
            offset: scene * SCENE + number * 100,
            role: Role::Present,
        });
        match found.iter_mut().find(|character| character.name() == *name) {
            Some(character) => character.mentions.extend(mentions),
            None => {
                let mentions: Vec<_> = mentions.collect();
                found.push(Character {
                    place: super::place(mentions[0].offset),
                    spellings: vec![Spelling {
                        text: (*name).to_owned(),
                        count: 6,
                        first: mentions[0],
                    }],
                    mentions,
                    is_joined: false,
                });
            }
        }
    }
    found
}

/// The first place that names the leader of a scene.
fn named_in(scene: u32) -> Place {
    (0, scene * SCENE)
}

/// Some tracks of one soundtrack. Their names are the one of the soundtrack with a number.
fn soundtrack(name: &str, number: i64, texts: &[&str]) -> Vec<Track> {
    (0..)
        .zip(texts)
        .map(|(index, text)| Track {
            soundtrack: Some(name.to_owned().try_into().unwrap()),
            ..track(&format!("{name}{}", index + 1), number * 100 + index, text)
        })
        .collect()
}

/// Tracks without a soundtrack, enough for a long time.
fn others(name: &str, number: i64, text: &str) -> Vec<Track> {
    (0..9)
        .map(|index| track(&format!("{name}{index}"), number * 100 + index, text))
        .collect()
}

/// The music is on and the first page counts.
fn read_story(story: &Story, tracks: Vec<Track>) -> Test {
    let scenes: Vec<&str> = story.iter().map(|(_, text)| *text).collect();
    let mut test = Test::before_reading(&scenes, tracks);
    test.does(Event::Characters(cast(story)));
    test.show(0).wait(4);
    test
}

/// The tracks of the theme of a character.
fn theme(test: &Test, name: &str) -> Option<Vec<TrackId>> {
    let characters = test.director.characters();
    let number = characters.iter().position(|who| who.name() == name)?;
    let themes = test.director.themes();
    let theme = themes.iter().find(|theme| theme.character == number)?;
    let mut tracks = theme.tracks.clone();
    tracks.sort();
    Some(tracks)
}

fn ids(names: &[&str]) -> Vec<TrackId> {
    names.iter().map(|name| id(name)).collect()
}

/// Which side of a theme plays, if any.
fn version(test: &Test) -> Option<Version> {
    match test.playing().reasons.first() {
        Some(Reason::Theme(version)) => Some(*version),
        _ => None,
    }
}

/// Turns to a page, and lets the track of this moment sound for some time and end.
fn hear(test: &mut Test, page: u32, time: u64) {
    test.show(page);
    test.signal(Signal::Sounding)
        .wait(time)
        .signal(Signal::Ended);
}

/// Music for every scene of the tests.
fn library() -> Vec<Track> {
    [
        others("quiet", 1, REST),
        others("fight", 2, BATTLE),
        others("road", 3, TRAVEL),
        others("tears", 4, GRIEF),
    ]
    .concat()
}

#[test]
fn a_theme_is_one_soundtrack_with_a_track_for_each_side() {
    let story = [("Ana", REST), ("", TRAVEL), ("Ana", BATTLE), ("Ana", GRIEF)];
    let mut tracks = library();
    tracks.extend(soundtrack("calm", 5, &[REST, REST, REST, REST]));
    tracks.extend(soundtrack("sea", 6, &[GRIEF, TRAVEL, BATTLE, REST]));
    let test = read_story(&story, tracks);
    assert_eq!(theme(&test, "Ana"), Some(ids(&["sea1", "sea3", "sea4"])));
    assert_eq!(test.director.themes()[0].origin, Origin::Suggested);
}

#[test]
fn two_characters_do_not_share_a_soundtrack() {
    let story = [("Ana", REST), ("Luis", REST), ("Ana", REST), ("Luis", REST)];
    let sea = soundtrack("sea", 5, &[REST; 8]);
    let test = read_story(&story, [library(), sea.clone()].concat());
    assert!(theme(&test, "Ana").is_some());
    assert_eq!(theme(&test, "Luis"), None);

    let sky = soundtrack("sky", 6, &[REST; 3]);
    let test = read_story(&story, [library(), sea, sky].concat());
    let (ana, luis) = (theme(&test, "Ana").unwrap(), theme(&test, "Luis").unwrap());
    assert!(ana.iter().all(|track| !luis.contains(track)));
}

#[test]
fn a_small_library_keeps_its_music_for_all_the_scenes() {
    let story = [("Ana", REST), ("", REST), ("Ana", REST)];
    let sea = soundtrack("sea", 5, &[REST; 4]);
    assert_eq!(theme(&read_story(&story, sea.clone()), "Ana"), None);
    let test = read_story(&story, [others("quiet", 1, REST), sea].concat());
    assert!(theme(&test, "Ana").is_some());
}

#[test]
fn somebody_who_leads_one_scene_has_no_theme() {
    let story = [("Ana", REST), ("", REST), ("", REST)];
    let sea = soundtrack("sea", 5, &[REST; 4]);
    let test = read_story(&story, [library(), sea].concat());
    assert_eq!(test.director.characters().len(), 1);
    assert_eq!(theme(&test, "Ana"), None);
}

#[test]
fn only_the_most_important_characters_have_a_theme() {
    let names = ["Ana", "Luis", "Eva", "Juan", "Sara", "Blas"];
    let story: Vec<_> = names
        .iter()
        .chain(&names)
        .map(|name| (*name, REST))
        .collect();
    let mut tracks = [others("quiet", 1, REST), others("still", 2, REST)].concat();
    tracks.extend(others("sleep", 3, REST));
    for (number, name) in (4..).zip(["one", "two", "three", "four", "five", "six"]) {
        tracks.extend(soundtrack(name, number, &[REST; 3]));
    }
    let test = read_story(&story, tracks);
    assert_eq!(test.director.themes().len(), 5);
    assert_eq!(theme(&test, "Blas"), None);
}

#[test]
fn the_person_can_choose_a_theme_or_turn_it_off() {
    let story = [("Ana", REST), ("Luis", REST), ("Ana", REST), ("Luis", REST)];
    let sea = soundtrack("sea", 5, &[REST; 4]);
    let mut test = read_story(&story, [library(), sea].concat());
    assert!(theme(&test, "Ana").is_some());

    // Any place that names somebody means them.
    test.does(Event::Choices(Choices {
        themes: vec![
            (named_in(2), ThemeChoice::Tracks(ids(&["quiet1"]))),
            (named_in(1), ThemeChoice::Off),
        ],
        ..Choices::default()
    }));
    assert_eq!(theme(&test, "Ana"), Some(ids(&["quiet1"])));
    assert_eq!(test.director.themes()[0].origin, Origin::Chosen);
    assert_eq!(theme(&test, "Luis"), None);

    test.does(Event::Choices(Choices::default()));
    assert_eq!(theme(&test, "Ana").unwrap().len(), 4);
}

/// Ana leads the first scene and comes back in the third and the fifth.
fn returns() -> Test {
    let story = [
        ("Ana", REST),
        ("", TRAVEL),
        ("Ana", BATTLE),
        ("", TRAVEL),
        ("Ana", REST),
    ];
    let sea = soundtrack("sea", 5, &[REST, BATTLE, BATTLE, REST]);
    read_story(&story, [library(), sea].concat())
}

#[test]
fn a_theme_plays_when_its_character_leads_and_follows_the_scene() {
    let mut test = returns();
    // Nothing sounded before, so a theme would be all of the music.
    assert_eq!(version(&test), None);
    for page in 0..3 {
        hear(&mut test, page * PAGE, 200);
    }
    assert_eq!(version(&test), Some(Version::Calm));
    let playing = test.playing().track;
    assert_eq!(test.director.theme_of(&playing).unwrap().character, 0);
    // The track of the scene before ends before it has to change.
    hear(&mut test, SCENE, 80);
    for page in 0..6 {
        hear(&mut test, SCENE + page * PAGE, 170);
        assert_eq!(version(&test), None);
    }
    test.signal(Signal::Sounding).wait(100);
    test.read(2 * SCENE).signal(Signal::Ended);
    assert_eq!(version(&test), Some(Version::Tense));
}

#[test]
fn a_theme_never_stops_a_track_that_fits() {
    let mut test = returns();
    for page in 0..2 {
        hear(&mut test, page * PAGE, 200);
    }
    assert_eq!(version(&test), None);
    let playing = test.playing().track;
    test.signal(Signal::Sounding).wait(150);
    assert_eq!(test.playing().track, playing);
    assert!(test.plays().is_empty());
    test.signal(Signal::Ended);
    assert_eq!(version(&test), Some(Version::Calm));
}

#[test]
fn a_theme_plays_once_until_its_character_goes_away() {
    let story = [("Ana", REST), ("Ana", REST), ("", REST), ("Ana", REST)];
    let sea = soundtrack("sea", 5, &[REST; 4]);
    let mut test = read_story(&story, [library(), sea].concat());
    let mut starts = 0;
    // An hour with her, page by page.
    for page in 0..18 {
        starts += usize::from(version(&test).is_some());
        hear(&mut test, page * PAGE, 200);
    }
    assert_eq!(starts, 1);

    test.read(2 * SCENE);
    hear(&mut test, 2 * SCENE, 200);
    assert_eq!(version(&test), None);
    test.read(3 * SCENE).signal(Signal::Sounding).wait(150);
    test.signal(Signal::Ended);
    assert!(version(&test).is_some());
}

#[test]
fn a_theme_rests_after_it_was_heard() {
    // They leave and come back in every scene.
    let story: Vec<_> = (0..20)
        .map(|scene| (if scene % 2 == 0 { "Ana" } else { "" }, REST))
        .collect();
    let sea = soundtrack("sea", 5, &[REST; 4]);
    let mut test = read_story(&story, [library(), others("still", 6, REST), sea].concat());
    let mut starts = Vec::new();
    for scene in 0..20 {
        test.read(scene * SCENE);
        hear(&mut test, scene * SCENE, 170);
        if version(&test).is_some() {
            starts.push(test.now);
        }
    }
    assert!(starts.len() > 1);
    for pair in starts.windows(2) {
        assert!(pair[1] - pair[0] >= Config::default().theme_rest);
    }
}

#[test]
fn a_character_whom_the_reader_does_not_know_gives_nothing_away() {
    let story = [("", REST), ("Ana", REST), ("Ana", REST)];
    let sea = soundtrack("sea", 5, &[REST; 4]);
    let mut test = read_story(&story, [library(), sea].concat());
    assert!(theme(&test, "Ana").is_some());
    for page in 0..8 {
        assert_eq!(version(&test), None);
        hear(&mut test, page * PAGE, 200);
    }
}

#[test]
fn a_theme_that_was_heard_stays_when_the_library_grows() {
    let story = [("Ana", REST), ("Ana", REST), ("", REST)];
    let sea = soundtrack("sea", 5, &[WALK; 3]);
    let sky = soundtrack("sky", 6, &[REST; 4]);
    let known = [library(), sea].concat();
    let all = [known.clone(), sky].concat();

    let mut test = read_story(&story, known.clone());
    assert!(test.director.kept_themes().is_empty());
    test.does(Event::Tracks(all.clone()));
    assert_eq!(theme(&test, "Ana").unwrap()[0], id("sky1"));

    let mut test = read_story(&story, known);
    let mut page = 0;
    while version(&test).is_none() {
        page += 1;
        hear(&mut test, page * PAGE, 200);
    }
    test.signal(Signal::Sounding);
    let kept = [(named_in(0), test.director.themes()[0].tracks.clone())];
    assert_eq!(test.director.kept_themes(), kept);
    test.does(Event::Tracks(all));
    assert_eq!(theme(&test, "Ana"), Some(ids(&["sea1", "sea2", "sea3"])));

    test.does(Event::Closed);
    assert!(test.director.kept_themes().is_empty());
}

#[test]
fn a_theme_that_was_heard_in_another_session_comes_back() {
    let story = [("Ana", REST), ("Ana", REST), ("", REST)];
    let sea = soundtrack("sea", 5, &[WALK; 3]);
    let sky = soundtrack("sky", 6, &[REST; 4]);
    let mut test = read_story(&story, [library(), sea, sky].concat());
    assert_eq!(theme(&test, "Ana").unwrap()[0], id("sky1"));

    let heard = vec![(named_in(0), ids(&["sea1", "sea2", "sea3"]))];
    let with = |themes| {
        Event::Choices(Choices {
            themes,
            kept_themes: heard.clone(),
            ..Choices::default()
        })
    };
    test.does(with(vec![]));
    assert_eq!(theme(&test, "Ana").unwrap()[0], id("sea1"));
    assert_eq!(test.director.themes()[0].origin, Origin::Heard);

    // What the person says comes first, and the newest is the only one that counts.
    let off = (named_in(1), ThemeChoice::Off);
    test.does(with(vec![off.clone()]));
    assert_eq!(theme(&test, "Ana"), None);
    test.does(with(vec![(named_in(0), ThemeChoice::Automatic), off]));
    assert_eq!(theme(&test, "Ana").unwrap()[0], id("sea1"));
}

#[test]
fn a_track_goes_to_the_character_who_got_it_last() {
    let story = [("Ana", REST), ("Luis", REST)];
    let mut test = read_story(&story, library());
    test.does(Event::Choices(Choices {
        themes: vec![
            (named_in(1), ThemeChoice::Tracks(ids(&["quiet1", "quiet2"]))),
            (named_in(0), ThemeChoice::Tracks(ids(&["quiet2", "quiet3"]))),
        ],
        ..Choices::default()
    }));
    assert_eq!(theme(&test, "Luis"), Some(ids(&["quiet1", "quiet2"])));
    assert_eq!(theme(&test, "Ana"), Some(ids(&["quiet3"])));
}

#[test]
fn a_track_that_the_person_asks_for_plays_until_the_scene_changes() {
    let story = [("", REST), ("", REST), ("", BATTLE)];
    let mut test = read_story(&story, library());
    test.does(Event::Listen(id("fight1")));
    assert_eq!(test.playing().track, id("fight1"));
    assert_eq!(test.playing().reasons, [Reason::Listen]);
    test.signal(Signal::Sounding).show(PAGE).wait(100);
    assert_eq!(test.playing().track, id("fight1"));
    // It does not fit the next scene either, so its time is over.
    test.show(SCENE).wait(40);
    assert_ne!(test.playing().track, id("fight1"));
}

#[test]
fn a_newer_choice_for_the_scene_ends_what_the_person_listens_to() {
    let mut test = read_story(&[("", REST), ("", REST)], library());
    let lock = |track| Choices {
        scene_locks: vec![(super::place(10), id(track))],
        ..Choices::default()
    };
    test.does(Event::Choices(lock("quiet1")));
    test.does(Event::Listen(id("fight1")));
    test.does(Event::Choices(Choices {
        lyrics: true,
        ..lock("quiet1")
    }));
    assert_eq!(test.playing().track, id("fight1"));
    test.does(Event::Choices(lock("quiet2")));
    assert_eq!(test.playing().track, id("quiet2"));
}

#[test]
fn listening_turns_the_music_on_when_the_track_can_play() {
    let mut test = read_story(&[("", REST), ("", REST)], library());
    test.does(Event::Music(false));
    test.does(Event::Listen(id("unknown")));
    assert_eq!(test.director.status(), Status::Off);
    test.does(Event::Choices(Choices {
        blocked: [id("quiet1")].into(),
        ..Choices::default()
    }));
    test.does(Event::Listen(id("quiet1")));
    assert_eq!(test.director.status(), Status::Off);
    test.does(Event::Listen(id("quiet2")));
    assert_eq!(test.playing().track, id("quiet2"));
}

#[test]
fn the_list_has_only_the_characters_and_the_names_that_the_reader_knows() {
    let story = [("Luis", REST), ("Ana", REST), ("Ana", REST), ("Eva", REST)];
    let sea = soundtrack("sea", 5, &[REST; 4]);
    let mut test = read_story(&story, [library(), sea].concat());
    let mut characters = cast(&story);
    characters[1].spellings.push(Spelling {
        text: "the queen".to_owned(),
        count: 1,
        first: Mention {
            section: 0,
            offset: 3 * SCENE,
            role: Role::Named,
        },
    });
    test.does(Event::Characters(characters));
    let names = |test: &Test| -> Vec<Vec<String>> {
        let plan = test.director.plan(test.now);
        let met = plan.met().into_iter();
        met.map(|met| met.names.into_iter().map(str::to_owned).collect())
            .collect()
    };
    test.show(PAGE).wait(10).signal(Signal::Sounding);
    assert_eq!(names(&test), [["Luis"]]);
    // A jump counts after a while.
    test.show(3 * SCENE - PAGE).wait(40);
    assert_eq!(names(&test), [["Ana"], ["Luis"]]);

    let plan = test.director.plan(test.now);
    let met = plan.met();
    assert_eq!(met[0].origin, Some(Origin::Suggested));
    assert_eq!(met[0].tracks[0].version, Some(Version::Calm));
    assert!(met[0].tracks[0].can_play);
    assert_eq!((met[1].origin, met[1].is_off), (None, false));

    // The tracks of the theme are the first ones, and nobody can ask about who comes later.
    let tracks = plan.theme_tracks(named_in(1)).unwrap();
    let first: Vec<_> = tracks[..4]
        .iter()
        .map(|track| track.track.clone())
        .collect();
    assert_eq!(Some(first), theme(&test, "Ana"));
    assert_eq!(tracks.len(), 40);
    assert_eq!(plan.theme_tracks(named_in(3)), None);
}

#[test]
fn the_themes_of_the_person_have_no_limit_and_count_first() {
    let names = ["Ana", "Luis", "Eva", "Juan", "Sara", "Blas"];
    let story: Vec<_> = names
        .iter()
        .chain(&names)
        .map(|name| (*name, REST))
        .collect();
    let mut tracks = [library(), others("still", 5, REST)].concat();
    for (number, name) in (6..).zip(["one", "two", "three"]) {
        tracks.extend(soundtrack(name, number, &[REST; 3]));
    }
    let mut test = read_story(&story, tracks);
    let chosen = |scene: u32| {
        let track = format!("tears{scene}");
        (named_in(scene), ThemeChoice::Tracks(ids(&[&track])))
    };
    test.does(Event::Choices(Choices {
        themes: (1..5).map(chosen).collect(),
        kept_themes: vec![
            (named_in(0), ids(&["one1", "one2", "one3"])),
            (named_in(5), ids(&["two1", "two2", "two3"])),
        ],
        ..Choices::default()
    }));
    assert_eq!(test.director.themes().len(), 5);
    assert!(theme(&test, "Ana").is_some());
    assert_eq!(theme(&test, "Blas"), None);

    test.does(Event::Choices(Choices {
        themes: (0..6).map(chosen).collect(),
        ..Choices::default()
    }));
    assert_eq!(test.director.themes().len(), 6);
}

#[test]
fn a_theme_has_each_track_once() {
    let mut test = read_story(&[("Ana", REST), ("Ana", REST)], library());
    let twice = ThemeChoice::Tracks(ids(&["quiet1", "quiet2", "quiet1"]));
    test.does(Event::Choices(Choices {
        themes: vec![(named_in(0), twice)],
        ..Choices::default()
    }));
    assert_eq!(theme(&test, "Ana"), Some(ids(&["quiet1", "quiet2"])));
}

#[test]
fn the_reason_changes_when_the_person_turns_off_the_theme_that_plays() {
    let mut test = returns();
    for page in 0..3 {
        hear(&mut test, page * PAGE, 200);
    }
    assert!(version(&test).is_some());
    test.signal(Signal::Sounding).wait(20).plays();
    let playing = test.playing().track;
    test.does(Event::Choices(Choices {
        themes: vec![(named_in(0), ThemeChoice::Off)],
        ..Choices::default()
    }));
    assert_eq!(version(&test), None);
    assert!(!test.playing().reasons.is_empty());
    assert_eq!(test.playing().track, playing);
    assert!(test.plays().is_empty());
}

#[test]
fn a_heard_theme_without_music_gives_its_place_to_a_new_one() {
    let story = [("Ana", REST), ("Ana", REST), ("", REST)];
    let sea = soundtrack("sea", 5, &[REST; 3]);
    let sky = soundtrack("sky", 6, &[REST; 3]);
    let mut test = read_story(&story, [library(), sea, sky].concat());
    let with = |heard: &[&str], blocked: &[&str]| {
        Event::Choices(Choices {
            kept_themes: vec![(named_in(0), ids(heard))],
            blocked: ids(blocked).into_iter().collect(),
            ..Choices::default()
        })
    };
    let sea = ["sea1", "sea2", "sea3"];
    test.does(with(&sea, &["sea1"]));
    assert_eq!(test.director.themes()[0].origin, Origin::Heard);
    test.does(with(&sea, &sea));
    assert_eq!(theme(&test, "Ana"), Some(ids(&["sky1", "sky2", "sky3"])));
    test.does(with(&["gone1", "gone2"], &[]));
    assert_eq!(test.director.themes()[0].origin, Origin::Suggested);
}

#[test]
fn the_person_can_find_every_track_of_a_theme_to_remove_it() {
    let mut test = read_story(&[("Ana", REST), ("Ana", REST)], library());
    let tracks = ThemeChoice::Tracks(ids(&["quiet1", "quiet2", "gone"]));
    test.does(Event::Choices(Choices {
        themes: vec![(named_in(0), tracks)],
        blocked: [id("quiet2"), id("quiet3")].into(),
        ..Choices::default()
    }));
    let plan = test.director.plan(test.now);
    let tracks = plan.theme_tracks(named_in(0)).unwrap();
    let mut first: Vec<_> = tracks[..3]
        .iter()
        .map(|track| (track.track.clone(), track.can_play))
        .collect();
    first.sort();
    let mut expected = vec![
        (id("gone"), false),
        (id("quiet1"), true),
        (id("quiet2"), false),
    ];
    expected.sort();
    assert_eq!(first, expected);
    assert!(tracks.iter().all(|track| *track.track != id("quiet3")));
}

#[test]
fn a_suggested_theme_does_not_tell_who_matters_later() {
    let story = [("Ana", REST), ("", REST), ("Ana", REST), ("", REST)];
    let sea = soundtrack("sea", 5, &[REST; 4]);
    let mut test = read_story(&story, [library(), sea].concat());
    let origin = |test: &Test| test.director.plan(test.now).met()[0].origin;
    assert!(theme(&test, "Ana").is_some());
    assert_eq!(origin(&test), None);
    test.signal(Signal::Sounding)
        .read(2 * SCENE + PAGE)
        .wait(40);
    assert_eq!(origin(&test), Some(Origin::Suggested));
}

#[test]
fn a_join_does_not_make_a_character_come_back() {
    let story = [("Ana", REST), ("Ana", REST), ("", REST), ("Luis", REST)];
    let sea = soundtrack("sea", 5, &[REST; 4]);
    let mut test = read_story(&story, [library(), sea].concat());
    let mut starts = 0;
    for page in 0..18 {
        starts += usize::from(version(&test).is_some());
        hear(&mut test, page * PAGE, 200);
        // Now the numbers of the characters are others.
        let mut characters = cast(&story);
        if page % 2 == 0 {
            characters.reverse();
        }
        test.does(Event::Characters(characters));
    }
    assert_eq!(starts, 1);
}

#[test]
fn a_chosen_theme_that_is_not_here_plays_with_its_soundtrack() {
    let story = [("Ana", REST), ("Luis", REST), ("Ana", REST), ("Luis", REST)];
    let mut sea = soundtrack("sea", 5, &[REST; 3]);
    sea[0].sources.clear();
    let choice = |names: &[&str]| {
        Event::Choices(Choices {
            themes: vec![(named_in(0), ThemeChoice::Tracks(ids(names)))],
            ..Choices::default()
        })
    };
    let mut test = read_story(&story, [library(), sea].concat());
    test.does(choice(&["sea1"]));
    let ana = |test: &Test| {
        let themes = test.director.themes();
        themes
            .iter()
            .find(|theme| theme.origin == Origin::Chosen)
            .unwrap()
            .clone()
    };
    assert_eq!(ana(&test).tracks, ids(&["sea1"]));
    let mut stand_ins = ana(&test).stand_ins;
    stand_ins.sort();
    assert_eq!(stand_ins, ids(&["sea2", "sea3"]));

    // One track of the theme is enough.
    test.does(choice(&["sea1", "sea2"]));
    assert_eq!(ana(&test).stand_ins, []);
}
