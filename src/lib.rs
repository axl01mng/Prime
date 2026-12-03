//! # Prime
//!
//! Moteur d'échecs UCI écrit en Rust, sans dépendance externe.
//!
//! Organisation du code (v0.1) :
//!
//! | module       | rôle                                                       |
//! |--------------|------------------------------------------------------------|
//! | [`types`]    | couleurs, pièces, cases, droits de roque                   |
//! | [`bitboard`] | opérations sur les bitboards (`u64`)                       |
//! | [`attacks`]  | tables d'attaques précalculées (sauts, magic bitboards)    |
//! | [`zobrist`]  | clés de hachage Zobrist                                    |
//! | [`board`]    | plateau, lecture/écriture FEN, `make_move`/`unmake_move`   |
//! | [`moves`]    | encodage compact des coups, liste de coups                 |
//! | [`movegen`]  | génération des coups légaux                                |
//! | [`perft`]    | perft, « divide » et positions de référence                |
//! | [`uci`]      | protocole UCI (minimal en v0.1, complet en v0.3)           |
//!
//! Les modules `search` (négamax alpha-bêta) et `eval` arrivent en v0.2.

pub mod attacks;
pub mod bitboard;
pub mod board;
pub mod movegen;
pub mod moves;
pub mod perft;
pub mod types;
pub mod uci;
pub mod zobrist;

/// Nom du moteur, annoncé par la commande UCI `uci`.
pub const ENGINE_NAME: &str = "Prime";

/// Version du moteur (celle déclarée dans `Cargo.toml`).
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Auteur du moteur (champ `authors` de `Cargo.toml`).
pub const ENGINE_AUTHOR: &str = env!("CARGO_PKG_AUTHORS");

/// Initialise les tables globales du moteur.
///
/// Facultatif : les tables sont sinon construites à leur première utilisation.
/// L'appeler au démarrage évite de compter cette construction dans une mesure
/// de temps.
pub fn init() {
    attacks::init();
}
