//! Vokabular für die automatische Verschlagwortung.
//!
//! CLIP versteht Englisch am besten. Jedes Konzept hat deshalb ein Schlagwort
//! (deutsch bzw. englisch je nach Sprache der Oberfläche – das landet im Katalog)
//! und eine englische Formulierung für das Modell.
//! Konzepte sind in Gruppen sortiert; innerhalb einer Gruppe konkurrieren sie
//! miteinander und mit einer neutralen Formulierung – gewinnt die neutrale,
//! wird aus dieser Gruppe nichts vergeben. Das verhindert, dass jedes Foto
//! irgendein „Wetter“ bekommt.

#[derive(Debug, Clone)]
pub struct Concept {
    /// Deutsches Schlagwort
    pub tag: &'static str,
    /// Englisches Schlagwort
    pub en: &'static str,
    pub phrase: &'static str,
}

impl Concept {
    /// Schlagwort in der Sprache der Oberfläche
    pub fn name(&self) -> &'static str {
        lumenkorn_develop::i18n::tr_s(self.tag, self.en)
    }
}

#[derive(Debug, Clone)]
pub struct Group {
    pub name: &'static str,
    /// Neutrale Formulierung, die „nichts davon“ vertritt.
    pub neutral: &'static str,
    /// Mindestwahrscheinlichkeit innerhalb der Gruppe.
    pub min_p: f32,
    /// Mehrere Schlagworte aus dieser Gruppe zulassen (z. B. Hund *und* Person).
    pub max_tags: usize,
    pub concepts: Vec<Concept>,
}

/// Vorlagen, die für jedes Konzept gemittelt werden.
pub const TEMPLATES: &[&str] = &["a photo of {}.", "a picture of {}.", "{}"];

macro_rules! c {
    ($tag:expr, $en:expr, $phrase:expr) => {
        Concept {
            tag: $tag,
            en: $en,
            phrase: $phrase,
        }
    };
}

pub fn default_groups() -> Vec<Group> {
    groups().to_vec()
}

/// Das Vokabular, einmal aufgebaut (die Suche übersetzt bei jeder Anfrage).
fn groups() -> &'static [Group] {
    static GROUPS: std::sync::OnceLock<Vec<Group>> = std::sync::OnceLock::new();
    GROUPS.get_or_init(build_groups)
}

fn build_groups() -> Vec<Group> {
    vec![
        Group {
            name: "Ort",
            neutral: "something",
            min_p: 0.30,
            max_tags: 2,
            concepts: vec![
                c!("Strand", "Beach", "a sandy beach"),
                c!("Meer", "Sea", "the sea"),
                c!("See", "Lake", "a lake"),
                c!("Fluss", "River", "a river"),
                c!("Wasserfall", "Waterfall", "a waterfall"),
                c!("Berge", "Mountains", "mountains"),
                c!("Wald", "Forest", "a forest"),
                c!("Wiese", "Meadow", "a green meadow"),
                c!("Feld", "Fields", "farm fields"),
                c!("Wüste", "Desert", "a desert"),
                c!("Stadt", "City", "a city street"),
                c!("Skyline", "Skyline", "a city skyline"),
                c!("Dorf", "Village", "a village"),
                c!("Park", "Park", "a park"),
                c!("Garten", "Garden", "a garden"),
                c!("Innenraum", "Indoor", "an indoor room"),
                c!("Küche", "Kitchen", "a kitchen"),
                c!("Restaurant", "Restaurant", "a restaurant"),
                c!("Bar", "Bar", "a bar or pub"),
                c!("Kirche", "Church", "a church"),
                c!("Bühne", "Stage", "a concert stage"),
                c!("Studio", "Studio", "a photo studio with a plain backdrop"),
                c!("Hafen", "Harbor", "a harbor with boats"),
                c!("Brücke", "Bridge", "a bridge"),
                c!("Straße", "Road", "a road"),
                c!("Bahnhof", "Train station", "a train station"),
                c!("Weltraum", "Space", "outer space or earth seen from orbit"),
            ],
        },
        Group {
            name: "Motiv",
            neutral: "an object",
            min_p: 0.22,
            max_tags: 3,
            concepts: vec![
                c!("Person", "Person", "a person"),
                c!("Personengruppe", "Group of people", "a group of people"),
                c!("Porträt", "Portrait", "a portrait of a face"),
                c!("Kind", "Child", "a child"),
                c!("Baby", "Baby", "a baby"),
                c!("Hochzeit", "Wedding", "a wedding couple"),
                c!("Hund", "Dog", "a dog"),
                c!("Katze", "Cat", "a cat"),
                c!("Pferd", "Horse", "a horse"),
                c!("Vogel", "Bird", "a bird"),
                c!("Wildtier", "Wildlife", "a wild animal"),
                c!("Insekt", "Insect", "an insect"),
                c!("Blume", "Flower", "a flower"),
                c!("Baum", "Tree", "a tree"),
                c!("Essen", "Food", "a plate of food"),
                c!("Getränk", "Drink", "a drink in a glass"),
                c!("Bier", "Beer", "a glass of beer"),
                c!("Auto", "Car", "a car"),
                c!("Fahrrad", "Bicycle", "a bicycle"),
                c!("Motorrad", "Motorcycle", "a motorcycle"),
                c!("Zug", "Train", "a train"),
                c!("Flugzeug", "Airplane", "an airplane"),
                c!("Boot", "Boat", "a boat"),
                c!("Gebäude", "Building", "a building"),
                c!("Denkmal", "Monument", "a monument or statue"),
                c!("Schuhe", "Shoes", "shoes"),
                c!("Produkt", "Product", "a product shot of an object"),
                c!("Dokument", "Document", "a document with text"),
                c!("Polarlicht", "Aurora", "the aurora borealis"),
                c!("Feuerwerk", "Fireworks", "fireworks"),
            ],
        },
        Group {
            name: "Licht",
            neutral: "a normal daytime photo",
            min_p: 0.40,
            max_tags: 1,
            concepts: vec![
                c!("Sonnenuntergang", "Sunset", "a sunset or sunrise"),
                c!("Nacht", "Night", "a photo taken at night"),
                c!("Blaue Stunde", "Blue hour", "the blue hour at dusk"),
                c!("Gegenlicht", "Backlight", "a backlit scene against the sun"),
                c!(
                    "Kunstlicht",
                    "Artificial light",
                    "a scene lit by colored artificial light"
                ),
            ],
        },
        Group {
            name: "Wetter",
            neutral: "clear weather",
            min_p: 0.40,
            max_tags: 1,
            concepts: vec![
                c!("Schnee", "Snow", "snow"),
                c!("Regen", "Rain", "rain"),
                c!("Nebel", "Fog", "fog or mist"),
                c!("Gewitter", "Storm", "dramatic storm clouds"),
                c!("Herbst", "Autumn", "autumn foliage"),
                c!("Frühling", "Spring", "spring blossoms"),
            ],
        },
        Group {
            name: "Stil",
            neutral: "an ordinary color photo",
            min_p: 0.45,
            max_tags: 1,
            concepts: vec![
                c!("Schwarzweiß", "Black and white", "a black and white photo"),
                c!("Makro", "Macro", "a macro close-up photo"),
                c!("Luftaufnahme", "Aerial", "an aerial drone photo"),
                c!(
                    "Langzeitbelichtung",
                    "Long exposure",
                    "a long exposure photo with motion blur"
                ),
                c!("Unscharf", "Blurry", "a blurry out of focus photo"),
                c!(
                    "Screenshot",
                    "Screenshot",
                    "a screenshot of a computer screen"
                ),
            ],
        },
    ]
}

/// Deutsche Wörter für die semantische Suche ins Englische übertragen – CLIP
/// versteht deutsche Anfragen kaum. Unbekannte Wörter bleiben unverändert.
///
/// Neben dem Wörterbuch ([`EXTRA`], `suchwoerter.tsv`, Schlagworte und
/// Tierarten) gelten feste Wendungen ([`IDIOMS`]), gebeugte Formen („rotes“ →
/// „rot“) und zusammengesetzte Wörter („Geburtstagskuchen“ → „birthday cake“).
/// Ein Schlagwort allein wird ausführlich formuliert („Strand“ → „sandy
/// beach“), in einer längeren Anfrage nur mit seinem englischen Namen.
///
/// Bei englischer Oberfläche wird nichts übersetzt; ein englisches Schlagwort
/// allein wird nur ausführlicher formuliert („beach“ → „sandy beach“).
/// Wörter, die im Englischen ebenfalls vorkommen ([`AMBIGUOUS`]), werden nur
/// ersetzt, wenn die Anfrage auch sonst Deutsch ist.
pub fn translate_query(query: &str) -> String {
    translate_for(query, lumenkorn_develop::i18n::is_english())
}

/// Ein übersetztes Wort: Ersatz und ob das Original auch englisch sein könnte
type Hit = Option<(String, bool)>;

fn translate_for(query: &str, english_ui: bool) -> String {
    let words: Vec<(&str, String)> = query
        .split_whitespace()
        .map(|raw| {
            (
                raw,
                raw.trim_matches(|c: char| !c.is_alphanumeric())
                    .to_lowercase(),
            )
        })
        .collect();
    let single = words.len() == 1;
    // Feste Wendungen zuerst: Sie ersetzen mehrere Wörter auf einmal
    let mut hits: Vec<Hit> = vec![None; words.len()];
    let mut skip = vec![false; words.len()];
    if !english_ui {
        let mut i = 0;
        while i < words.len() {
            let found = IDIOMS.iter().find(|(de, _)| {
                let parts: Vec<&str> = de.split(' ').collect();
                words.len() >= i + parts.len()
                    && parts.iter().enumerate().all(|(k, p)| words[i + k].1 == *p)
            });
            match found {
                Some((de, en)) => {
                    let n = de.split(' ').count();
                    hits[i] = Some((en.to_string(), false));
                    skip[i + 1..i + n].iter_mut().for_each(|s| *s = true);
                    i += n;
                }
                None => i += 1,
            }
        }
    }
    for (i, (_, w)) in words.iter().enumerate() {
        if hits[i].is_none() && !skip[i] {
            hits[i] = translate_word(w, english_ui, single);
        }
    }
    // „beim Wandern“ → „hiking“: vor einer Tätigkeit fällt „beim“ weg
    for i in 0..words.len().saturating_sub(1) {
        let next_is_activity = hits[i + 1]
            .as_ref()
            .is_some_and(|(en, _)| en.ends_with("ing"));
        if words[i].1 == "beim" && next_is_activity {
            skip[i] = true;
        }
    }
    let german = hits.iter().flatten().any(|(_, ambiguous)| !ambiguous);
    words
        .iter()
        .zip(hits)
        .zip(skip)
        .filter(|(_, skip)| !skip)
        .map(|(((raw, _), hit), _)| match hit {
            Some((en, ambiguous)) if german || !ambiguous => en,
            _ => raw.to_string(),
        })
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Ein Wort, auch gebeugt oder zusammengesetzt
fn translate_word(w: &str, english_ui: bool, single: bool) -> Hit {
    if let Some(hit) = lookup(w, english_ui, single) {
        return Some(hit);
    }
    if english_ui {
        return None;
    }
    lookup_inflected(w, single)
        .map(|en| (en, false))
        .or_else(|| split_compound(w, 0).map(|en| (en, false)))
}

/// Ein Wort genau so, wie es im Wörterbuch steht
fn lookup(w: &str, english_ui: bool, single: bool) -> Hit {
    let concept = groups()
        .iter()
        .flat_map(|g| &g.concepts)
        .find(|c| c.en.to_lowercase() == w || (!english_ui && c.tag.to_lowercase() == w));
    if let Some(c) = concept {
        let en = if single {
            strip_article(c.phrase).to_string()
        } else {
            c.en.to_lowercase()
        };
        return Some((en, false));
    }
    // Tierarten („Blaumeise“ → „eurasian blue tit“)
    if let Some(p) = crate::animals::phrase_for(w, english_ui) {
        return Some((strip_article(&p).to_string(), false));
    }
    if english_ui {
        return None;
    }
    if let Some((_, en)) = EXTRA.iter().find(|(de, _)| *de == w) {
        return Some((en.to_string(), AMBIGUOUS.contains(&w)));
    }
    search_words()
        .get(w)
        .map(|en| (en.to_string(), AMBIGUOUS.contains(&w)))
}

/// Endungen gebeugter deutscher Wörter, längste zuerst
const ENDINGS: &[&str] = &["es", "en", "em", "er", "e", "n", "s"];

/// Gebeugte Form auf die Grundform zurückführen („rotes“, „Bergen“, „Häuser“,
/// „Tänzerinnen“). Die gebeugte Form ist kein englisches Wort, mehrdeutige
/// Stämme („rot“) zählen also; Funktionswörter nicht („dies“ ist nicht „die“).
fn lookup_inflected(w: &str, single: bool) -> Option<String> {
    // Weibliche Form auf -er: „Tänzerin(nen)“ → „Tänzer“
    let base = ["innen", "in"]
        .iter()
        .find_map(|s| w.strip_suffix(s).filter(|b| b.ends_with("er")))
        .unwrap_or(w);
    let stems: Vec<&str> = std::iter::once(base)
        .chain(ENDINGS.iter().filter_map(|e| base.strip_suffix(e)))
        .filter(|stem| *stem != w && stem.chars().count() >= 3)
        .collect();
    // Erst die Stämme, wie sie sind („Kühen“ → „Kühe“), dann ohne Umlaut
    stems
        .iter()
        .map(|s| s.to_string())
        .chain(stems.iter().map(|s| without_umlaut(s)))
        .find_map(|stem| {
            lookup(&stem, false, single)
                .map(|(en, _)| en)
                .filter(|en| !FUNCTION_WORDS.contains(&en.as_str()))
        })
}

/// Den letzten Umlaut zurücknehmen, wie ihn der Plural setzt („häus“ → „haus“)
fn without_umlaut(stem: &str) -> String {
    let Some((i, c)) = stem
        .char_indices()
        .rev()
        .find(|(_, c)| matches!(c, 'ä' | 'ö' | 'ü'))
    else {
        return stem.to_string();
    };
    let plain = match c {
        'ä' => 'a',
        'ö' => 'o',
        _ => 'u',
    };
    format!("{}{plain}{}", &stem[..i], &stem[i + c.len_utf8()..])
}

/// Fugen zwischen den Teilen eines zusammengesetzten Wortes
const LINKS: &[&str] = &["", "s", "es", "n", "en", "e"];

/// Zusammengesetztes Wort in bekannte Teile zerlegen: das Grundwort hinten
/// möglichst lang, davor ein bekanntes Bestimmungswort (selbst bis zu einmal
/// zusammengesetzt). Englisch in derselben Reihenfolge („Frühstückstisch“ →
/// „breakfast table“).
fn split_compound(w: &str, depth: usize) -> Option<String> {
    const MIN: usize = 3;
    let chars: Vec<char> = w.chars().collect();
    if depth > 1 || chars.len() < 2 * MIN {
        return None;
    }
    for i in MIN..=chars.len() - MIN {
        let head: String = chars[i..].iter().collect();
        let Some(head_en) = lookup_part(&head) else {
            continue;
        };
        let modifier: String = chars[..i].iter().collect();
        let mod_en = LINKS.iter().find_map(|l| {
            let m = modifier.strip_suffix(l)?;
            if m.chars().count() < MIN {
                return None;
            }
            lookup_part(m).or_else(|| split_compound(m, depth + 1))
        });
        if let Some(mod_en) = mod_en {
            return Some(format!("{mod_en} {head_en}"));
        }
    }
    None
}

/// Teil eines zusammengesetzten Wortes: kurz formuliert, keine Funktionswörter
fn lookup_part(w: &str) -> Option<String> {
    lookup(w, false, false)
        .map(|(en, _)| en)
        .or_else(|| lookup_inflected(w, false))
        .filter(|en| !FUNCTION_WORDS.contains(&en.as_str()))
}

/// Übersetzungen von Funktionswörtern: keine Teile zusammengesetzter Wörter
const FUNCTION_WORDS: &[&str] = &[
    "the",
    "a",
    "at",
    "at the",
    "in the",
    "on",
    "with",
    "and",
    "under",
    "of",
    "to the",
    "over",
    "in front of",
    "without",
    "from the",
    "into the",
    "for",
];

/// Großer Grundwortschatz (`suchwoerter.tsv`: deutsch, Tab, englisch)
fn search_words() -> &'static std::collections::HashMap<&'static str, &'static str> {
    static WORDS: std::sync::OnceLock<std::collections::HashMap<&'static str, &'static str>> =
        std::sync::OnceLock::new();
    WORDS.get_or_init(|| {
        include_str!("suchwoerter.tsv")
            .lines()
            .filter_map(|l| l.trim_end_matches('\r').split_once('\t'))
            .collect()
    })
}

/// Feste Wendungen aus mehreren Wörtern (klein geschrieben)
const IDIOMS: &[(&str, &str)] = &[
    ("von innen", "interior"),
    ("von oben", "from above"),
    ("von unten", "from below"),
    ("von hinten", "from behind"),
    ("bei nacht", "at night"),
    ("in der nacht", "at night"),
    ("am abend", "in the evening"),
    ("am morgen", "in the morning"),
    ("unter wasser", "underwater"),
    ("eis essen", "eating ice cream"),
    ("zu fuß", "on foot"),
    ("blaue stunde", "blue hour"),
    ("goldene stunde", "golden hour"),
];

fn strip_article(s: &str) -> &str {
    for a in ["a ", "an ", "the "] {
        if let Some(rest) = s.strip_prefix(a) {
            return rest;
        }
    }
    s
}

/// Deutsche Funktionswörter aus [`EXTRA`], die auch englische Wörter sind.
/// Dazu Wörter aus `suchwoerter.tsv`, die im Englischen etwas anderes bedeuten.
const AMBIGUOUS: &[&str] = &[
    "am", "an", "die", "hell", "rot", "mit", "den", "in", "wetter", "tag", "rock", "bank", "chef",
    "brief", "handy", "laden", "roller", "fest", "still", "mini", "dick", "ton", "herd", "regal",
    "stall", "tor", "wand", "rad", "helm", "hose", "tee", "raps", "bad", "gift", "art", "rat",
];

const EXTRA: &[(&str, &str)] = &[
    ("am", "at the"),
    ("im", "in the"),
    ("an", "at"),
    ("auf", "on"),
    ("mit", "with"),
    ("und", "and"),
    ("bei", "at"),
    ("unter", "under"),
    ("vor", "in front of"),
    ("ohne", "without"),
    ("der", "the"),
    ("die", "the"),
    ("das", "the"),
    ("dem", "the"),
    ("den", "the"),
    ("des", "the"),
    ("ein", "a"),
    ("eine", "a"),
    ("einem", "a"),
    ("einer", "a"),
    ("einen", "a"),
    ("eines", "a"),
    ("vom", "from the"),
    ("ins", "into the"),
    ("zur", "to the"),
    ("für", "for"),
    ("neben", "next to"),
    ("hinter", "behind"),
    ("zwischen", "between"),
    ("durch", "through"),
    ("aus", "from"),
    ("in", "in"),
    ("viel", "many"),
    ("zwei", "two"),
    ("drei", "three"),
    ("rot", "red"),
    ("grün", "green"),
    ("blau", "blue"),
    ("gelb", "yellow"),
    ("weiß", "white"),
    ("schwarz", "black"),
    ("orange", "orange"),
    ("lila", "purple"),
    ("rosa", "pink"),
    ("braun", "brown"),
    ("frau", "woman"),
    ("mann", "man"),
    ("mädchen", "girl"),
    ("junge", "boy"),
    ("leute", "people"),
    ("menschen", "people"),
    ("haus", "house"),
    ("himmel", "sky"),
    ("wolken", "clouds"),
    ("sonne", "sun"),
    ("mond", "moon"),
    ("sterne", "stars"),
    ("wasser", "water"),
    ("eis", "ice"),
    ("feuer", "fire"),
    ("lachen", "laughing"),
    ("lachend", "laughing"),
    ("tanzen", "dancing"),
    ("laufen", "running"),
    ("hunde", "dogs"),
    ("katzen", "cats"),
    ("autos", "cars"),
    ("füße", "feet"),
    ("beine", "legs"),
    ("schatten", "shadows"),
    ("licht", "light"),
    ("dunkel", "dark"),
    ("hell", "bright"),
    ("winter", "winter"),
    ("sommer", "summer"),
    ("urlaub", "vacation"),
    // Hochzeit und Familie
    ("brautpaar", "bride and groom"),
    ("braut", "bride"),
    ("bräutigam", "groom"),
    ("brautkleid", "wedding dress"),
    ("hochzeitstorte", "wedding cake"),
    ("trauung", "wedding ceremony"),
    ("familie", "family"),
    ("kinder", "children"),
    ("paar", "couple"),
    ("freunde", "friends"),
    ("gäste", "guests"),
    // Körper, Kleidung
    ("gesicht", "face"),
    ("augen", "eyes"),
    ("haare", "hair"),
    ("hände", "hands"),
    ("lächeln", "smile"),
    ("kleid", "dress"),
    ("hut", "hat"),
    ("brille", "glasses"),
    ("anzug", "suit"),
    // Bauwerke, Orte
    ("burg", "castle"),
    ("schloss", "castle"),
    ("ruine", "ruin"),
    ("turm", "tower"),
    ("tempel", "temple"),
    ("schrein", "shrine"),
    ("kapelle", "chapel"),
    ("dom", "cathedral"),
    ("kathedrale", "cathedral"),
    ("altstadt", "old town"),
    ("gasse", "alley"),
    ("platz", "square"),
    ("markt", "market"),
    ("hütte", "hut"),
    ("zimmer", "room"),
    ("tisch", "table"),
    ("fenster", "window"),
    ("tür", "door"),
    ("treppe", "stairs"),
    ("weg", "path"),
    ("häuser", "houses"),
    ("kirchen", "churches"),
    ("brücken", "bridges"),
    // Natur
    ("spiegelung", "reflection"),
    ("spiegelungen", "reflections"),
    ("felsen", "rocks"),
    ("stein", "stone"),
    ("steine", "stones"),
    ("insel", "island"),
    ("küste", "coast"),
    ("welle", "wave"),
    ("wellen", "waves"),
    ("ufer", "shore"),
    ("teich", "pond"),
    ("bach", "stream"),
    ("gletscher", "glacier"),
    ("vulkan", "volcano"),
    ("hügel", "hill"),
    ("gipfel", "summit"),
    ("tal", "valley"),
    ("dschungel", "jungle"),
    ("regenbogen", "rainbow"),
    ("blitz", "lightning"),
    ("gras", "grass"),
    ("blätter", "leaves"),
    ("blüten", "blossoms"),
    ("kirschblüte", "cherry blossom"),
    ("blumen", "flowers"),
    ("bäume", "trees"),
    ("vögel", "birds"),
    ("pferde", "horses"),
    ("tiere", "animals"),
    ("tier", "animal"),
    ("fisch", "fish"),
    ("affe", "monkey"),
    ("reh", "deer"),
    ("hirsch", "deer"),
    ("ente", "duck"),
    ("schwan", "swan"),
    ("möwe", "seagull"),
    ("eule", "owl"),
    ("schmetterling", "butterfly"),
    ("libelle", "dragonfly"),
    // Zeit, Licht, Tätigkeiten
    ("abend", "evening"),
    ("morgen", "morning"),
    ("dämmerung", "dusk"),
    ("sonnenaufgang", "sunrise"),
    ("lichter", "lights"),
    ("flug", "flight"),
    ("fliegend", "flying"),
    ("fliegt", "flying"),
    ("spielen", "playing"),
    ("spielend", "playing"),
    ("schwimmen", "swimming"),
    ("wandern", "hiking"),
    ("sitzen", "sitting"),
    ("sitzend", "sitting"),
    ("über", "over"),
    ("von", "of"),
    ("zum", "to the"),
    ("beim", "at the"),
    ("groß", "big"),
    ("klein", "small"),
    ("alt", "old"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_known_words() {
        assert_eq!(translate_query("Hund am Strand"), "dog at the beach");
        assert_eq!(translate_query("Eiffelturm"), "Eiffelturm");
    }

    /// Ein Schlagwort allein wird ausführlich formuliert, in einer längeren
    /// Anfrage nur mit seinem Namen („Eis essen“ wurde sonst „ice plate of food“)
    #[test]
    fn single_keyword_gets_its_phrase() {
        assert_eq!(translate_query("Strand"), "sandy beach");
        assert_eq!(translate_query("Stadt bei Nacht"), "city at night");
    }

    /// Häufige Suchbegriffe, die früher deutsch beim englischen CLIP ankamen
    #[test]
    fn common_photo_words_translate() {
        assert_eq!(translate_query("Brautpaar"), "bride and groom");
        assert_eq!(translate_query("Burg"), "castle");
        assert_eq!(
            translate_query("Spiegelung im Wasser"),
            "reflection in the water"
        );
        assert_eq!(translate_query("Vogel im Flug"), "bird in the flight");
        assert_eq!(translate_query("Lichter der Stadt"), "lights the city");
        assert_eq!(translate_query("Leuchtturm"), "lighthouse");
    }

    #[test]
    fn inflected_forms_translate() {
        assert_eq!(translate_query("rotes Auto"), "red car");
        assert_eq!(translate_query("Katze auf dem Sofa"), "cat on the sofa");
        assert_eq!(
            translate_query("Brücke über einen Fluss"),
            "bridge over a river"
        );
        // Plural mit Umlaut, weibliche Form
        assert_eq!(translate_query("Türme"), "tower");
        assert_eq!(translate_query("Hochhäuser"), "skyscraper");
        assert_eq!(
            translate_query("Tänzerinnen auf der Bühne"),
            "dancer on the stage"
        );
        assert_eq!(translate_query("Japanischer Tempel"), "japanese temple");
        // Ohne Bezug zu einer weiblichen Form bleibt ein Wort auf -in, wie es ist
        assert_eq!(translate_query("Berlin"), "Berlin");
    }

    #[test]
    fn compounds_split_into_known_parts() {
        assert_eq!(translate_query("Geburtstagskuchen"), "birthday cake");
        assert_eq!(translate_query("Frühstückstisch"), "breakfast table");
        // Unbekannte Teile: bleibt, wie es ist
        assert_eq!(translate_query("Xyzabcturm"), "Xyzabcturm");
    }

    #[test]
    fn idioms_and_activities() {
        assert_eq!(translate_query("Kirche von innen"), "church interior");
        assert_eq!(translate_query("Eis essen"), "eating ice cream");
        assert_eq!(
            translate_query("Blaue Stunde am See"),
            "blue hour at the lake"
        );
        assert_eq!(
            translate_query("Kinder beim Schwimmen"),
            "children swimming"
        );
    }

    /// Jedes deutsche Wort steht nur einmal in den Wörterbüchern und nicht
    /// schon als Schlagwort (das würde dort ohnehin zuerst gefunden)
    #[test]
    fn extra_words_are_unique() {
        let mut seen = std::collections::HashSet::new();
        let tags: std::collections::HashSet<String> = default_groups()
            .iter()
            .flat_map(|g| g.concepts.iter().map(|c| c.tag.to_lowercase()))
            .collect();
        let tsv = include_str!("suchwoerter.tsv").lines().map(|l| {
            let (de, en) = l.split_once('\t').expect("Tab");
            assert!(
                !en.trim().is_empty() && de == de.to_lowercase() && !de.contains(' '),
                "{l}"
            );
            de
        });
        for de in EXTRA.iter().map(|(de, _)| *de).chain(tsv) {
            assert!(seen.insert(de), "doppelt: {de}");
            assert!(!tags.contains(de), "schon Schlagwort: {de}");
        }
        assert!(search_words().len() > 1000);
    }

    #[test]
    fn english_words_stay_alone() {
        // „an“, „die“, „hell“ sind auch englisch: ohne weiteres deutsches Wort bleiben sie
        assert_eq!(translate_query("an apple"), "an apple");
        assert_eq!(translate_query("die hard"), "die hard");
        assert_eq!(translate_query("hell"), "hell");
        assert_eq!(translate_query("rock concert"), "rock concert");
        assert_eq!(translate_query("Hund an Strand"), "dog at beach");
    }

    #[test]
    fn english_interface_does_not_translate_german() {
        let a = translate_for("Hund und beach", true);
        let b = translate_for("an der Strand", true);
        let c = translate_for("rotes Auto", true);
        assert_eq!(a, "Hund und beach");
        assert_eq!(b, "an der Strand");
        assert_eq!(c, "rotes Auto");
        assert_eq!(translate_for("beach", true), "sandy beach");
    }

    #[test]
    fn tags_are_unique() {
        for name in [|c: &Concept| c.tag, |c: &Concept| c.en] {
            let mut tags: Vec<&str> = default_groups()
                .iter()
                .flat_map(|g| g.concepts.iter().map(name))
                .collect();
            let n = tags.len();
            tags.sort();
            tags.dedup();
            assert_eq!(tags.len(), n);
        }
    }

    #[test]
    fn english_keywords_translate_too() {
        assert_eq!(translate_query("dog on the Beach"), "dog on the beach");
    }
}
