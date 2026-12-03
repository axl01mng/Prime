# Prime

**Prime** est un moteur d'échecs écrit en Rust, à partir de zéro et sans
aucune dépendance externe. Il parle le protocole UCI et se construit version
par version. La v0.1 a posé les fondations : un plateau en bitboards, une
génération exacte des coups légaux et les outils perft qui le prouvent. La
v0.2 lui apprend à jouer : Prime évalue une position et cherche le meilleur
coup avec un négamax à élagage alpha-bêta. Depuis la v0.3, il parle le
protocole UCI complet et se branche sur une interface graphique (Arena,
Cute Chess, BanksiaGUI…) pour jouer des parties à la pendule.

## Fonctionnalités

### Plateau et coups (v0.1)

- Plateau en bitboards (`u64`) doublé d'un tableau de 64 cases, lecture et
  écriture FEN avec validation de la position.
- Tables d'attaques précalculées : cavalier, roi et pion calculés à la
  compilation (`const fn`), fou et tour en magic bitboards.
- Génération des coups **strictement légaux** : roques, prise en passant,
  promotions, échecs simples et doubles, clouages.
- `make_move` / `unmake_move`, avec un hash Zobrist mis à jour incrémentalement.
- `prime perft` avec le détail par coup (« divide »), la suite de positions de
  référence du Chess Programming Wiki et un benchmark en nœuds par seconde.
- Réponse UCI minimale : `uci`, `isready`, `ucinewgame`, `quit`.

### Évaluation et recherche (v0.2)

- **Évaluation** : matériel (pion 100, cavalier 320, fou 330, tour 500,
  dame 900) et tables de position de la « Simplified Evaluation Function » de
  Tomasz Michniewski. Le roi a une table de milieu de partie (à l'abri derrière
  ses pions) et une table de finale (au centre) : les deux sont interpolées
  selon le matériel restant.
- **Recherche** : négamax avec élagage alpha-bêta, à profondeur fixe, et
  variante principale complète.
- **Mats et nulles** : mat et pat détectés jusque sur les feuilles, mat le
  plus court préféré, répétition de position et règle des 50 coups (un mat au
  100e demi-coup reste un mat).
- `prime search` cherche un coup et affiche le résultat au format UCI ;
  `prime eval` détaille l'évaluation d'une position ; `prime bench` mesure
  aussi la vitesse de la recherche.

### Protocole UCI (v0.3)

- Toutes les commandes : `uci`, `isready`, `setoption`, `ucinewgame`,
  `position`, `go`, `stop`, `quit`.
- `go` accepte tous les paramètres de la norme : `wtime`, `btime`, `winc`,
  `binc`, `movestogo`, `movetime`, `depth`, `nodes`, `mate`, `infinite` et
  `searchmoves`.
- La recherche tourne dans un fil d'exécution à part : le moteur répond à
  `isready` et s'arrête sur `stop` pendant qu'il cherche.
- Elle cherche à la profondeur 1, puis 2, 3… et joue le coup de la dernière
  profondeur terminée quand le temps est écoulé ou que `stop` arrive.
- Gestion du temps pour toutes les cadences (K.O., incrément, nombre de coups
  imposé), avec l'option `Move Overhead` pour compenser la latence de
  l'interface.

## Compiler

Prérequis : Rust stable, installé avec [rustup](https://rustup.rs). Prime est
testé avec Rust 1.100 ; la version minimale déclarée dans `Cargo.toml` est 1.70.
Sous Windows sans Visual Studio Build Tools, la chaîne GNU suffit :
`rustup default stable-x86_64-pc-windows-gnu`.

```sh
cargo build --release
```

L'exécutable est `target/release/prime` (`prime.exe` sous Windows). Les
exemples ci-dessous supposent qu'il est dans le `PATH`. Sinon, remplacer
`prime` par `cargo run --release --`.

Pour un gain de vitesse supplémentaire sur la machine de compilation
uniquement : `RUSTFLAGS="-C target-cpu=native" cargo build --release`.

## Utilisation

### Dans une interface graphique

Prime se déclare comme n'importe quel moteur UCI : il suffit d'indiquer à
l'interface le chemin de `prime.exe` et le protocole UCI. Dans Cute Chess, par
exemple : *Tools → Settings → Engines*, bouton *+*. Dans Arena :
*Engines → Install New Engine*.

### Mode UCI

Sans argument, Prime attend des commandes UCI sur l'entrée standard. Par
exemple (lignes envoyées au moteur, puis ses réponses) :

```text
$ prime
uci
isready
position startpos moves e2e4 e7e5
go depth 5
id name Prime 0.3.0
id author Axel Besombes
option name Move Overhead type spin default 30 min 0 max 5000
uciok
readyok
info depth 1 score cp 50 nodes 30 nps 2013422 time 0 pv b1c3
info depth 2 score cp 0 nodes 174 nps 1929046 time 0 pv b1c3 b8c6
info depth 3 score cp 130 nodes 1899 nps 6234405 time 0 pv g1f3 b8c6 f3e5
info depth 4 score cp -65 nodes 30601 nps 8420980 time 3 pv d1h5 d8f6 b1c3 f6f2
info depth 5 score cp 130 nodes 177343 nps 8827646 time 20 pv b1c3 b8c6 g1f3 g8f6 f3e5
bestmove b1c3
```

Une ligne `info` est envoyée à la fin de chaque profondeur : score du point de
vue du camp au trait, nœuds visités depuis le début (toutes profondeurs
confondues), vitesse, temps écoulé en millisecondes et variante principale.

| commande | effet |
|----------|-------|
| `uci` | identification, options, puis `uciok` |
| `isready` | `readyok`, immédiatement, même pendant une recherche |
| `setoption name Move Overhead value <ms>` | marge de temps réservée à chaque coup (30 ms par défaut, de 0 à 5000) |
| `ucinewgame` | nouvelle partie (retour à la position initiale) |
| `position startpos [moves <coup>...]` | position initiale, suivie de coups en notation UCI |
| `position fen <fen> [moves <coup>...]` | position donnée en FEN, suivie de coups |
| `go <paramètres>` | lance la recherche (voir ci-dessous) |
| `stop` | arrête la recherche, qui donne aussitôt son meilleur coup |
| `quit` | quitte le programme |
| `d` | hors norme : affiche la position courante (diagramme, FEN, hash) |

| paramètre de `go` | effet |
|-------------------|-------|
| `wtime <ms>` `btime <ms>` | temps restant aux blancs, aux noirs |
| `winc <ms>` `binc <ms>` | incrément par coup |
| `movestogo <n>` | coups à jouer avant le prochain contrôle de temps |
| `movetime <ms>` | temps exact à consacrer au coup |
| `depth <n>` | profondeur maximale (demi-coups) |
| `nodes <n>` | nombre maximal de nœuds |
| `mate <n>` | chercher un mat en n coups (profondeur 2n − 1) |
| `infinite` | chercher jusqu'à `stop` |
| `searchmoves <coup>...` | n'examiner que ces coups à la racine |

`go` sans paramètre cherche jusqu'à `stop`, comme `go infinite`. En recherche
infinie, le coup n'est donné qu'après `stop`, même si la recherche a fini plus
tôt (mat trouvé). La recherche s'arrête d'elle-même dès qu'un mat est établi :
une profondeur plus grande ne trouverait pas de mat plus court.

Les erreurs sont signalées par une ligne `info string` : commande ou option
inconnue, FEN invalide (la position reste inchangée), coup illégal dans
`position` (la position s'arrête au coup précédent, comme le fait Stockfish).
`debug`, `register` et `ponderhit` sont acceptés sans effet : Prime ne
réfléchit pas pendant le temps de l'adversaire et ne déclare donc pas
l'option `Ponder`.

Si l'entrée se termine sans `quit` (commandes envoyées par un script, comme
`printf 'position startpos\ngo depth 6\n' | prime`), une recherche limitée va à
son terme et donne son coup avant que le programme s'arrête.

### Gestion du temps

À la pendule, Prime vise pour chaque coup une part égale du temps restant
(un trentième, ou `1/movestogo` si la cadence le précise), plus les trois
quarts de l'incrément. Il ne commence plus de nouvelle profondeur passé la
moitié de ce temps visé, et interrompt la profondeur en cours à trois fois ce
temps (jamais plus des trois quarts du temps restant). Une profondeur
interrompue est abandonnée : le coup joué est celui de la dernière profondeur
terminée. La profondeur 1 va toujours à son terme, pour qu'il y ait toujours un
coup à jouer ; un coup forcé (seul coup légal) est joué tout de suite.

Exemple réel, 60 s plus 1 s par coup, depuis la position initiale :

```text
$ printf 'position startpos\ngo wtime 60000 btime 60000 winc 1000 binc 1000\n' | prime
info depth 1 score cp 50 nodes 21 nps 2800000 time 0 pv b1c3
...
info depth 7 score cp 95 nodes 2441231 nps 9654094 time 252 pv b1c3 e7e6 e2e4 g8e7 f1c4 b8c6 c4e6
info depth 8 score cp -60 nodes 22811635 nps 9273977 time 2459 pv e2e3 b8c6 b1c3 g8f6 g1f3 f6g4 e3e4 g4f2
bestmove e2e3
```

Temps visé : 59,97 s / 30 + 0,75 s ≈ 2,75 s. La profondeur 8 a commencé à
0,25 s (avant la borne de 1,37 s) et s'est terminée à 2,46 s ; la moitié du
temps visé étant passée, le moteur a joué.

### Chercher un coup

```sh
prime search <profondeur> [<fen> | startpos] [moves <coup>...]
```

Prime affiche la position, cherche à la profondeur demandée (en demi-coups),
puis donne le résultat comme le ferait un moteur UCI : score du point de vue du
camp au trait (`cp` en centipions, ou `mate` suivi du nombre de coups),
nœuds visités, vitesse, temps en millisecondes, variante principale et meilleur
coup.

```text
$ prime search 3 "k7/8/2K5/8/8/8/8/7R w - - 0 1"
(diagramme de la position, FEN et hash)

info depth 3 score mate 2 nodes 532 nps 11153039 time 0 pv c6b6 a8b8 h1h8
bestmove c6b6
```

S'il n'y a aucun coup légal, la recherche répond `bestmove (none)` avec un
score `mate 0` (mat) ou `cp 0` (pat).

**Limite connue : l'effet d'horizon.** Sans recherche de quiescence (prévue en
v0.4), la recherche s'arrête net à la profondeur demandée, même au milieu d'un
échange. Par exemple :

```text
$ prime search 5 startpos moves e2e4 e7e5
info depth 5 score cp 130 nodes 146742 nps 8518634 time 17 pv b1c3 b8c6 g1f3 g8f6 f3e5
bestmove b1c3
```

La variante se termine par la prise du pion e5 par le cavalier. La reprise du
cavalier par c6 serait le coup suivant, au-delà de l'horizon : le score de
+130 est donc trop optimiste. Les coups joués restent légaux et le matériel
en prise immédiate est bien vu, mais les échanges peuvent être mal jugés.

### Évaluer une position

```sh
prime eval [<fen> | startpos] [moves <coup>...]
```

```text
$ prime eval startpos moves e2e4 d7d5 e4d5
(diagramme de la position, FEN et hash)

Material:              +100
Piece-square tables:   +25 middlegame, +25 endgame
Game phase:            24/24 (24 = middlegame, 0 = endgame)
Evaluation (white):    +125 cp
Evaluation (to move):  -125 cp
```

La phase de jeu vaut 24 quand toutes les pièces sont présentes et 0 quand il
ne reste que les rois et les pions. La recherche utilise l'évaluation du point
de vue du camp au trait (ici les noirs).

### perft et divide

```sh
prime perft <profondeur> [<fen> | startpos] [moves <coup>...]
```

Prime affiche la position, puis le nombre de feuilles sous chaque coup légal
(triés par ordre alphabétique), puis le total :

```text
$ prime perft 3
(diagramme de la position, FEN et hash)

a2a3: 380
a2a4: 420
b1a3: 400
b1c3: 440
...
g2g4: 421
h2h3: 380
h2h4: 420

Moves: 20
Nodes searched: 8902
Time: 0.000 s (246.6 Mnps)
```

La FEN peut être donnée entre guillemets ou en plusieurs arguments, et
`moves` joue des coups (notation UCI) avant de compter :

```sh
prime perft 4 "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1"
prime perft 3 startpos moves e2e4 e7e5
```

**Isoler un bug avec divide.** On compare la sortie de `prime perft N <fen>` à
celle d'un moteur de référence (par exemple `go perft N` dans Stockfish). On
repère un coup dont le sous-total diffère, puis on descend dans son sous-arbre
avec `prime perft N-1 <fen> moves <coup>`, et ainsi de suite. À profondeur 1,
la liste montre directement le coup manquant ou en trop.

### Suite de référence

```sh
prime perft-suite
```

Compare perft aux valeurs du Chess Programming Wiki, à chaque profondeur, pour
les sept positions de référence (environ 8 s). Le code de sortie est non nul
en cas d'écart.

### Benchmark

```sh
prime bench            # perft puis recherche
prime bench perft      # perft seul
prime bench search     # recherche seule
```

**perft.** Mesure la vitesse de perft (environ 777 millions de nœuds) et
vérifie au passage chaque total. Au dernier niveau, les coups sont comptés sans
être joués (« bulk counting »), comme le font habituellement les perft de
moteurs : c'est possible parce que le générateur ne produit que des coups
légaux.

**Recherche.** Cherche chaque position de référence à une profondeur fixe. Le
nombre total de nœuds est une signature : il ne change que si la recherche ou
l'évaluation change. Il permettra de mesurer ce que gagneront le tri des coups
et la table de transposition (v0.4).

Résultats sur la machine de développement (un seul thread). Les temps varient
d'une exécution à l'autre : avec un code perft identique, la mesure de la v0.1
donnait 238 Mnps au total.

| perft              | profondeur |      nœuds | temps (s) |     vitesse |
|--------------------|-----------:|-----------:|----------:|------------:|
| startpos           |          6 | 119060324  |     0,331 | 360,0 Mnps  |
| kiwipete           |          5 | 193690690  |     0,432 | 448,8 Mnps  |
| position3          |          7 | 178633661  |     0,865 | 206,5 Mnps  |
| position4          |          5 | 15833292   |     0,042 | 374,6 Mnps  |
| position4-mirrored |          5 | 15833292   |     0,041 | 386,1 Mnps  |
| position5          |          5 | 89941194   |     0,215 | 418,1 Mnps  |
| position6          |          5 | 164075551  |     0,351 | 467,5 Mnps  |
| **total**          |            | 777068004  |     2,277 | **341,3 Mnps** |

| recherche          | profondeur |     nœuds | temps (s) |    vitesse | coup  | score    |
|--------------------|-----------:|----------:|----------:|-----------:|-------|----------|
| startpos           |          7 | 2149564   |     0,205 | 10,5 Mnps  | b1c3  | cp 95    |
| kiwipete           |          5 | 3562613   |     0,475 |  7,5 Mnps  | d5e6  | cp 315   |
| position3          |          8 | 3293758   |     0,307 | 10,7 Mnps  | b4f4  | cp 15    |
| position4          |          5 | 482267    |     0,083 |  5,8 Mnps  | c4c5  | cp -255  |
| position4-mirrored |          5 | 452207    |     0,060 |  7,5 Mnps  | c5c4  | cp -255  |
| position5          |          6 | 2689579   |     0,347 |  7,8 Mnps  | d7c8q | cp 330   |
| position6          |          5 | 1217184   |     0,142 |  8,6 Mnps  | c3d5  | cp 155   |
| **total**          |            | 13847172  |     1,618 | **8,6 Mnps** |     |          |

La recherche est environ 40 fois plus lente que perft par nœud : chaque nœud
est réellement joué, puis évalué ou développé, là où perft compte les coups du
dernier niveau sans les jouer. Les positions 4 et 4 symétrique donnent le même
score, comme attendu ; leurs nombres de nœuds diffèrent parce que les coups
y sont essayés dans un autre ordre.

## Tests

```sh
cargo test
```

Les tests sont compilés optimisés (profil `test` de `Cargo.toml`), avec les
assertions de debug actives. Ils prennent quelques secondes et couvrent :

- **perft sur les positions du Chess Programming Wiki** (position initiale,
  Kiwipete, positions 3, 4 et sa symétrique, 5 et 6), à toutes les
  profondeurs du tableau ci-dessous, jusqu'à 706 millions de nœuds ;
- **15 positions « pièges »** de Martin Sedlak et Steve Maughan : prises en
  passant illégales, roques donnant échec, promotions pour parer un échec,
  autopat, pats et mats ;
- `make_move` / `unmake_move` : restauration exacte de la position et
  cohérence du hash incrémental, sur tous les nœuds jusqu'à la profondeur 3 ;
- parties aléatoires : aller-retour FEN après chaque coup ;
- magic bitboards comparés à un calcul rayon par rayon, sur 64 000
  occupations aléatoires ; reproduction des nombres magiques par leur
  générateur ;
- cas particuliers de génération (clouages, double échec, prise en passant
  découvrant le roi sur sa rangée, roque à travers une case attaquée, mat,
  pat, promotions), lecture FEN (formes invalides rejetées) et UCI ;
- **évaluation** : position initiale à 0, symétrie exacte (une position et sa
  symétrique couleurs inversées ont la même évaluation), changement de signe
  avec le trait, phase de jeu, roi à l'abri en milieu de partie et centralisé
  en finale, tables vérifiées contre les fautes de recopie ;
- **recherche** : l'alpha-bêta donne exactement le score d'un minimax sans
  élagage (profondeurs 1 à 3 sur les sept positions de référence), en visitant
  bien moins de nœuds ; la variante principale est légale et mène à une
  feuille dont l'évaluation est le score annoncé ; le plateau est rendu
  intact ;
- **tactique et règles** : mat en un et en deux, préférence pour le mat le plus
  court, mat subi, racine matée ou pate, dame gagnée, pat évité, répétition
  réclamée par le camp perdant, règle des 50 coups (avec la priorité du mat),
  détection des répétitions sur le plateau et format des scores UCI ;
- **recherche pilotée par des limites** : un rapport par profondeur,
  identique à une recherche isolée à cette profondeur ; arrêt sur mat établi,
  limite de nœuds, délai, ordre d'arrêt (la profondeur 1 étant toujours
  terminée) ; coup forcé joué tout de suite ; restriction des coups de la
  racine ; budgets de temps de toutes les cadences ;
- **protocole UCI**, commande par commande : `position` (coups, FEN, erreurs),
  `go` sous toutes ses formes, `stop`, `isready` pendant une recherche,
  recherche infinie qui attend `stop`, `quit` pendant une recherche,
  `setoption` ;
- **UCI de bout en bout** (`tests/uci.rs`) : le programme est lancé comme le
  ferait une interface graphique, et piloté par son entrée et sa sortie
  standard (échange initial, courte partie, `stop` et `isready` pendant une
  recherche infinie, coup à la pendule rendu à temps, fin de l'entrée sans
  `quit`).

## Résultats perft : attendu et obtenu

Valeurs de référence :
[Chess Programming Wiki, Perft Results](https://www.chessprogramming.org/Perft_Results).
Les 40 vérifications (chaque position, de la profondeur 1 à la profondeur
indiquée) sont exactes.

| position | FEN | profondeur | attendu | obtenu | |
|---|---|---:|---:|---:|:-:|
| position initiale | `rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1` | 6 | 119 060 324 | 119 060 324 | ✅ |
| Kiwipete (position 2) | `r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1` | 5 | 193 690 690 | 193 690 690 | ✅ |
| position 3 | `8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1` | 7 | 178 633 661 | 178 633 661 | ✅ |
| position 4 | `r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1` | 6 | 706 045 033 | 706 045 033 | ✅ |
| position 4 symétrique | `r2q1rk1/pP1p2pp/Q4n2/bbp1p3/Np6/1B3NBn/pPPP1PPP/R3K2R b KQ - 0 1` | 6 | 706 045 033 | 706 045 033 | ✅ |
| position 5 | `rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8` | 5 | 89 941 194 | 89 941 194 | ✅ |
| position 6 | `r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0 10` | 5 | 164 075 551 | 164 075 551 | ✅ |

<details>
<summary>Détail de toutes les profondeurs (<code>prime perft-suite</code>)</summary>

```text
startpos: rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1
  depth 1: expected          20  got          20  ok      0.000 s
  depth 2: expected         400  got         400  ok      0.000 s
  depth 3: expected        8902  got        8902  ok      0.000 s
  depth 4: expected      197281  got      197281  ok      0.001 s
  depth 5: expected     4865609  got     4865609  ok      0.014 s
  depth 6: expected   119060324  got   119060324  ok      0.444 s
kiwipete: r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1
  depth 1: expected          48  got          48  ok      0.000 s
  depth 2: expected        2039  got        2039  ok      0.000 s
  depth 3: expected       97862  got       97862  ok      0.000 s
  depth 4: expected     4085603  got     4085603  ok      0.010 s
  depth 5: expected   193690690  got   193690690  ok      0.592 s
position3: 8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1
  depth 1: expected          14  got          14  ok      0.000 s
  depth 2: expected         191  got         191  ok      0.000 s
  depth 3: expected        2812  got        2812  ok      0.000 s
  depth 4: expected       43238  got       43238  ok      0.000 s
  depth 5: expected      674624  got      674624  ok      0.003 s
  depth 6: expected    11030083  got    11030083  ok      0.070 s
  depth 7: expected   178633661  got   178633661  ok      1.277 s
position4: r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1
  depth 1: expected           6  got           6  ok      0.000 s
  depth 2: expected         264  got         264  ok      0.000 s
  depth 3: expected        9467  got        9467  ok      0.000 s
  depth 4: expected      422333  got      422333  ok      0.001 s
  depth 5: expected    15833292  got    15833292  ok      0.051 s
  depth 6: expected   706045033  got   706045033  ok      2.333 s
position4-mirrored: r2q1rk1/pP1p2pp/Q4n2/bbp1p3/Np6/1B3NBn/pPPP1PPP/R3K2R b KQ - 0 1
  depth 1: expected           6  got           6  ok      0.000 s
  depth 2: expected         264  got         264  ok      0.000 s
  depth 3: expected        9467  got        9467  ok      0.000 s
  depth 4: expected      422333  got      422333  ok      0.001 s
  depth 5: expected    15833292  got    15833292  ok      0.060 s
  depth 6: expected   706045033  got   706045033  ok      2.466 s
position5: rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8
  depth 1: expected          44  got          44  ok      0.000 s
  depth 2: expected        1486  got        1486  ok      0.000 s
  depth 3: expected       62379  got       62379  ok      0.000 s
  depth 4: expected     2103487  got     2103487  ok      0.015 s
  depth 5: expected    89941194  got    89941194  ok      0.296 s
position6: r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0 10
  depth 1: expected          46  got          46  ok      0.000 s
  depth 2: expected        2079  got        2079  ok      0.000 s
  depth 3: expected       89890  got       89890  ok      0.000 s
  depth 4: expected     3894594  got     3894594  ok      0.012 s
  depth 5: expected   164075551  got   164075551  ok      0.481 s

All 40 checks passed in 8.1 s.
```

</details>

Les 15 positions pièges (`tests/perft.rs`) donnent elles aussi exactement les
valeurs attendues.

## Architecture

```text
src/
├── lib.rs            déclaration des modules, nom, version et auteur du moteur
├── main.rs           exécutable : mode UCI, search, eval, perft, perft-suite, bench
├── types.rs          Color, PieceType, Piece, Square, CastlingRights, description des roques
├── bitboard.rs       Bitboard (u64), constantes de colonnes et rangées, itération sur les cases
├── attacks/
│   ├── mod.rs        attaques des pièces sautantes, tables between/line
│   └── magic.rs      magic bitboards des fous et des tours
├── zobrist.rs        clés de hachage Zobrist, générées à la compilation
├── board/
│   ├── mod.rs        Board : bitboards et mailbox, attaques, échecs, hash, répétitions
│   ├── fen.rs        lecture et écriture FEN, validation de la position
│   └── makemove.rs   make_move / unmake_move
├── moves.rs          Move (16 bits) et MoveList (tableau sur la pile)
├── movegen.rs        génération des coups légaux
├── perft.rs          perft, divide, positions de référence
├── eval/
│   ├── mod.rs        évaluation : matériel, phase de jeu, interpolation
│   └── psqt.rs       tables de position, construites à la compilation
├── search.rs         négamax alpha-bêta, scores de mat, variante principale, limites et arrêt
├── timeman.rs        gestion du temps : budget de chaque coup
└── uci.rs            protocole UCI, recherche dans un fil d'exécution à part
tests/
├── perft.rs          tests perft (positions CPW et positions pièges)
└── uci.rs            tests UCI de bout en bout, sur le programme compilé
```

Quelques choix techniques :

- **Coups légaux directement.** Les échecs et les clouages sont calculés avant
  de générer les coups, ce qui restreint d'emblée les destinations de chaque
  pièce. Aucun coup n'est joué puis annulé pour tester sa légalité, sauf la
  prise en passant, simulée sur un bitboard.
- **Magic bitboards figés.** Les nombres magiques sont des constantes trouvées
  par une recherche aléatoire à graine fixe. Le générateur est conservé dans
  les tests, qui vérifient qu'il redonne exactement ces constantes. Au
  démarrage, il ne reste qu'à remplir les tables (moins de 1 ms).
- **Hash et répétitions.** Le hash Zobrist incrémental sert déjà à détecter
  les répétitions, et servira la table de transposition (v0.4). La case de
  prise en passant n'est enregistrée que si une prise est réellement possible,
  pour que deux positions identiques aient le même hash. La recherche des
  répétitions ne remonte que jusqu'au dernier coup irréversible (prise ou coup
  de pion), et ne compare qu'une position sur deux (même camp au trait).
- **Évaluation interpolée.** Chaque terme a une valeur de milieu de partie et
  une valeur de finale, mélangées selon la phase de jeu (cavalier et fou 1,
  tour 2, dame 4 ; 24 au départ). Le roi passe ainsi progressivement de sa
  table de milieu de partie à sa table de finale, sans le saut brutal d'un
  critère « finale ou pas ». Les tables de position sont calculées à la
  compilation pour chaque couleur.
- **Scores de mat relatifs à la racine.** Un mat en n demi-coups vaut
  `31000 - n` : le moteur préfère le mat le plus rapide et, s'il est perdu,
  retarde le mat le plus possible. L'affichage UCI les convertit en coups
  (`mate 2`, `mate -1`).
- **Mats vus jusqu'aux feuilles.** Les coups sont générés avant de tester la
  profondeur : une feuille sans coup légal est reconnue comme mat ou pat au
  lieu d'être évaluée. Sinon, un mat donné au dernier demi-coup passerait
  inaperçu. La génération étant très rapide, le coût reste modéré.
- **Nulle dès la première répétition.** Dans l'arbre, une position déjà vue
  vaut nulle : si elle se répète une fois, elle peut se répéter encore. C'est
  la convention de la plupart des moteurs, plus simple et plus prudente que
  d'attendre la troisième occurrence.
- **Un fil pour lire, un fil pour chercher.** Le fil principal lit les
  commandes UCI ; `go` confie une copie de la position et le moteur de
  recherche à un fil dédié, qui écrit ses lignes `info` et `bestmove` puis rend
  le moteur de recherche en se terminant. `stop` lève un drapeau atomique
  partagé, consulté à chaque nœud ; le temps, plus coûteux à lire, n'est
  consulté que tous les 1024 nœuds. Chaque ligne est écrite d'un bloc et
  envoyée aussitôt.
- **Profondeurs croissantes, version minimale.** Pour pouvoir s'arrêter à tout
  moment avec un coup sûr, `go` cherche à la profondeur 1, puis 2, 3… et garde
  le résultat de la dernière profondeur terminée. En v0.3, chaque profondeur
  repart de zéro, ce qui coûte de 5 à 20 % de nœuds en plus (selon la
  position) qu'une recherche directe à la profondeur finale. La v0.4 en fera
  un vrai approfondissement itératif : la variante de la profondeur
  précédente et la table de transposition guideront le tri des coups, et la
  gestion du temps sera revue en conséquence.
- **Prête pour la suite.** Les coups tiennent sur 16 bits (entrées de table
  compactes), l'historique de `unmake_move` accueillera le coup nul (v0.5) et
  le moteur de recherche (`Searcher`) conserve ses tables d'une recherche à
  l'autre, comme le fera la table de transposition.

## Feuille de route

| version | contenu |
|---------|---------|
| v0.1 | plateau en bitboards, FEN, coups légaux, make/unmake, perft |
| v0.2 | évaluation (matériel et tables de position), négamax avec élagage alpha-bêta |
| **v0.3** | protocole UCI complet (`uci`, `isready`, `position`, `go`, `stop`, `quit`), gestion du temps (**cette version**) |
| v0.4 | approfondissement itératif, tri des coups (MVV-LVA), table de transposition, recherche de quiescence |
| v0.5 | coups killers, historique, réductions des coups tardifs, coup nul |
| v0.6 | évaluation raffinée |
| v1.0 | réseau NNUE, multithread, tournois automatisés avec cutechess-cli |
