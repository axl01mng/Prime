//! Prime dans le navigateur : l'interface du module WebAssembly avec la page
//! (dossier `web/`), sans bibliothèque de liaison.
//!
//! La page écrit une commande (voir [`crate::play`]) dans la mémoire du
//! module, à l'adresse que rend `prime_input`, appelle `prime_command`, puis
//! lit la réponse à l'adresse que rend `prime_output`. Pendant une recherche,
//! le module lui envoie chaque ligne `info` par la fonction `prime_info`
//! qu'elle fournit, comme elle fournit l'heure (`prime_now`, voir
//! [`crate::clock`]). La page fait tourner le module dans un « worker » : une
//! recherche ne fige pas l'affichage.

use std::cell::RefCell;

use crate::play::Game;

#[link(wasm_import_module = "env")]
extern "C" {
    /// Ligne `info` de `len` octets (UTF-8) à l'adresse `text`.
    fn prime_info(text: *const u8, len: usize);
}

thread_local! {
    static GAME: RefCell<Game> = RefCell::new(Game::new());
    static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static OUTPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// Adresse où écrire une commande de `len` octets.
#[no_mangle]
pub extern "C" fn prime_input(len: usize) -> *mut u8 {
    INPUT.with(|input| {
        let mut input = input.borrow_mut();
        input.clear();
        input.resize(len, 0);
        input.as_mut_ptr()
    })
}

/// Exécute la commande écrite à l'adresse de `prime_input` (`len` octets,
/// UTF-8) ; rend la longueur de la réponse, à lire à l'adresse que rend
/// `prime_output`.
#[no_mangle]
pub extern "C" fn prime_command(len: usize) -> usize {
    let command = INPUT.with(|input| {
        let input = input.borrow();
        String::from_utf8_lossy(input.get(..len).unwrap_or_default()).into_owned()
    });
    let reply = GAME.with(|game| {
        game.borrow_mut().command(&command, &mut |line| {
            // SAFETY: la page lit les `len` octets de la ligne pendant l'appel,
            // tant qu'elle existe.
            unsafe { prime_info(line.as_ptr(), line.len()) }
        })
    });
    OUTPUT.with(|output| {
        let mut output = output.borrow_mut();
        output.clear();
        output.extend_from_slice(reply.as_bytes());
        output.len()
    })
}

/// Adresse de la dernière réponse de `prime_command`.
#[no_mangle]
pub extern "C" fn prime_output() -> *const u8 {
    OUTPUT.with(|output| output.borrow().as_ptr())
}
