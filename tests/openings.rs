//! Tests de la commande `prime openings`, lancée comme le ferait un script de
//! tournoi : positions EPD sur la sortie standard, progression et erreurs sur
//! la sortie d'erreur.

use std::process::{Command, Output};

use prime::board::Board;

fn prime(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_prime"))
        .args(args)
        .output()
        .expect("lancement de prime")
}

#[test]
fn openings_are_printed_one_per_line_in_epd() {
    let output = prime(&["openings", "3", "5"]);
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 3, "{stdout}");
    for line in &lines {
        assert_eq!(line.split_whitespace().count(), 4, "{line}");
        Board::from_fen(&format!("{line} 0 1")).unwrap_or_else(|err| panic!("{line} : {err}"));
    }
    assert!(String::from_utf8_lossy(&output.stderr).contains("3 positions"));
    // Même graine, mêmes positions.
    assert_eq!(prime(&["openings", "3", "5"]).stdout, stdout.as_bytes());
}

#[test]
fn bad_arguments_are_rejected() {
    for args in [
        &["openings"][..],
        &["openings", "many"],
        &["openings", "3", "-1"],
        &["openings", "3", "5", "extra"],
    ] {
        let output = prime(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
    }
}
