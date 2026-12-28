//! The catalogue of activity types, the effective type of an activity, and
//! `GET /api/activity-types` and `PATCH /api/activities/{id}/type`.
//!
//! What an activity is called comes from three places, in this order: the owner's choice for
//! that activity (`activity_type_choices`), the owner's rule for the watch code it was recorded
//! with (`activity_type_rules`), and what the watch says. The raw `sport` columns never change.
//!
//! Clean room (docs/LICENSING.md): no sport number is written here. A watch code is turned into a
//! name by the committed tables of `connect::rows` (the only ones Nimrag has), then the name into a
//! type below. A code with no name stays unknown until the owner names it once.

use super::{kind_of, ApiJson, Ctx};
use crate::api::{ApiError, AppState};
use crate::auth::DataUser;
use crate::connect::rows::{sport_name_of, sub_sport_name_of};
use axum::{
    extract::{Path, State},
    routing::{get, patch},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;
use ts_rs::TS;

type Res<T> = Result<T, ApiError>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/activity-types", get(catalogue))
        .route("/api/activities/{id}/type", patch(change))
}

// ---- the catalogue ---------------------------------------------------------------------------

/// One type of activity.
#[derive(Debug)]
pub struct Type {
    /// Stable snake_case key; stored in the owner's choices and rules.
    pub key: &'static str,
    /// English, sentence case.
    pub label: &'static str,
    pub group: &'static str,
    /// The kind (run, walk, hike, cycle, swim, strength, training or other) that decides how the
    /// activity page behaves.
    pub kind: &'static str,
    /// Other ways people say it, Danish included, and Garmin's own short names; matched without
    /// case and accents, for the dialog's search and for the watch's own activity name.
    pub aliases: &'static [&'static str],
}

/// The groups of the catalogue, in the order the dialog lists them.
pub const GROUPS: &[(&str, &str)] = &[
    ("running", "Running"),
    ("cycling", "Cycling"),
    ("walking", "Walking and hiking"),
    ("gym", "Gym and fitness"),
    ("climbing", "Climbing"),
    ("racket", "Racket sports"),
    ("team", "Team sports"),
    ("swimming", "Swimming"),
    ("water", "Water sports"),
    ("diving", "Diving"),
    ("winter", "Winter sports"),
    ("combat", "Combat sports"),
    ("outdoor", "Outdoor and other sports"),
    ("motor", "Motor sports"),
    ("air", "Air sports"),
    ("wheelchair", "Wheelchair"),
    ("mind", "Mind and body"),
    ("games", "Games"),
    ("other", "Other"),
];

const fn t(
    key: &'static str,
    label: &'static str,
    group: &'static str,
    kind: &'static str,
    aliases: &'static [&'static str],
) -> Type {
    Type {
        key,
        label,
        group,
        kind,
        aliases,
    }
}

pub static TYPES: &[Type] = &[
    t(
        "running",
        "Running",
        "running",
        "run",
        &["løb", "jogging", "jog", "run", "run outdoor"],
    ),
    t(
        "trail_running",
        "Trail running",
        "running",
        "run",
        &["trail", "terrænløb", "trailløb", "trail run"],
    ),
    t(
        "track_running",
        "Track running",
        "running",
        "run",
        &["bane løb", "track run"],
    ),
    t(
        "indoor_track_running",
        "Indoor track running",
        "running",
        "run",
        &[],
    ),
    t(
        "treadmill_running",
        "Treadmill running",
        "running",
        "run",
        &["løbebånd", "treadmill", "run treadmill", "treadmill run"],
    ),
    t(
        "indoor_running",
        "Indoor running",
        "running",
        "run",
        &["run indoor", "indoor run"],
    ),
    t(
        "virtual_running",
        "Virtual running",
        "running",
        "run",
        &["zwift run"],
    ),
    t(
        "ultra_running",
        "Ultra running",
        "running",
        "run",
        &["ultra", "ultraløb"],
    ),
    t(
        "obstacle_racing",
        "Obstacle racing",
        "running",
        "run",
        &["spartan", "forhindringsløb", "obstacle course"],
    ),
    t(
        "running_with_dog",
        "Running with dog",
        "running",
        "run",
        &["canicross", "løb med hund"],
    ),
    t(
        "orienteering",
        "Orienteering",
        "running",
        "run",
        &["orienteringsløb", "o-løb"],
    ),
    t(
        "cycling",
        "Cycling",
        "cycling",
        "cycle",
        &["cykling", "cykeltur", "bike", "biking", "bike outdoor"],
    ),
    t(
        "road_cycling",
        "Road cycling",
        "cycling",
        "cycle",
        &["racercykel", "road bike", "landevej"],
    ),
    t(
        "mountain_biking",
        "Mountain biking",
        "cycling",
        "cycle",
        &["mtb", "mountainbike", "mountain bike", "bike mountain"],
    ),
    t(
        "gravel_cycling",
        "Gravel cycling",
        "cycling",
        "cycle",
        &["gravel", "grus"],
    ),
    t(
        "indoor_cycling",
        "Indoor cycling",
        "cycling",
        "cycle",
        &[
            "spinning",
            "spin",
            "spinning cykel",
            "motionscykel",
            "bike indoor",
            "indoor bike",
        ],
    ),
    t(
        "virtual_cycling",
        "Virtual cycling",
        "cycling",
        "cycle",
        &["zwift", "virtual ride"],
    ),
    t(
        "bike_commuting",
        "Bike commuting",
        "cycling",
        "cycle",
        &["cykel pendling", "commute", "til arbejde"],
    ),
    t(
        "bike_touring",
        "Bike touring",
        "cycling",
        "cycle",
        &["cykelferie", "touring"],
    ),
    t("cyclocross", "Cyclocross", "cycling", "cycle", &["cx"]),
    t("bmx", "BMX", "cycling", "cycle", &[]),
    t(
        "e_biking",
        "E-biking",
        "cycling",
        "cycle",
        &["elcykel", "e-bike", "e bike", "ebike", "el cykel"],
    ),
    t(
        "e_mountain_biking",
        "E-mountain biking",
        "cycling",
        "cycle",
        &[
            "e-mtb",
            "e mtb",
            "emtb",
            "el mountainbike",
            "ebike mountain",
        ],
    ),
    t(
        "handcycling",
        "Handcycling",
        "cycling",
        "cycle",
        &["håndcykel"],
    ),
    t(
        "indoor_handcycling",
        "Indoor handcycling",
        "cycling",
        "cycle",
        &[],
    ),
    t(
        "cycling_with_dog",
        "Cycling with dog",
        "cycling",
        "cycle",
        &["cykling med hund"],
    ),
    t(
        "walking",
        "Walking",
        "walking",
        "walk",
        &["gåtur", "gå tur", "walk", "spadsere", "spadseretur"],
    ),
    t(
        "indoor_walking",
        "Indoor walking",
        "walking",
        "walk",
        &["gå på løbebånd", "walk indoor", "indoor walk"],
    ),
    t(
        "walking_with_dog",
        "Walking with dog",
        "walking",
        "walk",
        &["hundetur", "gåtur med hund", "dog walk", "walk dog"],
    ),
    t(
        "nordic_walking",
        "Nordic walking",
        "walking",
        "walk",
        &["stavgang", "nordic"],
    ),
    t(
        "hiking",
        "Hiking",
        "walking",
        "hike",
        &["vandring", "vandretur", "hike", "trek", "trekking"],
    ),
    t(
        "hiking_with_dog",
        "Hiking with dog",
        "walking",
        "hike",
        &["vandring med hund", "hike dog"],
    ),
    t(
        "rucking",
        "Rucking",
        "walking",
        "walk",
        &["ruck", "vægtet gåtur"],
    ),
    t(
        "mountaineering",
        "Mountaineering",
        "walking",
        "other",
        &["bjergbestigning", "alpinisme"],
    ),
    t(
        "expedition",
        "Expedition",
        "walking",
        "other",
        &["ekspedition"],
    ),
    t(
        "adventure_race",
        "Adventure race",
        "walking",
        "other",
        &["eventyrløb", "adventure racing"],
    ),
    t(
        "strength",
        "Strength",
        "gym",
        "strength",
        &[
            "styrketræning",
            "weights",
            "weight training",
            "lifting",
            "gym",
            "vægte",
            "fitness",
        ],
    ),
    t(
        "cardio",
        "Cardio",
        "gym",
        "other",
        &["kondition", "konditionstræning"],
    ),
    t(
        "hiit",
        "HIIT",
        "gym",
        "other",
        &["interval", "højintens", "high intensity"],
    ),
    t(
        "cross_training",
        "Cross training",
        "gym",
        "other",
        &["crossfit", "cross fit", "funktionel træning"],
    ),
    t(
        "elliptical",
        "Elliptical",
        "gym",
        "other",
        &["crosstrainer", "cross trainer"],
    ),
    t(
        "stair_climbing",
        "Stair climbing",
        "gym",
        "other",
        &["trappemaskine", "stairmaster", "trapper", "stair stepper"],
    ),
    t(
        "floor_climbing",
        "Floor climbing",
        "gym",
        "other",
        &["etager", "floors"],
    ),
    t(
        "indoor_rowing",
        "Indoor rowing",
        "gym",
        "other",
        &[
            "romaskine",
            "rowing machine",
            "ergometer",
            "erg",
            "row indoor",
        ],
    ),
    t(
        "indoor_skiing",
        "Indoor skiing",
        "gym",
        "other",
        &["skimaskine", "ski erg", "skierg"],
    ),
    t(
        "jump_rope",
        "Jump rope",
        "gym",
        "other",
        &["sjipning", "sjippe", "reb", "skipping"],
    ),
    t("yoga", "Yoga", "gym", "other", &[]),
    t("pilates", "Pilates", "gym", "other", &[]),
    t(
        "mobility",
        "Mobility",
        "gym",
        "other",
        &["smidighed", "mobilitet"],
    ),
    t(
        "stretching",
        "Stretching",
        "gym",
        "other",
        &["udstrækning", "strækøvelser", "flexibility"],
    ),
    t("dance", "Dance", "gym", "other", &["dans", "danse"]),
    t(
        "gymnastics",
        "Gymnastics",
        "gym",
        "other",
        &["gymnastik", "turn"],
    ),
    t(
        "climbing",
        "Climbing",
        "climbing",
        "other",
        &[
            "klatring",
            "rock climbing",
            "klatre",
            "sport climbing",
            "climb",
        ],
    ),
    t(
        "indoor_climbing",
        "Indoor climbing",
        "climbing",
        "other",
        &["klatrehal", "klatrevæg", "climbing gym"],
    ),
    t(
        "bouldering",
        "Bouldering",
        "climbing",
        "other",
        &["buldring", "bouldre"],
    ),
    t(
        "padel",
        "Padel",
        "racket",
        "other",
        &["paddle", "paddle tennis", "padel tennis", "padeltennis"],
    ),
    t("tennis", "Tennis", "racket", "other", &[]),
    t("badminton", "Badminton", "racket", "other", &["fjerbold"]),
    t("squash", "Squash", "racket", "other", &[]),
    t(
        "table_tennis",
        "Table tennis",
        "racket",
        "other",
        &["bordtennis", "ping pong", "pingpong"],
    ),
    t("pickleball", "Pickleball", "racket", "other", &[]),
    t(
        "racquetball",
        "Racquetball",
        "racket",
        "other",
        &["racketball"],
    ),
    t("platform_tennis", "Platform tennis", "racket", "other", &[]),
    t(
        "beach_tennis",
        "Beach tennis",
        "racket",
        "other",
        &["strandtennis"],
    ),
    t(
        "football",
        "Football",
        "team",
        "other",
        &["fodbold", "soccer", "fodboldkamp", "soccer football"],
    ),
    t(
        "futsal",
        "Futsal",
        "team",
        "other",
        &["indendørs fodbold", "indoor football"],
    ),
    t(
        "handball",
        "Handball",
        "team",
        "other",
        &["håndbold", "handbold"],
    ),
    t(
        "basketball",
        "Basketball",
        "team",
        "other",
        &["basket", "basketbold"],
    ),
    t("volleyball", "Volleyball", "team", "other", &["volley"]),
    t(
        "beach_volleyball",
        "Beach volleyball",
        "team",
        "other",
        &["beachvolley", "strandvolley"],
    ),
    t(
        "floorball",
        "Floorball",
        "team",
        "other",
        &["unihockey", "floor ball"],
    ),
    t(
        "ice_hockey",
        "Ice hockey",
        "team",
        "other",
        &["ishockey", "hockey"],
    ),
    t(
        "field_hockey",
        "Field hockey",
        "team",
        "other",
        &["landhockey"],
    ),
    t("rugby", "Rugby", "team", "other", &[]),
    t(
        "american_football",
        "American football",
        "team",
        "other",
        &["amerikansk fodbold", "nfl"],
    ),
    t("baseball", "Baseball", "team", "other", &[]),
    t("softball", "Softball", "team", "other", &[]),
    t("cricket", "Cricket", "team", "other", &[]),
    t("lacrosse", "Lacrosse", "team", "other", &[]),
    t(
        "ultimate_disc",
        "Ultimate disc",
        "team",
        "other",
        &["ultimate", "ultimate frisbee", "frisbee"],
    ),
    t(
        "pool_swimming",
        "Pool swimming",
        "swimming",
        "swim",
        &["svømmehal", "banesvømning", "lap swimming", "pool swim"],
    ),
    t(
        "open_water_swimming",
        "Open water swimming",
        "swimming",
        "swim",
        &["åbent vand", "fjord svømning", "sø svømning", "open water"],
    ),
    t(
        "swimming",
        "Swimming",
        "swimming",
        "swim",
        &["svømning", "svømme", "svom", "svømmetur"],
    ),
    t(
        "water_polo",
        "Water polo",
        "swimming",
        "other",
        &["vandpolo"],
    ),
    t(
        "winter_bathing",
        "Winter bathing",
        "swimming",
        "other",
        &[
            "vinterbadning",
            "vinterbader",
            "cold plunge",
            "ice bath",
            "koldt bad",
            "isbad",
        ],
    ),
    t(
        "rowing",
        "Rowing",
        "water",
        "other",
        &["roning", "ro", "sculling"],
    ),
    t(
        "kayaking",
        "Kayaking",
        "water",
        "other",
        &["kajak", "kajakroning", "kayak"],
    ),
    t("paddling", "Paddling", "water", "other", &["pagaj"]),
    t(
        "stand_up_paddling",
        "Stand-up paddling",
        "water",
        "other",
        &["sup", "paddleboard", "paddle board", "stand up paddle"],
    ),
    t(
        "rafting",
        "Whitewater",
        "water",
        "other",
        &["rafting", "white water"],
    ),
    t(
        "sailing",
        "Sailing",
        "water",
        "other",
        &["sejlads", "sejlsport", "sejle", "sejltur"],
    ),
    t(
        "sailing_expedition",
        "Sailing expedition",
        "water",
        "other",
        &["sejlerferie", "sejlads ekspedition"],
    ),
    t(
        "surfing",
        "Surfing",
        "water",
        "other",
        &["surf", "bølgesurfing"],
    ),
    t(
        "windsurfing",
        "Windsurfing",
        "water",
        "other",
        &["windsurf", "brætsejlads"],
    ),
    t(
        "kitesurfing",
        "Kitesurfing",
        "water",
        "other",
        &["kite", "kitesurf", "kiteboarding"],
    ),
    t(
        "wakeboarding",
        "Wakeboarding",
        "water",
        "other",
        &["wakeboard", "wake"],
    ),
    t(
        "wakesurfing",
        "Wakesurfing",
        "water",
        "other",
        &["wakesurf"],
    ),
    t(
        "water_skiing",
        "Water skiing",
        "water",
        "other",
        &["vandski", "waterski"],
    ),
    t("tubing", "Tubing", "water", "other", &["ringo"]),
    t(
        "boating",
        "Boating",
        "water",
        "other",
        &["sejlbåd", "motorbåd", "båd", "bådtur"],
    ),
    t(
        "fishing",
        "Fishing",
        "water",
        "other",
        &["fiskeri", "fisketur", "lystfiskeri", "angling"],
    ),
    t(
        "snorkeling",
        "Snorkeling",
        "diving",
        "other",
        &["snorkling", "snorkel"],
    ),
    t(
        "scuba_diving",
        "Scuba diving",
        "diving",
        "other",
        &["dykning", "dykker", "scuba", "diving"],
    ),
    t(
        "freediving",
        "Freediving",
        "diving",
        "other",
        &["fridykning", "free diving", "apnea"],
    ),
    t(
        "cross_country_skiing",
        "Cross-country skiing",
        "winter",
        "other",
        &[
            "skiløb",
            "langrend",
            "xc skiing",
            "langrendsløb",
            "xc classic ski",
            "classic ski",
        ],
    ),
    t(
        "skate_skiing",
        "Skate skiing",
        "winter",
        "other",
        &["skøjteteknik", "skating ski", "xc skate ski"],
    ),
    t(
        "alpine_skiing",
        "Alpine skiing",
        "winter",
        "other",
        &[
            "alpint",
            "downhill",
            "ski",
            "skiing",
            "pisteski",
            "slalom",
            "ski alpine",
        ],
    ),
    t(
        "backcountry_skiing",
        "Backcountry skiing",
        "winter",
        "other",
        &["topski", "off piste", "offpiste", "skitour"],
    ),
    t(
        "snowboarding",
        "Snowboarding",
        "winter",
        "other",
        &["snowboard"],
    ),
    t(
        "backcountry_snowboarding",
        "Backcountry snowboarding",
        "winter",
        "other",
        &["splitboard", "off piste snowboard"],
    ),
    t(
        "ice_skating",
        "Ice skating",
        "winter",
        "other",
        &["skøjteløb", "skøjter", "skøjtetur", "skating", "skate ice"],
    ),
    t(
        "snowshoeing",
        "Snowshoeing",
        "winter",
        "other",
        &["snesko", "snesko tur"],
    ),
    t(
        "skijoring",
        "Skijoring",
        "winter",
        "other",
        &["ski med hund"],
    ),
    t(
        "sledding",
        "Sledding",
        "winter",
        "other",
        &["kælk", "kælkning", "slæde"],
    ),
    t(
        "boxing",
        "Boxing",
        "combat",
        "other",
        &["boksning", "bokse"],
    ),
    t(
        "mixed_martial_arts",
        "Mixed martial arts",
        "combat",
        "other",
        &["mma", "blandet kampsport"],
    ),
    t(
        "martial_arts",
        "Martial arts",
        "combat",
        "other",
        &["kampsport"],
    ),
    t("fencing", "Fencing", "combat", "other", &["fægtning"]),
    t("golf", "Golf", "outdoor", "other", &["golfrunde"]),
    t(
        "disc_golf",
        "Disc golf",
        "outdoor",
        "other",
        &["frisbeegolf", "frisbee golf", "discgolf"],
    ),
    t(
        "horse_riding",
        "Horse riding",
        "outdoor",
        "other",
        &["ridning", "equestrian", "hest", "horseback", "ridetur"],
    ),
    t(
        "inline_skating",
        "Inline skating",
        "outdoor",
        "other",
        &["inliner", "inlines", "rulleskøjter inline"],
    ),
    t(
        "skateboarding",
        "Skateboarding",
        "outdoor",
        "other",
        &["skate", "skateboard"],
    ),
    t(
        "archery",
        "Archery",
        "outdoor",
        "other",
        &["bueskydning", "bue"],
    ),
    t(
        "hunting",
        "Hunting",
        "outdoor",
        "other",
        &["jagt", "jagttur"],
    ),
    t(
        "gardening",
        "Gardening",
        "outdoor",
        "other",
        &["havearbejde", "have", "haven"],
    ),
    t(
        "motorcycling",
        "Motorcycling",
        "motor",
        "other",
        &["motorcykel", "motorcykeltur", "mc"],
    ),
    t("motocross", "Motocross", "motor", "other", &["crosser"]),
    t("atv", "ATV", "motor", "other", &["firehjuling", "quad"]),
    t(
        "overlanding",
        "Overlanding",
        "motor",
        "other",
        &["offroad", "off road"],
    ),
    t(
        "snowmobiling",
        "Snowmobiling",
        "motor",
        "other",
        &["snescooter"],
    ),
    t(
        "meditation",
        "Meditation",
        "mind",
        "other",
        &["meditere", "mindfulness"],
    ),
    t(
        "breathwork",
        "Breathwork",
        "mind",
        "other",
        &["åndedræt", "vejrtrækning", "breathing"],
    ),
    t(
        "triathlon",
        "Triathlon",
        "other",
        "other",
        &["tri", "ironman"],
    ),
    t("swimrun", "Swimrun", "other", "other", &["swim run"]),
    t(
        "multisport",
        "Multisport",
        "other",
        "other",
        &["multi sport", "duathlon"],
    ),
    t(
        "health_snapshot",
        "Health Snapshot",
        "other",
        "other",
        &["health snapshot"],
    ),
    t(
        "training",
        "Training",
        "other",
        "training",
        &["træning", "workout", "motion"],
    ),
    t("other", "Other", "other", "other", &["andet", "diverse"]),
    t(
        "cross_country_running",
        "Cross-country running",
        "running",
        "run",
        &["cross country", "xc running", "terrænløb xc"],
    ),
    t(
        "track_and_field",
        "Track and field",
        "running",
        "run",
        &["atletik", "athletics"],
    ),
    t(
        "hybrid_racing",
        "Hybrid racing",
        "running",
        "other",
        &["hyrox", "hybrid race"],
    ),
    t(
        "recumbent_cycling",
        "Recumbent cycling",
        "cycling",
        "cycle",
        &["ligecykel", "velomobile", "recumbent"],
    ),
    t(
        "downhill_biking",
        "Downhill biking",
        "cycling",
        "cycle",
        &["downhill mtb", "nedkørsel cykel", "downhill bike"],
    ),
    t(
        "race_walking",
        "Race walking",
        "walking",
        "walk",
        &["kapgang"],
    ),
    t(
        "geocaching",
        "Geocaching",
        "walking",
        "other",
        &["geocache", "skattejagt"],
    ),
    t(
        "core_training",
        "Core training",
        "gym",
        "other",
        &["core", "mavetræning", "kernetræning"],
    ),
    t(
        "functional_training",
        "Functional training",
        "gym",
        "other",
        &["funktionel styrketræning", "functional strength training"],
    ),
    t(
        "weightlifting",
        "Weightlifting",
        "gym",
        "other",
        &["vægtløftning", "olympic lifting", "powerlifting"],
    ),
    t(
        "calisthenics",
        "Calisthenics",
        "gym",
        "other",
        &["kropsvægt", "bodyweight"],
    ),
    t("aerobics", "Aerobics", "gym", "other", &["aerobic"]),
    t(
        "step_aerobics",
        "Step aerobics",
        "gym",
        "other",
        &["step", "steptræning", "step training"],
    ),
    t("boot_camp", "Boot camp", "gym", "other", &["bootcamp"]),
    t(
        "circuit_training",
        "Circuit training",
        "gym",
        "other",
        &["cirkeltræning", "cirkel"],
    ),
    t("barre", "Barre", "gym", "other", &[]),
    t(
        "trampoline",
        "Trampoline",
        "gym",
        "other",
        &["trampolin", "trampolinspring"],
    ),
    t(
        "physical_therapy",
        "Physical therapy",
        "gym",
        "other",
        &["fysioterapi", "genoptræning", "rehab"],
    ),
    t(
        "virtual_rowing",
        "Virtual rowing",
        "gym",
        "other",
        &["zwift row"],
    ),
    t("zumba", "Zumba", "gym", "other", &[]),
    t("ballet", "Ballet", "gym", "other", &["balletdans"]),
    t(
        "ballroom_dancing",
        "Ballroom dancing",
        "gym",
        "other",
        &["selskabsdans", "social dance", "socialdans"],
    ),
    t(
        "pole_dance",
        "Pole dance",
        "gym",
        "other",
        &["pole", "poledance", "pole fitness"],
    ),
    t(
        "beach_football",
        "Beach football",
        "team",
        "other",
        &["strandfodbold", "beach soccer"],
    ),
    t(
        "beach_handball",
        "Beach handball",
        "team",
        "other",
        &["strandhåndbold"],
    ),
    t(
        "australian_football",
        "Australian football",
        "team",
        "other",
        &["aussie rules", "australsk fodbold"],
    ),
    t(
        "gaelic_football",
        "Gaelic football",
        "team",
        "other",
        &["gælisk fodbold"],
    ),
    t("netball", "Netball", "team", "other", &[]),
    t("korfball", "Korfball", "team", "other", &[]),
    t(
        "roller_hockey",
        "Roller hockey",
        "team",
        "other",
        &["rullehockey", "inline hockey"],
    ),
    t("dodgeball", "Dodgeball", "team", "other", &["rundbold"]),
    t(
        "tug_of_war",
        "Tug of war",
        "team",
        "other",
        &["tovtrækning", "tovtrækkeri"],
    ),
    t(
        "water_aerobics",
        "Water aerobics",
        "swimming",
        "other",
        &[
            "vandgymnastik",
            "vandaerobic",
            "aqua aerobics",
            "water fitness",
            "aquafitness",
        ],
    ),
    t(
        "artistic_swimming",
        "Artistic swimming",
        "swimming",
        "other",
        &["synkronsvømning", "synchronized swimming"],
    ),
    t(
        "fin_swimming",
        "Fin swimming",
        "swimming",
        "other",
        &["finnesvømning", "monofin"],
    ),
    t(
        "canoeing",
        "Canoeing",
        "water",
        "other",
        &["kano", "kanosejlads", "canoe"],
    ),
    t(
        "dragon_boating",
        "Dragon boating",
        "water",
        "other",
        &["dragebåd", "dragon boat"],
    ),
    t(
        "jet_skiing",
        "Jet skiing",
        "water",
        "other",
        &["jetski", "jet ski", "vandscooter"],
    ),
    t("biathlon", "Biathlon", "winter", "other", &["skiskydning"]),
    t("curling", "Curling", "winter", "other", &[]),
    t(
        "roller_skiing",
        "Roller skiing",
        "winter",
        "other",
        &["rulleski", "roller ski"],
    ),
    t(
        "snowkiting",
        "Snowkiting",
        "winter",
        "other",
        &["snow kiting"],
    ),
    t(
        "kickboxing",
        "Kickboxing",
        "combat",
        "other",
        &["kickboksning", "kickboks"],
    ),
    t(
        "muay_thai",
        "Muay Thai",
        "combat",
        "other",
        &["thaiboksning", "thai boxing"],
    ),
    t("judo", "Judo", "combat", "other", &[]),
    t("karate", "Karate", "combat", "other", &[]),
    t(
        "taekwondo",
        "Taekwondo",
        "combat",
        "other",
        &["tae kwon do"],
    ),
    t(
        "jujitsu",
        "Jujitsu",
        "combat",
        "other",
        &["jiu jitsu", "ju jitsu", "bjj", "brazilian jiu jitsu"],
    ),
    t(
        "wrestling",
        "Wrestling",
        "combat",
        "other",
        &["brydning", "bryde"],
    ),
    t("kendo", "Kendo", "combat", "other", &[]),
    t(
        "roller_skating",
        "Roller skating",
        "outdoor",
        "other",
        &["rulleskøjter", "rulleskøjteløb", "quad skating"],
    ),
    t(
        "parkour",
        "Parkour",
        "outdoor",
        "other",
        &["freerunning", "free running"],
    ),
    t(
        "shooting",
        "Shooting",
        "outdoor",
        "other",
        &["skydning", "skydesport", "riffelskydning"],
    ),
    t("paintball", "Paintball", "outdoor", "other", &[]),
    t(
        "laser_tag",
        "Laser tag",
        "outdoor",
        "other",
        &["lasertag", "laser tag spil"],
    ),
    t(
        "petanque",
        "Petanque",
        "outdoor",
        "other",
        &["pétanque", "boule", "boules"],
    ),
    t("croquet", "Croquet", "outdoor", "other", &["kroket"]),
    t(
        "mini_golf",
        "Mini golf",
        "outdoor",
        "other",
        &["minigolf", "crazy golf"],
    ),
    t(
        "kick_scooter",
        "Kick scooter",
        "outdoor",
        "other",
        &["løbehjul", "sparkesykkel", "scooter"],
    ),
    t(
        "karting",
        "Karting",
        "motor",
        "other",
        &["gokart", "go kart", "go-kart"],
    ),
    t(
        "auto_racing",
        "Auto racing",
        "motor",
        "other",
        &["motorsport", "racerløb", "racing"],
    ),
    t(
        "flying",
        "Flying",
        "air",
        "other",
        &["flyvning", "flyve", "svæveflyvning", "sejlflyvning"],
    ),
    t(
        "paragliding",
        "Paragliding",
        "air",
        "other",
        &["paragliding", "skærmflyvning"],
    ),
    t(
        "hang_gliding",
        "Hang gliding",
        "air",
        "other",
        &["drageflyvning", "hanggliding"],
    ),
    t(
        "skydiving",
        "Skydiving",
        "air",
        "other",
        &["faldskærm", "faldskærmsudspring", "faldskærmsspring"],
    ),
    t(
        "wheelchair_walking",
        "Wheelchair walking",
        "wheelchair",
        "other",
        &["kørestol", "kørestol gang", "wheelchair"],
    ),
    t(
        "wheelchair_running",
        "Wheelchair running",
        "wheelchair",
        "other",
        &["kørestol løb", "racerkørestol"],
    ),
    t(
        "tai_chi",
        "Tai chi",
        "mind",
        "other",
        &["taichi", "tai-chi"],
    ),
    t(
        "bowling",
        "Bowling",
        "games",
        "other",
        &["bowle", "keglespil", "kegler", "kegle"],
    ),
    t(
        "billiards",
        "Billiards",
        "games",
        "other",
        &["billard", "snooker"],
    ),
    t("darts", "Darts", "games", "other", &["dart", "pilekast"]),
    t(
        "table_football",
        "Table football",
        "games",
        "other",
        &["bordfodbold", "foosball", "fodboldspil"],
    ),
    t("shuffleboard", "Shuffleboard", "games", "other", &[]),
    t("chess", "Chess", "games", "other", &["skak"]),
    t(
        "gaming",
        "Gaming",
        "games",
        "other",
        &["esport", "e-sport", "computerspil", "videospil"],
    ),
];

pub fn by_key(key: &str) -> Option<&'static Type> {
    TYPES.iter().find(|t| t.key == key)
}

// ---- names ---------------------------------------------------------------------------------------

/// A name as it is compared: lower case, no accents, letters and digits separated by single
/// spaces ("Håndbold" and "handbold", "E-Bike" and "e bike" match).
pub fn norm(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut gap = true;
    for c in text.chars().flat_map(char::to_lowercase) {
        let folded: &str = match c {
            'æ' => "ae",
            'ø' | 'ö' | 'ó' | 'ò' | 'ô' | 'õ' => "o",
            'å' | 'ä' | 'á' | 'à' | 'â' | 'ã' => "a",
            'é' | 'è' | 'ê' | 'ë' => "e",
            'í' | 'ì' | 'î' | 'ï' => "i",
            'ú' | 'ù' | 'û' | 'ü' => "u",
            'ý' | 'ÿ' => "y",
            'ñ' => "n",
            'ç' => "c",
            'š' => "s",
            'ž' => "z",
            'ß' => "ss",
            _ => "",
        };
        if !folded.is_empty() {
            out.push_str(folded);
            gap = false;
        } else if c.is_alphanumeric() {
            out.push(c);
            gap = false;
        } else if !gap {
            out.push(' ');
            gap = true;
        }
    }
    out.truncate(out.trim_end().len());
    out
}

/// The watch's name for an activity without a copy's number: "Bike(2)" is "Bike".
pub fn clean_name(raw: &str) -> String {
    let t = raw.trim();
    if let Some(open) = t.rfind('(') {
        let inner = &t[open + 1..];
        if let Some(digits) = inner.strip_suffix(')') {
            if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
                return t[..open].trim_end().to_owned();
            }
        }
    }
    t.to_owned()
}

/// A name as it is compared with the other services' names: [`norm`] without the spaces, so that
/// `WeightTraining`, `weight_training` and "Weight training" are one name.
pub fn compact(text: &str) -> String {
    norm(text).replace(' ', "")
}

/// Every key, label and alias of the catalogue, and the names the other services use ([`SERVICES`]),
/// compacted, to its type.
fn index() -> &'static HashMap<String, &'static Type> {
    static INDEX: OnceLock<HashMap<String, &'static Type>> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut m: HashMap<String, &'static Type> = HashMap::new();
        for ty in TYPES {
            // Aliases first so that a type's own key and label win a clash.
            for a in ty.aliases {
                m.entry(compact(a)).or_insert(ty);
            }
        }
        for (name, key) in SERVICES {
            if let Some(ty) = by_key(key) {
                m.entry(compact(name)).or_insert(ty);
            }
        }
        for ty in TYPES {
            m.insert(compact(ty.label), ty);
            m.insert(compact(ty.key), ty);
        }
        m
    })
}

/// The type a whole name stands for: the watch's own name for an activity ("Bike(2)", "Pool
/// Swim", "Padel"), a label, a key or an alias, without case and accents.
pub fn match_name(name: &str) -> Option<&'static Type> {
    let n = compact(&clean_name(name));
    if n.is_empty() {
        return None;
    }
    index().get(&n).copied()
}

/// The names Strava (SportType), Android Health Connect (ExerciseSessionRecord) and Apple
/// (HKWorkoutActivityType) use that are not already a label, key or alias, with the catalogue key
/// they stand for. Names only, taken from those services' public lists. They are compared compacted,
/// so `WeightTraining` and `weight_training` are the same name.
const SERVICES: &[(&str, &str)] = &[
    // Strava
    ("AlpineSki", "alpine_skiing"),
    ("BackcountrySki", "backcountry_skiing"),
    ("Crossfit", "cross_training"),
    ("EBikeRide", "e_biking"),
    ("EMountainBikeRide", "e_mountain_biking"),
    ("GravelRide", "gravel_cycling"),
    ("Handcycle", "handcycling"),
    ("HighIntensityIntervalTraining", "hiit"),
    ("Hike", "hiking"),
    ("IceSkate", "ice_skating"),
    ("InlineSkate", "inline_skating"),
    ("Kitesurf", "kitesurfing"),
    ("MountainBikeRide", "mountain_biking"),
    ("NordicSki", "cross_country_skiing"),
    ("Ride", "cycling"),
    ("RockClimbing", "climbing"),
    ("RollerSki", "roller_skiing"),
    ("Run", "running"),
    ("Sail", "sailing"),
    ("Snowboard", "snowboarding"),
    ("Snowshoe", "snowshoeing"),
    ("Soccer", "football"),
    ("StairStepper", "stair_climbing"),
    ("Swim", "swimming"),
    ("TrailRun", "trail_running"),
    ("Velomobile", "recumbent_cycling"),
    ("VirtualRide", "virtual_cycling"),
    ("VirtualRow", "virtual_rowing"),
    ("VirtualRun", "virtual_running"),
    ("Walk", "walking"),
    ("WeightTraining", "strength"),
    ("Wheelchair", "wheelchair_walking"),
    ("Windsurf", "windsurfing"),
    ("Workout", "training"),
    // Health Connect
    ("BIKING", "cycling"),
    ("BIKING_STATIONARY", "indoor_cycling"),
    ("BOOT_CAMP", "boot_camp"),
    ("DANCING", "dance"),
    ("EXERCISE_CLASS", "training"),
    ("FOOTBALL_AMERICAN", "american_football"),
    ("FOOTBALL_AUSTRALIAN", "australian_football"),
    ("FRISBEE_DISC", "ultimate_disc"),
    ("GUIDED_BREATHING", "breathwork"),
    ("HIGH_INTENSITY_INTERVAL_TRAINING", "hiit"),
    ("HIKING", "hiking"),
    ("ROCK_CLIMBING", "climbing"),
    ("ROWING_MACHINE", "indoor_rowing"),
    ("RUNNING", "running"),
    ("RUNNING_TREADMILL", "treadmill_running"),
    ("SKATING", "ice_skating"),
    ("SKIING", "alpine_skiing"),
    ("SOCCER", "football"),
    ("STAIR_CLIMBING_MACHINE", "stair_climbing"),
    ("STRENGTH_TRAINING", "strength"),
    ("SWIMMING_OPEN_WATER", "open_water_swimming"),
    ("SWIMMING_POOL", "pool_swimming"),
    ("WALKING", "walking"),
    ("WHEELCHAIR", "wheelchair_walking"),
    ("OTHER_WORKOUT", "other"),
    // Apple
    ("americanFootball", "american_football"),
    ("australianFootball", "australian_football"),
    ("coreTraining", "core_training"),
    ("crossTraining", "cross_training"),
    ("discSports", "ultimate_disc"),
    ("downhillSkiing", "alpine_skiing"),
    ("equestrianSports", "horse_riding"),
    ("fitnessGaming", "gaming"),
    ("flexibility", "stretching"),
    ("functionalStrengthTraining", "functional_training"),
    ("hockey", "ice_hockey"),
    ("mindAndBody", "meditation"),
    ("mixedCardio", "cardio"),
    ("paddleSports", "paddling"),
    ("skatingSports", "ice_skating"),
    ("snowSports", "alpine_skiing"),
    ("socialDance", "ballroom_dancing"),
    ("stairs", "stair_climbing"),
    ("stepTraining", "step_aerobics"),
    ("surfingSports", "surfing"),
    ("traditionalStrengthTraining", "strength"),
    ("underwaterDiving", "scuba_diving"),
    ("waterFitness", "water_aerobics"),
    ("wheelchairWalkPace", "wheelchair_walking"),
    ("wheelchairRunPace", "wheelchair_running"),
    ("swimBikeRun", "triathlon"),
    ("cardioDance", "dance"),
    ("cooldown", "stretching"),
];

/// Types whose key, label or aliases contain the text (normalised), best first: a whole name,
/// then a name that starts with it, then one that contains it. The dialog's search.
pub fn search(text: &str) -> Vec<&'static Type> {
    let q = norm(text);
    if q.is_empty() {
        return TYPES.iter().collect();
    }
    let mut hits: Vec<(u8, &'static Type)> = Vec::new();
    for ty in TYPES {
        let names = std::iter::once(ty.label.to_owned())
            .chain(std::iter::once(ty.key.replace('_', " ")))
            .chain(ty.aliases.iter().map(|a| (*a).to_owned()))
            .map(|n| norm(&n));
        let best = names
            .filter_map(|n| {
                if n == q {
                    Some(0)
                } else if n.starts_with(&q) {
                    Some(1)
                } else {
                    n.contains(&q).then_some(2)
                }
            })
            .min();
        if let Some(rank) = best {
            hits.push((rank, ty));
        }
    }
    hits.sort_by_key(|h| h.0);
    hits.into_iter().map(|h| h.1).collect()
}

// ---- what the watch says -----------------------------------------------------------------------

/// The names Connect uses for a few types, by their catalogue key. Everything else matches by its
/// own name (after `_v2` is dropped).
const ALIASES: &[(&str, &str)] = &[
    ("soccer", "football"),
    ("rock_climbing", "climbing"),
    ("horseback_riding", "horse_riding"),
    ("stand_up_paddleboarding", "stand_up_paddling"),
    ("indoor_cardio", "cardio"),
    ("fitness_equipment", "cardio"),
    ("strength_training", "strength"),
    ("lap_swimming", "pool_swimming"),
    ("road_biking", "road_cycling"),
    ("virtual_ride", "virtual_cycling"),
    ("casual_walking", "walking"),
    ("speed_walking", "walking"),
    ("generic", "other"),
    ("transition", "other"),
];

fn by_connect_name(name: &str) -> Option<&'static Type> {
    let n = name.trim().to_ascii_lowercase().replace([' ', '-'], "_");
    let n = n.strip_suffix("_v2").unwrap_or(&n);
    if let Some((_, to)) = ALIASES.iter().find(|(from, _)| *from == n) {
        return by_key(to);
    }
    by_key(n)
}

/// What a sub sport says about the type, with the sport it needs (`None` = any sport).
fn by_sub(sport: Option<&str>, sub: &str) -> Option<&'static Type> {
    let on = |s: &str| sport == Some(s);
    let key = match sub {
        "treadmill" if on("running") => "treadmill_running",
        "treadmill" if on("walking") => "indoor_walking",
        "trail" if on("running") => "trail_running",
        "track" if on("running") => "track_running",
        "indoor_running" => "indoor_running",
        "road" if on("cycling") => "road_cycling",
        "mountain" if on("cycling") => "mountain_biking",
        "gravel_cycling" => "gravel_cycling",
        "indoor_cycling" | "spin" => "indoor_cycling",
        "virtual_activity" if on("cycling") => "virtual_cycling",
        "indoor_walking" => "indoor_walking",
        "lap_swimming" => "pool_swimming",
        "open_water" => "open_water_swimming",
        "strength_training" => "strength",
        "yoga" => "yoga",
        "pilates" => "pilates",
        "flexibility_training" => "stretching",
        "cardio_training" => "cardio",
        "elliptical" => "elliptical",
        "stair_climbing" => "stair_climbing",
        "indoor_rowing" => "indoor_rowing",
        _ => return None,
    };
    by_key(key)
}

/// The type the watch's own sport and sub sport stand for. The code is turned into a name by the
/// committed tables first, then the stored names are tried (a Connect type key such as `padel`
/// arrives as a bare name). `None` when neither says anything Nimrag has a type for. A sub sport
/// wins where it says more (trail, treadmill, yoga). The generic sport gives `other`.
pub fn from_watch(
    sport: Option<i64>,
    sport_name: Option<&str>,
    sub_sport: Option<i64>,
    sub_sport_name: Option<&str>,
) -> Option<&'static Type> {
    let sport_n = sport
        .and_then(sport_name_of)
        .or(sport_name.filter(|n| !n.is_empty()));
    let sub_n = sub_sport
        .and_then(sub_sport_name_of)
        .or(sub_sport_name.filter(|n| !n.is_empty()));
    let sport_key = sport_n.map(|n| n.trim().to_ascii_lowercase());
    let sport_key = sport_key
        .as_deref()
        .map(|n| n.strip_suffix("_v2").unwrap_or(n));
    if let Some(ty) = sub_n.and_then(|s| by_sub(sport_key, s)) {
        return Some(ty);
    }
    sport_key.and_then(by_connect_name)
}

// ---- the effective type ---------------------------------------------------------------------------

/// Where an activity's type comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum TypeFrom {
    /// The owner chose it for this activity.
    You,
    /// The owner named the watch activity it was recorded as.
    Rule,
    /// The watch's own sport says it.
    Watch,
    /// The watch's own name for the activity says it (or Nimrag shows that name as the title).
    Name,
    /// Nobody Nimrag knows says anything.
    Unknown,
}

/// The type an activity has now, and everything the API says about it.
#[derive(Debug, Clone)]
pub struct Effective {
    pub key: &'static str,
    pub label: String,
    pub group: &'static str,
    /// The kind that decides how the activity page behaves (the effective one).
    pub kind: &'static str,
    pub from: TypeFrom,
}

fn humanise(name: &str) -> String {
    let s = name.replace('_', " ");
    let s = s.trim();
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| {
        f.to_uppercase().collect::<String>() + c.as_str()
    })
}

/// What an activity row says about its type: the watch's code and the watch's own name for it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Code<'a> {
    /// `COALESCE(activity_key, sha256)`: what choices are keyed by.
    pub ident: &'a str,
    pub sport: Option<i64>,
    pub sport_name: Option<&'a str>,
    pub sub: Option<i64>,
    pub sub_name: Option<&'a str>,
    pub watch_name: Option<&'a str>,
}

/// The key of a rule: sport and sub sport (`-1` for none) and the normalised watch name (`""`
/// for none).
fn rule_key(sport: Option<i64>, sub: Option<i64>, watch_name: Option<&str>) -> (i64, i64, String) {
    (
        sport.unwrap_or(-1),
        sub.unwrap_or(-1),
        watch_name.map(|n| norm(&clean_name(n))).unwrap_or_default(),
    )
}

impl Code<'_> {
    /// The watch's name for the activity, without a copy's number; `None` when it has none.
    pub fn name(&self) -> Option<String> {
        self.watch_name
            .map(clean_name)
            .filter(|n| !norm(n).is_empty())
    }

    /// A rule for "every activity recorded as this on the watch" makes sense unless the watch
    /// gave nothing to tell them by: a generic or missing sport and no name (or a name that only
    /// says "other").
    pub fn rule_possible(&self) -> bool {
        let generic = matches!(self.sport, None | Some(0));
        let says_other = match self.name() {
            None => true,
            Some(n) => match_name(&n).is_some_and(|t| t.key == "other"),
        };
        !(generic && says_other)
    }
}

/// The owner's choices and rules, loaded once per request ([`Ctx::types`]).
#[derive(Debug, Default)]
pub struct TypeChoices {
    /// Activity ident to type.
    choices: HashMap<String, &'static Type>,
    /// [`rule_key`] to type.
    rules: HashMap<(i64, i64, String), &'static Type>,
}

impl TypeChoices {
    pub async fn load(ctx: &Ctx) -> Res<Self> {
        let choices: Vec<(String, String)> = sqlx::query_as(
            "SELECT activity_ident, type_key FROM activity_type_choices WHERE user_id = ?",
        )
        .bind(ctx.uid)
        .fetch_all(&ctx.pool)
        .await?;
        let rules: Vec<(i64, i64, String, String)> = sqlx::query_as(
            "SELECT sport, sub_sport, watch_name, type_key FROM activity_type_rules WHERE user_id = ?",
        )
        .bind(ctx.uid)
        .fetch_all(&ctx.pool)
        .await?;
        // A key this build does not know (a newer server's) is ignored: the watch's type shows.
        Ok(Self {
            choices: choices
                .into_iter()
                .filter_map(|(i, k)| by_key(&k).map(|t| (i, t)))
                .collect(),
            rules: rules
                .into_iter()
                .filter_map(|(s, b, n, k)| by_key(&k).map(|t| ((s, b, norm(&n)), t)))
                .collect(),
        })
    }

    /// The effective type of one activity, in this order: the owner's choice for it, the owner's
    /// rule for what the watch recorded it as, a watch code Nimrag names (the watch's own name may
    /// refine it within the same kind), the watch's own name, nothing.
    pub fn resolve(&self, c: &Code) -> Effective {
        let owned = |ty: &'static Type, from| Effective {
            key: ty.key,
            label: ty.label.to_owned(),
            group: ty.group,
            kind: ty.kind,
            from,
        };
        if let Some(ty) = self.choices.get(c.ident) {
            return owned(ty, TypeFrom::You);
        }
        if let Some(ty) = self.rules.get(&rule_key(c.sport, c.sub, c.watch_name)) {
            return owned(ty, TypeFrom::Rule);
        }
        // What kind_of said before the catalogue existed stays the kind of what the watch says.
        let kind = kind_of(c.sport, c.sub);
        let named = c.name();
        let by_name = named.as_deref().and_then(match_name);
        let base =
            from_watch(c.sport, c.sport_name, c.sub, c.sub_name).filter(|t| t.key != "other");
        if let Some(base) = base {
            let ty = by_name
                .filter(|n| n.kind == kind && n.key != "other")
                .unwrap_or(base);
            return Effective {
                kind,
                ..owned(ty, TypeFrom::Watch)
            };
        }
        match (named, by_name) {
            (Some(_), Some(ty)) if ty.key != "other" => owned(ty, TypeFrom::Name),
            (Some(n), _) => Effective {
                key: "other",
                label: n,
                group: "other",
                kind,
                from: TypeFrom::Name,
            },
            (None, _) => Effective {
                key: "other",
                label: c
                    .sport_name
                    .filter(|n| !n.is_empty() && *n != "generic")
                    .map_or_else(|| "Other".to_owned(), humanise),
                group: "other",
                kind,
                from: TypeFrom::Unknown,
            },
        }
    }
}

// ---- GET /api/activity-types ------------------------------------------------------------------------

#[derive(Debug, Serialize, Deserialize, TS)]
pub struct ActivityTypeInfo {
    pub key: String,
    pub label: String,
    pub group: String,
    pub kind: String,
    /// Other names for the search (Danish ones, Garmin's short names).
    pub aliases: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, TS)]
pub struct ActivityTypeGroup {
    pub key: String,
    pub label: String,
}

#[derive(Debug, Serialize, Deserialize, TS)]
pub struct ActivityTypesResponse {
    pub groups: Vec<ActivityTypeGroup>,
    pub types: Vec<ActivityTypeInfo>,
    /// The type keys the user has activities of, the most used first.
    pub used: Vec<String>,
}

/// An owned row of the activity columns the type is made from.
pub struct Coded {
    pub ident: String,
    pub sport: Option<i64>,
    pub sport_name: Option<String>,
    pub sub: Option<i64>,
    pub sub_name: Option<String>,
    pub watch_name: Option<String>,
}

impl Coded {
    pub fn code(&self) -> Code<'_> {
        Code {
            ident: &self.ident,
            sport: self.sport,
            sport_name: self.sport_name.as_deref(),
            sub: self.sub,
            sub_name: self.sub_name.as_deref(),
            watch_name: self.watch_name.as_deref(),
        }
    }

    pub fn rule_possible(&self) -> bool {
        self.code().rule_possible()
    }

    pub fn effective(&self, types: &TypeChoices) -> Effective {
        types.resolve(&self.code())
    }
}

type CodedRow = (
    String,
    Option<i64>,
    Option<String>,
    Option<i64>,
    Option<String>,
    Option<String>,
);

/// The columns of [`Coded`] of `activities_current a`, for a `SELECT`.
pub const CODED_COLS: &str =
    "COALESCE(a.activity_key, a.sha256), a.sport, a.sport_name, a.sub_sport, a.sub_sport_name, a.watch_name";

impl From<CodedRow> for Coded {
    fn from(r: CodedRow) -> Self {
        Self {
            ident: r.0,
            sport: r.1,
            sport_name: r.2,
            sub: r.3,
            sub_name: r.4,
            watch_name: r.5,
        }
    }
}

/// How many activities of each type key the user has, most first (ties by key).
pub async fn used_keys(ctx: &Ctx) -> Res<Vec<String>> {
    let rows: Vec<CodedRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {CODED_COLS} FROM activities_current a WHERE a.user_id = ? AND a.start_ts IS NOT NULL"
    )))
    .bind(ctx.uid)
    .fetch_all(&ctx.pool)
    .await?;
    let types = ctx.types().await?;
    let mut counts: HashMap<&'static str, u32> = HashMap::new();
    for r in rows {
        *counts
            .entry(Coded::from(r).effective(types).key)
            .or_default() += 1;
    }
    let mut used: Vec<(&'static str, u32)> = counts.into_iter().collect();
    used.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    Ok(used.into_iter().map(|(k, _)| k.to_owned()).collect())
}

async fn catalogue(
    user: DataUser,
    State(state): State<AppState>,
) -> Res<Json<ActivityTypesResponse>> {
    let ctx = Ctx::new(&state, user.id).await?;
    Ok(Json(ActivityTypesResponse {
        groups: GROUPS
            .iter()
            .map(|(k, l)| ActivityTypeGroup {
                key: (*k).to_owned(),
                label: (*l).to_owned(),
            })
            .collect(),
        types: TYPES
            .iter()
            .map(|t| ActivityTypeInfo {
                key: t.key.to_owned(),
                label: t.label.to_owned(),
                group: t.group.to_owned(),
                kind: t.kind.to_owned(),
                aliases: t.aliases.iter().map(|a| (*a).to_owned()).collect(),
            })
            .collect(),
        used: used_keys(&ctx).await?,
    }))
}

// ---- PATCH /api/activities/{id}/type -----------------------------------------------------------------

/// Set or clear the type of one activity, or of every activity recorded as the same thing on the
/// watch.
#[derive(Debug, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct ActivityTypePatch {
    /// A type key, or `null` to go back to what the watch says.
    #[serde(rename = "type")]
    #[ts(rename = "type")]
    pub type_key: Option<String>,
    /// Apply it to everything recorded like this one (same sport, sub sport and watch name: a
    /// rule) instead of to this activity alone. With `type: null` it also removes the rule.
    #[serde(default)]
    pub same_watch_activity: bool,
}

/// The type fields of one activity after a change.
#[derive(Debug, Serialize, Deserialize, TS)]
pub struct ActivityTypeResponse {
    pub id: String,
    pub kind: String,
    pub type_key: String,
    pub type_label: String,
    pub type_group: String,
    pub type_from: TypeFrom,
    /// The watch's own name for the activity, without a copy's number.
    pub type_watch_name: Option<String>,
    /// True when the owner may name everything recorded like this activity at once.
    pub type_same_watch_ok: bool,
}

/// The identity and watch code of one of the user's activities (someone else's is a 404).
pub async fn coded_of(ctx: &Ctx, id: &str) -> Res<Coded> {
    if !super::activities::valid_id(id) {
        return Err(ApiError::not_found("no such activity"));
    }
    let row: Option<CodedRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {CODED_COLS} FROM activities a
         JOIN file_owners o ON o.sha256 = a.sha256 AND o.user_id = ? WHERE a.sha256 = ?"
    )))
    .bind(ctx.uid)
    .bind(id)
    .fetch_optional(&ctx.pool)
    .await?;
    row.map(Coded::from)
        .ok_or_else(|| ApiError::not_found("no such activity"))
}

async fn change(
    user: DataUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    ApiJson(body): ApiJson<ActivityTypePatch>,
) -> Res<Json<ActivityTypeResponse>> {
    let ctx = Ctx::new(&state, user.id).await?;
    let code = coded_of(&ctx, &id).await?;
    let chosen = match body.type_key.as_deref() {
        Some(k) => Some(by_key(k).ok_or_else(|| ApiError::bad_request("unknown activity type"))?),
        None => None,
    };
    if chosen.is_some() && body.same_watch_activity && !code.rule_possible() {
        return Err(ApiError::bad_request(
            "the watch sent no profile or name to tell this activity by; change this activity alone",
        ));
    }
    let (sport, sub, name) = {
        let k = rule_key(code.sport, code.sub, code.watch_name.as_deref());
        // The rule keeps the name as the watch wrote it (copy number off), for the checkbox text.
        (k.0, k.1, code.code().name().unwrap_or_default())
    };
    let mut tx = state.pool.begin().await.map_err(anyhow::Error::from)?;
    // A rule must show on this activity too: its own choice would hide it.
    if chosen.is_none() || body.same_watch_activity {
        sqlx::query("DELETE FROM activity_type_choices WHERE user_id = ? AND activity_ident = ?")
            .bind(ctx.uid)
            .bind(&code.ident)
            .execute(&mut *tx)
            .await?;
    }
    match (chosen, body.same_watch_activity) {
        (Some(ty), false) => {
            sqlx::query(
                "INSERT INTO activity_type_choices (user_id, activity_ident, type_key, updated_at)
                 VALUES (?, ?, ?, ?)
                 ON CONFLICT (user_id, activity_ident) DO UPDATE SET type_key = excluded.type_key,
                                                                    updated_at = excluded.updated_at",
            )
            .bind(ctx.uid)
            .bind(&code.ident)
            .bind(ty.key)
            .bind(ctx.now)
            .execute(&mut *tx)
            .await?;
        }
        (Some(ty), true) => {
            sqlx::query(
                "INSERT INTO activity_type_rules (user_id, sport, sub_sport, watch_name, type_key, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?)
                 ON CONFLICT (user_id, sport, sub_sport, watch_name) DO UPDATE
                   SET type_key = excluded.type_key, updated_at = excluded.updated_at",
            )
            .bind(ctx.uid)
            .bind(sport)
            .bind(sub)
            .bind(&name)
            .bind(ty.key)
            .bind(ctx.now)
            .execute(&mut *tx)
            .await?;
        }
        (None, true) => {
            // Rules are matched without case, so every spelling of the name goes.
            let rules: Vec<(String,)> = sqlx::query_as(
                "SELECT watch_name FROM activity_type_rules
                 WHERE user_id = ? AND sport = ? AND sub_sport = ?",
            )
            .bind(ctx.uid)
            .bind(sport)
            .bind(sub)
            .fetch_all(&mut *tx)
            .await?;
            for (stored,) in rules {
                if norm(&stored) == norm(&name) {
                    sqlx::query(
                        "DELETE FROM activity_type_rules
                         WHERE user_id = ? AND sport = ? AND sub_sport = ? AND watch_name = ?",
                    )
                    .bind(ctx.uid)
                    .bind(sport)
                    .bind(sub)
                    .bind(stored)
                    .execute(&mut *tx)
                    .await?;
                }
            }
        }
        (None, false) => {}
    }
    tx.commit().await.map_err(anyhow::Error::from)?;
    // Read it back through the same code every reader uses (a fresh load: the request's copy is old).
    let fresh = TypeChoices::load(&ctx).await?;
    let e = code.effective(&fresh);
    Ok(Json(ActivityTypeResponse {
        id,
        kind: e.kind.to_owned(),
        type_key: e.key.to_owned(),
        type_label: e.label,
        type_group: e.group.to_owned(),
        type_from: e.from,
        type_watch_name: code.code().name(),
        type_same_watch_ok: code.rule_possible(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connect::rows::{sport_code, sub_sport_code};

    fn watch(sport: &str, sub: &str) -> Code<'static> {
        Code {
            ident: "x",
            sport: sport_code(sport),
            sub: sub_sport_code(sub),
            ..Code::default()
        }
    }

    fn named(c: Code<'static>, name: &'static str) -> Code<'static> {
        Code {
            watch_name: Some(name),
            ..c
        }
    }

    #[test]
    fn keys_are_unique_snake_case_and_in_known_groups_and_kinds() {
        let mut seen = std::collections::HashSet::new();
        for ty in TYPES {
            assert!(seen.insert(ty.key), "duplicate {}", ty.key);
            assert!(
                !ty.key.is_empty() && ty.key.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'),
                "{}",
                ty.key
            );
            assert!(GROUPS.iter().any(|(g, _)| *g == ty.group), "{}", ty.key);
            assert!(
                crate::web_api::activities::KINDS.contains(&ty.kind),
                "{}",
                ty.key
            );
            assert!(!ty.label.is_empty());
        }
        // Every group has a type (so a glyph and a colour have something to draw), and the
        // Connect aliases only point at catalogue keys.
        for (g, _) in GROUPS {
            assert!(TYPES.iter().any(|t| t.group == *g), "{g}");
        }
        for (_, to) in ALIASES {
            assert!(by_key(to).is_some(), "{to}");
        }
        assert!(TYPES.len() >= 200, "{}", TYPES.len());
    }

    #[test]
    fn the_kinds_follow_the_groups_as_the_spec_says() {
        let kind = |k: &str| by_key(k).unwrap().kind;
        for ty in TYPES.iter().filter(|t| t.group == "running") {
            // Hybrid racing (strength stations between runs) is not a run.
            let want = if ty.key == "hybrid_racing" {
                "other"
            } else {
                "run"
            };
            assert_eq!(ty.kind, want, "{}", ty.key);
        }
        for ty in TYPES.iter().filter(|t| t.group == "cycling") {
            assert_eq!(ty.kind, "cycle", "{}", ty.key);
        }
        for k in [
            "walking",
            "indoor_walking",
            "walking_with_dog",
            "nordic_walking",
            "rucking",
        ] {
            assert_eq!(kind(k), "walk", "{k}");
        }
        assert_eq!(kind("race_walking"), "walk");
        assert_eq!(kind("cross_country_running"), "run");
        assert_eq!(kind("track_and_field"), "run");
        for k in [
            "wheelchair_walking",
            "wheelchair_running",
            "geocaching",
            "e_biking",
        ] {
            let want = if k == "e_biking" { "cycle" } else { "other" };
            assert_eq!(kind(k), want, "{k}");
        }
        for k in ["hiking", "hiking_with_dog"] {
            assert_eq!(kind(k), "hike", "{k}");
        }
        for k in ["pool_swimming", "open_water_swimming", "swimming"] {
            assert_eq!(kind(k), "swim", "{k}");
        }
        assert_eq!(kind("strength"), "strength");
        assert_eq!(kind("training"), "training");
        for ty in TYPES {
            if !matches!(ty.group, "running" | "cycling") {
                let special = [
                    "walking",
                    "indoor_walking",
                    "walking_with_dog",
                    "nordic_walking",
                    "rucking",
                    "race_walking",
                    "hiking",
                    "hiking_with_dog",
                    "pool_swimming",
                    "open_water_swimming",
                    "swimming",
                    "strength",
                    "training",
                ];
                assert!(
                    special.contains(&ty.key) || ty.kind == "other",
                    "{}",
                    ty.key
                );
            }
        }
    }

    #[test]
    fn every_alias_points_to_one_type_and_the_search_finds_it() {
        let mut owner: HashMap<String, &str> = HashMap::new();
        for ty in TYPES {
            let mut names = vec![ty.label.to_owned(), ty.key.replace('_', " ")];
            names.extend(ty.aliases.iter().map(|a| (*a).to_owned()));
            for n in names {
                let n = compact(&n);
                assert!(!n.is_empty(), "{}", ty.key);
                if let Some(other) = owner.insert(n.clone(), ty.key) {
                    assert_eq!(other, ty.key, "{n:?} names {other} and {}", ty.key);
                }
            }
        }
        let first = |q: &str| search(q).first().map(|t| t.key);
        assert_eq!(first("padel"), Some("padel"));
        assert_eq!(first("paddle"), Some("padel"));
        assert_eq!(first("Fodbold"), Some("football"));
        assert_eq!(first("handbold"), Some("handball"));
        assert_eq!(first("håndbold"), Some("handball"));
        assert_eq!(first("SUP"), Some("stand_up_paddling"));
        assert_eq!(first("vinterbadning"), Some("winter_bathing"));
        assert_eq!(first("styrketræning"), Some("strength"));
        assert!(search("zzzz").is_empty());
    }

    /// Every Strava `SportType` and every Health Connect exercise type (written out here) is
    /// recognised, by the name as the service writes it.
    #[test]
    fn every_strava_and_health_connect_name_resolves() {
        let strava = [
            "AlpineSki",
            "BackcountrySki",
            "Badminton",
            "Canoeing",
            "Crossfit",
            "EBikeRide",
            "Elliptical",
            "EMountainBikeRide",
            "Golf",
            "GravelRide",
            "Handcycle",
            "HighIntensityIntervalTraining",
            "Hike",
            "IceSkate",
            "InlineSkate",
            "Kayaking",
            "Kitesurf",
            "MountainBikeRide",
            "NordicSki",
            "Pickleball",
            "Pilates",
            "Racquetball",
            "Ride",
            "RockClimbing",
            "RollerSki",
            "Rowing",
            "Run",
            "Sail",
            "Skateboard",
            "Snowboard",
            "Snowshoe",
            "Soccer",
            "Squash",
            "StairStepper",
            "StandUpPaddling",
            "Surfing",
            "Swim",
            "TableTennis",
            "Tennis",
            "TrailRun",
            "Velomobile",
            "VirtualRide",
            "VirtualRow",
            "VirtualRun",
            "Walk",
            "WeightTraining",
            "Wheelchair",
            "Windsurf",
            "Workout",
            "Yoga",
            "HybridRacing",
            "PhysicalTherapy",
        ];
        let health_connect = [
            "BADMINTON",
            "BASEBALL",
            "BASKETBALL",
            "BIKING",
            "BIKING_STATIONARY",
            "BOOT_CAMP",
            "BOXING",
            "CALISTHENICS",
            "CRICKET",
            "DANCING",
            "ELLIPTICAL",
            "EXERCISE_CLASS",
            "FENCING",
            "FOOTBALL_AMERICAN",
            "FOOTBALL_AUSTRALIAN",
            "FRISBEE_DISC",
            "GOLF",
            "GUIDED_BREATHING",
            "GYMNASTICS",
            "HANDBALL",
            "HIGH_INTENSITY_INTERVAL_TRAINING",
            "HIKING",
            "ICE_HOCKEY",
            "ICE_SKATING",
            "MARTIAL_ARTS",
            "PADDLING",
            "PARAGLIDING",
            "PILATES",
            "RACQUETBALL",
            "ROCK_CLIMBING",
            "ROLLER_HOCKEY",
            "ROWING",
            "ROWING_MACHINE",
            "RUGBY",
            "RUNNING",
            "RUNNING_TREADMILL",
            "SAILING",
            "SCUBA_DIVING",
            "SKATING",
            "SKIING",
            "SNOWBOARDING",
            "SNOWSHOEING",
            "SOCCER",
            "SOFTBALL",
            "SQUASH",
            "STAIR_CLIMBING",
            "STAIR_CLIMBING_MACHINE",
            "STRENGTH_TRAINING",
            "STRETCHING",
            "SURFING",
            "SWIMMING_OPEN_WATER",
            "SWIMMING_POOL",
            "TABLE_TENNIS",
            "TENNIS",
            "VOLLEYBALL",
            "WALKING",
            "WATER_POLO",
            "WEIGHTLIFTING",
            "WHEELCHAIR",
            "YOGA",
            "OTHER_WORKOUT",
        ];
        for n in strava.iter().chain(&health_connect) {
            assert!(match_name(n).is_some(), "{n}");
        }
        let key = |n: &str| match_name(n).unwrap().key;
        assert_eq!(key("Workout"), "training");
        assert_eq!(key("Crossfit"), "cross_training");
        assert_eq!(key("Velomobile"), "recumbent_cycling");
        assert_eq!(key("spinning"), "indoor_cycling");
        assert_eq!(key("Hyrox"), "hybrid_racing");
        assert_eq!(key("traditionalStrengthTraining"), "strength");
        assert_eq!(key("mindAndBody"), "meditation");
        assert_eq!(key("EBikeRide"), "e_biking");
        assert_eq!(key("Pool Swim"), "pool_swimming");
        assert_eq!(key("Soccer/Football"), "football");
    }

    #[test]
    fn every_type_has_a_group_the_web_can_draw() {
        // The glyph and the colour are chosen by group; a type of an unknown group would have none.
        let groups: Vec<&str> = GROUPS.iter().map(|g| g.0).collect();
        for ty in TYPES {
            assert!(groups.contains(&ty.group), "{}", ty.key);
        }
        assert_eq!(groups.len(), 19);
    }

    /// Every sport and sub sport the old `kind_of` knew keeps its kind: the effective kind of what
    /// the watch says is `kind_of` itself.
    #[test]
    fn the_kind_of_what_the_watch_says_is_unchanged() {
        let none = TypeChoices::default();
        let mut codes: Vec<Option<i64>> = vec![None];
        codes.extend((0..100).map(Some));
        for &s in &codes {
            for &b in &codes {
                let e = none.resolve(&Code {
                    ident: "x",
                    sport: s,
                    sub: b,
                    ..Code::default()
                });
                assert_eq!(e.kind, kind_of(s, b), "{s:?} {b:?}");
            }
        }
        for (s, b, kind) in [
            (1, 0, "run"),
            (2, 0, "cycle"),
            (5, 0, "swim"),
            (10, 20, "strength"),
            (4, 20, "strength"),
            (10, 0, "training"),
            (11, 0, "walk"),
            (17, 0, "hike"),
        ] {
            let e = none.resolve(&Code {
                ident: "x",
                sport: Some(s),
                sub: Some(b),
                ..Code::default()
            });
            assert_eq!(e.kind, kind);
            assert_eq!(e.from, TypeFrom::Watch);
        }
    }

    #[test]
    fn a_code_is_named_by_the_committed_tables_and_then_by_name() {
        let key = |s: &str, b: &str| {
            from_watch(sport_code(s), None, sub_sport_code(b), None).map(|t| t.key)
        };
        assert_eq!(key("running", "generic"), Some("running"));
        assert_eq!(key("running", "trail"), Some("trail_running"));
        assert_eq!(key("running", "treadmill"), Some("treadmill_running"));
        assert_eq!(key("cycling", "road"), Some("road_cycling"));
        assert_eq!(key("cycling", "indoor_cycling"), Some("indoor_cycling"));
        assert_eq!(key("training", "yoga"), Some("yoga"));
        assert_eq!(key("training", "strength_training"), Some("strength"));
        assert_eq!(key("fitness_equipment", "elliptical"), Some("elliptical"));
        assert_eq!(key("swimming", "lap_swimming"), Some("pool_swimming"));
        assert_eq!(key("swimming", "open_water"), Some("open_water_swimming"));
        assert_eq!(key("tennis", "generic"), Some("tennis"));
        assert_eq!(key("generic", "generic"), Some("other"));
        let by = |s: &str| from_watch(None, Some(s), None, None).map(|t| t.key);
        assert_eq!(by("padel"), Some("padel"));
        assert_eq!(by("tennis_v2"), Some("tennis"));
        assert_eq!(by("rock_climbing"), Some("climbing"));
        assert_eq!(by("no_such_sport"), None);
        assert!(from_watch(Some(200), None, Some(0), None).is_none());
        assert!(from_watch(None, None, None, None).is_none());
        // Every sport of the committed table has a type.
        for code in 0..100 {
            if let Some(name) = sport_name_of(code) {
                assert!(from_watch(Some(code), None, None, None).is_some(), "{name}");
            }
        }
    }

    #[test]
    fn the_watch_names_in_the_owners_files_get_their_types() {
        let none = TypeChoices::default();
        let r = |sport: Option<i64>, name: &'static str| {
            let e = none.resolve(&Code {
                ident: "x",
                sport,
                sub: Some(0),
                watch_name: Some(name),
                ..Code::default()
            });
            (e.key, e.label, e.from)
        };
        // The names seen in the owner's files, on the committed codes (60 is no committed code).
        assert_eq!(r(sport_code("running"), "Run").0, "running");
        assert_eq!(r(sport_code("cycling"), "Bike").0, "cycling");
        assert_eq!(r(sport_code("hiking"), "Hike").0, "hiking");
        assert_eq!(r(sport_code("swimming"), "Pool Swim").0, "pool_swimming");
        assert_eq!(r(sport_code("training"), "Strength").0, "training");
        assert_eq!(
            r(sport_code("horseback_riding"), "Horseback").0,
            "horse_riding"
        );
        assert_eq!(r(sport_code("kayaking"), "Kayak").0, "kayaking");
        // Generic code, no match: other, titled with the watch's name.
        assert_eq!(
            r(sport_code("generic"), "Heart"),
            ("other", "Heart".to_owned(), TypeFrom::Name)
        );
        // An unnamed code: the name decides.
        assert_eq!(
            r(Some(60), "Health Snapshot"),
            (
                "health_snapshot",
                "Health Snapshot".to_owned(),
                TypeFrom::Name
            )
        );
    }

    #[test]
    fn a_name_on_a_generic_or_unknown_code_is_matched_whole() {
        let none = TypeChoices::default();
        let key = |sport: Option<i64>, name: &'static str| {
            none.resolve(&Code {
                ident: "x",
                sport,
                sub: Some(0),
                watch_name: Some(name),
                ..Code::default()
            })
            .key
        };
        assert_eq!(key(sport_code("generic"), "Padel"), "padel");
        assert_eq!(key(Some(200), "Padel"), "padel");
        assert_eq!(key(None, "padel"), "padel");
        // A copy's number is ignored; case and accents do not matter; only whole names match.
        assert_eq!(key(Some(200), "Bike(2)"), "cycling");
        assert_eq!(key(Some(200), "HÅNDBOLD"), "handball");
        assert_eq!(key(Some(200), "Padel court"), "other");
        assert_eq!(clean_name("Bike(2)"), "Bike");
        assert_eq!(clean_name("Bike (12)"), "Bike");
        assert_eq!(clean_name("Bike (x)"), "Bike (x)");
    }

    #[test]
    fn a_custom_name_on_a_named_code_refines_it_only_within_the_kind() {
        let none = TypeChoices::default();
        let e = |c: Code| none.resolve(&c);
        let trail = e(named(watch("running", "generic"), "Trail Run"));
        assert_eq!((trail.key, trail.kind), ("trail_running", "run"));
        // A walk's name on a running code does not make it a walk, and a custom name stays a run.
        let walk = e(named(watch("running", "generic"), "Walk"));
        assert_eq!((walk.key, walk.kind), ("running", "run"));
        let custom = e(named(watch("running", "generic"), "Morning shuffle"));
        assert_eq!(
            (custom.key, custom.kind, custom.from),
            ("running", "run", TypeFrom::Watch)
        );
        // Tennis with the name "Padel": same kind, so it is padel.
        assert_eq!(e(named(watch("tennis", "generic"), "Padel")).key, "padel");
        // An e-bike on a cycling code stays a ride.
        let ebike = e(named(watch("cycling", "generic"), "eBike"));
        assert_eq!((ebike.key, ebike.kind), ("e_biking", "cycle"));
    }

    #[test]
    fn rules_are_keyed_by_the_name_and_a_choice_beats_a_rule() {
        let mut t = TypeChoices::default();
        t.rules
            .insert((0, 0, norm("Heart")), by_key("meditation").unwrap());
        let heart = Code {
            ident: "a",
            sport: Some(0),
            sub: Some(0),
            watch_name: Some("Heart(3)"),
            ..Code::default()
        };
        let e = t.resolve(&heart);
        assert_eq!((e.key, e.from), ("meditation", TypeFrom::Rule));
        // Another name on the same code is not covered.
        let other = Code {
            watch_name: Some("Hearts"),
            ..heart
        };
        assert_eq!(t.resolve(&other).from, TypeFrom::Name);
        t.choices.insert("a".into(), by_key("yoga").unwrap());
        assert_eq!(t.resolve(&heart).from, TypeFrom::You);
    }

    #[test]
    fn a_rule_is_possible_unless_the_watch_gave_nothing_to_tell_by() {
        let c = |sport: Option<i64>, name: Option<&'static str>| Code {
            ident: "x",
            sport,
            sub: Some(0),
            watch_name: name,
            ..Code::default()
        };
        assert!(c(Some(200), None).rule_possible());
        assert!(c(Some(0), Some("Heart")).rule_possible());
        assert!(c(None, Some("Padel")).rule_possible());
        assert!(c(sport_code("running"), Some("Run")).rule_possible());
        assert!(!c(Some(0), None).rule_possible());
        assert!(!c(None, None).rule_possible());
        assert!(!c(Some(0), Some("Other")).rule_possible());
    }
}
