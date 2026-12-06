//! # Prime
//!
//! Moteur d'échecs UCI écrit en Rust, sans dépendance externe.
//!
//! Organisation du code (v1.1) :
//!
//! | module       | rôle                                                       |
//! |--------------|------------------------------------------------------------|
//! | [`types`]    | couleurs, pièces, cases, droits de roque                   |
//! | [`bitboard`] | opérations sur les bitboards (`u64`)                       |
//! | [`attacks`]  | tables d'attaques précalculées (sauts, magic bitboards)    |
//! | [`zobrist`]  | clés de hachage Zobrist                                    |
//! | [`board`]    | plateau, FEN, `make_move`/`unmake_move`, échecs donnés, répétitions |
//! | [`moves`]    | encodage compact des coups, liste de coups                 |
//! | [`san`]      | notation algébrique (`Nf3`, `exd5`, `O-O`) : lecture et écriture |
//! | [`movegen`]  | génération des coups légaux                                |
//! | [`perft`]    | perft, « divide » et positions de référence                |
//! | [`eval`]     | évaluation : matériel, tables de position, structure de pions et pions passés, mobilité, paire de fous et tours sur colonne ouverte, sécurité du roi, finales |
//! | [`nnue`]     | réseau de neurones : évaluation incrémentale en entiers, données d'entraînement ([`nnue::data`]), génération par parties contre soi-même ([`nnue::datagen`]), entraînement ([`nnue::train`]) |
//! | [`search`]   | approfondissement itératif, fenêtres d'aspiration, alpha-bêta à fenêtre nulle, coup nul, réduction des coups tardifs, élagages près de l'horizon, extension des échecs, quiescence ; table de transposition ([`search::tt`]), ordre des coups, killers et historiques ([`search::ordering`]), évaluation des échanges ([`search::see`]) |
//! | [`skill`]    | niveaux de force : profondeur bridée, coup tiré au sort parmi les meilleurs |
//! | [`syzygy`]   | tables de finales Syzygy : résultat exact et distance jusqu'à la prochaine prise ou au prochain coup de pion |
//! | [`book`]     | livres d'ouvertures : livre intégré, format Polyglot ([`book::polyglot`]) |
//! | [`timeman`]  | gestion du temps : budget de chaque coup                   |
//! | [`uci`]      | protocole UCI, recherche dans un fil d'exécution à part    |
//! | [`play`]     | partie contre Prime pour la page web : coups, notation, fin de partie, coup de Prime |
//! | `web`        | interface du module WebAssembly avec la page web (navigateur seulement) |
//! | [`clock`]    | horloge de la recherche (celle de la page, dans le navigateur) |
//! | [`openings`] | positions d'ouverture équilibrées pour les tournois        |
//! | [`rng`]      | générateur pseudo-aléatoire reproductible                  |

pub mod attacks;
pub mod bitboard;
pub mod board;
pub mod book;
pub mod clock;
pub mod eval;
pub mod movegen;
pub mod moves;
pub mod nnue;
pub mod openings;
pub mod perft;
pub mod play;
pub mod rng;
pub mod san;
pub mod search;
pub mod skill;
pub mod syzygy;
pub mod timeman;
pub mod types;
pub mod uci;
#[cfg(target_arch = "wasm32")]
pub mod web;
pub mod zobrist;

/// Nom du moteur, annoncé par la commande UCI `uci`.
pub const ENGINE_NAME: &str = "Prime";

/// Version du moteur (celle déclarée dans `Cargo.toml`).
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Auteur du moteur (champ `authors` de `Cargo.toml`).
pub const ENGINE_AUTHOR: &str = env!("CARGO_PKG_AUTHORS");

/// Initialise les tables globales du moteur et lit le réseau intégré.
///
/// Facultatif : les tables et le réseau sont sinon préparés à leur première
/// utilisation. L'appeler au démarrage évite de compter cette préparation dans
/// une mesure de temps.
pub fn init() {
    attacks::init();
    nnue::network();
}
