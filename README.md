# Prime

**Prime** est un moteur d'échecs écrit en Rust, à partir de zéro et sans
aucune dépendance externe. Il parle le protocole UCI et se construit version
par version : la v0.1 pose les fondations, avec une représentation du plateau
en bitboards, une génération exacte des coups légaux et les outils perft qui
le prouvent. La recherche et l'évaluation arrivent à partir de la v0.2.

## Fonctionnalités de la v0.1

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

### Mode UCI

Sans argument, Prime attend des commandes UCI sur l'entrée standard :

```text
$ prime
uci
id name Prime 0.1.0
id author Axel Besombes
uciok
isready
readyok
quit
```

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
prime bench
```

Mesure la vitesse de perft (environ 777 millions de nœuds) et vérifie au
passage chaque total. Au dernier niveau, les coups sont comptés sans être joués
(« bulk counting »), comme le font habituellement les perft de moteurs : c'est
possible parce que le générateur ne produit que des coups légaux.

Résultat sur la machine de développement (un seul thread) :

| position           | profondeur |      nœuds | temps (s) |     vitesse |
|--------------------|-----------:|-----------:|----------:|------------:|
| startpos           |          6 | 119060324  |     0,459 | 259,3 Mnps  |
| kiwipete           |          5 | 193690690  |     0,686 | 282,4 Mnps  |
| position3          |          7 | 178633661  |     1,239 | 144,1 Mnps  |
| position4          |          5 | 15833292   |     0,053 | 298,1 Mnps  |
| position4-mirrored |          5 | 15833292   |     0,063 | 252,3 Mnps  |
| position5          |          5 | 89941194   |     0,346 | 259,8 Mnps  |
| position6          |          5 | 164075551  |     0,419 | 391,8 Mnps  |
| **total**          |            | 777068004  |     3,265 | **238,0 Mnps** |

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
  pat, promotions), lecture FEN (formes invalides rejetées) et UCI.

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
├── main.rs           exécutable : mode UCI, perft, perft-suite, bench
├── types.rs          Color, PieceType, Piece, Square, CastlingRights, description des roques
├── bitboard.rs       Bitboard (u64), constantes de colonnes et rangées, itération sur les cases
├── attacks/
│   ├── mod.rs        attaques des pièces sautantes, tables between/line
│   └── magic.rs      magic bitboards des fous et des tours
├── zobrist.rs        clés de hachage Zobrist, générées à la compilation
├── board/
│   ├── mod.rs        Board : bitboards et mailbox, attaques, échecs, hash
│   ├── fen.rs        lecture et écriture FEN, validation de la position
│   └── makemove.rs   make_move / unmake_move
├── moves.rs          Move (16 bits) et MoveList (tableau sur la pile)
├── movegen.rs        génération des coups légaux
├── perft.rs          perft, divide, positions de référence
└── uci.rs            protocole UCI (minimal en v0.1)
tests/
└── perft.rs          tests perft (positions CPW et positions pièges)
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
- **Prête pour la suite.** Le hash Zobrist incrémental servira la table de
  transposition (v0.4) et la détection des répétitions. La case de prise en
  passant n'est enregistrée que si une prise est réellement possible, pour que
  deux positions identiques aient le même hash. Les coups tiennent sur 16 bits
  (entrées de table compactes) et l'historique de `unmake_move` accueillera le
  coup nul (v0.5).

## Feuille de route

| version | contenu |
|---------|---------|
| **v0.1** | plateau en bitboards, FEN, coups légaux, make/unmake, perft (**cette version**) |
| v0.2 | évaluation (matériel et tables de position), négamax avec élagage alpha-bêta |
| v0.3 | protocole UCI complet (`uci`, `isready`, `position`, `go`, `stop`, `quit`) |
| v0.4 | approfondissement itératif, tri des coups (MVV-LVA), table de transposition, recherche de quiescence |
| v0.5 | coups killers, historique, réductions des coups tardifs, coup nul |
| v0.6 | évaluation raffinée |
| v1.0 | réseau NNUE, multithread, tournois automatisés avec cutechess-cli |
