//! Words of English and Spanish that say something about the name next to them.
//!
//! Both languages are always used together, so a book without a language still works.

use std::collections::HashMap;
use std::sync::LazyLock;

/// Whom a title belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum Title {
    /// A man.
    Man,
    /// A married woman, or a woman of any state.
    Woman,
    /// An unmarried woman. In a family, it is not the mother.
    Young,
    /// Anybody, such as a doctor.
    Anybody,
}

const TITLES: [(Title, &str); 4] = [
    (
        Title::Man,
        "mr mister sir lord master squire uncle father brother king prince duke count baron \
         marquis viscount earl monsieur m herr signor don d señor sr señorito tío padre fray \
         hermano rey príncipe duque conde barón marqués vizconde maese abate abbé compadre",
    ),
    (
        Title::Woman,
        "mrs mistress madam madame mme lady aunt mother queen princess duchess countess baroness \
         marchioness frau signora doña señora sra tía madre sor reina princesa duquesa condesa \
         baronesa marquesa vizcondesa comadre",
    ),
    (
        Title::Young,
        "miss mademoiselle mlle fräulein sister señorita srta",
    ),
    (
        Title::Anybody,
        "dr doctor doctora professor profesor profesora captain capitán capitana colonel coronel \
         major mayor general lieutenant teniente sergeant sargento corporal judge juez \
         inspector old young poor little dear maestro maestra",
    ),
];

/// Points after these words do not end a sentence. Titles are in the list above.
const ABBREVIATIONS: &str = "mr mrs ms dr st m mme mlle messrs mssrs capt col gen lieut lt sgt \
    prof rev hon esq jr sr sra srta sres d dña fr sta sto ud uds vd vds etc no nº núm";

/// Verbs that a person does, next to the name.
const PERSON_VERBS: &str = "\
    said says asked asks replied answered cried exclaimed whispered shouted murmured muttered \
    returned added continued remarked observed inquired enquired declared thought knew felt \
    looked smiled laughed nodded sighed wept frowned blushed turned came went walked ran sat \
    stood rose took gave told saw heard spoke began seemed wished hoped wanted loved hated \
    answered entered left \
    dijo dice decía preguntó preguntaba respondió respondía contestó contestaba replicó exclamó \
    gritó murmuró añadió repuso repitió continuó prosiguió interrumpió observó pensó pensaba \
    sabía sintió sentía miró miraba sonrió reía rió suspiró lloraba salió entró volvió vino fue \
    iba corrió sentó levantó tomó dio vio oyó habló hablaba comenzó empezó quiso quería creyó \
    creía estaba quedó hizo cogió llegó acercó bajó subió se";

/// Verbs of the list above that say who speaks.
const SPEECH_VERBS: &str = "\
    said says asked asks replied answered cried exclaimed whispered shouted murmured muttered \
    returned added continued remarked observed inquired enquired declared \
    dijo dice decía preguntó preguntaba respondió respondía contestó contestaba replicó exclamó \
    gritó murmuró añadió repuso repitió continuó prosiguió interrumpió observó";

/// Words before the name of a place.
const PLACE_WORDS: &str = "in into at near through within around across towards outside inside \
    reached via en hacia desde";

/// Words between two parts of one name.
const PARTICLES: &str = "de del la las los von van der den du des";

const ARTICLES: &str = "the el la los las un una an al del";

/// Words with a capital letter that are not names of characters.
const NEVER: &str = "\
    i i'm i'll i've i'd i’m i’ll i’ve i’d o oh ah eh hey ay mr mrs ms sir madam ma'am ma’am \
    god lord christ jesus heaven heavens providence almighty bible gospel scripture church devil \
    satan hell virgin trinity amen testament \
    dios señor cristo jesucristo jesús cielo cielos providencia biblia evangelio iglesia diablo \
    demonio satanás infierno virgen trinidad amén escritura \
    monday tuesday wednesday thursday friday saturday sunday january february march april june \
    july august september october november december christmas easter michaelmas \
    lunes martes miércoles jueves viernes sábado domingo enero febrero marzo abril mayo junio \
    julio agosto septiembre setiembre octubre noviembre diciembre navidad pascua \
    english englishman englishmen englishwoman british scotch scottish irish welsh french \
    frenchman frenchmen german germans spanish spaniard spaniards italian italians greek greeks \
    roman romans latin dutch russian turkish turk turks american americans indian indians arab \
    arabs moor moors jew jews jewish christian christians catholic protestant european chinese \
    español española españoles inglés inglesa ingleses francés francesa franceses alemán alemanes \
    italiano italianos griego griegos romano romanos moro moros judío judíos cristiano cristianos \
    católico turco turcos árabe árabes gallego castellano \
    europe england france spain italy germany russia america africa asia india china scotland \
    ireland london paris rome madrid europa inglaterra francia españa italia alemania rusia \
    américa áfrica londres parís roma \
    north south east west norte sur oriente occidente este oeste \
    chapter part book volume capítulo parte libro tomo volumen \
    street road square house hall park castle river sea ocean bay island mountain mount bridge \
    calle plaza camino casa castillo río mar isla monte puente \
    majesty highness excellency honour honor worship lordship ladyship grace reverence \
    majestad alteza excelencia excelentísimo señoría merced usted ustedes ud uds vd vds vuestra \
    vuestro vuesa vuecencia ilustrísima usía usiría \
    esq esquire messrs gutenberg yes no saint st san santa santo";

/// Words that make one name with the next one, as in "St. John".
const SAINTS: &str = "saint st san santa santo";

static TITLE_OF: LazyLock<HashMap<&str, Title>> = LazyLock::new(|| {
    let words = |(title, list): &(Title, &'static str)| {
        let title = *title;
        list.split_whitespace().map(move |word| (word, title))
    };
    TITLES.iter().flat_map(words).collect()
});

#[derive(Clone, Copy, Default)]
struct Meaning {
    is_abbreviation: bool,
    is_person_verb: bool,
    is_speech_verb: bool,
    is_before_place: bool,
    is_particle: bool,
    is_article: bool,
    is_never_name: bool,
    is_saint: bool,
}

static MEANING_OF: LazyLock<HashMap<&str, Meaning>> = LazyLock::new(|| {
    let mut meanings: HashMap<&str, Meaning> = HashMap::new();
    let mut mark = |list: &'static str, mark: fn(&mut Meaning)| {
        for word in list.split_whitespace() {
            mark(meanings.entry(word).or_default());
        }
    };
    mark(ABBREVIATIONS, |word| word.is_abbreviation = true);
    mark(PERSON_VERBS, |word| word.is_person_verb = true);
    mark(SPEECH_VERBS, |word| word.is_speech_verb = true);
    mark(PLACE_WORDS, |word| word.is_before_place = true);
    mark(PARTICLES, |word| word.is_particle = true);
    mark(ARTICLES, |word| word.is_article = true);
    mark(NEVER, |word| word.is_never_name = true);
    mark(SAINTS, |word| word.is_saint = true);
    meanings
});

fn meaning(key: &str) -> Meaning {
    MEANING_OF.get(key).copied().unwrap_or_default()
}

/// The title that a word in small letters means.
pub(super) fn title(key: &str) -> Option<Title> {
    TITLE_OF.get(key).copied()
}

pub(super) fn is_abbreviation(word: &str) -> bool {
    word.len() <= 5 && meaning(&word.to_lowercase()).is_abbreviation
}

pub(super) fn is_person_verb(key: &str) -> bool {
    meaning(key).is_person_verb
}

pub(super) fn is_speech_verb(key: &str) -> bool {
    meaning(key).is_speech_verb
}

pub(super) fn is_before_place(key: &str) -> bool {
    meaning(key).is_before_place
}

pub(super) fn is_particle(key: &str) -> bool {
    meaning(key).is_particle
}

pub(super) fn is_article(key: &str) -> bool {
    meaning(key).is_article
}

pub(super) fn is_never_name(key: &str) -> bool {
    meaning(key).is_never_name
}

pub(super) fn is_saint(key: &str) -> bool {
    meaning(key).is_saint
}
