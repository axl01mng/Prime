#!/usr/bin/env bash
# Construit la page de Prime pour le navigateur, target/web/prime.html : un
# seul fichier, moteur compris (module WebAssembly en base64), qui s'ouvre
# directement dans le navigateur, sans serveur.
#
# usage : web/build.sh
#
# Il faut la cible WebAssembly de Rust :
#     rustup target add wasm32-unknown-unknown
# Le module utilise les instructions SIMD de WebAssembly, qui doublent la
# vitesse de la recherche (tous les navigateurs les connaissent depuis 2023),
# et une pile de 4 Mo pour la récursion de la recherche.
set -eu
cd "$(dirname "$0")/.."
cargo rustc --release --lib --target wasm32-unknown-unknown --crate-type cdylib -- \
    -C target-feature=+simd128 -C link-arg=-zstack-size=4194304
wasm=target/wasm32-unknown-unknown/release/prime.wasm
page=target/web/prime.html
mkdir -p target/web
# Le modèle, avec le module à la place de la ligne @PRIME_WASM@.
while IFS= read -r line || [ -n "$line" ]; do
    line=${line%$'\r'}
    if [ "$line" = "@PRIME_WASM@" ]; then
        base64 < "$wasm" | tr -d '\n'
        echo
    else
        printf '%s\n' "$line"
    fi
done < web/prime.html > "$page"
echo "Wrote $page ($(($(wc -c < "$page") / 1024)) KiB)"
