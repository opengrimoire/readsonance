//! What the title, the album and the genre of a track suggest, before the app hears it.

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::Tag;
use crate::vocabulary::Color::{
    Celtic, EastAsian, Futuristic, Medieval, MiddleEastern, Nordic, WesternFrontier,
};
use crate::vocabulary::Function::{
    Ceremony, Chase, Combat, Comedy, DailyLife, Danger, Grief, Mystery, Rest, Romance, Travel,
    Triumph, Wonder,
};
use crate::vocabulary::Setting::{
    Castle, Desert, Forest, Mountain, Night, Rain, Ruins, SacredPlace, Sea, Snow, Tavern,
    Technology, Town,
};
use crate::vocabulary::{Amount, Function, Mood, Style, Tags, Vocals};

/// How sure a word is. A title can be a joke or the name of a place.
const TRUST: f32 = 0.7;

/// Words in English, Spanish and Japanese that suggest a tag. A space inside an entry separates
/// words. Entries in Japanese have no spaces around them.
const TITLES: &[(Tag, &[&str])] = &[
    (
        Tag::Function(Combat),
        &[
            "battle",
            "battles",
            "boss",
            "fight",
            "fighting",
            "combat",
            "duel",
            "war",
            "clash",
            "attack",
            "assault",
            "showdown",
            "batalla",
            "combate",
            "pelea",
            "guerra",
            "duelo",
            "jefe",
            "kessen",
            "tatakai",
            "sentou",
            "戦",
            "バトル",
            "ボス",
        ],
    ),
    (
        Tag::Function(Chase),
        &[
            "chase",
            "pursuit",
            "escape",
            "run away",
            "getaway",
            "persecucion",
            "huida",
            "escapar",
            "追跡",
            "逃走",
            "脱出",
        ],
    ),
    (
        Tag::Function(Danger),
        &[
            "danger",
            "dangerous",
            "threat",
            "menace",
            "crisis",
            "peril",
            "ominous",
            "dread",
            "fear",
            "terror",
            "horror",
            "nightmare",
            "peligro",
            "amenaza",
            "miedo",
            "pesadilla",
            "kyoufu",
            "危機",
            "恐怖",
            "不安",
            "緊迫",
            "悪夢",
        ],
    ),
    (
        Tag::Function(Mystery),
        &[
            "mystery",
            "mysterious",
            "mysteries",
            "secret",
            "secrets",
            "enigma",
            "suspense",
            "riddle",
            "misterio",
            "misterioso",
            "secreto",
            "nazo",
            "himitsu",
            "謎",
            "神秘",
            "秘密",
        ],
    ),
    (
        Tag::Function(Grief),
        &[
            "sad",
            "sadness",
            "sorrow",
            "sorrowful",
            "grief",
            "farewell",
            "goodbye",
            "tears",
            "loss",
            "requiem",
            "lament",
            "elegy",
            "mourning",
            "melancholy",
            "lonely",
            "loneliness",
            "despair",
            "triste",
            "tristeza",
            "dolor",
            "adios",
            "despedida",
            "lagrimas",
            "soledad",
            "kanashimi",
            "namida",
            "wakare",
            "kodoku",
            "zetsubou",
            "悲",
            "涙",
            "別れ",
            "哀",
            "孤独",
            "絶望",
        ],
    ),
    (
        Tag::Function(Romance),
        &[
            "love",
            "romance",
            "romantic",
            "lovers",
            "amor",
            "romantico",
            "beso",
            "恋",
            "愛",
        ],
    ),
    (
        Tag::Function(Wonder),
        &[
            "wonder",
            "wonders",
            "miracle",
            "magic",
            "magical",
            "dream",
            "dreams",
            "stars",
            "starry",
            "maravilla",
            "milagro",
            "magia",
            "sueno",
            "suenos",
            "estrellas",
            "kiseki",
            "yume",
            "mahou",
            "奇跡",
            "夢",
            "魔法",
            "星",
        ],
    ),
    (
        Tag::Function(Triumph),
        &[
            "victory",
            "triumph",
            "triumphant",
            "fanfare",
            "glory",
            "hero",
            "heroes",
            "heroic",
            "victoria",
            "triunfo",
            "gloria",
            "heroe",
            "heroes",
            "shouri",
            "eiyuu",
            "勝利",
            "英雄",
            "栄光",
        ],
    ),
    (
        Tag::Function(Travel),
        &[
            "journey",
            "adventure",
            "adventures",
            "voyage",
            "travel",
            "overworld",
            "world map",
            "expedition",
            "departure",
            "viaje",
            "aventura",
            "aventuras",
            "travesia",
            "camino",
            "tabi",
            "tabidachi",
            "bouken",
            "旅",
            "冒険",
        ],
    ),
    (
        Tag::Function(Rest),
        &[
            "rest",
            "sleep",
            "sleeping",
            "lullaby",
            "peace",
            "peaceful",
            "calm",
            "relax",
            "relaxing",
            "serenity",
            "tranquil",
            "tranquility",
            "gentle",
            "save room",
            "cancion de cuna",
            "paz",
            "descanso",
            "calma",
            "tranquilo",
            "tranquila",
            "komoriuta",
            "安らぎ",
            "子守唄",
            "子守歌",
            "平和",
            "眠り",
            "静",
        ],
    ),
    (
        Tag::Function(DailyLife),
        &[
            "daily",
            "everyday",
            "morning",
            "school",
            "home",
            "shop",
            "breakfast",
            "cotidiano",
            "escuela",
            "hogar",
            "casa",
            "tienda",
            "nichijou",
            "gakkou",
            "日常",
            "朝",
            "学校",
            "放課後",
        ],
    ),
    (
        Tag::Function(Comedy),
        &[
            "comedy",
            "comical",
            "funny",
            "silly",
            "playful",
            "clown",
            "mischief",
            "comedia",
            "gracioso",
            "divertido",
            "コミカル",
            "ドタバタ",
        ],
    ),
    (
        Tag::Function(Ceremony),
        &[
            "wedding",
            "funeral",
            "coronation",
            "ceremony",
            "waltz",
            "hymn",
            "ritual",
            "boda",
            "coronacion",
            "ceremonia",
            "vals",
            "himno",
            "儀式",
            "結婚",
            "葬",
            "ワルツ",
        ],
    ),
    (
        Tag::Setting(Tavern),
        &["tavern", "inn", "pub", "taberna", "posada", "酒場", "宿屋"],
    ),
    (
        Tag::Setting(Town),
        &[
            "town", "village", "city", "market", "streets", "pueblo", "ciudad", "aldea", "mercado",
            "街", "町", "村", "市場",
        ],
    ),
    (
        Tag::Setting(Castle),
        &[
            "castle", "palace", "throne", "kingdom", "castillo", "palacio", "trono", "城", "宮殿",
        ],
    ),
    (
        Tag::Setting(Forest),
        &["forest", "woods", "jungle", "bosque", "selva", "mori", "森"],
    ),
    (
        Tag::Setting(Sea),
        &[
            "sea", "ocean", "ship", "pirate", "pirates", "sailing", "harbor", "beach", "island",
            "mar", "oceano", "barco", "pirata", "piratas", "playa", "isla", "umi", "海", "船",
            "島",
        ],
    ),
    (
        Tag::Setting(Mountain),
        &[
            "mountain",
            "mountains",
            "cliff",
            "cliffs",
            "summit",
            "montana",
            "montanas",
            "山",
        ],
    ),
    (
        Tag::Setting(Desert),
        &["desert", "dunes", "desierto", "dunas", "sabaku", "砂漠"],
    ),
    (
        Tag::Setting(Snow),
        &[
            "snow", "snowy", "ice", "winter", "frozen", "blizzard", "nieve", "hielo", "invierno",
            "yuki", "fuyu", "雪", "氷", "冬",
        ],
    ),
    (
        Tag::Setting(Ruins),
        &[
            "ruins",
            "dungeon",
            "cave",
            "cavern",
            "caverns",
            "tomb",
            "crypt",
            "catacombs",
            "ruinas",
            "cueva",
            "caverna",
            "mazmorra",
            "tumba",
            "遺跡",
            "洞窟",
            "ダンジョン",
        ],
    ),
    (
        Tag::Setting(SacredPlace),
        &[
            "temple",
            "church",
            "cathedral",
            "shrine",
            "monastery",
            "templo",
            "iglesia",
            "catedral",
            "monasterio",
            "神社",
            "神殿",
            "教会",
            "寺",
        ],
    ),
    (
        Tag::Setting(Night),
        &[
            "night",
            "moon",
            "moonlight",
            "moonlit",
            "midnight",
            "nocturne",
            "noche",
            "luna",
            "medianoche",
            "nocturno",
            "yoru",
            "tsuki",
            "夜",
            "月",
        ],
    ),
    (
        Tag::Setting(Rain),
        &[
            "rain", "rainy", "storm", "thunder", "lluvia", "tormenta", "雨", "嵐",
        ],
    ),
    (
        Tag::Setting(Technology),
        &[
            "laboratory",
            "machine",
            "machines",
            "robot",
            "robots",
            "factory",
            "laboratorio",
            "maquina",
            "maquinas",
            "fabrica",
            "研究所",
            "工場",
            "機械",
            "ロボット",
        ],
    ),
    (
        Tag::Color(Medieval),
        &[
            "medieval",
            "knight",
            "knights",
            "minstrel",
            "bard",
            "caballero",
            "caballeros",
            "trovador",
            "騎士",
            "中世",
        ],
    ),
    (
        Tag::Color(Futuristic),
        &["cyber", "cyberpunk", "sci fi", "future", "futuro", "未来"],
    ),
    (
        Tag::Color(EastAsian),
        &[
            "samurai", "ninja", "shinobi", "shogun", "sakura", "侍", "忍", "桜",
        ],
    ),
    (
        Tag::Color(Nordic),
        &[
            "viking", "vikings", "norse", "nordic", "vikingo", "vikingos", "nordico",
        ],
    ),
    (
        Tag::Color(Celtic),
        &["celtic", "irish", "gaelic", "celta", "irlandes"],
    ),
    (
        Tag::Color(MiddleEastern),
        &["arabian", "arabic", "persian", "arabe", "persa", "アラビア"],
    ),
    (
        Tag::Color(WesternFrontier),
        &[
            "wild west",
            "cowboy",
            "cowboys",
            "saloon",
            "vaquero",
            "vaqueros",
            "西部",
        ],
    ),
];

const SOUNDTRACK: &[&str] = &[
    "ost",
    "soundtrack",
    "soundtracks",
    "original sound track",
    "original sound version",
    "bgm",
    "original score",
    "film score",
    "background music",
    "banda sonora",
    "サウンドトラック",
    "サントラ",
    "劇伴",
    "音楽集",
];
/// Words that an album adds to the name of its game, series or film.
const ALBUM: &[&str] = &[
    "the",
    "of",
    "from",
    "original",
    "official",
    "complete",
    "full",
    "game",
    "video",
    "videogame",
    "tv",
    "anime",
    "animation",
    "series",
    "film",
    "movie",
    "motion",
    "picture",
    "music",
    "sound",
    "track",
    "tracks",
    "version",
    "score",
    "ost",
    "soundtrack",
    "soundtracks",
    "bgm",
    "banda",
    "sonora",
    "de",
    "オリジナル",
    "サウンドトラック",
];
/// These win over the words for a song: the version without the singer.
const WITHOUT_VOICE: &[&str] = &[
    "instrumental",
    "off vocal",
    "karaoke",
    "without vocals",
    "no vocals",
    "sin voz",
    "オフボーカル",
    "カラオケ",
    "インスト",
];
const SONG: &[&str] = &[
    "op",
    "ed",
    "opening",
    "ending",
    "song",
    "songs",
    "vocal",
    "vocals",
    "feat",
    "ft",
    "featuring",
    "lyrics",
    "lyric",
    "tv size",
    "single",
    "music video",
    "cancion",
    "canciones",
    "letra",
    "j pop",
    "jpop",
    "k pop",
    "hip hop",
    "rap",
    "vocaloid",
    "歌",
    "うた",
    "ソング",
    "主題歌",
    "シングル",
    "ボーカル",
];
const SPEECH: &[&str] = &[
    "drama",
    "dialogue",
    "dialogues",
    "interview",
    "audiobook",
    "audio book",
    "podcast",
    "narration",
    "audiolibro",
    "dialogo",
    "entrevista",
    "narracion",
    "zadankai",
    "ドラマ",
    "座談会",
    "朗読",
    "インタビュー",
];
const STYLES: &[(Style, &[&str])] = &[
    (
        Style::Anime,
        &["anime", "tv animation", "アニメ", "tvアニメ"],
    ),
    (
        Style::Game,
        &[
            "game",
            "games",
            "videogame",
            "videogames",
            "video game",
            "video games",
            "videojuego",
            "videojuegos",
            "ゲーム",
        ],
    ),
    (
        Style::Ambient,
        &["ambient", "ambience", "ambiente", "ambiental"],
    ),
];
const LOOP: &[&str] = &["loop", "looped", "looping", "bucle", "ループ"];

/// What the words of a track suggest. Nothing in it is certain.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Guess {
    /// The tags of a scene that would fit.
    pub tags: Tags,
    /// Whether it has a voice. Nothing when the words do not say it.
    pub vocals: Option<Vocals>,
    /// Where it comes from.
    pub style: Option<Style>,
    /// Whether it was made to repeat without an end.
    pub is_loop: bool,
}

/// Reads the title, and the texts around it from the closest to the farthest: the name of the file,
/// the album, the genre and the folders. The closest text that says something about the voice wins,
/// because a folder of soundtracks can hold a single, and the genre of a soundtrack can be "pop".
pub fn guess<'text>(title: &str, around: impl IntoIterator<Item = &'text str>) -> Guess {
    let title = words(title);
    let around: Vec<String> = around.into_iter().map(words).collect();
    let all = || std::iter::once(&title).chain(&around);
    let mut guess = Guess {
        vocals: all().find_map(|text| vocals(text)),
        style: STYLES
            .iter()
            .find(|(_, entries)| all().any(|text| has(text, entries)))
            .map(|(style, _)| *style),
        is_loop: has(&title, LOOP),
        ..Guess::default()
    };
    for (tag, entries) in TITLES {
        if has(&title, entries) {
            guess.tags.set(*tag, TRUST);
        }
    }
    guess.tags = usual_levels(&guess.tags);
    guess
}

/// Fills an unknown mood, energy or tension with the usual one of the functions. The tags stay as
/// they are without a function.
pub fn usual_levels(tags: &Tags) -> Tags {
    let mut tags = tags.clone();
    if tags.functions.is_empty() {
        return tags;
    }
    let count = tags.functions.len() as f32;
    let mut sum = [0.0; 3];
    for function in tags.functions.keys() {
        for (sum, value) in sum.iter_mut().zip(usual(*function)) {
            *sum += value;
        }
    }
    let [mood, energy, tension] = sum.map(|sum| sum / count);
    tags.mood = tags.mood.or(Some(Mood::clamped(mood)));
    tags.energy = tags.energy.or(Some(Amount::clamped(energy)));
    tags.tension = tags.tension.or(Some(Amount::clamped(tension)));
    tags
}

fn vocals(text: &str) -> Option<Vocals> {
    if has(text, WITHOUT_VOICE) {
        Some(Vocals::None)
    } else if has(text, SPEECH) {
        Some(Vocals::Speech)
    } else if has(text, SONG) || text.split(' ').any(is_numbered_theme) {
        Some(Vocals::Lyrics)
    } else {
        has(text, SOUNDTRACK).then_some(Vocals::None)
    }
}

/// Whether a word is the number of an opening or an ending, such as "op2", "ed10" or "ed1v2".
fn is_numbered_theme(word: &str) -> bool {
    word.strip_prefix("op")
        .or_else(|| word.strip_prefix("ed"))
        .is_some_and(|rest| {
            rest.starts_with(|first: char| first.is_ascii_digit())
                && rest
                    .split('v')
                    .all(|part| part.bytes().all(|byte| byte.is_ascii_digit()))
        })
}

/// A text in the form that finds the same name in another writing: only its words.
pub fn name_key(text: &str) -> String {
    words(text).trim().to_owned()
}

/// Whether an album is the soundtrack of a work: the name of the work, and nothing more than words
/// that say "original soundtrack". Another number or subtitle is another work.
pub fn is_soundtrack_of(album: &str, work: &str) -> bool {
    let (album, work) = (words(album), words(work));
    if work.trim().is_empty() {
        return false;
    }
    let Some((before, after)) = album.split_once(work.as_str()) else {
        return false;
    };
    before
        .split(' ')
        .chain(after.split(' '))
        .all(|word| word.is_empty() || ALBUM.contains(&word))
}

/// The words of an album without those around them that say "original soundtrack". Empty when
/// nothing is left.
pub fn soundtrack_name(album: &str) -> String {
    let words = words(album);
    let all: Vec<&str> = words.split_whitespace().collect();
    let is_own = |word: &&str| !ALBUM.contains(word);
    let first = all.iter().position(is_own);
    let last = all.iter().rposition(is_own);
    first
        .zip(last)
        .and_then(|(first, last)| all.get(first..=last))
        .unwrap_or_default()
        .join(" ")
}

/// The usual mood, energy and tension of the music for a function.
fn usual(function: Function) -> [f32; 3] {
    match function {
        Combat => [-0.2, 0.9, 0.8],
        Chase => [-0.1, 0.9, 0.8],
        Danger => [-0.6, 0.5, 0.9],
        Mystery => [-0.3, 0.3, 0.6],
        Grief => [-0.8, 0.2, 0.3],
        Romance => [0.5, 0.3, 0.1],
        Wonder => [0.5, 0.4, 0.2],
        Triumph => [0.8, 0.8, 0.2],
        Travel => [0.5, 0.6, 0.2],
        Rest => [0.4, 0.1, 0.0],
        DailyLife => [0.6, 0.4, 0.1],
        Comedy => [0.8, 0.6, 0.1],
        Ceremony => [0.2, 0.4, 0.2],
    }
}

/// Lowercase words without accents, with one space around each one.
pub(crate) fn words(text: &str) -> String {
    let mut words = String::from(" ");
    let simple = text
        .nfkd()
        .filter(|character| !is_latin_mark(*character))
        .nfc()
        .flat_map(char::to_lowercase);
    for character in simple {
        if character.is_alphanumeric() || character == 'ー' {
            words.push(character);
        } else if !words.ends_with(' ') {
            words.push(' ');
        }
    }
    if !words.ends_with(' ') {
        words.push(' ');
    }
    words
}

/// The marks of accents. The marks of Japanese change the letter, so they stay.
fn is_latin_mark(character: char) -> bool {
    is_combining_mark(character) && !matches!(character, '\u{3099}' | '\u{309a}')
}

/// Whether the words contain an entry. An entry in Japanese can be inside of a longer word.
fn has(words: &str, entries: &[&str]) -> bool {
    entries.iter().any(|entry| {
        words.match_indices(entry).any(|(start, found)| {
            !entry.is_ascii()
                || (words[..start].ends_with(' ') && words[start + found.len()..].starts_with(' '))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vocabulary::{Setting, TagList};

    fn title(text: &str) -> Guess {
        guess(text, [])
    }

    #[test]
    fn words_of_three_languages_suggest_the_same() {
        for text in ["Boss Battle!", "La gran batalla", "決戦のとき", "バトル1"] {
            assert_eq!(title(text).tags.main_function(), Some(Combat), "{text}");
        }
        for text in ["Canción de la montaña", "The Mountains", "山へ"] {
            assert!(
                title(text).tags.settings.contains_key(&Setting::Mountain),
                "{text}"
            );
        }
    }

    #[test]
    fn an_album_belongs_to_a_work_only_when_the_rest_says_soundtrack() {
        let skyrim = "The Elder Scrolls V: Skyrim";
        for album in [
            "The Elder Scrolls V: Skyrim",
            "The Elder Scrolls V Skyrim (Original Game Soundtrack)",
            "OST - the elder scrolls v - skyrim",
        ] {
            assert!(is_soundtrack_of(album, skyrim), "{album}");
        }
        for (album, work) in [
            ("Persona 5 Original Soundtrack", "Persona"),
            ("NieR:Automata Original Soundtrack", "NieR"),
            ("Skyrimming OST", "Skyrim"),
            ("Original Soundtrack", ""),
        ] {
            assert!(!is_soundtrack_of(album, work), "{album}");
        }
        assert_eq!(name_key("  Café — Del MAR! "), "cafe del mar");
    }

    #[test]
    fn a_part_of_a_word_says_nothing() {
        for text in ["Warm Starship", "Seasons", "Scared", "Innocent", ""] {
            assert_eq!(title(text), Guess::default(), "{text}");
        }
    }

    #[test]
    fn the_functions_give_the_scales() {
        let calm = title("Lullaby").tags;
        let fierce = title("Final battle").tags;
        assert!(calm.energy < fierce.energy);
        assert!(calm.tension < fierce.tension);
        assert_eq!(title("Track 3").tags, Tags::default());
    }

    #[test]
    fn a_soundtrack_has_no_voice_unless_a_word_says_it() {
        for (text, album, expected) in [
            (
                "Arrival",
                "A Tale (Original Soundtrack)",
                Some(Vocals::None),
            ),
            ("Arrival", "A Tale OST", Some(Vocals::None)),
            (
                "Arrival",
                "A Tale オリジナルサウンドトラック",
                Some(Vocals::None),
            ),
            (
                "Arrival (feat. Somebody)",
                "A Tale OST",
                Some(Vocals::Lyrics),
            ),
            ("Opening Theme", "A Tale OST", Some(Vocals::Lyrics)),
            ("Opening (instrumental)", "Single", Some(Vocals::None)),
            ("Drama Part 1", "A Tale OST", Some(Vocals::Speech)),
            ("Opening 2", "A Tale", Some(Vocals::Lyrics)),
            ("A Tale OP20", "Music", Some(Vocals::Lyrics)),
            ("A Tale ED1v2", "Music", Some(Vocals::Lyrics)),
            ("Opus 2, edo", "Music", None),
            ("Arrival (instrumental)", "Audio drama", Some(Vocals::None)),
            ("Arrival", "A Tale", None),
            ("Arrival", "Lost", None),
        ] {
            assert_eq!(guess(text, [album]).vocals, expected, "{text}, {album}");
        }
    }

    #[test]
    fn the_closest_text_decides_the_voice() {
        let voice = |around: [&str; 2]| guess("Arrival", around).vocals;
        assert_eq!(voice(["Original Soundtrack", "J-Pop"]), Some(Vocals::None));
        assert_eq!(
            voice(["Arrival - single", "Soundtracks"]),
            Some(Vocals::Lyrics)
        );
    }

    #[test]
    fn the_places_around_the_title_give_only_the_style_and_the_voice() {
        let found = guess(
            "Arrival",
            ["Battle of the Sea", "Video Game", "Music/Anime"],
        );
        assert_eq!(found.tags, Tags::default());
        assert_eq!(found.style, Some(Style::Anime));
        assert_eq!(
            guess("Arrival", ["Video Game Music"]).style,
            Some(Style::Game)
        );
        assert!(title("Tavern (loop)").is_loop);
    }

    #[test]
    fn every_function_and_every_setting_has_words() {
        for function in Function::ALL {
            assert!(
                TITLES
                    .iter()
                    .any(|(tag, _)| *tag == Tag::Function(*function))
            );
        }
        for setting in Setting::ALL {
            assert!(TITLES.iter().any(|(tag, _)| *tag == Tag::Setting(*setting)));
        }
        // An entry with a capital letter or an accent would never match.
        let entries = TITLES.iter().map(|(_, entries)| *entries);
        let others = STYLES.iter().map(|(_, entries)| *entries);
        for entry in entries
            .chain(others)
            .chain([SOUNDTRACK, WITHOUT_VOICE, SONG, SPEECH, LOOP])
            .flatten()
        {
            assert_eq!(words(entry).trim(), *entry);
        }
    }
}
