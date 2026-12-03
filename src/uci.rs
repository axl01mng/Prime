//! Protocole UCI (Universal Chess Interface).
//!
//! Version 0.1 : seules les commandes d'identification et de synchronisation
//! sont gérées (`uci`, `isready`, `ucinewgame`, `quit`). `position`, `go` et
//! `stop` arriveront avec la recherche, en v0.3.

use std::io::{self, BufRead, Write};

use crate::{ENGINE_AUTHOR, ENGINE_NAME, ENGINE_VERSION};

/// Boucle principale : lit les commandes sur l'entrée standard jusqu'à `quit`
/// ou la fin de l'entrée.
pub fn run() -> io::Result<()> {
    let stdin = io::stdin();
    let mut stdout = io::stdout().lock();
    for line in stdin.lock().lines() {
        if !handle_command(&line?, &mut stdout)? {
            break;
        }
    }
    Ok(())
}

/// Traite une ligne de commande UCI et écrit la réponse dans `out`.
/// Renvoie `false` quand le moteur doit s'arrêter.
pub fn handle_command(line: &str, out: &mut impl Write) -> io::Result<bool> {
    let mut tokens = line.split_whitespace();
    match tokens.next() {
        Some("uci") => {
            writeln!(out, "id name {ENGINE_NAME} {ENGINE_VERSION}")?;
            writeln!(out, "id author {ENGINE_AUTHOR}")?;
            writeln!(out, "uciok")?;
        }
        Some("isready") => writeln!(out, "readyok")?,
        Some("ucinewgame") => {}
        Some("quit") => return Ok(false),
        Some(command) => writeln!(out, "info string unknown command: {command}")?,
        None => {}
    }
    out.flush()?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn respond(line: &str) -> (String, bool) {
        let mut out = Vec::new();
        let keep_running = handle_command(line, &mut out).unwrap();
        (String::from_utf8(out).unwrap(), keep_running)
    }

    #[test]
    fn uci_identifies_the_engine() {
        let (output, keep_running) = respond("uci");
        assert!(keep_running);
        assert_eq!(
            output,
            format!("id name Prime {ENGINE_VERSION}\nid author {ENGINE_AUTHOR}\nuciok\n")
        );
    }

    #[test]
    fn isready_ucinewgame_and_quit() {
        assert_eq!(respond("isready"), ("readyok\n".to_string(), true));
        assert_eq!(respond("  ucinewgame  "), (String::new(), true));
        assert_eq!(respond(""), (String::new(), true));
        assert!(!respond("quit").1);
    }
}
