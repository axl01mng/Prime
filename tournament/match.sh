#!/usr/bin/env bash
#
# Match entre deux versions de Prime, arbitré par cutechess-cli.
#
# Un moteur est une révision git (compilée une fois, puis gardée dans
# target/tournament/), l'arbre de travail (« . ») ou un exécutable. Les
# ouvertures sont tirées au hasard dans tournament/openings.epd, et chacune
# est jouée deux fois, couleurs inversées : l'avantage d'une ouverture profite
# aux deux moteurs à tour de rôle.
#
# Fonctionne sous Linux, macOS et Git Bash (Windows). Options : --help.

set -euo pipefail

usage() {
    cat <<'EOF'
Usage: tournament/match.sh [options] <engine1> <engine2>

Play a match between two versions of Prime with cutechess-cli, and report the
Elo difference of engine1 over engine2.

An engine is a git revision (v0.6.0, main, HEAD~1, a commit hash), "." for
the working tree, or the path of an executable. Git revisions are built once
and kept in target/tournament/.

Options:
  -g, --games N         number of games (default 1000); each opening is played
                        twice, colours reversed
  -t, --tc TC           time control, in seconds per game + increment per move
                        (default 10+0.1)
  -c, --concurrency N   games played at the same time (default: processors - 1)
  -o, --openings FILE   EPD opening book (default tournament/openings.epd)
      --hash MB         hash table size of each engine (default 16)
      --sprt E0,E1      sequential probability ratio test: stop as soon as the
                        games tell "engine1 is at most E0 Elo stronger" (H0)
                        from "at least E1 Elo stronger" (H1), with 5 % error
                        rates; --games is then the maximum
  -h, --help            show this help

Environment:
  CUTECHESS             cutechess-cli executable (default: cutechess-cli from
                        the PATH)

The games and the cutechess-cli output are saved in tournament/results/.
EOF
}

die() {
    echo "error: $*" >&2
    exit 2
}

# Chemin compréhensible par un programme Windows (git, cargo, cutechess-cli),
# qui ne connaît pas les chemins /c/... de Git Bash : Git Bash les convertit
# d'ordinaire, mais pas toujours (pas ceux qui contiennent des crochets).
# La forme C:/... convient aussi à bash. Ailleurs, chemin inchangé.
native_path() {
    if command -v cygpath >/dev/null 2>&1; then
        cygpath -m "$1"
    else
        printf '%s\n' "$1"
    fi
}

# Nom utilisable dans un nom de fichier.
file_safe() {
    printf '%s' "$1" | tr -c 'A-Za-z0-9._-' '_'
}

script_dir=$(native_path "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)")
repo=$(native_path "$(cd "$script_dir/.." && pwd)")
cache=$repo/target/tournament
case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN*) exe=.exe ;;
    *) exe= ;;
esac

games=1000
tc=10+0.1
concurrency=
book=$script_dir/openings.epd
hash=16
sprt=
engines=()

while (($#)); do
    case $1 in
        -h | --help)
            usage
            exit 0
            ;;
        -g | --games | -t | --tc | -c | --concurrency | -o | --openings | --hash | --sprt)
            (($# >= 2)) || die "option $1 needs a value"
            case $1 in
                -g | --games) games=$2 ;;
                -t | --tc) tc=$2 ;;
                -c | --concurrency) concurrency=$2 ;;
                -o | --openings) book=$2 ;;
                --hash) hash=$2 ;;
                --sprt) sprt=$2 ;;
            esac
            shift 2
            ;;
        -?*) die "unknown option '$1' (see --help)" ;;
        *)
            engines+=("$1")
            shift
            ;;
    esac
done

((${#engines[@]} == 2)) || {
    usage >&2
    exit 2
}
[[ $games =~ ^[0-9]+$ ]] && ((games >= 2)) || die "--games: expected a number of games, at least 2"
[[ $hash =~ ^[0-9]+$ ]] && ((hash >= 1)) || die "--hash: expected a size in MB"
[[ -z $sprt || $sprt =~ ^-?[0-9.]+,-?[0-9.]+$ ]] || die "--sprt: expected E0,E1, for example 0,10"
[[ -f $book ]] || die "opening book not found: $book"
if [[ -z $concurrency ]]; then
    processors=$(nproc 2>/dev/null || getconf _NPROCESSORS_ONLN 2>/dev/null || echo 2)
    concurrency=$((processors > 1 ? processors - 1 : 1))
fi
[[ $concurrency =~ ^[0-9]+$ ]] && ((concurrency >= 1)) || die "--concurrency: expected a number of games"
# Les ouvertures sont jouées par paires.
games=$(((games + 1) / 2 * 2))

cutechess=${CUTECHESS:-cutechess-cli}
command -v "$cutechess" >/dev/null 2>&1 ||
    die "cutechess-cli not found: put it on the PATH or set CUTECHESS to its path" \
        "(downloads: https://github.com/cutechess/cutechess/releases)"

# Prépare le moteur $1 : renseigne engine_bin (son exécutable) et engine_name.
resolve_engine() {
    local spec=$1
    mkdir -p "$cache/bin"
    if [[ $spec == . ]]; then
        echo "Building the working tree..." >&2
        cargo build --release --manifest-path "$repo/Cargo.toml"
        # Copie de l'exécutable : une compilation lancée pendant le match ne
        # doit pas le remplacer (sous Windows, elle échouerait).
        engine_bin=$cache/bin/prime-worktree$exe
        cp "$repo/target/release/prime$exe" "$engine_bin"
        engine_name=worktree
    elif [[ -f $spec ]]; then
        engine_bin=$(native_path "$(cd "$(dirname "$spec")" && pwd)")/$(basename "$spec")
        engine_name=$(basename "$spec" "$exe")
    else
        local commit
        commit=$(git -C "$repo" rev-parse --verify --quiet "$spec^{commit}") ||
            die "'$spec' is neither a git revision nor a file"
        engine_bin=$cache/bin/prime-${commit:0:12}$exe
        engine_name=$spec
        if [[ ! -f $engine_bin ]]; then
            echo "Building $spec (${commit:0:12})..." >&2
            local src=$cache/src/${commit:0:12}
            rm -rf "$src"
            mkdir -p "$src"
            git -C "$repo" archive "$commit" | tar -x -C "$src"
            cargo build --release --manifest-path "$src/Cargo.toml" --target-dir "$cache/build"
            cp "$cache/build/release/prime$exe" "$engine_bin"
            rm -rf "$src"
        fi
    fi
}

resolve_engine "${engines[0]}"
bin1=$engine_bin
name1=$engine_name
resolve_engine "${engines[1]}"
bin2=$engine_bin
name2=$engine_name
# cutechess-cli identifie les joueurs par leur nom.
[[ $name1 != "$name2" ]] || name2=$name2-2

mkdir -p "$script_dir/results"
base=$script_dir/results/$(date +%Y%m%d-%H%M%S)_$(file_safe "$name1")_vs_$(file_safe "$name2")
pgn=$base.pgn
log=$base.log

args=(
    -engine "cmd=$bin1" "name=$name1"
    -engine "cmd=$bin2" "name=$name2"
    -each proto=uci "tc=$tc" "option.Hash=$hash"
    -openings "file=$(native_path "$book")" format=epd order=random
    -repeat -games 2 -rounds $((games / 2))
    -concurrency "$concurrency"
    # Adjudications prudentes : nulle si les deux moteurs voient moins de
    # 0,10 pion d'écart pendant 8 coups après le 40ᵉ ; abandon si les deux
    # voient plus de 6 pions d'écart pendant 3 coups.
    -draw movenumber=40 movecount=8 score=10
    -resign movecount=3 score=600 twosided=true
    -ratinginterval 50
    # Un moteur qui plante perd la partie, puis il est relancé.
    -recover
    # Seules les parties terminées sont enregistrées : celles qu'interrompt la
    # fin du match (décision du SPRT, Ctrl+C) n'ont pas de résultat.
    -pgnout "$pgn" fi
)
if [[ -n $sprt ]]; then
    args+=(-sprt "elo0=${sprt%,*}" "elo1=${sprt#*,}" alpha=0.05 beta=0.05)
fi

cat <<EOF
Match:        $name1 vs $name2
Games:        $games at $tc, $concurrency at a time, hash $hash MB${sprt:+, SPRT [$sprt]}
Openings:     $book ($(grep -c . "$book") positions)
Results:      $pgn
EOF

status=0
"$cutechess" "${args[@]}" 2>&1 | tee "$log" || status=$?

# Pertes au temps, coups illégaux, plantages : un défaut d'un moteur (ou une
# machine trop chargée), pas une différence de force.
if [[ -f $pgn ]]; then
    echo
    echo "Games saved: $(grep -c '^\[Result ' "$pgn" || true), in $pgn"
    terminations=$(grep -o '^\[Termination "[^"]*"' "$pgn" | cut -d'"' -f2 | sort | uniq -c || true)
    if [[ -n $terminations ]]; then
        echo "Games not ended on the board:"
        echo "$terminations"
    fi
    if grep -v -E '^ *[0-9]+ adjudication$' <<<"$terminations" | grep -q .; then
        echo "warning: some games did not end normally (see above and $log)" >&2
    fi
fi
exit "$status"
