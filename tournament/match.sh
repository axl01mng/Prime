#!/usr/bin/env bash
#
# Match entre deux versions de Prime, arbitré par fastchess (ou, à défaut,
# par cutechess-cli, l'arbitre des versions 0.7 à 1.2).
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

Play a match between two versions of Prime with fastchess (or cutechess-cli),
and report the Elo difference of engine1 over engine2.

An engine is a git revision (v0.6.0, main, HEAD~1, a commit hash), "." for
the working tree, or the path of an executable. Git revisions are built once
and kept in target/tournament/.

Options:
  -g, --games N         number of games (default 1000); each opening is played
                        twice, colours reversed
  -t, --tc TC           time control, in seconds per game + increment per move
                        (default 10+0.1)
  -c, --concurrency N   games played at the same time (default: processors - 1,
                        divided by the largest number of threads)
  -o, --openings FILE   EPD opening book (default tournament/openings.epd)
      --hash MB         hash table size of each engine (default 16)
      --threads N[,M]   search threads of engine1 and engine2 (default 1;
                        N for both if M is not given)
      --option1 NAME=VALUE
      --option2 NAME=VALUE
                        UCI option sent to engine1 or engine2, for example
                        --option2 UCI_Elo=2700; repeat for several options
      --name1 NAME
      --name2 NAME      player name of engine1 or engine2 (default: the
                        revision, "worktree" or the file name)
      --sprt E0,E1      sequential probability ratio test: stop as soon as the
                        games tell "engine1 is at most E0 Elo stronger" (H0)
                        from "at least E1 Elo stronger" (H1), with 5 % error
                        rates; --games is then the maximum
  -h, --help            show this help

Environment:
  FASTCHESS             fastchess executable (default: fastchess from the PATH)
  CUTECHESS             cutechess-cli executable, used when fastchess is
                        neither given nor on the PATH (default: cutechess-cli
                        from the PATH)

The games and the referee's output are saved in tournament/results/.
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
threads=1
sprt=
engines=()
options1=()
options2=()
custom_name1=
custom_name2=

while (($#)); do
    case $1 in
        -h | --help)
            usage
            exit 0
            ;;
        -g | --games | -t | --tc | -c | --concurrency | -o | --openings | --hash | --threads | --sprt | \
            --option1 | --option2 | --name1 | --name2)
            (($# >= 2)) || die "option $1 needs a value"
            case $1 in
                -g | --games) games=$2 ;;
                -t | --tc) tc=$2 ;;
                -c | --concurrency) concurrency=$2 ;;
                -o | --openings) book=$2 ;;
                --hash) hash=$2 ;;
                --threads) threads=$2 ;;
                --sprt) sprt=$2 ;;
                --option1 | --option2)
                    [[ $2 =~ ^[^=]+=.*$ ]] || die "$1: expected NAME=VALUE, for example UCI_Elo=2700"
                    if [[ $1 == --option1 ]]; then options1+=("$2"); else options2+=("$2"); fi
                    ;;
                --name1)
                    [[ -n $2 ]] || die "--name1: expected a name"
                    custom_name1=$2
                    ;;
                --name2)
                    [[ -n $2 ]] || die "--name2: expected a name"
                    custom_name2=$2
                    ;;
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
[[ $threads =~ ^[0-9]+(,[0-9]+)?$ ]] || die "--threads: expected N or N,M, for example 4,1"
threads1=${threads%,*}
threads2=${threads#*,}
((threads1 >= 1 && threads1 <= 256 && threads2 >= 1 && threads2 <= 256)) ||
    die "--threads: from 1 to 256 threads per engine"
[[ -z $sprt || $sprt =~ ^-?[0-9.]+,-?[0-9.]+$ ]] || die "--sprt: expected E0,E1, for example 0,10"
[[ -f $book ]] || die "opening book not found: $book"
if [[ -z $concurrency ]]; then
    # Un processeur reste libre pour le système et l'arbitre ; une partie
    # occupe au plus autant de processeurs que son moteur le plus gourmand
    # (les deux moteurs ne réfléchissent jamais en même temps).
    processors=$(nproc 2>/dev/null || getconf _NPROCESSORS_ONLN 2>/dev/null || echo 2)
    most_threads=$((threads1 > threads2 ? threads1 : threads2))
    concurrency=$(((processors - 1) / most_threads))
    ((concurrency >= 1)) || concurrency=1
fi
[[ $concurrency =~ ^[0-9]+$ ]] && ((concurrency >= 1)) || die "--concurrency: expected a number of games"
# Les ouvertures sont jouées par paires.
games=$(((games + 1) / 2 * 2))

# L'arbitre : fastchess s'il est donné ou trouvé, sinon cutechess-cli. Les deux
# prennent presque les mêmes options (fastchess reprend celles de
# cutechess-cli) ; les différences sont traitées plus bas.
if [[ -n ${FASTCHESS:-} ]] || { [[ -z ${CUTECHESS:-} ]] && command -v fastchess >/dev/null 2>&1; }; then
    referee=fastchess
    referee_bin=${FASTCHESS:-fastchess}
else
    referee=cutechess-cli
    referee_bin=${CUTECHESS:-cutechess-cli}
fi
command -v "$referee_bin" >/dev/null 2>&1 ||
    die "no referee found: put fastchess on the PATH or set FASTCHESS to its path" \
        "(downloads: https://github.com/Disservin/fastchess/releases)"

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
            # git archive date les fichiers de l'heure du commit. Toutes les
            # révisions se compilent dans le même dossier : les sources d'un
            # commit plus ancien que la compilation précédente sembleraient à
            # jour à cargo, qui rendrait l'exécutable de l'autre révision. Les
            # sources sont donc datées de maintenant.
            find "$src" -type f -exec touch {} +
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
# Le nombre de fils fait partie du nom du joueur : « v0.8.0-t4 ». Un nom
# donné par --name1 ou --name2 est pris tel quel.
((threads1 == 1)) || name1=$name1-t$threads1
((threads2 == 1)) || name2=$name2-t$threads2
[[ -z $custom_name1 ]] || name1=$custom_name1
[[ -z $custom_name2 ]] || name2=$custom_name2
# L'arbitre identifie les joueurs par leur nom.
[[ $name1 != "$name2" ]] || name2=$name2-2

mkdir -p "$script_dir/results"
base=$script_dir/results/$(date +%Y%m%d-%H%M%S)_$(file_safe "$name1")_vs_$(file_safe "$name2")
pgn=$base.pgn
log=$base.log

# L'option Threads n'est envoyée qu'au-delà d'un fil : les versions
# antérieures à la v0.8 ne la connaissent pas.
engine1=(-engine "cmd=$bin1" "name=$name1")
((threads1 == 1)) || engine1+=("option.Threads=$threads1")
engine2=(-engine "cmd=$bin2" "name=$name2")
((threads2 == 1)) || engine2+=("option.Threads=$threads2")
# Le livre d'ouvertures (v1.2) est coupé : les parties partent des positions
# du fichier EPD, et la mesure porte sur la recherche. Il n'est coupé que
# chez les moteurs qui ont l'option : l'arbitre se plaindrait des autres.
has_option() { [[ $(printf 'uci\nquit\n' | "$1" 2>/dev/null) == *"option name $2 "* ]]; }
! has_option "$bin1" OwnBook || engine1+=("option.OwnBook=false")
! has_option "$bin2" OwnBook || engine2+=("option.OwnBook=false")
# Options UCI données par --option1 et --option2 (« ${tableau[@]+…} » : un
# tableau vide n'est pas une erreur avec set -u, même dans les vieux bash).
for option in ${options1[@]+"${options1[@]}"}; do engine1+=("option.$option"); done
for option in ${options2[@]+"${options2[@]}"}; do engine2+=("option.$option"); done
threads_note=
((threads1 == 1 && threads2 == 1)) || threads_note=", threads $threads1 vs $threads2"

args=(
    "${engine1[@]}"
    "${engine2[@]}"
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
)
# Seules les parties terminées sont enregistrées : celles qu'interrompt la
# fin du match (décision du SPRT, Ctrl+C) n'ont pas de résultat.
if [[ $referee == fastchess ]]; then
    # Le compte rendu au format de cutechess-cli : le même que celui des
    # matchs des versions précédentes.
    args+=(-pgnout "file=$pgn" -output format=cutechess)
    # fastchess enregistre l'état du match (de quoi le reprendre avec
    # -config file=…) : à côté des parties plutôt que dans le dossier courant.
    args+=(-config "outname=$base.json")
else
    args+=(-pgnout "$pgn" fi)
fi
# Les bornes du SPRT sont en Elo ordinaire (logistique) : c'est le modèle de
# cutechess-cli, et fastchess compte par défaut en Elo « normalisé ».
if [[ -n $sprt ]]; then
    args+=(-sprt "elo0=${sprt%,*}" "elo1=${sprt#*,}" alpha=0.05 beta=0.05)
    [[ $referee != fastchess ]] || args+=(model=logistic)
fi

cat <<EOF
Referee:      $referee
Match:        $name1 vs $name2
Games:        $games at $tc, $concurrency at a time, hash $hash MB$threads_note${sprt:+, SPRT [$sprt]}
Openings:     $book ($(grep -c . "$book") positions)
Results:      $pgn
EOF
((${#options1[@]} == 0)) || echo "UCI options:  $name1: ${options1[*]}"
((${#options2[@]} == 0)) || echo "UCI options:  $name2: ${options2[*]}"

status=0
"$referee_bin" "${args[@]}" 2>&1 | tee "$log" || status=$?

# Pertes au temps, coups illégaux, plantages : un défaut d'un moteur (ou une
# machine trop chargée), pas une différence de force. (fastchess marque aussi
# les parties finies sur l'échiquier : « normal ».)
if [[ -f $pgn ]]; then
    echo
    echo "Games saved: $(grep -c '^\[Result ' "$pgn" || true), in $pgn"
    terminations=$(grep -o '^\[Termination "[^"]*"' "$pgn" | cut -d'"' -f2 | grep -v '^normal$' |
        sort | uniq -c || true)
    if [[ -n $terminations ]]; then
        echo "Games not ended on the board:"
        echo "$terminations"
    fi
    if grep -v -E '^ *[0-9]+ adjudication$' <<<"$terminations" | grep -q .; then
        echo "warning: some games did not end normally (see above and $log)" >&2
    fi
fi
exit "$status"
