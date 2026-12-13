# Prime

[![Tests](https://github.com/axl01mng/Prime/actions/workflows/tests.yml/badge.svg)](https://github.com/axl01mng/Prime/actions/workflows/tests.yml)

**Prime** est un moteur d'échecs écrit en Rust, à partir de zéro et sans
aucune dépendance externe. Il parle le protocole UCI, se branche sur toutes
les interfaces graphiques d'échecs, et joue aussi dans le navigateur.

**[Jouer contre Prime en ligne](https://axl01mng.github.io/Prime/)** ·
[Télécharger](https://github.com/axl01mng/Prime/releases/latest) ·
[Compiler](#compiler) · [Utilisation](#utilisation)

![La page de Prime dans le navigateur : une partie en cours, Prime réfléchit](web/capture.png)

| | |
|---|---|
| **Force** | environ 2980 Elo sur l'échelle de Stockfish 19 bridé (`UCI_Elo`) pour la v1.4 : 33,7 % des points contre Stockfish réglé à 3100, sur 600 parties à 10 s plus 0,1 s par coup ; la v1.5 gagne environ 61 Elo contre la v1.4 (58,8 % des points sur 600 parties) |
| **Évaluation** | un réseau de neurones (NNUE) appris sur 70 millions de positions tirées de ses propres parties, par un entraîneur écrit en Rust lui aussi |
| **Recherche** | alpha-bêta avec table de transposition, élagages, réductions et extensions (dont les extensions singulières, simples, doubles ou négatives), sur un ou plusieurs fils ; temps de réflexion adapté au déroulement de la recherche ; 2,1 millions de nœuds par seconde sur un fil |
| **Théorie** | tables de finales Syzygy, livre intégré de 40 variantes vérifiées par ses propres recherches, livres Polyglot |
| **Pour jouer** | 21 niveaux de force, de 380 à 2810 Elo environ, et une page autonome pour jouer dans le navigateur (WebAssembly) |
| **Code** | 20 000 lignes de Rust sans dépendance, 272 tests, compilé et testé sous Linux, Windows et macOS à chaque envoi |

## Version par version

Prime se construit version par version. La v0.1 a posé les fondations : un
plateau en bitboards, une
génération exacte des coups légaux et les outils perft qui le prouvent. La
v0.2 lui apprend à jouer : Prime évalue une position et cherche le meilleur
coup avec un négamax à élagage alpha-bêta. Depuis la v0.3, il parle le
protocole UCI complet et se branche sur une interface graphique (Arena,
Cute Chess, BanksiaGUI…) pour jouer des parties à la pendule. La v0.4 rend la
recherche plus juste et plus économe : approfondissement itératif, table de
transposition, tri des coups et recherche de quiescence. À profondeur égale,
elle visite environ dix fois moins de nœuds et ne s'arrête plus au milieu d'un
échange. La v0.5 rend la recherche sélective : coups killers, historique,
réductions des coups tardifs et coup nul. Dans le même temps, elle va de 5 à 9
demi-coups plus loin, et elle a battu la v0.4 avec 83,5 % des points sur 200
parties rapides. La v0.6 affine l'évaluation : structure de pions, pions
passés, mobilité des pièces, sécurité du roi et connaissance des finales.
Chaque position lui coûte plus cher à évaluer et elle voit un peu moins loin,
mais elle juge mieux ce qu'elle voit : elle a battu la v0.5 avec 72 % des
points sur 200 parties rapides. La v0.7 apporte les tournois automatisés :
Prime tire lui-même un livre de 5000 ouvertures équilibrées, et un script fait
jouer deux versions l'une contre l'autre sous l'arbitrage de cutechess-cli
pour mesurer leur écart d'Elo. Rejoué ainsi sur 1000 parties à 10 s plus 0,1 s
par coup, le match de la v0.6 contre la v0.5 donne 80 % des points à la v0.6,
environ +242 Elo. La v0.8 cherche sur plusieurs fils d'exécution à la fois,
qui se partagent la table de transposition sans verrou (« Lazy SMP »). Contre
elle-même sur un seul fil, à la même cadence, elle marque 64 % des points avec
2 fils (environ +98 Elo) et 74 % avec 4 fils (environ +182 Elo). La v0.9
remplace l'évaluation écrite à la main par un réseau de neurones (NNUE)
entièrement fait maison : Prime a joué 189 591 parties contre lui-même pour
noter 14 millions de positions, et son propre entraîneur, écrit en Rust, en a
tiré le réseau intégré à l'exécutable. Contre la v0.8, elle marque 61,6 % des
points sur 350 parties, environ +82 Elo. La v1.0 apprend un second réseau sur
les parties de la v0.9 : contre elle, elle marque 63,2 % des points sur 310
parties, environ +94 Elo, et fait jeu égal avec Stockfish 19 réglé à 2700 Elo
(49,2 % des points sur 200 parties à 10 s plus 0,1 s par coup). La v1.1
affine la recherche (évaluation des échanges, élagages près de l'horizon,
fenêtres d'aspiration, extension des échecs, historique des suites de
coups) : dans le même temps, elle va de 5 à 9 demi-coups plus loin. Contre la
v1.0, elle marque 84,7 % des points sur 85 parties, environ +297 Elo ; contre
Stockfish réglé à 2900 Elo, 31,3 % des points sur 200 parties, soit environ
70 Elo de plus que la v1.0 sur cette échelle. La v1.2 apprend un troisième
réseau, sur 20 millions de positions tirées des parties de la v1.1 : contre
elle, elle marque 73,2 % des points sur 151 parties, environ +174 Elo.
Elle apprend aussi la théorie, aux deux
bouts de la partie : les tables de finales Syzygy lui donnent le résultat
exact des positions de 7 pièces au plus (selon les tables installées), et un
livre de 40 variantes, vérifiées coup par coup par ses propres recherches,
lui fait jouer les ouvertures classiques ; elle lit aussi les livres au
format Polyglot. Enfin, on peut jouer contre elle : elle cherche plusieurs
variantes à la fois, joue à 21 niveaux de force, de 400 Elo
environ à sa pleine force, et une page web la fait jouer dans le navigateur,
sans rien installer. Contre Stockfish réglé à 2900 Elo, elle marque 52,2 %
des points sur 200 parties : environ 150 Elo de plus que la v1.1 sur cette
échelle. La v1.3 ne touche pas au moteur : elle l'ouvre au public. GitHub
compile et teste Prime sous Linux, Windows et macOS à chaque envoi, construit
les exécutables des trois systèmes à chaque version, et met en ligne la page
pour jouer contre lui ; les matchs entre versions sont désormais arbitrés par
fastchess. La v1.4 apprend deux nouveaux réseaux, le dernier sur 70 millions
de positions, et affine la recherche : historiques gardés d'un coup à
l'autre, extensions singulières, temps de réflexion adapté au déroulement de
la recherche. Chaque changement a dû gagner son SPRT pour être gardé.
Contre la v1.3, elle marque 75,8 % des points sur 600 parties
(+354 −44 =202), environ +199 Elo ; contre Stockfish réglé à 3100 Elo,
33,7 % des points sur 600 parties : environ 2980 sur cette échelle, 65 Elo
de plus que la v1.2 et la v1.3. Comme pour la v1.1, le gain mesuré contre sa
propre version précédente ne se retrouve qu'en partie contre un autre moteur.
La v1.5 dose les extensions singulières : un coup nettement le seul bon est
cherché deux demi-coups plus loin, un coup qui coupe déjà un demi-coup moins
loin. Elle calcule aussi le réseau en AVX2 dans tous les exécutables pour
PC, et apporte l'outil d'un réglage automatique des paramètres (SPSA) ; des
sept essais de la recherche, deux ont gagné leur SPRT. Contre la v1.4, elle
marque 58,8 % des points sur 600 parties (+182 −77 =341), environ +61
Elo. Elle n'a pas encore été remesurée contre Stockfish : la v1.4 se
situait vers 2980 sur son échelle.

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

### Recherche efficace (v0.4)

- **Approfondissement itératif** : chaque profondeur essaie d'abord le
  meilleur coup de la précédente, et la table de transposition lui fournit le
  meilleur coup déjà trouvé dans les positions déjà rencontrées. Une profondeur
  interrompue par le temps n'est plus perdue, pourvu que son premier coup ait
  été entièrement cherché.
- **Table de transposition** : 16 Mo par défaut (option `Hash`, de 1 à
  4096 Mo), entrées de 16 octets. Elle coupe les positions dont le score est
  déjà connu, et se conserve d'un coup à l'autre pendant la partie ;
  `ucinewgame` et `Clear Hash` la vident.
- **Tri des coups** : le coup de la table d'abord, puis les prises et les
  promotions en dame, de la victime la plus précieuse à l'attaquant le moins
  précieux (MVV-LVA), puis les coups calmes.
- **Recherche de quiescence** : aux feuilles, la recherche continue sur les
  prises et les promotions en dame jusqu'à une position calme. Le camp au trait
  peut aussi s'en tenir à l'évaluation statique (« stand pat ») ; en échec,
  toutes les parades sont examinées, et mats et pats sont reconnus.
- Lignes `info` enrichies : `seldepth`, la plus grande profondeur atteinte
  (quiescence comprise), et `hashfull`, le remplissage de la table en pour
  mille.

### Recherche sélective (v0.5)

- **Coups killers** : pour chaque demi-coup depuis la racine, les deux
  derniers coups tranquilles qui y ont provoqué une coupure sont essayés
  juste après les prises.
- **Historique** : les autres coups tranquilles sont triés selon leur succès
  passé dans toute la recherche (coupures obtenues, essais infructueux).
- **Fenêtres nulles** (PVS) : après le premier coup, chaque coup est d'abord
  testé à moindre coût (« fait-il mieux que le meilleur coup actuel ? »), et
  cherché complètement seulement si c'est le cas.
- **Réductions des coups tardifs** (LMR) : les coups tranquilles essayés
  tard, a priori moins bons grâce au tri, sont cherchés moins profondément,
  et de nouveau à pleine profondeur s'ils surprennent.
- **Coup nul** : quand le camp au trait est si bien placé que même en passant
  son tour il garde l'avantage (recherche réduite), la position est coupée
  sans examiner ses coups. Jamais en échec ni en finale de pions (zugzwang).

### Évaluation raffinée (v0.6)

- **Structure de pions** : pions doublés, isolés et arriérés pénalisés.
- **Pions passés** : bonus qui croît avec la rangée du pion ; en finale, il
  augmente encore quand le roi adverse est loin de la case devant le pion et
  que son propre roi en est proche.
- **Mobilité** : cavaliers, fous, tours et dames sont récompensés selon le
  nombre de cases qu'ils atteignent, sans compter celles qu'occupe leur camp
  ni celles que contrôle un pion adverse.
- **Pièces** : paire de fous, tours sur colonne ouverte ou demi-ouverte.
- **Sécurité du roi** (milieu de partie) : bouclier de pions devant le roi,
  et attaques des pièces adverses sur les cases qui l'entourent ; le malus
  croît comme le carré de l'attaque, dès que deux pièces y participent.
- **Finales** : une pièce mineure seule, ou deux cavaliers contre un roi seul,
  ne peuvent pas gagner (évaluation nulle) ; l'évaluation est réduite dans les
  finales sans pion où l'avance est trop faible (tour contre fou…) et avec des
  fous de couleurs opposées. Contre un roi seul, elle guide le mat : roi
  adverse repoussé vers le bord, ou vers un coin de la couleur du fou avec fou
  et cavalier, et rois rapprochés.
- `prime eval` détaille chaque terme, en milieu de partie et en finale.

### Tournois automatisés (v0.7)

- **Matchs entre versions** : `tournament/match.sh` fait jouer deux versions
  de Prime l'une contre l'autre, arbitrées par
  [cutechess-cli](https://github.com/cutechess/cutechess). Une version est une
  révision git (`v0.6.0`, `main`, un commit), l'arbre de travail ou un
  exécutable ; chaque révision est compilée une fois, puis gardée en cache.
- **Ouvertures équilibrées** : `prime openings` tire des positions de début de
  partie (8 demi-coups, chacun proche du meilleur coup), gardées si une
  recherche plus profonde les juge équilibrées. Le livre
  `tournament/openings.epd` en contient 5000 ; chaque ouverture est jouée deux
  fois, couleurs inversées.
- **Résultats chiffrés** : écart d'Elo avec son intervalle de confiance, ou
  test séquentiel (SPRT) qui s'arrête dès que les parties ont tranché ; bilan
  des fins de partie anormales (temps dépassé, coup illégal, plantage).

### Recherche parallèle (v0.8)

- **Plusieurs fils de recherche** : option UCI `Threads` (1 par défaut, de 1
  à 256). Tous les fils cherchent la même position et partagent la table de
  transposition (« Lazy SMP ») : chacun profite de ce que les autres y
  inscrivent. Le fil principal gère le temps, envoie les lignes `info` et
  donne le coup.
- **Table de transposition partagée sans verrou** : les fils y lisent et
  écrivent en même temps, sans s'attendre ; une entrée abîmée par deux
  écritures simultanées est reconnue et ignorée.
- Avec un seul fil, la recherche est exactement celle de la v0.7 (le
  benchmark visite les mêmes nœuds).
- `prime bench search <fils>` mesure la recherche sur plusieurs fils, et
  `tournament/match.sh --threads` fait jouer des moteurs multithreads.

### Réseau de neurones (v0.9)

- **Évaluation par un réseau de neurones** (NNUE) : 768 entrées (chaque pièce
  possible sur chaque case, vue par chaque camp), une couche cachée de 256
  neurones par camp, une sortie. Le réseau est intégré à l'exécutable
  (`nets/prime.nnue`, 386 Ko) et remplace l'évaluation écrite à la main, qui
  reste disponible (option UCI `Use NNUE`).
- **Calcul incrémental en entiers** : un coup ne change que deux à quatre
  entrées. La recherche met donc à jour les accumulateurs du réseau au lieu de
  tout recalculer, et seulement pour les positions qu'elle évalue vraiment.
  Les poids sont des entiers de 16 bits : le calcul est exact, et le même sur
  toutes les machines.
- **Données faites maison** : `prime datagen` fait jouer Prime contre
  lui-même, plusieurs parties à la fois, et enregistre les positions calmes
  avec le score de sa recherche et le résultat de la partie.
- **Entraîneur en Rust** : `prime train` apprend le réseau sur ces positions
  (descente de gradient avec Adam, calcul réparti sur tous les cœurs), sans
  aucune bibliothèque, puis l'arrondit au format du moteur.
- **Connaissances de finale gardées** : le réseau ignore que roi et cavalier
  ne peuvent pas mater un roi seul, et ne sait pas mater avec fou et cavalier.
  Sa sortie passe donc par le facteur d'échelle de l'évaluation classique
  (0 quand le camp qui mène ne peut pas gagner), et contre un roi seul,
  l'évaluation classique prend le relais.
- `prime eval` donne aussi l'évaluation du réseau.

### Finitions (v1.0)

- **Réseau de deuxième génération** : la v0.9 a joué 130 737 parties contre
  elle-même, avec son réseau cette fois, et un nouveau réseau a appris sur ces
  10 millions de positions. Il remplace le premier : 63,2 % des points sur
  310 parties contre la v0.9, environ +94 Elo.
- **Force mesurée contre Stockfish** : à 10 s plus 0,1 s par coup, la v1.0
  fait jeu égal avec Stockfish 19 réglé à 2700 Elo (49,2 % des points sur 200
  parties), là où la v0.7 faisait jeu égal avec le réglage 2600 (voir
  [Tournois](#tournois)).
- **Matchs contre d'autres moteurs** : `tournament/match.sh` envoie des
  options UCI à chaque moteur (`--option1`, `--option2`) et nomme les joueurs
  (`--name1`, `--name2`).
- **Version publiable** : documentation relue, exécutable Windows prêt à
  l'emploi joint à la version publiée sur GitHub.

### Recherche affinée (v1.1)

- **Évaluation des échanges** (SEE, « static exchange evaluation ») : sans
  jouer aucun coup, Prime calcule ce que rapporte une prise une fois toutes
  les reprises jouées sur la case, pièces cachées derrière les premières
  comprises (rayons X). Les prises qui perdent du matériel sont essayées après
  les coups tranquilles, et la quiescence les ignore.
- **Élagages près de l'horizon** : à quelques demi-coups de la fin de la
  recherche, l'évaluation statique suffit pour couper une position qui
  dépasse largement bêta, et pour écarter les coups tranquilles qui ne peuvent
  pas ramener le score jusqu'à alpha, les coups tranquilles essayés le plus
  tard et les coups qui perdent trop de matériel. Jamais sur la variante
  principale, ni en échec, ni pour un coup qui donne échec.
- **Coup nul plus hardi** : la recherche qui vérifie la coupure est d'autant
  plus réduite que la profondeur est grande et que l'évaluation dépasse
  bêta.
- **Fenêtres d'aspiration** : à partir de la profondeur 4, la racine est
  cherchée dans une fenêtre étroite autour du score de la profondeur
  précédente, élargie si le score en sort.
- **Profondeur ajustée** : un coup qui donne échec est cherché un demi-coup
  plus loin, la réponse étant forcée ; une position que la table de
  transposition ne connaît pas, un demi-coup moins loin.
- **Historique des suites de coups** : un coup tranquille est aussi noté
  d'après les deux coups qui le précèdent dans la ligne, la réponse à tel
  coup de l'adversaire ou la suite de tel coup de son propre camp. Cette note
  règle aussi la réduction des coups tardifs.
- **Quiescence plus économe** : les prises perdantes, et celles qui ne
  peuvent pas ramener le score jusqu'à alpha, sont écartées ; la table de
  transposition y coupe aussi.
- **Plus profonde, plus forte** : dans le même temps, la v1.1 va de 5 à 9
  demi-coups plus loin que la v1.0 (voir [Benchmark](#benchmark)). Contre
  elle, 84,7 % des points sur 85 parties (environ +297 Elo) ; contre
  Stockfish 19 réglé à 2900 Elo, 31,3 % des points sur 200 parties, soit
  environ 70 Elo de plus que la v1.0 sur cette échelle (voir
  [Tournois](#tournois)).

### Réseau de troisième génération (v1.2)

- **Un réseau mieux instruit** : le troisième réseau de Prime a appris sur
  20 millions de positions, deux fois plus que le précédent, notées dans
  236 998 parties de la v1.1 contre elle-même (voir
  [Entraîner le réseau](#entraîner-le-réseau)). Contre la v1.1, la v1.2
  marque 73,2 % des points sur 151 parties, environ +174 Elo.
- **Élagages essayés un par un** : cinq réglages des élagages et du coup nul
  ont été mesurés chacun par un SPRT contre la valeur en place (voir
  [Tournois](#tournois)). Aucun n'a apporté de gain mesurable : les valeurs
  de la v1.1 restent en place.
- **Contre Stockfish** : contre Stockfish 19 réglé à 2900 Elo, 52,2 % des
  points sur 200 parties (+72 −63 =65), soit environ 2915 sur cette échelle
  et 150 Elo de plus que la v1.1 (voir [Tournois](#tournois)).

### Finales et ouvertures (v1.2)

- **Tables de finales Syzygy** : Prime lit lui-même, sans bibliothèque
  externe, les tables de Ronald de Man, le format de référence des moteurs
  d'échecs. Pour toute position de 7 pièces au plus, rois compris, elles
  donnent le résultat avec un jeu parfait, et la distance jusqu'au prochain
  coup qui remet à zéro le compteur des 50 coups (prise ou coup de pion).
  Les tables se téléchargent à part (environ 1 Go jusqu'à 5 pièces, 150 Go
  pour 6, 17 To pour 7) ; l'option UCI `SyzygyPath` indique leur dossier
  (voir [Tables de finales](#tables-de-finales)).
- **Finales jouées sans faute** : quand la position à jouer est dans les
  tables, Prime ne cherche que les coups qui gardent le meilleur résultat,
  et parmi les gains, ceux qui aboutissent avant la règle des 50 coups ; le
  score annoncé est celui des tables. Dans l'arbre, dès qu'une prise ou un
  coup de pion fait entrer une position dans les tables, son résultat exact
  remplace la recherche.
- **Règle des 50 coups** : un gain qui demanderait plus de 50 coups sans
  prise ni coup de pion est compté comme une nulle, tout comme une perte qui
  en demanderait autant (option `Syzygy50MoveRule`, comme dans les autres
  moteurs) ; la recherche préfère tout de même un tel gain à une nulle
  franche.
- **Livre d'ouvertures intégré** : 40 variantes classiques de 10 à 15 coups,
  écrites en notation algébrique dans un fichier texte compilé avec Prime :
  partie espagnole (cinq variantes), italienne, deux cavaliers, écossaise,
  Petrov ; sicilienne (Najdorf, Sveshnikov, Scheveningen, dragon, dragon
  accéléré) ; française, Caro-Kann, scandinave, Pirc ; gambit dame refusé et
  accepté, slave, semi-slave, système de Londres ; nimzo-, ouest- et
  est-indienne, Grünfeld, catalane ; anglaise et Réti. Dans une position,
  chaque coup est joué en proportion du nombre de variantes qui le jouent :
  Prime varie ses ouvertures d'une partie à l'autre, et retrouve le livre
  quel que soit l'ordre des coups (voir
  [Livre d'ouvertures](#livre-douvertures)).
- **Livre vérifié par Prime** : chacun des 808 coups du livre a été cherché
  à la profondeur 16 (`prime book verify`) : 4 seulement sont jugés plus
  d'un pion moins bons que le choix de la recherche (1,6 pion au plus), des
  coups de théorie que Prime juge autrement. Les défenses dont il juge la
  position finale nettement meilleure pour les blancs (d'un pion ou plus) ne
  servent qu'aux blancs : Prime sait y répondre, mais ne les choisit pas avec
  les noirs.
- **Livres Polyglot** : l'option `Book File` remplace le livre intégré par
  un livre au format Polyglot (`.bin`), celui que lisent la plupart des
  interfaces, et `prime book export` écrit le livre intégré dans ce format.
  En UCI, l'option `OwnBook` active le livre (désactivé par défaut depuis
  la v1.4) ; la partie contre Prime de la page web le garde.
- **Notation algébrique** : lecture et écriture des coups comme dans un
  livre d'échecs (`Nf3`, `exd5`, `O-O`, `e8=Q+`), ambiguïtés levées (`Nbd7`,
  `R1e2`).

### Jouer contre Prime (v1.2)

- **21 niveaux de force** : du niveau 0 au niveau 20 (option `Skill Level`),
  Prime joue moins bien sur demande, sans pour autant jouer n'importe quoi.
  Sa recherche est bridée en profondeur, et son coup est tiré au sort parmi
  ses meilleurs, avec d'autant plus de liberté que le niveau est bas ; un mat
  qu'il voit est toujours joué. Au niveau 20, il joue de toute sa force. Les
  options `UCI_LimitStrength` et `UCI_Elo` choisissent le niveau d'après une
  force en points Elo, mesurée contre Stockfish : environ 380 au niveau 0,
  2180 au niveau 10 et 2810 au niveau 19 (voir
  [Niveaux de force](#niveaux-de-force)).
- **Plusieurs variantes** : avec l'option `MultiPV`, Prime cherche les n
  meilleurs coups, chacun avec son score et sa variante, pour analyser une
  position dans une interface (voir [Plusieurs variantes](#plusieurs-variantes)).
- **Dans le navigateur** : une page web, un seul fichier à ouvrir, fait
  jouer Prime contre soi sans rien installer. Le moteur, compilé en
  WebAssembly, calcule sur la machine du joueur : rien n'est envoyé nulle
  part. Niveau, temps de réflexion, livre d'ouvertures, reprise d'un coup,
  copie de la partie ; à la souris, au doigt ou au clavier (voir
  [Jouer dans le navigateur](#jouer-dans-le-navigateur)).

### Vitrine GitHub (v1.3)

- **Tests automatiques** : à chaque envoi sur GitHub, Prime est compilé et
  testé sous Linux, Windows et macOS (GitHub Actions) ; la mise en forme du
  code, les avertissements de Clippy, la plus ancienne version de Rust
  annoncée (1.70) et la construction de la page sont vérifiés aussi. Le
  benchmark de recherche y tourne sur les trois systèmes, et sa signature
  doit être partout celle qu'annonce le dépôt (`tests/bench-signature.txt`,
  5 482 085 nœuds en v1.3) : sur un fil, la recherche est déterministe (voir
  [Intégration continue](#intégration-continue)).
- **Exécutables pour trois systèmes** : quand une version est marquée d'un
  tag, GitHub compile Prime pour Windows, Linux (x86-64 et ARM64) et macOS
  (puce Apple et Intel), construit la page pour le navigateur, et prépare la
  release avec ces fichiers et leurs empreintes SHA-256.
- **Jouer en ligne** : la page est publiée sur GitHub Pages, à l'adresse
  <https://axl01mng.github.io/Prime/>, à chaque nouvelle version.
- **Arbitre fastchess** : `tournament/match.sh` fait arbitrer les matchs par
  [fastchess](https://github.com/Disservin/fastchess), plus récent que
  cutechess-cli et conçu pour les cadences rapides ; cutechess-cli reste
  possible (voir [Tournois](#tournois)).

### Deux réseaux et une recherche plus fine (v1.4)

- **Deux nouveaux réseaux** : le quatrième réseau de Prime a appris sur
  50 millions de positions, dont 20 millions tirées des parties de la v1.3 ;
  le cinquième, celui de la v1.4, sur 70 millions, dont 20 millions tirées
  des parties du moteur doté du quatrième (voir
  [Entraîner le réseau](#entraîner-le-réseau)). Chacun a gagné son SPRT
  contre le précédent (voir [Tournois](#tournois)). Les positions des
  premières générations restent utiles : la quantité de données compte plus
  que la force des parties qui les ont produites.
- **Historiques gardés** : l'historique des coups tranquilles et celui des
  suites de coups se gardent d'un coup à l'autre pendant la partie, comme la
  table de transposition, au lieu de repartir de zéro à chaque recherche.
- **Extensions singulières** : quand un coup est nettement le seul bon d'une
  position, il est cherché un demi-coup plus loin ; quand deux coups au moins
  réfutent la ligne, la position est coupée sans plus chercher (voir
  [Architecture](#architecture)).
- **Temps adapté à la recherche** : Prime s'arrête plus tôt quand son
  meilleur coup ne change plus, et cherche plus longtemps quand il change ou
  que son score baisse (voir [Gestion du temps](#gestion-du-temps)).
- **Chaque changement mesuré** : ces trois changements de la recherche ont
  chacun gagné leur SPRT, de +24 à +39 Elo ; deux autres essais, un
  historique des prises et une table de transposition par paquets, n'ont
  rien apporté et ont été écartés (voir [Tournois](#tournois)). Contre la
  v1.3, la v1.4 marque 75,8 % des points sur 600 parties (+354 −44 =202),
  environ +199 Elo.
- **Plus rapide** : la quiescence ne génère plus que les prises et les
  promotions, pour exactement la même recherche (environ 4 % plus vite),
  et les releases ajoutent pour Windows et Linux un exécutable compilé pour
  les processeurs récents (AVX2, depuis 2013 environ), environ 11 % plus
  rapide (voir [Télécharger](#télécharger)).
- **Tables de finales lues à la demande** : les fichiers sont vérifiés dès
  que l'option `SyzygyPath` est donnée, hors de toute recherche, et leurs
  données lues par pages, dans un cache de 16 Mo au plus (voir
  [Tables de finales](#tables-de-finales)).
- **Livre coupé par défaut en UCI** : une interface ou un tournoi qui fournit
  ses propres ouvertures n'est plus surpris par le livre de Prime ; l'option
  `OwnBook` le remet (voir [Livre d'ouvertures](#livre-douvertures)).
- **Livre revérifié** : jugées par la v1.4, cinq variantes de plus finissent
  sur un avantage d'un pion ou plus pour les blancs ; Prime ne les joue plus
  avec les noirs, soit neuf variantes réservées aux blancs au lieu de quatre
  (voir [Livre d'ouvertures](#livre-douvertures)).
- **Page refaite** : la page pour jouer dans le navigateur prend l'allure
  des sites d'échecs en ligne (thème sombre, échiquier vert et crème, barre
  d'évaluation, panneau à onglets), et ses pièces sont celles de Colin M. L.
  Burnett, en SVG dans la page, au lieu de caractères Unicode : elles ne
  dépendent plus des polices du système (voir
  [Jouer dans le navigateur](#jouer-dans-le-navigateur)).
- **Page enrichie** : la page joue aussi à la pendule (de 3+2 à 15+10),
  analyse la partie finie et y marque les imprécisions, erreurs et gaffes,
  revoit la partie coup par coup, en trace la courbe d'évaluation, montre
  les flèches et cercles tracés au clic droit, et part au besoin d'une
  position FEN ; elle a des sons et trois échiquiers au choix.
- **Signature vérifiée** : l'intégration continue compare la signature du
  benchmark de recherche à celle du dépôt sur les trois systèmes
  (16 131 533 nœuds en v1.4).
- **Contre Stockfish** : contre Stockfish 19 réglé à 3100 Elo, 33,7 % des
  points sur 600 parties (+88 −284 =228), soit environ 2980 sur cette échelle
  et 65 Elo de plus que la v1.3 (voir [Tournois](#tournois)).
- **Niveaux recalibrés** : les 20 niveaux bridés, remesurés contre
  Stockfish, vont de 380 à 2810 Elo (de 410 à 2750 en v1.3) ; les niveaux 8
  à 19 gagnent de 60 à 220 Elo, et `UCI_Elo` suit la nouvelle table (voir
  [Niveaux de force](#niveaux-de-force)).

### Extensions doubles et réseau en AVX2 (v1.5)

- **Extensions doubles et négatives** : un coup nettement le seul bon de sa
  position est cherché deux demi-coups plus loin au lieu d'un ; un coup de
  la table qui n'est pas le seul bon, mais qui coupe déjà, est cherché un
  demi-coup moins loin (voir [Architecture](#architecture)). Au SPRT,
  +44 ± 22 Elo.
- **Réseau en AVX2 pour tous** : l'exécutable pour tout processeur calcule
  lui aussi le réseau en AVX2 quand le processeur le permet (le choix se
  fait au lancement), pour exactement les mêmes évaluations : environ 7 %
  plus rapide, +20 ± 14 Elo au SPRT (voir [Télécharger](#télécharger)).
- **Réglage automatique** : compilé avec l'option `tune`, Prime offre 14
  paramètres de la recherche comme options UCI, et `tournament/spsa.mjs` les
  règle tous ensemble par SPSA ; le réglage lui-même viendra avec la v1.6
  (voir [Tournois](#tournois)).
- **Sept essais mesurés** : chaque changement de la recherche a dû gagner
  son SPRT contre la v1.4, et deux sur sept l'ont gagné ; ProbCut, deux
  corrections de l'évaluation, des réductions plus fines et un élagage par
  l'historique ont été écartés (voir [Tournois](#tournois)). Contre la
  v1.4, la v1.5 marque 58,8 % des points sur 600 parties (+182 −77 =341),
  environ +61 Elo.
- **Pas encore remesurée contre Stockfish** : le match prévu a été faussé
  par un autre programme qui occupait la machine (près d'un tiers des
  parties perdues au temps) ; la force indiquée en tête reste celle de la
  v1.4, environ 2980 sur l'échelle de Stockfish, et sera remesurée avec la
  v1.6.
- **Signature** : le benchmark de recherche visite 22 244 557 nœuds
  (16 131 533 en v1.4), les extensions doubles prolongeant les lignes
  forcées.
- **Niveaux et livre inchangés** : les niveaux de force et les variantes du
  livre réservées aux blancs restent ceux mesurés avec la v1.4.

## Télécharger

Chaque version publiée a sa page sur GitHub
([Releases](https://github.com/axl01mng/Prime/releases)), avec un exécutable
prêt à l'emploi pour chaque système : rien à installer, il ne dépend que des
bibliothèques du système. Il suffit de le déclarer dans une interface
graphique (voir [Utilisation](#utilisation)).

| fichier | système |
|---------|---------|
| `prime-X.Y.Z-windows-x86_64-avx2.exe` | Windows 64 bits, processeur avec AVX2 (plus rapide) |
| `prime-X.Y.Z-windows-x86_64.exe` | Windows 64 bits, tout processeur |
| `prime-X.Y.Z-linux-x86_64-avx2` | Linux sur PC (x86-64), processeur avec AVX2 (plus rapide) |
| `prime-X.Y.Z-linux-x86_64` | Linux sur PC (x86-64), tout processeur ; toutes distributions (exécutable statique) |
| `prime-X.Y.Z-linux-aarch64` | Linux sur ARM 64 bits (Raspberry Pi 4 et 5, serveurs ARM) |
| `prime-X.Y.Z-macos-aarch64` | Mac à puce Apple (M1 et suivants) |
| `prime-X.Y.Z-macos-x86_64` | Mac à processeur Intel |
| `prime-X.Y.Z.html` | la page pour jouer dans le navigateur, sur tout système |
| `SHA256SUMS.txt` | les empreintes SHA-256 des fichiers |

Les exécutables pour Linux et macOS sont joints depuis la v1.3 (la v1.0 à la
v1.2 n'avaient que celui de Windows). Depuis la v1.4, Windows et Linux sur
PC en ont deux : celui marqué `avx2` est compilé pour les processeurs x86-64
de niveau v3 (AVX2, chez Intel depuis 2013, chez AMD depuis 2015), et
calcule environ 11 % plus vite ; il ne fonctionne pas sur un processeur plus
ancien, auquel convient l'autre. Depuis la v1.5, l'exécutable pour tout
processeur calcule lui aussi le réseau en AVX2 quand le processeur le
connaît (le choix se fait au lancement) : environ 7 % plus vite qu'en v1.4
sur un tel processeur ; celui marqué `avx2` reste compilé tout entier pour
ces processeurs. Sous Linux et macOS, il faut d'abord
rendre le fichier exécutable : `chmod +x prime-X.Y.Z-…`. macOS bloque au
premier lancement les programmes téléchargés qui ne viennent pas d'un
développeur enregistré auprès d'Apple ; pour l'autoriser :
`xattr -d com.apple.quarantine prime-X.Y.Z-macos-…`, ou *Réglages système →
Confidentialité et sécurité → Ouvrir quand même*.

Pour jouer sans rien télécharger, la page est en ligne :
<https://axl01mng.github.io/Prime/> (voir
[Jouer dans le navigateur](#jouer-dans-le-navigateur)).

## Compiler

Prérequis : Rust stable, installé avec [rustup](https://rustup.rs). Prime est
testé avec la dernière version stable de Rust (1.100 lors de la v1.3), sous
Linux, Windows et macOS ; la version minimale déclarée dans `Cargo.toml`,
1.70, est vérifiée elle aussi (voir [Intégration continue](#intégration-continue)).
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

La page pour le navigateur se construit avec la cible WebAssembly de Rust :

```sh
rustup target add wasm32-unknown-unknown
web/build.sh
```

Le script compile le moteur en WebAssembly et l'insère dans le modèle
`web/prime.html` : la page complète, `target/web/prime.html`, est un seul
fichier d'environ 1 Mo, à ouvrir directement.

## Utilisation

### Dans une interface graphique

Prime se déclare comme n'importe quel moteur UCI : il suffit d'indiquer à
l'interface le chemin de `prime.exe` (ou de l'exécutable téléchargé) et le
protocole UCI. Dans Cute Chess, par exemple : *Tools → Settings → Engines*,
bouton *+*. Dans Arena : *Engines → Install New Engine*. Les options (taille
de la table de transposition, nombre de fils, niveau de force, livre
d'ouvertures, dossier des tables de finales…) se règlent ensuite depuis
l'interface (voir le tableau ci-dessous).

### Jouer dans le navigateur

La page de Prime le fait jouer contre soi dans un navigateur récent (Chrome,
Edge, Firefox, Safari), sur ordinateur comme sur téléphone. Elle est en ligne
à l'adresse <https://axl01mng.github.io/Prime/>, jointe aux versions publiées
(`prime-X.Y.Z.html`), et se construit avec `web/build.sh` (voir
[Compiler](#compiler)). C'est un seul fichier, qui s'ouvre aussi directement
depuis le disque : pas de serveur, pas d'installation. Le moteur y est le
même que dans l'exécutable, compilé en WebAssembly ; il calcule sur la
machine du joueur, et rien n'est envoyé nulle part, même depuis la page en
ligne. Les pièces sont celles de Colin M. L. Burnett, le jeu de Wikipédia et
de Lichess (voir [Licence](#licence)), en SVG dans la page : elles
s'affichent de la même façon sur tous les systèmes.

- **Jouer** : un coup se joue en cliquant sur la pièce puis sur sa case
  d'arrivée (les coups possibles sont marqués), en la faisant glisser, ou au
  clavier ; pour une promotion, la page demande la pièce. Prime répond après
  avoir réfléchi le temps choisi, ou selon sa pendule. Un clic droit trace un
  cercle sur une case,
  ou une flèche jusqu'à la case où il est relâché (en rouge avec Maj) ; un
  clic gauche les efface.
- **Régler** : dans l'onglet « Réglages », son camp (blancs, noirs ou au
  hasard), le niveau de Prime, de 0 à 20, avec sa force en points Elo, la
  pendule, son temps de réflexion par coup sans pendule (de 0,5 à 10 s), son
  livre d'ouvertures, l'évaluation (barre et courbe), les sons et
  l'échiquier (vert, bois ou bleu).
- **Jouer à la pendule** : avec une cadence (3+2, 5+3, 10+5 ou 15+10 :
  minutes par joueur, plus secondes gagnées à chaque coup), chaque camp a sa
  pendule à côté de son nom, et celle du camp au trait tourne. Prime gère son
  temps comme dans une partie UCI (voir
  [Gestion du temps](#gestion-du-temps)) ; son temps de réflexion est
  décompté de sa pendule. Le temps écoulé perd la partie, ou la rend nulle si
  l'adversaire ne peut plus mater (roi seul, ou roi et un fou ou un
  cavalier). Une reprise de coup remet les pendules à leur état d'avant ; le
  PGN copié donne la cadence (balise `TimeControl`).
- **Suivre** : pendant que Prime réfléchit, la page montre sa profondeur,
  son évaluation et sa vitesse ; ensuite, son coup et ce qu'il en pense. Une
  barre à gauche de l'échiquier montre son évaluation du point de vue des
  blancs : elle bouge pendant sa réflexion, garde ensuite sa dernière
  évaluation, et donne le résultat en fin de partie. Sous la liste des
  coups, une courbe retrace ses évaluations au fil de la partie ; son survol
  donne le coup et l'évaluation, un clic revoit la position. Les coups joués
  s'affichent en notation figurine, l'avance matérielle à côté de chaque
  camp.
- **Revenir en arrière** : « Reprendre » annule le dernier coup du joueur
  (et la réponse de Prime), même pendant la réflexion de Prime, qui
  s'interrompt.
- **Garder la partie** : la partie en cours, avec ses pendules et son
  analyse, et les réglages survivent à un
  rechargement de la page ; la partie se copie au format PGN, la position au
  format FEN, pour une analyse ailleurs.
- **Revoir la partie** : un clic sur un coup de la liste, les boutons sous
  elle ou les touches ←, →, Origine et Fin montrent une position passée,
  avec l'évaluation qu'en avait Prime, sans rien reprendre ; Fin, ou un clic
  sur l'échiquier, ramène à la position actuelle.
- **Analyser la partie** : « Analyser la partie » fait chercher Prime, à
  pleine force, 0,4 s sur chaque position de la partie (une trentaine de
  secondes pour 40 coups). D'après ses évaluations, traduites en chances de
  gain, un coup qui en fait perdre au moins 5 % est une imprécision (?!),
  10 % une erreur (?) et 15 % une gaffe (??) : les signes s'affichent dans
  la liste des coups et sur la courbe, et un tableau les compte pour chaque
  joueur. En revoyant la partie, une flèche bleue montre le meilleur coup de
  la position, et le panneau dit ce qu'il fallait jouer à la place d'un coup
  marqué. L'analyse s'arrête à la demande et se complète ensuite ; avec une
  pendule, elle attend la fin de la partie.
- **Partir d'une position** : un FEN collé dans les réglages lance une
  partie depuis cette position, avec le camp choisi ; le PGN copié la donne
  (balises `SetUp` et `FEN`).

Prime calcule dans un fil à part (« worker ») : la page reste fluide pendant
qu'il cherche. Compilé avec les instructions SIMD de WebAssembly, il y
visite environ 1,2 million de nœuds par seconde (Chrome, sur la machine de
développement), un peu plus de la moitié de sa vitesse dans l'exécutable sur
un seul fil (2,3 millions au benchmark).

### Mode UCI

Sans argument, Prime attend des commandes UCI sur l'entrée standard. Par
exemple (lignes envoyées au moteur, puis ses réponses) :

```text
$ prime
uci
isready
position startpos moves e2e4 e7e5
go depth 5
id name Prime 1.5.0
id author Axel Besombes
option name Hash type spin default 16 min 1 max 4096
option name Clear Hash type button
option name Threads type spin default 1 min 1 max 256
option name MultiPV type spin default 1 min 1 max 256
option name Skill Level type spin default 20 min 0 max 20
option name UCI_LimitStrength type check default false
option name UCI_Elo type spin default 380 min 380 max 2810
option name Move Overhead type spin default 30 min 0 max 5000
option name Use NNUE type check default true
option name OwnBook type check default false
option name Book File type string default <empty>
option name SyzygyPath type string default <empty>
option name SyzygyProbeDepth type spin default 1 min 1 max 100
option name Syzygy50MoveRule type check default true
option name SyzygyProbeLimit type spin default 7 min 0 max 7
uciok
readyok
info depth 1 seldepth 3 score cp 45 nodes 35 nps 332699 hashfull 0 time 0 pv g1f3
info depth 2 seldepth 4 score cp 29 nodes 124 nps 652975 hashfull 0 time 0 pv g1f3 b8c6
info depth 3 seldepth 5 score cp 44 nodes 310 nps 837611 hashfull 0 time 0 pv g1f3 g8f6 f1c4
info depth 4 seldepth 6 score cp 40 nodes 564 nps 1140315 hashfull 1 time 0 pv g1f3 g8f6 f3e5 f6e4
info depth 5 seldepth 8 score cp 62 nodes 1081 nps 1459824 hashfull 1 time 0 pv g1f3 b8c6 f1c4 g8f6 b1c3
bestmove g1f3
```

Une ligne `info` est envoyée à la fin de chaque profondeur : profondeur
nominale et profondeur sélective (`seldepth`, la plus longue suite de coups
examinée, quiescence comprise), score du point de vue du camp au trait, nœuds
visités depuis le début (toutes profondeurs et tous fils confondus), vitesse,
remplissage de la table de transposition (`hashfull`, en pour mille), temps
écoulé en millisecondes et variante principale. Avec plusieurs fils, les
profondeurs, le score et la variante sont ceux du fil principal. Avec
plusieurs variantes (`MultiPV`), chaque profondeur donne une ligne par
variante, numérotée par `multipv`. Avec des tables de finales, `tbhits`
compte les positions trouvées dans les tables. Un coup pris dans le livre
d'ouvertures est annoncé par `info string book move <coup>`, sans recherche.

| commande | effet |
|----------|-------|
| `uci` | identification, options, puis `uciok` |
| `isready` | `readyok`, immédiatement, même pendant une recherche |
| `setoption name Hash value <Mo>` | taille de la table de transposition (16 Mo par défaut, de 1 à 4096) ; la table est vidée |
| `setoption name Clear Hash` | vide la table de transposition et les historiques |
| `setoption name Threads value <n>` | nombre de fils de recherche (1 par défaut, de 1 à 256) |
| `setoption name MultiPV value <n>` | nombre de variantes cherchées et annoncées (1 par défaut, de 1 à 256 ; voir [Plusieurs variantes](#plusieurs-variantes)) |
| `setoption name Skill Level value <n>` | niveau de force, de 0 à 20 (pleine force, par défaut ; voir [Niveaux de force](#niveaux-de-force)) |
| `setoption name UCI_LimitStrength value <true\|false>` | force réglée par `UCI_Elo` plutôt que par `Skill Level` (non par défaut) |
| `setoption name UCI_Elo value <elo>` | force visée, en points Elo, quand `UCI_LimitStrength` est activée (380 à 2810) |
| `setoption name Move Overhead value <ms>` | marge de temps réservée à chaque coup (30 ms par défaut, de 0 à 5000) |
| `setoption name Use NNUE value <true\|false>` | évaluation par le réseau de neurones (par défaut) ou par l'évaluation classique |
| `setoption name OwnBook value <true\|false>` | livre d'ouvertures (désactivé par défaut) : tant que la position y est, un coup de partie est joué sans chercher |
| `setoption name Book File value <fichier>` | livre au format Polyglot (`.bin`) à la place du livre intégré ; vide : livre intégré |
| `setoption name SyzygyPath value <dossier>` | dossier des tables de finales Syzygy (plusieurs dossiers séparés par `;` sous Windows, `:` ailleurs) ; vide : sans tables |
| `setoption name SyzygyProbeDepth value <n>` | profondeur restante minimale pour consulter les tables dans l'arbre (1 par défaut) |
| `setoption name Syzygy50MoveRule value <true\|false>` | gains et pertes au-delà de la règle des 50 coups comptés comme nuls (par défaut) |
| `setoption name SyzygyProbeLimit value <n>` | nombre maximal de pièces des positions consultées (7 par défaut, 0 : jamais) |
| `ucinewgame` | nouvelle partie : retour à la position initiale, table de transposition et historiques vidés |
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
un score de mat est prouvé par une suite forcée, le mat est donc sûr, même si
une recherche plus profonde pourrait en trouver un plus court (les réductions
des coups tardifs peuvent le masquer).

Les erreurs sont signalées par une ligne `info string` : commande ou option
inconnue, FEN invalide (la position reste inchangée), coup illégal dans
`position` (la position s'arrête au coup précédent, comme le fait Stockfish).
`debug`, `register` et `ponderhit` sont acceptés sans effet : Prime ne
réfléchit pas pendant le temps de l'adversaire et ne déclare donc pas
l'option `Ponder`. Les options `Hash`, `Clear Hash`, `Threads` et `Use NNUE`
reçues pendant une recherche prennent effet à la fin de celle-ci.

Si l'entrée se termine sans `quit` (commandes envoyées par un script, comme
`printf 'position startpos\ngo depth 6\n' | prime`), une recherche limitée va à
son terme et donne son coup avant que le programme s'arrête.

### Gestion du temps

À la pendule, Prime vise pour chaque coup une part égale du temps restant
(un trentième, ou `1/movestogo` si la cadence le précise), plus les trois
quarts de l'incrément. Il ne commence plus de nouvelle profondeur passé une
borne souple, la moitié de ce temps visé, et interrompt la profondeur en
cours à une borne ferme, trois fois ce temps (jamais plus des trois quarts du
temps restant). Une profondeur interrompue compte si son premier coup, le
meilleur de la profondeur précédente, a été entièrement cherché : le coup
joué est alors le meilleur qu'elle a trouvé. Sinon, c'est celui de la
dernière profondeur terminée. La profondeur 1 va toujours à son terme, pour
qu'il y ait toujours un coup à jouer ; un coup forcé (seul coup légal) est
joué tout de suite.

Depuis la v1.4, la borne souple suit la recherche. Elle est multipliée par 2
quand le meilleur coup vient de changer, puis par 1,4, 1,1, 0,9 et 0,75 quand
il est resté le même 1, 2, 3, puis 4 profondeurs de suite ou plus ; et par
1 + b/200 quand le score a baissé de b centipions depuis la profondeur
précédente, entre 0,8 et 1,5 : une baisse d'un pion fait chercher moitié plus
longtemps, une hausse abrège d'au plus 20 %. Elle ne dépasse jamais la borne
ferme. Le temps gagné sur les coups évidents sert ainsi aux positions
difficiles : mesuré par un SPRT, environ +39 Elo (voir
[Tournois](#tournois)). À temps fixe (`go movetime`), rien ne change.

Exemple réel, 60 s plus 1 s par coup, depuis la position initiale :

```text
$ printf 'position startpos\ngo wtime 60000 btime 60000 winc 1000 binc 1000\n' | prime
info depth 1 seldepth 1 score cp 49 nodes 24 nps 349344 hashfull 0 time 0 pv d2d4
...
info depth 17 seldepth 25 score cp 49 nodes 1984440 nps 1761835 hashfull 338 time 1126 pv e2e4 e7e6 d2d4 d7d5 e4e5 c7c5 c2c3 b8c6 g1f3 c8d7 f1e2 c5d4 c3d4 g8e7 b1c3 e7f5 e1g1 f8e7 f1e1 e8g8
info depth 18 seldepth 26 score cp 53 nodes 2447098 nps 1746446 hashfull 387 time 1401 pv e2e4 e7e5 g1f3 b8c6 d2d4 e5d4 f3d4 g8f6 d4c6 b7c6 f1d3 d7d5 e4d5 c6d5 e1g1 f8e7 c2c4 e8g8 c4d5 d8d5
info depth 19 seldepth 29 score cp 47 nodes 3184660 nps 1648976 hashfull 487 time 1931 pv e2e4 e7e5 g1f3 b8c6 d2d4 e5d4 f3d4 g8f6 d4c6 b7c6 f1d3 d7d5 e4d5 c6d5 e1g1 f8e7 c2c4 d5c4 d1a4 c8d7 a4c4 e8g8 f1d1 a8b8 b1c3
bestmove e2e4
```

Temps visé : 59,97 s / 30 + 0,75 s ≈ 2,75 s, dont la moitié, 1,37 s, est la
borne souple de base. Après la profondeur 17, terminée à 1,13 s, le meilleur
coup (`e2e4`) n'était le même que depuis une profondeur, et le score venait
de baisser de 23 centipions : la borne souple valait 1,37 × 1,4 × 1,115 ≈
2,15 s, et la profondeur 18 a commencé. Elle s'est terminée à 1,40 s, avec le
même coup (deux profondeurs de suite) et un score remonté de 4 centipions :
borne à 1,37 × 1,1 × 0,98 ≈ 1,48 s, pas encore atteinte, d'où la
profondeur 19. Terminée à 1,93 s, toujours avec `e2e4` et un score en baisse
de 6 centipions, elle a fixé la borne à 1,37 × 0,9 × 1,03 ≈ 1,27 s, déjà
passée : le moteur a joué. Avec la même cadence et une borne souple fixe de
1,37 s, la v1.2 terminait la profondeur 19 à 1,06 s, puis la profondeur 20 à
1,45 s, et jouait ; la v1.1 terminait la profondeur 18 à 1,11 s, puis la
profondeur 19 à 1,71 s ; la v1.0 terminait la profondeur 14 à 1,17 s, puis
la profondeur 15 à 2,07 s ; la v0.9 terminait la
profondeur 14 à 1,55 s, après la borne, et jouait donc sans commencer la
profondeur 15 ; la v0.8 terminait de justesse la profondeur 14 avant la borne
(à 1,368 s), et atteignait donc la profondeur 15, en 2,18 s ; la v0.5
atteignait la profondeur 16 en 2,63 s, la v0.4 la profondeur 9 en 1,46 s, et
la v0.3 la profondeur 8 en 2,46 s. Chaque version depuis la v0.6 calcule
moins vite que la v0.5 (son évaluation est plus coûteuse), mais joue mieux.
La v1.1 visite encore moins de positions par seconde que la v1.0 (1,9 million
au lieu de 3,5), mais elle en écarte tant qu'elle va quatre demi-coups plus
loin : voir les parties plus bas. La v1.2, avec son nouveau réseau, va encore
un demi-coup plus loin, à 2,1 millions de positions par seconde. La v1.4 va
moins loin en profondeur nominale : ses extensions singulières allongent les
lignes forcées, si bien qu'une profondeur lui coûte plus de nœuds mais voit
plus loin là où il le faut (voir [Benchmark](#benchmark)).

### Chercher un coup

```sh
prime search <profondeur> [<fen> | startpos] [moves <coup>...]
```

Prime affiche la position, puis cherche aux profondeurs 1, 2… jusqu'à la
profondeur demandée (en demi-coups), avec une table de transposition neuve de
16 Mo. Il affiche les résultats comme le ferait un moteur UCI : une ligne
`info` par profondeur (score du point de vue du camp au trait, `cp` en
centipions ou `mate` suivi du nombre de coups), puis le meilleur coup.

```text
$ prime search 3 "k7/8/2K5/8/8/8/8/7R w - - 0 1"
(diagramme de la position, FEN et hash)

info depth 1 seldepth 2 score cp 705 nodes 26 nps 246212 hashfull 0 time 0 pv c6d5
info depth 2 seldepth 4 score cp 676 nodes 84 nps 474576 hashfull 0 time 0 pv c6d5 a8b7
info depth 3 seldepth 6 score mate 2 nodes 250 nps 624063 hashfull 0 time 0 pv c6b6 a8b8 h1h8
bestmove c6b6
```

Ici, les noirs n'ont plus que leur roi : c'est l'évaluation classique qui
juge les positions (voir les choix techniques).

S'il n'y a aucun coup légal, la recherche répond `bestmove (none)` avec un
score `mate 0` (mat) ou `cp 0` (pat).

**L'effet d'horizon corrigé par la quiescence.** En v0.3, la recherche
s'arrêtait net à la profondeur demandée, même au milieu d'un échange :

```text
$ prime search 5 startpos moves e2e4 e7e5        # v0.3
info depth 5 score cp 130 nodes 146742 nps 8518634 time 17 pv b1c3 b8c6 g1f3 g8f6 f3e5
bestmove b1c3
```

La variante se terminait par la prise du pion e5 par le cavalier ; la reprise
par le cavalier c6, au-delà de l'horizon, n'était pas vue, d'où un score de
+130 bien trop optimiste. En v0.4, la quiescence poursuit les prises jusqu'à
une position calme :

```text
$ prime search 5 startpos moves e2e4 e7e5        # v0.4
(diagramme de la position, FEN et hash)

info depth 1 seldepth 3 score cp 50 nodes 32 nps 1576354 hashfull 0 time 0 pv b1c3
info depth 2 seldepth 8 score cp 0 nodes 273 nps 1930693 hashfull 0 time 0 pv b1c3 b8c6
info depth 3 seldepth 6 score cp 50 nodes 1337 nps 3846375 hashfull 1 time 0 pv b1c3 b8c6 g1f3
info depth 4 seldepth 16 score cp 0 nodes 9731 nps 5416945 hashfull 1 time 1 pv b1c3 b8c6 g1f3 g8f6
info depth 5 seldepth 14 score cp 40 nodes 53428 nps 6749027 hashfull 4 time 7 pv b1c3 b8c6 g1f3 g8f6 d2d4
bestmove b1c3
```

Grâce aux prises qui prolongent les feuilles, certaines suites examinées
atteignent 16 demi-coups (`seldepth`), et le score reste modeste à toutes les
profondeurs. La profondeur 5 demande aussi près de trois fois moins de nœuds
qu'en v0.3 (53 428 contre 146 742). En v0.5, la même recherche donnait le
même score et la même variante avec 7 937 nœuds seulement. En v0.6, la
variante reste la même (7 742 nœuds), mais le score passe à +54 : l'évaluation
tient compte désormais de la mobilité des pièces, de la structure de pions et
de la sécurité des rois. En v0.9, avec le réseau, il fallait 5 003 nœuds, le
score était de +18 et la variante allait jusqu'à la reprise du pion d4 (`b1c3
b8c6 g1f3 g8f6 d2d4 e5d4 f3d4`). En v1.0, avec le second réseau, il faut
8 828 nœuds, pour un score de +28 et une autre variante (`f1c4 b8c6 g1f3 f8c5
c2c3`). En v1.1, avec le même réseau, il n'en faut plus que 1 416 : la
variante joue les mêmes coups dans un autre ordre (`g1f3 b8c6 f1c4 f8c5
c2c3`), pour la même position finale et le même score. En v1.2, avec le
troisième réseau, il en faut 1 910, pour un score de +50 et la même
variante, à son dernier coup près (`a2a3` au lieu de `c2c3`). En v1.4, avec
le cinquième réseau, il en faut 1 081, pour un score de +62 et une variante
qui développe les deux cavaliers (`g1f3 b8c6 f1c4 g8f6 b1c3`).

### Évaluer une position

```sh
prime eval [<fen> | startpos] [moves <coup>...]
```

```text
$ prime eval startpos moves e2e4 d7d5 e4d5
(diagramme de la position, FEN et hash)

White - black          middlegame  endgame
Material                     +100     +100
Piece-square tables           +25      +25
Pawn structure                -10      -20
Passed pawns                   +0       +0
Mobility                      +10      +11
Pieces                         +0       +0
King safety                    +0       +0
Total                        +125     +116

Game phase:            24/24 (24 = middlegame, 0 = endgame)
Endgame scale:         64/64
Mop-up:                +0
Evaluation (white):    +125 cp
Evaluation (to move):  -125 cp

Network (to move):     -115 cp
Network + endgame:     -115 cp
```

Chaque ligne donne la valeur du terme pour les blancs moins celle pour les
noirs, au milieu de partie puis en finale. Ici, les blancs ont un pion de plus,
mais doublé sur la colonne d (pénalité plus lourde en finale), et leurs pièces
ont un peu plus de cases. Le total est interpolé entre ses deux colonnes selon
la phase de jeu, qui vaut 24 quand toutes les pièces sont présentes et 0 quand
il ne reste que les rois et les pions. Il est ensuite multiplié par le facteur
d'échelle de la finale (sur 64), puis le mop-up s'y ajoute. L'évaluation
classique utilisée par la recherche est celle du camp au trait (ici les
noirs).

Viennent ensuite la sortie du réseau, toujours du point de vue du camp au
trait, puis l'évaluation que la recherche utilise par défaut : le réseau
complété des connaissances de finale de l'évaluation classique (facteur
d'échelle, et évaluation classique contre un roi seul ; voir les choix
techniques). Ici, le réseau et l'évaluation classique jugent tous deux les
noirs en retard d'environ un pion.

Dans une finale de fous de couleurs opposées, un pion de plus suffit rarement
à gagner : l'évaluation interpolée, +138, est divisée par deux, et la sortie
du réseau aussi.

```text
$ prime eval "4k3/5p2/8/3b4/8/2B5/5PP1/6K1 w - - 0 40"
(diagramme de la position, FEN et hash)

White - black          middlegame  endgame
Material                     +100     +100
Piece-square tables           +40      +10
Pawn structure                +10      +15
Passed pawns                   +0       +0
Mobility                      +10      +10
Pieces                         +0       +0
King safety                   +22       +0
Total                        +182     +135

Game phase:            2/24 (24 = middlegame, 0 = endgame)
Endgame scale:         32/64
Mop-up:                +0
Evaluation (white):    +69 cp
Evaluation (to move):  +69 cp

Network (to move):     +125 cp
Network + endgame:     +62 cp
```

L'évaluation classique et le réseau sur quelques positions (`prime eval`,
centipions du point de vue du camp au trait) :

| position | classique | réseau | réseau et finales |
|----------|----------:|-------:|------------------:|
| position initiale | 0 | +34 | +34 |
| après 1.e4 (noirs au trait) | −56 | −42 | −42 |
| sans la dame noire, blancs au trait | +879 | +1754 | +1754 |
| sans la dame noire, noirs au trait | −879 | −1685 | −1685 |
| fou et cavalier contre roi (`8/8/8/4k3/8/8/8/2N1KB2 w - -`) | +734 | +376 | +734 |
| cavalier contre roi (`8/8/4k3/8/8/3K4/8/6N1 w - -`) | 0 | +252 | 0 |
| fous de couleurs opposées (ci-dessus) | +69 | +125 | +62 |
| position 3 du benchmark | −54 | +85 | +85 |

Pour le réseau de la v1.4, une dame de plus vaut environ 17 pions (avoir le
trait en plus vaut 69 centipions de mieux), contre 18 pour celui de la v1.2,
plus de 14 pour celui de la v1.0, plus de 10 pour celui de la v0.9 et 8,8
pour l'évaluation classique. Contre un roi seul, l'évaluation classique
prend le relais ; avec cavalier contre roi, le facteur d'échelle
ramène le réseau à 0.

### Plusieurs variantes

Avec l'option `MultiPV` réglée à n, Prime cherche les n meilleurs coups. À
chaque profondeur, il cherche le meilleur coup, puis le meilleur des coups
restants, et ainsi de suite, chaque variante dans sa propre fenêtre
d'aspiration. Chaque profondeur donne alors n lignes `info`, de la meilleure
à la moins bonne, numérotées par `multipv` ; `bestmove` est le coup de la
première. Les trois meilleurs coups de la position initiale :

```text
$ printf 'setoption name MultiPV value 3\nposition startpos\ngo depth 12\n' | prime
info depth 1 seldepth 1 multipv 1 score cp 49 nodes 68 nps 666013 hashfull 0 time 0 pv d2d4
info depth 1 seldepth 1 multipv 2 score cp 42 nodes 68 nps 666013 hashfull 0 time 0 pv e2e4
info depth 1 seldepth 1 multipv 3 score cp 32 nodes 68 nps 666013 hashfull 0 time 0 pv g1f3
…
info depth 12 seldepth 22 multipv 1 score cp 53 nodes 144754 nps 1930359 hashfull 24 time 74 pv e2e4 c7c5 g1f3 e7e6 f1e2 b8c6 c2c3 d7d5 e4d5 e6d5 d2d4 g8f6
info depth 12 seldepth 22 multipv 2 score cp 28 nodes 144754 nps 1930359 hashfull 24 time 74 pv g1f3 g8f6 e2e3 e7e6 f1e2 d7d5 c2c4 f8e7 d2d4 d5c4 e2c4 c7c5
info depth 12 seldepth 22 multipv 3 score cp 28 nodes 144754 nps 1930359 hashfull 24 time 74 pv d2d4 d7d5 g1f3 e7e6 c2c4 g8f6 e2e3 f8e7 f1e2 d5c4 e2c4 c7c5
bestmove e2e4
```

À la profondeur 12, 1.e4 devance 1.Nf3 et 1.d4, à égalité, de 25 centipions ;
le livre d'ouvertures n'intervient pas, puisque `go depth` est une analyse.

Chercher n variantes coûte à peu près n fois plus cher : à temps égal, la
recherche va moins loin. Elle ne s'arrête d'elle-même sur un mat que quand
toutes les variantes en sont.

### Niveaux de force

Au niveau 20 (option `Skill Level`, par défaut), Prime joue de toute sa
force. En dessous, sa recherche est bridée et son coup tiré au sort parmi les
meilleurs :

- **profondeur** : au plus 1 + niveau demi-coups (la quiescence voit
  toujours la fin des échanges en cours) ;
- **candidats** : les 4 meilleurs coups, et davantage sous le niveau 10
  (jusqu'à 14 au niveau 0), cherchés comme autant de variantes ;
- **tirage** : chaque candidat a une chance proportionnelle à
  exp(−perte / T), sa perte étant son écart de score avec le meilleur. La
  « température » T va de 300 centipions au niveau 0 à une dizaine au
  niveau 19 : un coup qui perd T centipions sort e ≈ 2,7 fois moins souvent
  que le meilleur. Un mat vu est toujours joué ; un coup qui perd beaucoup
  n'est choisi qu'aux plus faibles niveaux.

Force de chaque niveau, mesurée contre Stockfish 19 réglé en Elo, à 10 s plus
0,1 s par coup (voir [Tournois](#tournois)) :

| niveau |  Elo | niveau |  Elo |
|-------:|-----:|-------:|-----:|
|      0 |  380 |     10 | 2180 |
|      1 |  580 |     11 | 2360 |
|      2 |  790 |     12 | 2590 |
|      3 |  910 |     13 | 2680 |
|      4 | 1040 |     14 | 2740 |
|      5 | 1150 |     15 | 2750 |
|      6 | 1350 |     16 | 2780 |
|      7 | 1490 |     17 | 2790 |
|      8 | 1630 |     18 | 2800 |
|      9 | 1730 |     19 | 2810 |

Le niveau 20, la pleine force, se situe vers 2980 sur la même échelle. Les
niveaux 1, 3, 7 et 17 sont interpolés entre leurs voisins ; les autres sont
mesurés à ±80 Elo près environ (jusqu'à ±210 sous le niveau 5), sur 80
parties chacun, puis rendus croissants : les niveaux 14 et 15, comme 18 et
19, sont sortis dans le désordre, à quelques points l'un de l'autre. Depuis
la v1.3, les niveaux 8 à 19 ont gagné de 60 à 220 Elo, le plus au niveau
10 ; en dessous, les écarts vont de −30 (niveau 0) à +110 Elo, pour des
niveaux mesurés moins précisément, de proche en proche à partir du
niveau 6. Ce sont des Elo de moteurs, sur l'échelle de Stockfish : ils ne
se comparent pas directement au classement FIDE d'un joueur.

Avec l'option `UCI_LimitStrength` activée, `UCI_Elo` choisit le niveau
d'après cette table, entre deux niveaux entiers au prorata de l'écart : une
interface qui propose de jouer contre un moteur d'une force donnée trouve
ainsi le bon réglage.

### Tables de finales

Les tables se téléchargent à part, par exemple sur le site de lichess
(<https://tablebase.lichess.ovh/tables/standard/>) : son dossier `3-4-5`
contient les 290 fichiers des finales de 3 à 5 pièces (940 Mo). Il suffit
ensuite d'indiquer leur dossier dans l'option `SyzygyPath`.

Depuis la v1.4, tous les fichiers sont ouverts et leurs en-têtes décodés dès
que l'option est donnée, hors de toute recherche : un fichier abîmé est
signalé tout de suite (`info string syzygy: …`) et mis de côté, au lieu de
faire échouer une consultation en pleine partie. Les données, elles, sont
lues par pages de 4 Ko au fil des consultations, et gardées dans un cache de
16 Mo au plus : la mémoire reste bornée, quelle que soit la taille des
tables, et les positions consultées souvent ne coûtent pas de lecture.

`prime syzygy` montre ce que les tables disent d'une position, puis de
chacun de ses coups :

```text
$ prime syzygy C:/syzygy "8/8/4k3/8/2K5/3P4/8/8 w - - 0 1"
  +---+---+---+---+---+---+---+---+
8 |   |   |   |   |   |   |   |   |
  +---+---+---+---+---+---+---+---+
7 |   |   |   |   |   |   |   |   |
  +---+---+---+---+---+---+---+---+
6 |   |   |   |   | k |   |   |   |
  +---+---+---+---+---+---+---+---+
5 |   |   |   |   |   |   |   |   |
  +---+---+---+---+---+---+---+---+
4 |   |   | K |   |   |   |   |   |
  +---+---+---+---+---+---+---+---+
3 |   |   |   | P |   |   |   |   |
  +---+---+---+---+---+---+---+---+
2 |   |   |   |   |   |   |   |   |
  +---+---+---+---+---+---+---+---+
1 |   |   |   |   |   |   |   |   |
  +---+---+---+---+---+---+---+---+
    a   b   c   d   e   f   g   h

FEN:  8/8/4k3/8/2K5/3P4/8/8 w - - 0 1
Hash: e194efe04ffcdc28

Tables: 145 WDL, 145 DTZ, up to 5 pieces
Result (side to move): win
Distance to zeroing: 7 plies

Moves, best first (ranked by DTZ):
  c4c5   win           dtz -6
  c4b3   draw          dtz 0
  c4c3   draw          dtz 0
  c4b4   draw          dtz 0
  c4d4   draw          dtz 0
  c4b5   draw          dtz 0
  d3d4   draw          dtz 0
```

Les blancs gagnent, mais un seul coup garde le gain : Kc5 ; après les
autres, le roi noir prend l'opposition. La distance d'un coup est celle de
la position qui suit, du point de vue de l'adversaire, comme sur le site de
lichess : après Kc5, les noirs sont perdus, et un coup de pion viendra au
plus tard dans 6 demi-coups. À résultat égal, les coups sont classés de la
remise à zéro la plus proche à la plus lointaine.

En mode UCI, avec les tables, Prime annonce le résultat des tables dès la
racine :

```text
$ printf 'setoption name SyzygyPath value C:/syzygy\nposition fen 8/8/8/4k3/8/8/8/3QK3 w - - 0 1\ngo depth 10\n' | prime
info string Found 145 WDL and 145 DTZ tablebase files (up to 5 pieces)
info depth 1 seldepth 2 score cp 20000 nodes 25 nps 82128 hashfull 0 tbhits 21 time 0 pv e1f2
info depth 2 seldepth 4 score cp 20000 nodes 215 nps 368150 hashfull 0 tbhits 21 time 0 pv d1h5 e5e4 e1e2
…
info depth 10 seldepth 15 score cp 20000 nodes 68545 nps 4038734 hashfull 6 tbhits 21 time 16 pv e1f2 e5e6 d1d4 e6e7 f2e3 e7e6 e3e4 e6e7 e4f5 e7f7
bestmove e1f2
```

Les tables ont classé les 21 coups de la racine (`tbhits 21`) : la
recherche ne choisit que parmi ceux qui gagnent dans les limites de la règle
des 50 coups.

Un gain sûr est annoncé `cp 20000` (moins la distance en demi-coups quand il
est trouvé dans l'arbre), bien au-delà de toute évaluation, mais en dessous
des scores de mat : une interface le montre comme un avantage de 200 pions.

### Livre d'ouvertures

En UCI, le livre intégré ne sert que si l'option `OwnBook` est activée :
il est désactivé par défaut depuis la v1.4, pour qu'une interface ou un
testeur qui ne pense pas à le couper ne fasse pas jouer à Prime ses propres
ouvertures au lieu de celles qu'il lui donne. La partie contre Prime de la
page web le garde. Une fois activé, tant que la position
y est, Prime joue un de ses coups sans chercher, et le dit dans une ligne
`info string`. Cela ne vaut que pour un coup de partie (`go` avec la
pendule, ou `movetime`) : une analyse (`go depth`, `go infinite`…) cherche
toujours. Après 1.e4 e5 2.Nf3, par exemple (le coup est tiré au sort, il
change d'une partie à l'autre) :

```text
$ prime
setoption name OwnBook value true
position startpos moves e2e4 e7e5 g1f3
go wtime 60000 btime 60000 winc 1000 binc 1000
info string book move b8c6
bestmove b8c6
```

`prime book` montre les coups du livre dans une position, avec la part de
chacun :

```text
$ prime book startpos moves e2e4 e7e5 g1f3
…
FEN:  rnbqkbnr/pppp1ppp/8/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R b KQkq - 1 2
Hash: 3081db1d778ec2d7

Book moves:
  Nc6      b8c6   weight     7   88 %
  Nf6      g8f6   weight     1   13 %
```

Parmi les variantes que Prime joue avec les noirs, sept continuent par
2…Nc6 et une par 2…Nf6 (la défense Petrov) : Prime joue le premier sept fois
sur huit (les parts sont arrondies).

`prime book --file <livre.bin> …` fait de même avec un livre Polyglot, et
`prime book export prime.bin` écrit le livre intégré dans ce format, pour
une interface ou un autre moteur. `prime book verify` cherche chaque coup du
livre et signale ceux que la recherche juge nettement moins bons que son
propre choix ; avec `--ends`, il ne juge que la position finale de chaque
variante :

```text
$ prime book verify --ends --depth 20 --threads 1
Espagnole, fermée (Tchigorine)
  end of line: cp 33 for White
Espagnole, fermée (Breyer) [White only]
  end of line: cp 167 for White
…
Sicilienne Najdorf, 6.Bg5 [White only]
  end of line: cp 137 for White
…
Anglaise, sicilienne inversée
  end of line: cp 3 for White
Réti, attaque est-indienne
  end of line: cp 74 for White

40 line ends searched to depth 20 in 2 min 27 s
```

Les variantes réservées aux blancs (`[White only]`) sont celles dont la
position finale leur donne au moins un pion d'avance. Jugées par la v1.2,
elles étaient quatre : Najdorf 6.Bg5, slave, scandinave et Pirc. Jugées par
la v1.4, ces quatre-là le restent (+137, +133, +141 et +140), et cinq
autres les rejoignent : Espagnole Breyer (+167), gambit dame refusé 5.Bf4
(+155), est-indienne classique (+117), dragon accéléré Maroczy (+109) et
Grünfeld d'échange (+103). Avec les noirs, Prime répond toujours à 1.e4 par
1…e5, 1…c5, 1…e6 ou 1…c6, et à 1.d4 par 1…d5 ou 1…Nf6. Coup par coup, à la
profondeur 16 (`prime book verify --depth 16`, 4 min sur 8 fils), la v1.4
juge 6 des 808 coups du livre plus d'un pion moins bons que son propre choix
(1,4 pion au plus) ; la v1.2 en comptait 4.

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
prime bench search 4   # recherche seule, sur 4 fils
```

**perft.** Mesure la vitesse de perft (environ 777 millions de nœuds) et
vérifie au passage chaque total. Au dernier niveau, les coups sont comptés sans
être joués (« bulk counting »), comme le font habituellement les perft de
moteurs : c'est possible parce que le générateur ne produit que des coups
légaux.

**Recherche.** Cherche chaque position de référence à une profondeur fixe,
avec une table de transposition et des historiques vidés avant chaque
position, sur un seul fil
sauf si on en demande plus. Avec un seul fil, le nombre total de nœuds est une
signature : il ne change que si la recherche ou l'évaluation change. La
signature attendue est notée dans `tests/bench-signature.txt`, que
l'intégration continue vérifie.

Résultats de la v1.4 sur la machine de développement (`prime bench`, un seul
fil, un jeu occupant alors environ deux cœurs sur huit). Les temps varient
d'une exécution à l'autre : avec un code perft identique, la mesure de la
v0.1 donnait 238 Mnps au total, celle de la v0.3 341 Mnps, celle de la v0.5
356 Mnps, celle de la v0.6 331 Mnps, celle de la v0.8 358,5 Mnps, celle de la
v0.9 347,7 Mnps, celle de la v1.0 355,2 Mnps, celle de la v1.1 336,3 Mnps (un
autre programme occupant alors environ un cœur), celle de la v1.2 360,0 Mnps.

| perft              | profondeur |      nœuds | temps (s) |     vitesse |
|--------------------|-----------:|-----------:|----------:|------------:|
| startpos           |          6 | 119060324  |     0,349 | 341,2 Mnps  |
| kiwipete           |          5 | 193690690  |     0,570 | 339,5 Mnps  |
| position3          |          7 | 178633661  |     0,834 | 214,3 Mnps  |
| position4          |          5 | 15833292   |     0,043 | 368,4 Mnps  |
| position4-mirrored |          5 | 15833292   |     0,042 | 375,8 Mnps  |
| position5          |          5 | 89941194   |     0,221 | 406,2 Mnps  |
| position6          |          5 | 164075551  |     0,363 | 452,6 Mnps  |
| **total**          |            | 777068004  |     2,422 | **320,8 Mnps** |

| recherche          | profondeur |     nœuds | temps (s) |    vitesse | coup  | score    |
|--------------------|-----------:|----------:|----------:|-----------:|-------|----------|
| startpos           |         16 | 1539758   |     0,793 |  1,9 Mnps  | e2e4  | cp 72    |
| kiwipete           |         17 | 1260708   |     0,637 |  2,0 Mnps  | e2a6  | cp -185  |
| position3          |         25 | 5668036   |     1,967 |  2,9 Mnps  | b4f4  | cp 258   |
| position4          |         18 | 1650434   |     0,855 |  1,9 Mnps  | c4c5  | cp -790  |
| position4-mirrored |         18 | 1900493   |     1,009 |  1,9 Mnps  | c5c4  | cp -831  |
| position5          |         17 | 2341729   |     1,282 |  1,8 Mnps  | d7c8q | cp 960   |
| position6          |         18 | 1770375   |     1,019 |  1,7 Mnps  | c3d5  | cp 356   |
| **total**          |            | 16131533  |     7,562 | **2,1 Mnps** |     |          |

Les profondeurs du benchmark de recherche sont relevées à chaque version qui
accélère la recherche (en v0.5, de 3 à 6 demi-coups selon la position ; en
v1.1, de 4 à 7), pour qu'il dure toujours quelques secondes (environ deux en
v0.5, trois en v1.0 et en v1.1).
La v0.6 les garde : elle ne cherche pas plus vite, et les mêmes profondeurs
la comparent directement à la v0.5.
La v0.7 et la v0.8 (sur un seul fil) cherchent exactement comme la v0.6 :
mêmes coups, mêmes scores, mêmes nœuds (9 825 141 au total). Les positions 4
et 4 symétrique donnent le même score, comme attendu ; leurs nombres de nœuds
diffèrent parce que les coups de même valeur y sont essayés dans un autre
ordre.

La v0.9 change l'évaluation, donc l'arbre : aux mêmes profondeurs, elle
visite 23 % de nœuds en plus (12 119 576), et ses scores, mesurés par le
réseau, ne se comparent pas à ceux de l'évaluation classique. Le réseau coûte
à peine plus cher que l'évaluation classique : lancés en alternance, deux fois
chacun, les benchmarks de recherche de la v0.8 et de la v0.9 tournent à 3,6 et
3,7 Mnps pour la première, à 3,5 et 3,4 Mnps pour la seconde.

La v1.0 ne change que le réseau : aux mêmes profondeurs, elle visite 8 % de
nœuds en moins que la v0.9 (11 154 991), et joue le même coup sur six
positions sur sept (`d2d4` au lieu de `e2e4` depuis la position initiale).
Le nouveau réseau a la même taille que l'ancien, donc le même coût : lancés en
alternance, deux fois chacun, les benchmarks de recherche de la v0.9 et de la
v1.0 tournent à 3,6 Mnps pour la première et à 3,7 Mnps pour la seconde, aux
deux mesures.

La v1.1 change la recherche, pas le réseau. Aux profondeurs du benchmark de la
v1.0, elle visite 25 fois moins de nœuds, et joue les mêmes coups sur les sept
positions (deux mesures en alternance, identiques en nœuds) :

| position           | profondeur | nœuds v1.0 | nœuds v1.1 | rapport | score v1.0 | score v1.1 |
|--------------------|-----------:|-----------:|-----------:|--------:|-----------:|-----------:|
| startpos           |         12 |  1 149 815 |     97 499 |  11,8 × |      cp 23 |      cp 26 |
| kiwipete           |         10 |  1 230 295 |     27 858 |  44,2 × |     cp -69 |     cp -57 |
| position3          |         18 |  1 653 141 |    156 310 |  10,6 × |     cp 353 |     cp 302 |
| position4          |         11 |    813 933 |     10 406 |  78,2 × |    cp -683 |    cp -683 |
| position4-mirrored |         11 |    812 960 |     10 403 |  78,1 × |    cp -683 |    cp -683 |
| position5          |         13 |  1 658 834 |     71 033 |  23,4 × |     cp 820 |     cp 796 |
| position6          |         12 |  3 836 013 |     70 030 |  54,8 × |     cp 112 |     cp 113 |
| **total**          |            | 11 154 991 |    443 539 | **25,2 ×** |       |            |

Ces profondeurs lui demandent 0,21 à 0,22 s au lieu de 3,3 à 3,4 s. Les
scores restent proches, sauf sur la position 3 (51 centipions de moins). En
revanche, chaque nœud coûte plus cher : 2,2 Mnps au lieu de 3,3 à 3,6. Sans
doute parce que chaque nœud est désormais évalué avant l'examen de ses coups
(ce qui oblige à calculer l'accumulateur du réseau), que la SEE et l'échec
annoncé sont calculés pour beaucoup de coups, et que les coups élagués sont
générés et notés sans compter comme nœuds. Aux nouvelles profondeurs, les
positions 4 et 4 symétrique ne donnent plus exactement le même score (−569 et
−587) : les élagages dépendent de l'ordre des coups, et les deux arbres
cherchés diffèrent.

La v1.2 ne change que le réseau (les réglages essayés n'ont pas été gardés) :
aux mêmes profondeurs, elle visite 6 301 453 nœuds, 4 % de moins que la v1.1,
et joue le même coup sur six positions sur sept (`e2e4` au lieu de `d2d4`
depuis la position initiale). Le réseau a la même taille, donc le même coût :
lancés en alternance, deux fois chacun, les benchmarks de recherche de la
v1.1 et de la v1.2 tournent à 2,2 et 2,0 Mnps pour la première, à 2,1 et
2,3 Mnps pour la seconde.

La v1.4 change le réseau et la recherche. Aux mêmes profondeurs, elle visite
16 131 533 nœuds, 2,6 fois plus que la v1.2 et la v1.3, et joue les mêmes
coups sur les sept positions. Ce n'est pas une recherche moins efficace : les
extensions singulières prolongent les lignes où un seul coup tient, si bien
qu'une profondeur nominale voit plus loin qu'avant, et coûte plus cher.
Lancés en alternance, deux fois chacun, les benchmarks de recherche de la
v1.3 et de la v1.4 tournent tous deux à 2,1 puis 2,0 Mnps : la quiescence
plus rapide compense le coût des nouveautés. La profondeur atteinte ne se
compare donc plus d'une version à l'autre : en 2 s par coup (`go movetime`),
la v1.4 atteint une profondeur nominale moindre que la v1.3 sur les sept
positions (de 1 à 5 demi-coups de moins, par exemple 19 au lieu de 20 depuis
la position initiale), et la bat pourtant nettement (voir
[Tournois](#tournois)).

L'exécutable AVX2 (compilé pour les processeurs x86-64 de niveau v3) fait la
même recherche, plus vite : sur le même benchmark, alors à 5 482 085 nœuds,
la meilleure de cinq mesures en alternance (un jeu tournait aussi sur la
machine) passait de 2,61 s à 2,34 s, soit environ 11 % de mieux. La quiescence qui ne génère que les coups tactiques,
mesurée de même avant et après, avait fait passer ce temps de 2,70 s à
2,61 s, environ 4 % de mieux, pour exactement les mêmes nœuds.

La v1.5 change la recherche : aux mêmes profondeurs, elle visite
22 244 557 nœuds, 38 % de plus que la v1.4, les extensions doubles
prolongeant les lignes forcées. Le calcul du réseau en AVX2 dans
l'exécutable pour tout processeur a été mesuré à part, sur le benchmark de
la v1.4 (16 131 533 nœuds dans les deux cas), trois fois chacun en
alternance, pendant qu'un jeu tournait sur la machine : 8,17, 8,12 et
8,73 s sans lui, 7,57, 7,65 et 7,82 s avec, soit de 8,12 à 7,57 s pour la
meilleure mesure, environ 7 % de mieux.

**Plusieurs fils.** `prime bench search <fils>` fait la même recherche sur
plusieurs fils. Deux mesures de la v0.8 pour chaque nombre de fils (totaux du
benchmark, sur 8 cœurs) :

| fils | temps (s)     | nœuds                     | vitesse          | temps gagné |
|-----:|---------------|---------------------------|------------------|------------:|
|    1 | 2,563         | 9 825 141                 | 3,8 Mnps         |             |
|    2 | 2,189 · 2,225 | 16 849 047 · 17 134 969   | 7,7 Mnps         |      × 1,16 |
|    4 | 1,699 · 1,690 | 24 768 203 · 25 107 058   | 14,6 · 14,9 Mnps |      × 1,51 |
|    8 | 1,401 · 1,409 | 37 438 245 · 38 126 399   | 26,7 · 27,1 Mnps |      × 1,82 |

La vitesse croît presque comme le nombre de fils (× 2,0 à 2 fils, × 3,9 à 4,
× 7,1 à 8), mais une profondeur donnée n'est atteinte qu'un peu plus tôt : les
fils cherchent en bonne partie les mêmes positions, et le fil principal doit
toujours parcourir lui-même chaque profondeur. Le travail en plus n'est pas
perdu pour autant : les fils auxiliaires examinent d'autres coups, et
remplissent la table de résultats que le fil principal n'a pas à calculer.
C'est en parties que se mesure le gain (voir [Tournois](#tournois)). Avec
plusieurs fils, la recherche n'est plus reproductible : les nœuds, et parfois
le coup ou le score, changent d'une exécution à l'autre (`b1c3`, cp 14, au
lieu de `g1f3`, cp 12, depuis la position initiale à 4 fils).

Profondeur entièrement cherchée en 2 s par position (`go movetime 2030`) par
la v0.8, selon le nombre de fils (option `Threads`) :

| position           | 1 fil | 2 fils | 4 fils | 8 fils |
|--------------------|------:|-------:|-------:|-------:|
| startpos           |    14 |     15 |     16 |     17 |
| kiwipete           |    12 |     12 |     13 |     13 |
| position3          |    22 |     22 |     24 |     24 |
| position4          |    15 |     15 |     16 |     16 |
| position4-mirrored |    14 |     15 |     15 |     16 |
| position5          |    15 |     16 |     17 |     18 |
| position6          |    13 |     13 |     14 |     15 |

C'est la profondeur du fil principal, la dernière terminée avant l'échéance.
Avec 4 fils, il va un à deux demi-coups plus loin qu'avec un seul. Une
seconde série de mesures donne les mêmes profondeurs, à un demi-coup près dans
trois cases. Mesurée de la même façon, la v0.7 atteint les mêmes profondeurs
que la v0.8 sur un seul fil (15 sur la position 4 symétrique) ; les écarts
d'un demi-coup avec la colonne v0.6 du tableau plus bas tiennent au moment de
la mesure, pas à la recherche.

La v0.8, la v0.9 et la v1.0, sur un seul fil, mesurées en alternance dans les
mêmes conditions (deux séries, un autre programme occupant environ un cœur) :

| position           | v0.8 | v0.9 |    v1.0 |
|--------------------|-----:|-----:|--------:|
| startpos           |   14 |   14 |      14 |
| kiwipete           |   12 |   12 |      13 |
| position3          |   22 |   20 |      20 |
| position4          |   14 |   14 |      14 |
| position4-mirrored |   14 |   14 |      14 |
| position5          |   15 |   16 |      15 |
| position6          |   13 |   12 | 14 · 13 |

Quand les deux séries diffèrent, les deux valeurs sont données. Les réseaux
vont presque partout aussi loin que l'évaluation classique : la v0.9 va un
demi-coup plus loin sur la position 5, un ou deux de moins sur les positions 3
et 6 ; la v1.0 va un demi-coup plus loin sur Kiwipete (et sur la position 6
dans une série), deux de moins sur la position 3. Ces mesures restent un peu
bruitées : la v0.8 perd ici un demi-coup sur la position 4 par rapport au
tableau précédent.

La v1.0 et la v1.1, mesurées de la même façon (deux séries, en alternance) :

| position           |    v1.0 | v1.1 |
|--------------------|--------:|-----:|
| startpos           |      14 |   19 |
| kiwipete           |      13 |   19 |
| position3          |      20 |   27 |
| position4          |      14 |   22 |
| position4-mirrored |      14 |   22 |
| position5          |      15 |   20 |
| position6          | 13 · 14 |   22 |

Dans le même temps, la v1.1 va de 5 à 9 demi-coups plus loin que la v1.0.
Une profondeur de la v1.1 ne vaut pas une profondeur de la v1.0, puisque bien
des coups n'y sont pas cherchés du tout : seules des parties disent si le
pari est gagnant (voir [Tournois](#tournois)).

La v1.1 et la v1.2, mesurées de la même façon (deux séries, en alternance) :

| position           |    v1.1 | v1.2 |
|--------------------|--------:|-----:|
| startpos           |      19 |   20 |
| kiwipete           | 19 · 20 |   21 |
| position3          | 28 · 27 |   29 |
| position4          |      22 |   22 |
| position4-mirrored |      22 |   22 |
| position5          |      20 |   19 |
| position6          |      22 |   21 |

La v1.2 va un ou deux demi-coups plus loin sur trois positions, aussi loin
sur deux, et un de moins sur les positions 5 et 6.

**v0.5 contre v0.6, à profondeurs égales** (celles du benchmark) :

| position           | profondeur | nœuds v0.5 | nœuds v0.6 | coup v0.5 | coup v0.6 | score v0.5 | score v0.6 |
|--------------------|-----------:|-----------:|-----------:|-----------|-----------|-----------:|-----------:|
| startpos           |         12 |  1 342 379 |  1 384 360 | e2e4      | g1f3      |       cp 5 |      cp 12 |
| kiwipete           |         10 |  2 053 282 |  1 578 479 | e2a6      | e2a6      |     cp -50 |     cp -10 |
| position3          |         18 |  1 470 493 |  1 365 437 | b4f4      | b4f4      |      cp 65 |      cp 87 |
| position4          |         11 |  1 452 231 |    833 294 | c4c5      | c4c5      |    cp -530 |    cp -435 |
| position4-mirrored |         11 |  1 424 555 |    838 929 | c5c4      | c5c4      |    cp -530 |    cp -435 |
| position5          |         13 |  1 602 363 |  1 372 712 | d7c8q     | d7c8q     |     cp 511 |     cp 516 |
| position6          |         12 |  2 158 105 |  2 451 930 | c3d5      | c3d5      |      cp 23 |      cp 63 |
| **total**          |            | 11 503 408 |  9 825 141 |           |           |            |            |

À profondeurs égales, la v0.6 visite 15 % de nœuds en moins : l'arbre change
avec l'évaluation. Mais chaque nœud coûte environ 40 % plus cher (de 3,5 à
3,8 Mnps selon les mesures, contre 4,9 à 5,3 pour la v0.5 mesurée le même
jour), si bien que le benchmark dure environ 2,7 s au lieu de 2,2 à 2,3. Six
coups sur sept sont les mêmes ; les scores, eux, ne se comparent pas d'une
évaluation à l'autre.

Profondeur entièrement cherchée en 2 s par position (`go movetime 2030`, soit
2 s de recherche avec la marge par défaut) :

| position           | v0.4 | v0.5 | v0.6 |
|--------------------|-----:|-----:|-----:|
| startpos           |    9 |   15 |   14 |
| kiwipete           |    8 |   13 |   11 |
| position3          |   13 |   22 |   22 |
| position4          |   10 |   15 |   14 |
| position4-mirrored |    9 |   15 |   14 |
| position5          |    8 |   17 |   15 |
| position6          |    8 |   14 |   13 |

Dans le même temps, la v0.6 va jusqu'à deux demi-coups moins loin que la
v0.5 : elle voit moins loin, mais juge mieux ce qu'elle voit. Seules des
parties disent si l'échange est gagnant.

**Parties v0.6 contre v0.5.** 200 parties à 100 ms par coup (70 ms de
recherche avec la marge par défaut), depuis 100 ouvertures tirées au hasard
(8 demi-coups aléatoires, évaluation de la v0.5 comprise entre −60 et +60),
chacune jouée deux fois en inversant les couleurs : **+131 =26 −43** pour la
v0.6, soit 72 % des points, environ **+164 Elo** (intervalle de confiance à
95 % : de +118 à +217). 174 parties se sont terminées par un mat, 16 par une
répétition, 7 faute de matériel et 3 par la règle des 50 coups. Ce sont les
mêmes ouvertures que pour le match de la v0.5 contre la v0.4 (détails plus
bas). Les parties ont été arbitrées par un petit programme de développement,
hors du dépôt. Rejoué en v0.7 avec cutechess-cli, sur 1000 parties à 10 s
plus 0,1 s par coup, ce match donne +242 Elo à la v0.6 (voir
[Tournois](#tournois)).

**Fou et cavalier.** Pour mater avec roi, fou et cavalier contre roi seul, il
faut pousser le roi adverse dans un coin de la couleur du fou, bien au-delà de
ce que voit la recherche. Trois essais, le moteur jouant les deux camps à
100 ms par coup, depuis les positions `8/8/8/4k3/8/8/8/2N1KB2 w - - 0 1`,
`8/8/8/3k4/8/8/8/1NB1K3 w - - 0 1` et `4k3/8/8/8/8/8/8/4KBN1 b - - 0 1` : la
v0.6 a maté les trois fois, en 31, 30 et 27 coups ; la v0.5 une seule fois (en
31 coups), les deux autres parties finissant nulles par la règle des 50
coups. Rejoué en v0.9 avec cutechess-cli, à la même cadence : le réseau seul
ne mate jamais, mais la v0.9, qui confie ces finales à l'évaluation
classique, mate les trois fois, en 35, 31 et 35 coups (30, 32 et 32 avec
l'évaluation classique partout, option `Use NNUE` à `false`). D'une
exécution à l'autre, ces nombres varient de quelques coups.

<details>
<summary>v0.4 contre v0.5, à profondeurs égales et en parties (mesures de la v0.5)</summary>

**À profondeurs égales** (celles du benchmark de la v0.4, chaque position
cherchée avec `prime search`) :

| position           | profondeur | nœuds v0.4 | nœuds v0.5 | rapport | score v0.4 | score v0.5 |
|--------------------|-----------:|-----------:|-----------:|--------:|-----------:|-----------:|
| startpos           |          8 |  1 997 116 |     46 336 |  43,1 × |       cp 0 |       cp 0 |
| kiwipete           |          7 |  3 868 538 |    341 010 |  11,3 × |      cp 30 |      cp 30 |
| position3          |         12 |  3 222 632 |    104 776 |  30,8 × |      cp 38 |      cp 18 |
| position4          |          8 |    930 646 |    137 107 |   6,8 × |    cp -512 |    cp -512 |
| position4-mirrored |          8 |    931 311 |    144 890 |   6,4 × |    cp -512 |    cp -512 |
| position5          |          7 |  1 060 943 |     37 248 |  28,5 × |     cp 563 |     cp 563 |
| position6          |          7 |  2 148 746 |    104 964 |  20,5 × |      cp 15 |      cp 15 |
| **total**          |            | 14 159 932 |    916 331 | **15,5 ×** |       |            |

La v0.5 visite 15,5 fois moins de nœuds et met 0,18 s au lieu de 2,26 s. Six
scores sur sept sont identiques ; mais la v0.5 ne garantit plus le score exact
à profondeur donnée, puisque les coups réduits et les positions coupées par le
coup nul ne sont pas cherchés jusqu'au bout. Chaque amélioration compte : sur
ce benchmark, killers, historique et fenêtres nulles retirent à eux seuls
environ 27 % des nœuds (10,35 millions au lieu de 14,16). Partant de là, le
coup nul seul en retire encore environ 63 %, les réductions des coups tardifs
seules environ 90 %, et les deux ensemble 91 %. Chaque nœud coûte un peu plus
cher (5,5 Mnps contre 6,3), sans doute à cause de l'évaluation statique que
demande le coup nul et du tri des coups tranquilles par l'historique.

Une profondeur de la v0.5 ne vaut pas une profondeur de la v0.4 (les coups
tardifs y sont moins approfondis) : seules des parties disent si le pari est
gagnant.

**Parties v0.5 contre v0.4.** 200 parties à 100 ms par coup, depuis les mêmes
ouvertures que le match de la v0.6 contre la v0.5 : **+151 =32 −17** pour la
v0.5, soit 83,5 % des points, environ **+280 Elo** (intervalle de confiance à
95 % : de +232 à +343). 168 parties se sont terminées par un mat, 24 par une
répétition et 8 faute de matériel.

</details>

<details>
<summary>v0.3 contre v0.4, à profondeurs égales (mesures de la v0.4)</summary>

| position           | profondeur | nœuds v0.3 | nœuds v0.4 | rapport | score v0.3 | score v0.4 |
|--------------------|-----------:|-----------:|-----------:|--------:|-----------:|-----------:|
| startpos           |          7 |  2 149 564 |    580 650 |   3,7 × |      cp 95 |      cp 35 |
| kiwipete           |          5 |  3 562 613 |    299 456 |  11,9 × |     cp 315 |      cp 40 |
| position3          |          8 |  3 293 758 |     79 709 |  41,3 × |      cp 15 |      cp 30 |
| position4          |          5 |    482 267 |     36 849 |  13,1 × |    cp -255 |    cp -484 |
| position4-mirrored |          5 |    452 207 |     34 564 |  13,1 × |    cp -255 |    cp -484 |
| position5          |          6 |  2 689 579 |    270 748 |   9,9 × |     cp 330 |     cp 524 |
| position6          |          5 |  1 217 184 |    119 383 |  10,2 × |     cp 155 |      cp 35 |
| **total**          |            | 13 847 172 |  1 421 359 | **9,7 ×** |          |            |

La v0.4 visitait 9,7 fois moins de nœuds que la v0.3 et mettait 0,24 s au lieu
de 1,62 s, alors que chacune de ses feuilles était prolongée par la
quiescence. Les scores changeaient aussi, parce que la v0.4 ne s'arrête plus au
milieu d'un échange : les +315 de Kiwipete en v0.3 venaient de la variante
`d5e6 b4c3 e6f7 e8f8 f3f6`, qui se termine par la prise du cavalier f6 par la
dame, sans voir la reprise.

</details>

### Tournois

`tournament/match.sh` fait jouer deux versions de Prime l'une contre l'autre
et en tire l'écart d'Elo. Depuis la v1.3, l'arbitre est
[fastchess](https://github.com/Disservin/fastchess), à installer à part :
des versions compilées pour Windows, macOS et Linux sont publiées sur sa page
[Releases](https://github.com/Disservin/fastchess/releases) (Prime est testé
avec la 1.8.3). Le script le cherche dans le `PATH`, ou à l'endroit
qu'indique la variable `FASTCHESS`. Il fonctionne sous Linux, sous macOS et,
sous Windows, dans Git Bash (installé avec Git) :

```sh
export FASTCHESS=/c/outils/fastchess/fastchess.exe   # s'il n'est pas dans le PATH
tournament/match.sh v0.6.0 v0.5.0
```

Sans fastchess, le script se rabat sur
[cutechess-cli](https://github.com/cutechess/cutechess), l'arbitre des
versions 0.7 à 1.2 (testé avec la 1.5.1), cherché dans le `PATH` ou indiqué
par la variable `CUTECHESS`. Les deux prennent les mêmes réglages, et
fastchess écrit son compte rendu au format de cutechess-cli : les sorties de
cette section, enregistrées avec l'un ou l'autre, se lisent de la même façon.
Les bornes du SPRT sont dans les deux cas en Elo ordinaire (modèle
logistique).

Premier match arbitré par fastchess (v1.3) : le SPRT de la v1.2 contre la
v1.1, sur 8 processeurs (début et fin de la sortie) :

```text
$ tournament/match.sh --sprt 0,10 --concurrency 7 v1.2.0 v1.1.0
Referee:      fastchess
Match:        v1.2.0 vs v1.1.0
Games:        1000 at 10+0.1, 7 at a time, hash 16 MB, SPRT [0,10]
Openings:     C:/Users/Utilisateur/Documents/[ Prime ]/tournament/openings.epd (5000 positions)
Results:      C:/Users/Utilisateur/Documents/[ Prime ]/tournament/results/20261207-135427_v1.2.0_vs_v1.1.0.pgn
Indexing opening suite...
Started game 5 of 1000 (v1.2.0 vs v1.1.0)
…
Finished game 175 (v1.2.0 vs v1.1.0): 1-0 {White wins by adjudication}
Score of v1.2.0 vs v1.1.0: 103 - 24 - 44  [0.731] 171
Score of v1.2.0 vs v1.1.0: 103 - 24 - 44  [0.731] 171
Elo difference: 173.66 +/- 48.68, LOS: 100.00 %, DrawRatio: 25.73 %
SPRT: llr 2.98 (101.1%), lbound -2.94, ubound 2.94 - H1 was accepted
Tournament finished
Finished match
Total Time: 00:09:18 (hours:minutes:seconds)


Games saved: 171, in C:/Users/Utilisateur/Documents/[ Prime ]/tournament/results/20261207-135427_v1.2.0_vs_v1.1.0.pgn
Games not ended on the board:
    137 adjudication
```

H1 est acceptée après 171 parties, +174 ± 49 Elo, en 9 min 18 s, sans
aucune perte au temps. Arbitré par cutechess-cli, le même test (même
recherche : même signature de benchmark) avait accepté H1 après 151 parties,
+174 ± 52 : les deux arbitres concordent. Avec fastchess, le LLR tient compte
des paires de parties jouées sur la même ouverture (statistique
« pentanomiale »), ce qui le rend un peu plus juste. fastchess enregistre
aussi l'état du match à côté des parties (`….json`), de quoi le reprendre
après une interruption avec `-config file=…`.

Une version est une révision git (tag, branche, commit), `.` pour l'arbre de
travail, ou le chemin d'un exécutable. Par défaut, le match compte 1000
parties à 10 s plus 0,1 s par coup, avec 16 Mo de table de transposition et un
seul fil de recherche par moteur, et joue autant de parties simultanées que de
processeurs moins un ; `--games`, `--tc`, `--hash` et `--concurrency` changent
ces réglages (détails avec `--help`). Chaque partie part d'une ouverture tirée
au hasard dans `tournament/openings.epd`, jouée deux fois en inversant les
couleurs.

`--option1 NOM=VALEUR` et `--option2 NOM=VALEUR` envoient une option UCI au
premier ou au second moteur (`--option2 UCI_Elo=2700` ; à répéter pour
plusieurs options), et `--name1`, `--name2` changent le nom des joueurs :
de quoi opposer Prime à un autre moteur, Stockfish bridé par exemple (voir
plus bas).

`--threads 4,1` donne 4 fils de recherche au premier moteur et 1 au second
(`--threads 4` en donne 4 à chacun), et le nombre de fils s'ajoute au nom du
moteur (`v0.8.0-t4`). Les deux moteurs ne réfléchissent jamais en même temps :
une partie occupe autant de processeurs que le plus gourmand des deux, et le
nombre de parties simultanées est divisé d'autant (7 / 4, soit une partie à la
fois, sur 8 processeurs).

Le script affiche la sortie de l'arbitre : une ligne au début et à la fin
de chaque partie, le score après chacune et, toutes les 50 parties, l'écart
d'Elo. Début et fin du match de la v0.6 contre la v0.5 (sur 8 processeurs,
donc 7 parties à la fois ; arbitré par cutechess-cli, en v0.7) :

```text
Match:        v0.6.0 vs v0.5.0
Games:        1000 at 10+0.1, 7 at a time, hash 16 MB
Openings:     C:/Users/Utilisateur/Documents/[ Prime ]/tournament/openings.epd (5000 positions)
Results:      C:/Users/Utilisateur/Documents/[ Prime ]/tournament/results/20261204-194327_v0.6.0_vs_v0.5.0.pgn
Indexing opening suite...
…
Score of v0.6.0 vs v0.5.0: 718 - 116 - 166  [0.801] 1000
...      v0.6.0 playing White: 365 - 51 - 84  [0.814] 500
...      v0.6.0 playing Black: 353 - 65 - 82  [0.788] 500
...      White vs Black: 430 - 404 - 166  [0.513] 1000
Elo difference: 241.9 +/- 23.2, LOS: 100.0 %, DrawRatio: 16.6 %
SPRT: llr 0 (0.0%), lbound -inf, ubound inf

Player: v0.6.0
   "Draw by 3-fold repetition": 68
   "Draw by adjudication": 31
   "Draw by fifty moves rule": 12
   "Draw by insufficient mating material": 54
   "Draw by stalemate": 1
   "Loss: Black loses on time": 1
   "Loss: Black wins by adjudication": 50
   "Loss: White loses on time": 1
   "Loss: White wins by adjudication": 64
   "Win: Black loses on time": 1
   "Win: Black mates": 6
   "Win: Black wins by adjudication": 345
   "Win: White loses on time": 2
   "Win: White mates": 3
   "Win: White wins by adjudication": 361
Player: v0.5.0
…
Finished match

Games saved: 1000, in C:/Users/Utilisateur/Documents/[ Prime ]/tournament/results/20261204-194327_v0.6.0_vs_v0.5.0.pgn
Games not ended on the board:
    851 adjudication
      5 time forfeit
warning: some games did not end normally (see above and C:/Users/Utilisateur/Documents/[ Prime ]/tournament/results/20261204-194327_v0.6.0_vs_v0.5.0.log)
```

`Score of` donne les victoires, défaites et nulles de la première version, sa
part des points et le nombre de parties : **+718 −116 =166**, 80,1 % des
points pour la v0.6. `Elo difference` est l'écart estimé, **+242 Elo**, suivi
de la demi-largeur de son intervalle de confiance à 95 % (de +219 à +265 ;
le match de la v0.6, à 100 ms par coup, avait mesuré +164, de +118 à +217).
`LOS` (*likelihood of superiority*) est la probabilité que la première version
soit vraiment la plus forte, `DrawRatio` la part des nulles ; la ligne `SPRT`
ne sert qu'avec `--sprt`. Viennent ensuite les fins de partie de chaque
moteur, puis le bilan du script, qui relève les parties terminées autrement
que sur l'échiquier.

Les 5 pertes au temps de ce match (2 pour la v0.6, 3 pour la v0.5) ne
viennent pas des moteurs : toutes ont eu lieu dans la même minute, pendant un
blocage de la machine de quelques secondes, alors que Windows mettait à jour
une application. Sur les 124 689 coups du match, 39 seulement ont dépassé de
plus de 0,1 s la limite que s'impose Prime : tous pendant ce blocage ou un
second, une demi-heure plus tard (installation de mises à jour Windows),
dans les deux moteurs et dans plusieurs parties à la fois. Ailleurs, la pendule de la
v0.6 n'est descendue sous la seconde que dans 5 parties très longues (de 114
à 216 coups), et jamais sous 0,7 s. Pendant un match, mieux vaut laisser la
machine au repos ; le PGN, qui note le temps de chaque coup, permet
d'examiner toute partie signalée.

**Progression des versions.** Chaque version contre la précédente, avec les
réglages par défaut, sur 400 parties (1000 pour la v0.6 ; de la v0.9 à la
v1.2, un SPRT, arrêté après 350, 310, 85 et 151 parties ; pour la v1.2, avant
le réglage des élagages) :

| match            | parties |          score |  points |        Elo |
|------------------|--------:|---------------:|--------:|-----------:|
| v0.4 contre v0.3 |     400 |     +394 −1 =5 |  99,1 % | +822 ± 209 |
| v0.5 contre v0.4 |     400 |   +320 −20 =60 |  87,5 % |  +338 ± 42 |
| v0.6 contre v0.5 |    1000 | +718 −116 =166 |  80,1 % |  +242 ± 23 |
| v0.7 contre v0.6 |     400 | +123 −105 =172 |  52,2 % |   +16 ± 26 |
| v0.8 contre v0.7 |     400 | +106 −115 =179 |  48,9 % |    −8 ± 25 |
| v0.9 contre v0.8 |     350 |   +173 −92 =85 |  61,6 % |   +82 ± 32 |
| v1.0 contre v0.9 |     310 |   +161 −79 =70 |  63,2 % |   +94 ± 35 |
| v1.1 contre v1.0 |      85 |     +63 −4 =18 |  84,7 % |  +297 ± 82 |
| v1.2 contre v1.1 |     151 |    +91 −21 =39 |  73,2 % |  +174 ± 52 |

Plus le score s'éloigne de 50 %, moins l'écart d'Elo est précis : contre la
v0.3, la v0.4 gagne presque toutes ses parties, et ses +822 Elo ne sont qu'un
ordre de grandeur. Les matchs de la v0.7 et de la v0.8 servent de témoins :
la v0.7 ne change ni la recherche ni l'évaluation, et la v0.8, sur un seul
fil, cherche exactement comme elle (le benchmark visite les mêmes 9 825 141
nœuds). Les moteurs opposés ont donc la même force, et les écarts mesurés ne
sont que du hasard : leurs intervalles, de −10 à +41 Elo puis de −33 à +18,
contiennent 0.
Le match de la v0.7 a lui aussi connu 4 pertes au temps (3 pour la v0.6, 1
pour la v0.7), toutes en moins de deux secondes, pendant un nouveau blocage
de la machine : dans les parties alors en cours, les deux moteurs, pourtant
identiques, ont dépassé ensemble leur limite, jusqu'à réfléchir 3,6 s au lieu
de 0,6 s au plus. Les matchs de la v0.4, de la v0.5 et de la v0.8 n'en ont eu
aucune ; dans celui de la v0.8, aucun des 49 611 coups n'a dépassé de plus de
0,1 s la limite que s'impose Prime.

**La v0.9 contre la v0.8** a été mesurée par un test séquentiel (voir plus
bas), plus court qu'un match complet. Un jeu occupait environ un cœur de la
machine : 5 parties simultanées au lieu de 7, pour laisser de la marge aux
pendules. `worktree` désigne l'arbre de travail, ici la v0.9 avant son commit.

```sh
tournament/match.sh --sprt 0,10 --concurrency 5 . v0.8.0
```

```text
Match:        worktree vs v0.8.0
Games:        1000 at 10+0.1, 5 at a time, hash 16 MB, SPRT [0,10]
…
Score of worktree vs v0.8.0: 173 - 92 - 85  [0.616] 350
...      worktree playing White: 102 - 37 - 37  [0.685] 176
...      worktree playing Black: 71 - 55 - 48  [0.546] 174
...      White vs Black: 157 - 108 - 85  [0.570] 350
Elo difference: 81.9 +/- 32.3, LOS: 100.0 %, DrawRatio: 24.3 %
SPRT: llr 2.95 (100.1%), lbound -2.94, ubound 2.94 - H1 was accepted
…
Games saved: 350, in C:/Users/Utilisateur/Documents/[ Prime ]/tournament/results/20261205-184429_worktree_vs_v0.8.0.pgn
Games not ended on the board:
    285 adjudication
```

L'hypothèse H1 (au moins 10 Elo d'avance) a été acceptée après 350 parties,
en 29 minutes : **+173 −92 =85**, 61,6 % des points, environ **+82 ± 32 Elo**
(de +50 à +114). Relevée toutes les 50 parties, l'estimation est restée entre
+82 et +115. Aucune partie n'a été perdue au temps. Le réseau, appris en moins
d'une heure de parties et moins de quatre minutes d'entraînement, vaut
donc déjà nettement mieux que l'évaluation écrite à la main.

**La v1.0 contre la v0.9** oppose le réseau de deuxième génération au premier,
et rien d'autre : le reste du moteur est le même. Elle a été mesurée de la
même façon :

```sh
tournament/match.sh --sprt 0,10 --concurrency 5 . v0.9.0
```

```text
Match:        worktree vs v0.9.0
Games:        1000 at 10+0.1, 5 at a time, hash 16 MB, SPRT [0,10]
…
Score of worktree vs v0.9.0: 161 - 79 - 70  [0.632] 310
...      worktree playing White: 82 - 37 - 36  [0.645] 155
...      worktree playing Black: 79 - 42 - 34  [0.619] 155
...      White vs Black: 124 - 116 - 70  [0.513] 310
Elo difference: 94.1 +/- 35.0, LOS: 100.0 %, DrawRatio: 22.6 %
SPRT: llr 2.95 (100.3%), lbound -2.94, ubound 2.94 - H1 was accepted
…
Games saved: 310, in C:/Users/Utilisateur/Documents/[ Prime ]/tournament/results/20261205-201942_worktree_vs_v0.9.0.pgn
Games not ended on the board:
    256 adjudication
```

H1 a été acceptée après 310 parties, en 25 minutes : **+161 −79 =70**, 63,2 %
des points, environ **+94 ± 35 Elo** (de +59 à +129). Relevée toutes les 50
parties, l'estimation est restée entre +70 et +94, et aucune partie n'a été
perdue au temps. Le second réseau gagne donc sur le premier à peu près ce que
le premier gagnait sur l'évaluation écrite à la main ; seules ses données
d'entraînement ont changé : des parties jouées avec le premier réseau au lieu
de l'évaluation classique.

**La v1.1 contre la v1.0** ne change que la recherche : le réseau est le
même. Elle a été mesurée de la même façon :

```sh
tournament/match.sh --sprt 0,10 --concurrency 5 . v1.0.0
```

```text
Match:        worktree vs v1.0.0
Games:        1000 at 10+0.1, 5 at a time, hash 16 MB, SPRT [0,10]
…
Score of worktree vs v1.0.0: 63 - 4 - 18  [0.847] 85
...      worktree playing White: 30 - 3 - 9  [0.821] 42
...      worktree playing Black: 33 - 1 - 9  [0.872] 43
...      White vs Black: 31 - 36 - 18  [0.471] 85
Elo difference: 297.4 +/- 82.4, LOS: 100.0 %, DrawRatio: 21.2 %
SPRT: llr 2.98 (101.1%), lbound -2.94, ubound 2.94 - H1 was accepted
…
Games saved: 85, in C:/Users/Utilisateur/Documents/[ Prime ]/tournament/results/20261205-224659_worktree_vs_v1.0.0.pgn
Games not ended on the board:
     71 adjudication
```

H1 a été acceptée après 85 parties seulement, en 6 minutes : **+63 −4 =18**,
84,7 % des points, environ **+297 ± 82 Elo** (de +215 à +380) ; après 50
parties, l'estimation était de +288. Aucune partie n'a été perdue au temps.
Un écart aussi grand se tranche vite, mais se mesure mal : c'est un ordre de
grandeur, à comparer au match contre Stockfish ci-dessous. Pendant le
développement, les nouveautés avaient été mesurées en deux lots (voir les
choix techniques, « Réglages mesurés un par un ») : environ +334 Elo pour le
premier contre la v1.0, puis +47 pour le second contre le premier.

**La v1.2 contre la v1.1** ne change que le réseau, celui de troisième
génération (voir [Entraîner le réseau](#entraîner-le-réseau)) ; les élagages
ont été réglés ensuite, voir plus bas. Elle a été mesurée de la même façon, à
7 parties simultanées :

```sh
tournament/match.sh --sprt 0,10 --concurrency 7 --name1 v1.2-net3 . v1.1.0
```

```text
Match:        v1.2-net3 vs v1.1.0
Games:        1000 at 10+0.1, 7 at a time, hash 16 MB, SPRT [0,10]
…
Score of v1.2-net3 vs v1.1.0: 91 - 21 - 39  [0.732] 151
...      v1.2-net3 playing White: 54 - 8 - 14  [0.803] 76
...      v1.2-net3 playing Black: 37 - 13 - 25  [0.660] 75
...      White vs Black: 67 - 45 - 39  [0.573] 151
Elo difference: 174.4 +/- 51.8, LOS: 100.0 %, DrawRatio: 25.8 %
SPRT: llr 2.95 (100.1%), lbound -2.94, ubound 2.94 - H1 was accepted
…
Games saved: 151, in C:/Users/Utilisateur/Documents/[ Prime ]/tournament/results/20261206-034032_v1.2-net3_vs_v1.1.0.pgn
Games not ended on the board:
    121 adjudication
```

H1 a été acceptée après 151 parties : **+91 −21 =39**, 73,2 % des points,
environ **+174 ± 52 Elo** (de +123 à +226). Aucune partie n'a été perdue au
temps. C'est le plus grand gain d'un nouveau réseau : le premier rapportait
+82 Elo contre l'évaluation classique, le deuxième +94 contre le premier.

**Réglage des élagages.** Les seuils des élagages et du coup nul venaient de
valeurs courantes, jamais ajustées pour Prime (voir les choix techniques,
« Réglages mesurés un par un »). Après le changement de réseau, dont l'échelle
n'est plus la même (une dame de plus vaut 18 pions au lieu de 14), plusieurs
d'entre eux ont été essayés, un à la fois : chaque essai est un SPRT de la
nouvelle valeur (l'arbre de travail) contre l'ancienne (le dernier commit),
à 5 s plus 0,05 s par coup, deux fois plus vite que les matchs entre
versions, et 2000 parties au plus ; un essai qui n'a pas conclu après 2000
parties compte comme un échec. Seul un gain mesuré est gardé.

```sh
tournament/match.sh --sprt 0,10 --tc 5+0.05 --games 2000 --concurrency 7 \
    --name1 lmr-div2.0 --name2 base . HEAD
```

| paramètre | valeur | essai | parties | score | Elo | verdict |
|-----------|-------:|------:|--------:|------:|----:|---------|
| réduction des coups tardifs : diviseur de ln(profondeur) × ln(rang) | 2,25 | 2,0 | 2000 | +560 −527 =913 | +6 ± 11 | non conclu |
| réduction des coups tardifs : même diviseur | 2,25 | 2,5 | 1675 | +429 −460 =786 | −6 ± 12 | H0 |
| coup nul : demi-coups de profondeur par demi-coup de réduction en plus | 5 | 4 | 2000 | +497 −491 =1012 | +1 ± 11 | non conclu |
| futility : marge par demi-coup restant | 60 | 80 | 800 | +211 −220 =369 | −4 ± 18 | interrompu |
| SEE des coups tranquilles : perte tolérée par demi-coup restant | 64 | 48 | 2000 | +515 −529 =956 | −2 ± 11 | non conclu |

L'essai de la futility a été interrompu après 1435 parties : une analyse
antivirus occupait alors cinq des huit cœurs de la machine, et près de 200
parties avaient été perdues au temps depuis la 800ᵉ. Le tableau donne ses
800 premières parties, jouées avant l'analyse (5 pertes au temps), qui ne
montraient aucun gain.

Aucun essai n'a apporté de gain mesurable : les valeurs de la v1.1 restent
en place. S'il existe, l'écart de chaque essai est plus petit que ce que
2000 parties permettent de voir (environ ±11 Elo). Restent à essayer la
marge d'avance du coup nul, la SEE des prises, le poids de l'historique
dans les réductions, et chaque paramètre dans l'autre sens.

**Réglage automatique (v1.5).** Essayer les paramètres un par un coûte cher
pour des gains trop petits pour être vus. La v1.5 apporte l'outil d'un
réglage d'ensemble, par SPSA (*simultaneous perturbation stochastic
approximation*) : à chaque itération, tous les paramètres sont décalés en
même temps, chacun dans un sens tiré au hasard ; deux copies de Prime, l'une
décalée dans un sens, l'autre dans l'autre, jouent quelques paires de
parties, et chaque paramètre avance vers le côté qui a gagné. Chaque
mini-match est très bruité, mais le bruit se moyenne sur des milliers
d'itérations, et une itération coûte le même prix quel que soit le nombre de
paramètres. Compilé avec l'option `tune` (`cargo build --release --features
tune`), Prime offre 14 paramètres de la recherche comme options UCI, et
`prime spsa` les décrit au format d'OpenBench (nom, type, valeur, bornes,
décalage et taux d'apprentissage en fin de réglage) :

```text
$ prime spsa
RfpMargin, int, 75, 20, 200, 8, 0.002
FutilityBase, int, 90, 0, 250, 10, 0.002
FutilityMargin, int, 60, 20, 200, 8, 0.002
SeeQuietMargin, int, 64, 10, 200, 8, 0.002
SeeTacticalMargin, int, 20, 5, 80, 3, 0.002
DeltaMargin, int, 200, 50, 500, 15, 0.002
AspirationWindow, int, 20, 5, 80, 3, 0.002
LmrBase, int, 75, 0, 200, 8, 0.002
LmrDivisor, int, 225, 120, 400, 12, 0.002
LmrHistoryStep, int, 8192, 2048, 32768, 800, 0.002
HistoryBonusScale, int, 16, 4, 64, 2, 0.002
HistoryBonusMax, int, 1024, 256, 4096, 100, 0.002
SingularMargin, int, 32, 8, 96, 4, 0.002
DoubleExtensionMargin, int, 15, 0, 60, 3, 0.002
```

`tournament/spsa.mjs` (Node.js) mène le réglage, fastchess arbitrant les
mini-matchs ; il enregistre son état après chaque itération, et la même
commande reprend un réglage interrompu :

```sh
prime spsa > params.txt     # l'exécutable compilé avec --features tune
FASTCHESS=…/fastchess.exe node tournament/spsa.mjs --engine prime.exe \
    --params params.txt --iterations 2000 --tc 5+0.05 --concurrency 7
```

Dans l'exécutable ordinaire, les paramètres restent des constantes : il ne
change pas (même signature du benchmark). Le réglage lui-même, qui demande
des dizaines de milliers de parties, sera fait sur le réseau de la v1.6.

**Quatrième réseau (v1.4).** Trois réseaux ont été appris sur les parties de
la v1.3, chacun sur des positions différentes (voir
[Entraîner le réseau](#entraîner-le-réseau)), et départagés par des SPRT
[0, 10] à 10 s plus 0,1 s par coup, arbitrés par fastchess ; un moteur est
ici un exécutable compilé avec le réseau à essayer :

```sh
tournament/match.sh --sprt 0,10 --concurrency 7 --name1 net4b --name2 v1.3.0 \
    data/prime-net4b.exe v1.3.0
```

| réseau | positions apprises | adversaire | parties | score | points | Elo | verdict |
|--------|--------------------|------------|--------:|------:|-------:|----:|---------|
| A | 20 millions (parties de la v1.3) | B | 225 | +36 −91 =98 | 37,8 % | −87 ± 34 | H0 |
| B | 40 millions (v1.1 et v1.3) | v1.3.0 | 270 | +116 −49 =105 | 62,4 % | +88 ± 33 | H1 |
| C | 50 millions (v1.0, v1.1 et v1.3) | B | 873 | +263 −196 =414 | 53,8 % | +27 ± 17 | H1 |

Aucune partie n'a été perdue au temps. A et B étant à environ 87 Elo l'un de
l'autre, A ne vaut pas mieux que le réseau de la v1.3 : vingt millions de
positions ne suffisent plus, même tirées de parties plus fortes. C a été
retenu.

**Cinquième réseau (v1.4).** Les parties du moteur doté du réseau C ont
donné à leur tour 20 millions de positions, et le cinquième réseau a appris sur ces positions
ajoutées aux 50 millions du quatrième (voir
[Entraîner le réseau](#entraîner-le-réseau)). Même SPRT, 6 parties à la
fois :

| réseau | positions apprises | adversaire | parties | score | points | Elo | verdict |
|--------|--------------------|------------|--------:|------:|-------:|----:|---------|
| 5 | 70 millions (v1.0, v1.1, v1.3 et réseau C) | C | 916 | +279 −211 =426 | 53,7 % | +26 ± 16 | H1 |

Aucune partie n'a été perdue au temps : le cinquième réseau est celui de la
v1.4.

**Recherche (v1.4).** Cinq changements de la recherche ont été essayés
l'un après l'autre, chacun contre la version qui avait gardé les
précédents, par un SPRT [0, 10] à 5 s plus 0,05 s par coup, 2000 parties au
plus, 6 parties à la fois ; un essai qui n'a pas conclu après 2000 parties
compte comme un échec. Par exemple, pour les extensions singulières, dont
la branche git était `exp-singular` :

```sh
tournament/match.sh --sprt 0,10 --tc 5+0.05 --games 2000 --concurrency 6 \
    --name1 singular --name2 v14 exp-singular v1.4
```

| essai | adversaire | parties | score | Elo | verdict |
|-------|------------|--------:|------:|----:|---------|
| historiques gardés d'un coup à l'autre | réseau 5 | 618 | +176 −118 =324 | +33 ± 19 | H1 |
| historique des prises | historiques gardés | 2000 | +491 −465 =1044 | +5 ± 11 | non conclu |
| extensions singulières | historiques gardés | 938 | +263 −199 =476 | +24 ± 16 | H1 |
| table par paquets de 4 entrées, évaluation gardée, quiescence qui écrit | extensions singulières | 488 | +106 −154 =228 | −34 ± 23 | H0 |
| borne souple adaptée à la recherche | extensions singulières | 439 | +116 −67 =256 | +39 ± 21 | H1 |

Trois changements sont gardés (voir [Architecture](#architecture) et
[Gestion du temps](#gestion-du-temps)). L'historique des prises notait
chaque prise d'après la pièce qui prend, sa case d'arrivée et la pièce
prise, pour mieux les trier : s'il rapporte quelque chose, c'est moins que
ce que 2000 parties permettent de voir. La table de transposition par
paquets de 4 entrées (une ligne de cache), qui gardait aussi l'évaluation
statique de chaque position et recevait les résultats de la quiescence, a
nettement perdu : ces écritures, bien plus nombreuses que celles de la
recherche, chassent sans doute de la table des entrées plus précieuses. Une
autre fois, chacune de ces trois idées pourra être essayée seule. Seules 2
parties ont été perdues au temps, une de chaque côté, au tout début du
match des historiques.

Ces matchs ont révélé une erreur de `tournament/match.sh` : les sources de
chaque révision, extraites par `git archive`, portent la date de son commit,
et le dossier de compilation est commun à toutes les révisions. Cargo, qui
juge d'après les dates qu'une compilation est à jour, pouvait alors
reprendre l'exécutable d'une autre révision : les deux moteurs d'un match
étaient le même programme. Les sources extraites sont désormais datées du
moment de l'extraction, et le match alors en cours a été arrêté et rejoué.

**La v1.4 contre la v1.3.** Une fois tous ses changements en place, la v1.4
a joué un match de 600 parties contre la v1.3, sans SPRT, à 10 s plus 0,1 s
par coup (début et fin de la sortie) :

```text
$ tournament/match.sh -g 600 -c 6 -t 10+0.1 v1.4 v1.3.0
Referee:      fastchess
Match:        v1.4 vs v1.3.0
Games:        600 at 10+0.1, 6 at a time, hash 16 MB
…
Score of v1.4 vs v1.3.0: 354 - 44 - 202  [0.758] 600
Elo difference: 198.66 +/- 23.94, LOS: 100.00 %, DrawRatio: 33.67 %
Finished match
Total Time: 00:36:57 (hours:minutes:seconds)
…
Games not ended on the board:
    430 adjudication
```

**+354 −44 =202**, 75,8 % des points, environ +199 ± 24 Elo, sans aucune
partie perdue au temps. C'est un peu moins que la somme des gains mesurés un
par un (environ +115 pour le quatrième réseau, +26 pour le cinquième, puis
+33, +24 et +39 pour la recherche, soit +237) : chaque SPRT s'arrête dès
qu'il conclut, ce qui surestime un peu les gains, et une partie des gains se
recouvre.

**Recherche (v1.5).** Sept changements ont été essayés, chacun contre la
v1.4 (la branche `v1.5` en était alors au commit de la v1.4.0), par un SPRT
[0, 10] à 5 s plus 0,05 s par coup, 4 à 7 parties à la fois, 2000 parties
au plus pour les deux premiers puis 4000 ; un essai qui n'a pas conclu
compte comme un échec. Par exemple, pour les extensions doubles :

```sh
tournament/match.sh --sprt 0,10 --tc 5+0.05 --games 4000 --concurrency 4 \
    --name1 singular2 --name2 v15 exp-singular2 v1.5
```

| essai | parties | score | Elo | verdict |
|-------|--------:|------:|----:|---------|
| évaluation corrigée selon la structure de pions | 2000 | +462 −425 =1113 | +6 ± 10 | non conclu |
| ProbCut | 1800 | +369 −387 =1044 | −3 ± 10 | H0 |
| évaluation corrigée selon les pions, les pièces mineures et les pièces de chaque camp | 4000 | +930 −873 =2197 | +5 ± 7 | non conclu |
| réductions plus fines (nœuds qui devraient couper, évaluation qui ne progresse pas) | 2572 | +549 −556 =1467 | −1 ± 9 | H0 |
| extensions singulières doubles et négatives | 376 | +99 −52 =225 | +44 ± 22 | H1 |
| élagage des coups tranquilles à l'historique très mauvais | 1775 | +379 −399 =997 | −4 ± 11 | H0 |
| réseau calculé en AVX2 dans l'exécutable pour tout processeur | 951 | +223 −167 =561 | +20 ± 14 | H1 |

Deux changements sont gardés : les extensions doubles et négatives (voir
[Architecture](#architecture)), et le calcul du réseau en AVX2, choisi à
l'exécution quand le processeur le permet (voir [Télécharger](#télécharger)).
Un arrêt aussi rapide que le leur surestime le gain : +44 et +20 sont sans
doute flattés, et le match contre la v1.4, plus bas, mesure leur effet
réel. La correction de l'évaluation, qui ajoute à
l'évaluation statique l'écart moyen observé entre elle et le score des
recherches dans des positions semblables, a gagné un peu les deux fois
(+6 puis +5), sans que 4000 parties suffisent à le prouver ; elle pourra
être reprise avec des bornes plus fines. ProbCut (une prise qui dépasse
nettement bêta en quiescence puis à une recherche réduite de 4 demi-coups
coupe le nœud), les réductions plus fines et l'élagage par l'historique
n'ont rien apporté. Sept parties ont été perdues au temps, six pendant
l'essai de la correction complète, quand un jeu occupait toute la machine,
et une pendant celui de l'élagage par l'historique. Quatre autres essais
(historique des suites étendu au coup joué quatre demi-coups plus haut,
historique selon la structure de pions, historique des prises, table de
transposition par paquets seule) attendent la v1.6.

**La v1.5 contre la v1.4.** Ses deux changements en place, la v1.5 a joué
600 parties contre la v1.4, sans SPRT, à 10 s plus 0,1 s par coup (début et
fin de la sortie) :

```text
$ tournament/match.sh -g 600 -c 6 -t 10+0.1 v1.5 v1.4.0
Referee:      fastchess
Match:        v1.5 vs v1.4.0
Games:        600 at 10+0.1, 6 at a time, hash 16 MB
…
Score of v1.5 vs v1.4.0: 182 - 77 - 341  [0.588] 600
Elo difference: 61.43 +/- 18.18, LOS: 100.00 %, DrawRatio: 56.83 %
Finished match
Total Time: 00:39:41 (hours:minutes:seconds)
…
Games not ended on the board:
    328 adjudication
      1 time forfeit
```

**+182 −77 =341**, 58,8 % des points, environ +61 ± 18 Elo : à peu près
la somme des deux gains mesurés par SPRT (+44 et +20), cette fois à la
cadence des matchs entre versions, deux fois plus lente. Un jeu a occupé
environ quatre cœurs de la machine pendant le dernier tiers du match ; la
seule partie perdue au temps, par la v1.5 d'une demi-seconde, date du
moment où il s'est lancé.

**Contre Stockfish.** Les matchs entre versions mesurent des écarts, pas une
force. Pour situer la v1.0, elle a affronté Stockfish 19 bridé : avec l'option
`UCI_LimitStrength`, Stockfish joue au niveau demandé par `UCI_Elo` (de 1320 à
3190), une échelle que ses auteurs ont calibrée à 120 s plus 1 s par coup,
contre les moteurs de la liste CCRL.

```sh
tournament/match.sh --games 200 --concurrency 5 --name1 prime-1.0 --name2 stockfish-2700 \
    --option2 UCI_LimitStrength=true --option2 UCI_Elo=2700 \
    . /c/outils/stockfish/stockfish-windows-x86-64-universal.exe
```

```text
Match:        prime-1.0 vs stockfish-2700
Games:        200 at 10+0.1, 5 at a time, hash 16 MB
…
UCI options:  stockfish-2700: UCI_LimitStrength=true UCI_Elo=2700
…
Score of prime-1.0 vs stockfish-2700: 85 - 88 - 27  [0.492] 200
...      prime-1.0 playing White: 45 - 43 - 12  [0.510] 100
...      prime-1.0 playing Black: 40 - 45 - 15  [0.475] 100
...      White vs Black: 90 - 83 - 27  [0.517] 200
Elo difference: -5.2 +/- 45.0, LOS: 41.0 %, DrawRatio: 13.5 %
…
Games saved: 200, in C:/Users/Utilisateur/Documents/[ Prime ]/tournament/results/20261205-205406_prime-1.0_vs_stockfish-2700.pgn
Games not ended on the board:
    182 adjudication
```

**+85 −88 =27**, 49,2 % des points, un écart de −5 ± 45 Elo : à cette cadence,
la v1.0 fait jeu égal avec Stockfish réglé à 2700 Elo. À la même cadence, sur
100 parties, la v0.7 faisait jeu égal avec le réglage 2600 (+48 −47 =5,
+4 ± 67 Elo). Ce n'est pas un classement CCRL : la cadence est plus de dix
fois plus rapide que celle de la calibration de Stockfish, et un moteur bridé
ne joue pas comme un moteur de même force. Sur cette échelle, la v1.0 a pourtant
environ 90 Elo de plus que la v0.7, à 80 Elo près ; c'est moins que la somme
des matchs entre versions (+168 de la v0.7 à la v1.0) : comme souvent, un
moteur gagne plus contre ses propres versions que contre un autre moteur.
Aucune partie n'a été perdue au temps.

La v1.1 a affronté Stockfish de la même façon, réglé cette fois à 2900 Elo :

```sh
tournament/match.sh --games 200 --concurrency 5 --name1 prime-1.1 --name2 stockfish-2900 \
    --option2 UCI_LimitStrength=true --option2 UCI_Elo=2900 \
    . /c/outils/stockfish/stockfish-windows-x86-64-universal.exe
```

```text
Match:        prime-1.1 vs stockfish-2900
Games:        200 at 10+0.1, 5 at a time, hash 16 MB
…
UCI options:  stockfish-2900: UCI_LimitStrength=true UCI_Elo=2900
…
Score of prime-1.1 vs stockfish-2900: 46 - 121 - 33  [0.313] 200
...      prime-1.1 playing White: 28 - 51 - 21  [0.385] 100
...      prime-1.1 playing Black: 18 - 70 - 12  [0.240] 100
...      White vs Black: 98 - 69 - 33  [0.573] 200
Elo difference: -137.0 +/- 47.0, LOS: 0.0 %, DrawRatio: 16.5 %
…
Games saved: 200, in C:/Users/Utilisateur/Documents/[ Prime ]/tournament/results/20261205-225327_prime-1.1_vs_stockfish-2900.pgn
Games not ended on the board:
    182 adjudication
      3 time forfeit
```

**+46 −121 =33**, 31,3 % des points, un écart de −137 ± 47 Elo : la v1.1 se
situe vers 2760 sur cette échelle (de 2716 à 2810), soit environ 70 Elo de
plus que la v1.0, à 65 Elo près. C'est bien moins que les +297 du match contre
la v1.0 : là encore, le gain mesuré contre sa propre version précédente ne se
retrouve qu'en partie contre un autre moteur. Les 3 parties terminées au temps
ont été perdues par Stockfish : deux à la même seconde, pendant un
ralentissement de la machine (Prime venait lui aussi de mettre 1,8 s à jouer
un coup, bien au-delà de son budget), la troisième isolée. Prime était perdant
dans deux d'entre elles, à égalité dans la troisième ; sans elles, il marque
30,2 % des points.

La v1.2, une fois ses réglages essayés, a affronté Stockfish réglé à
2900 Elo de la même façon, 7 parties à la fois au lieu de 5 :

```sh
tournament/match.sh --games 200 --concurrency 7 --name1 prime-1.2 --name2 stockfish-2900 \
    --option2 UCI_LimitStrength=true --option2 UCI_Elo=2900 \
    HEAD /c/outils/stockfish/stockfish-windows-x86-64-universal.exe
```

```text
Match:        prime-1.2 vs stockfish-2900
Games:        200 at 10+0.1, 7 at a time, hash 16 MB
…
UCI options:  stockfish-2900: UCI_LimitStrength=true UCI_Elo=2900
…
Score of prime-1.2 vs stockfish-2900: 72 - 63 - 65  [0.522] 200
...      prime-1.2 playing White: 37 - 28 - 35  [0.545] 100
...      prime-1.2 playing Black: 35 - 35 - 30  [0.500] 100
...      White vs Black: 72 - 63 - 65  [0.522] 200
Elo difference: 15.6 +/- 39.7, LOS: 78.1 %, DrawRatio: 32.5 %
…
Games saved: 200, in C:/Users/Utilisateur/Documents/[ Prime ]/tournament/results/20261206-181918_prime-1.2_vs_stockfish-2900.pgn
Games not ended on the board:
    172 adjudication
      2 time forfeit
```

**+72 −63 =65**, 52,2 % des points, un écart de +16 ± 40 Elo : la v1.2 se
situe vers 2915 sur cette échelle (de 2876 à 2955), environ 150 Elo de plus
que la v1.1. Cette fois, le gain sur l'échelle de Stockfish est proche de
celui mesuré contre la version précédente (+174), alors que la v1.1 n'avait
retrouvé qu'un quart du sien. Les 2 parties terminées au temps ont été
perdues par Stockfish ; sans elles, Prime marque 51,8 % des points.

La v1.4 a affronté Stockfish réglé à 3100 Elo, sur 600 parties cette fois,
6 à la fois, arbitrées par fastchess (`d29cf21` est le dernier commit de la
v1.4 qui touche à la recherche ou à l'évaluation) :

```sh
tournament/match.sh --games 600 --concurrency 6 --name1 prime-1.4 --name2 stockfish-3100 \
    --option2 UCI_LimitStrength=true --option2 UCI_Elo=3100 \
    d29cf21 /c/outils/stockfish/stockfish-windows-x86-64-universal.exe
```

```text
Referee:      fastchess
Match:        prime-1.4 vs stockfish-3100
Games:        600 at 10+0.1, 6 at a time, hash 16 MB
…
UCI options:  stockfish-3100: UCI_LimitStrength=true UCI_Elo=3100
…
Score of prime-1.4 vs stockfish-3100: 88 - 284 - 228  [0.337] 600
Elo difference: -117.81 +/- 22.34, LOS: 0.00 %, DrawRatio: 38.00 %
Finished match
Total Time: 00:53:53 (hours:minutes:seconds)
…
Games not ended on the board:
    475 adjudication
      3 time forfeit
```

**+88 −284 =228**, 33,7 % des points, un écart de −118 ± 22 Elo : la v1.4
se situe vers 2980 sur cette échelle (de 2960 à 3005), environ 65 Elo de
plus que la v1.2 et la v1.3. C'est à peu près le tiers des +199 mesurés
contre la v1.3 : comme pour la v1.1, une bonne part du gain obtenu contre sa
propre version précédente ne se retrouve pas contre un autre moteur. Les 3
parties terminées au temps ont été perdues par Stockfish, dont deux dans les
dernières minutes du match, pendant que d'autres programmes tournaient sur la
machine ; sans elles, Prime marque 33,3 % des points.

**Force des niveaux.** Chaque niveau mesuré a joué contre Stockfish 19
bridé, réglé près de sa force supposée, à 10 s plus 0,1 s par coup, 7 parties
à la fois. Stockfish ne descend pas sous 1320 Elo : les niveaux 0, 2 et 4,
plus faibles, ont joué contre des niveaux plus forts de Prime. Par exemple :

```sh
tournament/match.sh --games 80 --concurrency 7 --name1 prime-level12 --name2 stockfish-2450 \
    --option1 "Skill Level=12" --option2 UCI_LimitStrength=true --option2 UCI_Elo=2450 \
    HEAD /c/outils/stockfish/stockfish-windows-x86-64-universal.exe
```

| niveau | adversaire | parties | score | points |
|-------:|------------|--------:|------:|-------:|
|  0 | niveau 2 | 80 | +13 −67 =0 | 16,3 % |
|  0 | Stockfish 1320 | 60 | +0 −60 =0 | 0,0 % |
|  2 | niveau 4 | 80 | +17 −63 =0 | 21,2 % |
|  4 | niveau 6 | 80 | +9 −70 =1 | 11,9 % |
|  5 | Stockfish 1320 | 80 | +18 −62 =0 | 22,5 % |
|  5 | Stockfish 1500 | 60 | +6 −53 =1 | 10,8 % |
|  6 | Stockfish 1320 | 80 | +36 −44 =0 | 45,0 % |
|  8 | Stockfish 1650 | 80 | +21 −59 =0 | 26,3 % |
|  9 | Stockfish 1700 | 80 | +35 −44 =1 | 44,4 % |
| 10 | Stockfish 1950 | 60 | +30 −29 =1 | 50,8 % |
| 11 | Stockfish 2200 | 80 | +38 −36 =6 | 51,2 % |
| 12 | Stockfish 2250 | 80 | +61 −14 =5 | 79,4 % |
| 12 | Stockfish 2450 | 80 | +32 −36 =12 | 47,5 % |
| 13 | Stockfish 2500 | 80 | +40 −28 =12 | 57,5 % |
| 14 | Stockfish 2500 | 80 | +43 −31 =6 | 57,5 % |
| 15 | Stockfish 2350 | 60 | +46 −10 =4 | 80,0 % |
| 16 | Stockfish 2650 | 80 | +35 −28 =17 | 54,4 % |
| 18 | Stockfish 2700 | 80 | +41 −29 =10 | 57,5 % |
| 19 | Stockfish 2750 | 60 | +20 −24 =16 | 46,7 % |

Soit 1420 parties, aucune perdue au temps. Le classement de chaque niveau est
celui qui explique le mieux l'ensemble de ces résultats (maximum de
vraisemblance, chaque Stockfish étant fixé à son réglage) : à ±80 Elo près
environ, ±140 à ±190 pour les niveaux 0 à 4, mesurés à travers d'autres
niveaux. Les niveaux 1, 3, 7 et 17 sont interpolés entre leurs voisins, et la
table est rendue croissante (les niveaux 13 et 14, mesurés tous deux à 2553,
et 18 et 19, mesurés à 2753 et 2727, sont départagés de 10 Elo) : voir
[Niveaux de force](#niveaux-de-force). La force monte vite entre les
niveaux 9 et 12, d'environ 1660 à 2450 Elo : la température du tirage y
passe de 98 à 56 centipions, et la profondeur maximale de 10 à 13
demi-coups.

**Plusieurs fils.** La v0.8 sur plusieurs fils contre elle-même sur un seul,
avec les autres réglages par défaut :

```sh
tournament/match.sh --threads 2,1 -g 400 . .
tournament/match.sh --threads 4,1 -g 200 . .
```

| match           | parties | simultanées |         score |  points |       Elo |
|-----------------|--------:|------------:|--------------:|--------:|----------:|
| 2 fils contre 1 |     400 |           3 | +172 −62 =166 |  63,7 % | +98 ± 26  |
| 4 fils contre 1 |     200 |           1 |  +110 −14 =76 |  74,0 % | +182 ± 39 |

Chaque fil de plus rapporte des points, bien plus que ne le laisse penser le
benchmark à profondeur fixe. Ce sont des matchs de Prime contre lui-même : face
à d'autres moteurs, l'écart est d'ordinaire moins grand. Le match à 4 fils
compte moins de parties, jouées une à une pour que chaque moteur ait toujours
tous ses processeurs (environ une heure vingt), d'où un intervalle plus
large. Aucune partie n'a été perdue au temps. Seuls quelques coups ont dépassé
de plus de 0,1 s la limite que s'impose Prime, tous pendant de brefs blocages
de la machine : 3 sur 48 252 dans le premier match, au même instant dans trois
parties et pour les deux moteurs ; 2 sur 23 367 dans le second, deux coups de
suite du moteur à 4 fils (2,8 s au lieu de 0,96 s au plus, puis 1,4 s), entre
lesquels le moteur à un fil, ralenti lui aussi, n'a atteint que la profondeur
6.

**Test séquentiel (SPRT).** Pour savoir si une modification fait gagner des
points, un test séquentiel vaut mieux qu'un nombre fixe de parties : il
s'arrête dès que les parties ont tranché, d'autant plus vite que l'écart est
grand. `--sprt 0,10` oppose deux hypothèses : H0, la première version n'a pas
d'avance ; H1, elle a au moins 10 Elo d'avance. Le match s'arrête dès que
l'une des deux est acceptée (avec 5 % de risque d'erreur de chaque côté), ou
au bout de `--games` parties.

```sh
tournament/match.sh --sprt 0,10 v0.6.0 v0.5.0
```

```text
Match:        v0.6.0 vs v0.5.0
Games:        1000 at 10+0.1, 7 at a time, hash 16 MB, SPRT [0,10]
…
Score of v0.6.0 vs v0.5.0: 33 - 6 - 11  [0.770] 50
…
SPRT: llr 1.11 (37.7%), lbound -2.94, ubound 2.94
…
Score of v0.6.0 vs v0.5.0: 67 - 11 - 22  [0.780] 100
…
SPRT: llr 2.35 (79.7%), lbound -2.94, ubound 2.94
…
Finished game 128 (v0.5.0 vs v0.6.0): * {No result}
Score of v0.6.0 vs v0.5.0: 84 - 13 - 26  [0.789] 123
...      v0.6.0 playing White: 42 - 7 - 12  [0.787] 61
...      v0.6.0 playing Black: 42 - 6 - 14  [0.790] 62
...      White vs Black: 48 - 49 - 26  [0.496] 123
Elo difference: 228.7 +/- 63.4, LOS: 100.0 %, DrawRatio: 21.1 %
SPRT: llr 2.97 (100.8%), lbound -2.94, ubound 2.94 - H1 was accepted
…
Games saved: 123, in C:/Users/Utilisateur/Documents/[ Prime ]/tournament/results/20261204-215913_v0.6.0_vs_v0.5.0.pgn
Games not ended on the board:
    104 adjudication
```

Ici, 123 parties ont suffi : un peu plus de 8 minutes, contre environ une heure
pour les 1000 parties du match complet. `llr` est le logarithme du rapport de
vraisemblance entre H1 et H0, recalculé après chaque partie ; le match
s'arrête dès qu'il sort de l'intervalle entre `lbound` et `ubound` (±2,94,
soit ln 19, pour 5 % de risque d'erreur de chaque côté), et le pourcentage
indique le chemin parcouru vers la borne. Le SPRT tranche entre les deux
hypothèses mais ne mesure pas l'écart : l'estimation qui l'accompagne,
+229 ± 63 Elo, est bien moins précise que celle du match complet
(+242 ± 23). Les 6 parties en cours au moment de la décision sont
interrompues : cutechess-cli les compte comme « No result », et le script ne
les enregistre pas.

**Ouvertures.** Le livre a été tiré par Prime lui-même (v0.7), avec la
graine 1 (le détail du tirage est dans les choix techniques, plus bas) :

```sh
prime openings 5000 1 > tournament/openings.epd
```

```text
5000 positions in 1569.2 s (seed 1)
```

Soit environ 0,3 s par position. Dans un terminal, la progression s'affiche au
fur et à mesure (sur la sortie d'erreur), et chaque position est écrite dès
qu'elle est trouvée : une génération interrompue garde ce qu'elle a produit.
Une ligne par position, au format EPD (la FEN sans les compteurs de coups) ;
les premières :

```text
r1bqkbnr/ppp2pp1/2npp2p/3N4/4P3/5N2/PPPP1PPP/R1BQKB1R w KQkq -
r1b1kb1r/ppp1pppp/2n2n2/3q4/3P1B2/8/PPP2PPP/RN1QKBNR w KQkq -
r1bqkb1r/ppp1pppp/2n5/3pP3/3Pn3/2N5/PPP2PPP/R1BQKBNR w KQkq -
```

### Entraîner le réseau

```sh
prime datagen <positions> <fichier> [--threads <n>] [--nodes <n>] [--seed <n>] [--classic]
prime train <données> <réseau> [--epochs <n>] [--batch <n>] [--lr <x>] [--wdl <x>]
            [--threads <n>] [--seed <n>]
```

Le réseau intégré a été produit en trois étapes, toutes par Prime lui-même :
des parties contre lui-même, l'entraînement, puis l'intégration à
l'exécutable.

**Données.** `prime datagen` fait jouer Prime contre lui-même, une partie par
fil (autant de fils que de cœurs par défaut), à 5000 nœuds par coup, avec le
réseau intégré ou, avec `--classic`, l'évaluation classique. Il écrit les
positions retenues (voir les choix techniques, plus bas), 32 octets chacune,
jusqu'au nombre demandé. La progression s'affiche toutes les 10 secondes sur
la sortie d'erreur. Le premier réseau a appris sur des parties jouées avec
l'évaluation classique (ici dans le dossier `data/`, ignoré par git) :

```text
$ prime datagen 14000000 v09-classic.bin --classic --seed 1
14000000 positions, 8 threads, 5000 nodes per move, classic evaluation, seed 1
43264/14000000 positions, 590 games (white 37 %, draws 21 %, black 43 %), 4321 positions/s, 10 s, 53 min 49 s left
86574/14000000 positions, 1177 games (white 38 %, draws 20 %, black 42 %), 4323 positions/s, 20 s, 53 min 38 s left
…
13991966/14000000 positions, 189480 games (white 39 %, draws 20 %, black 41 %), 3980 positions/s, 58 min 35 s, 2 s left
14000000/14000000 positions, 189591 games (white 39 %, draws 20 %, black 41 %), 3980 positions/s, 58 min 38 s
```

Soit 189 591 parties en moins d'une heure sur 8 cœurs, et un fichier de
448 Mo. Avec un seul fil, une graine donne toujours le même fichier ; avec
plusieurs, l'ordre des parties dépend de leur vitesse.

**Entraînement.** `prime train` charge toutes les positions, en met un
centième de côté pour la validation (100 000 au plus), puis fait 30 passes
(« époques ») sur les autres, par lots de 16 384 positions. Après chaque
époque, il affiche l'erreur moyenne sur les positions d'entraînement et sur
celles de validation, le taux d'apprentissage et le temps écoulé, puis
enregistre le réseau arrondi en entiers : un entraînement interrompu garde
son dernier réseau.

```text
$ prime train v09-classic.bin v09-net1.nnue
14000000 positions (white wins 38 %, draws 22 %, black wins 40 %)
30 epochs, batches of 16384, learning rate 0.001, result weight 0.3, 8 threads, seed 0
epoch   1/30  train loss 0.014317  validation loss 0.010585  lr 9.97e-4  7 s
epoch   2/30  train loss 0.010311  validation loss 0.010092  lr 9.89e-4  14 s
epoch   3/30  train loss 0.009953  validation loss 0.009877  lr 9.76e-4  20 s
…
epoch  28/30  train loss 0.008466  validation loss 0.008786  lr 2.08e-5  3 min 08 s
epoch  29/30  train loss 0.008461  validation loss 0.008785  lr 1.27e-5  3 min 14 s
epoch  30/30  train loss 0.008459  validation loss 0.008785  lr 1.00e-5  3 min 21 s
Network saved to v09-net1.nnue
```

L'erreur de validation baisse jusqu'au bout et reste proche de l'erreur
d'entraînement : le réseau généralise au lieu d'apprendre les positions par
cœur. Les résultats de la première ligne sont comptés par position, et non
par partie : les longues parties y pèsent plus.

**Deuxième génération (v1.0).** Le réseau de la v1.0 a appris sur des parties
jouées par la v0.9, donc avec le premier réseau (sans `--classic`), sur 6 fils
seulement, la machine servant en même temps à autre chose :

```text
$ prime datagen 10000000 v10-gen2.bin --threads 6 --seed 2
10000000 positions, 6 threads, 5000 nodes per move, network evaluation, seed 2
30841/10000000 positions, 389 games (white 40 %, draws 22 %, black 38 %), 3077 positions/s, 10 s, 53 min 59 s left
…
10000000/10000000 positions, 130737 games (white 39 %, draws 21 %, black 40 %), 3113 positions/s, 53 min 32 s

$ prime train v10-gen2.bin v10-net2.nnue --threads 6
10000000 positions (white wins 38 %, draws 23 %, black wins 39 %)
30 epochs, batches of 16384, learning rate 0.001, result weight 0.3, 6 threads, seed 0
epoch   1/30  train loss 0.019489  validation loss 0.012498  lr 9.97e-4  5 s
epoch   2/30  train loss 0.011942  validation loss 0.011467  lr 9.89e-4  10 s
…
epoch  29/30  train loss 0.008834  validation loss 0.009306  lr 1.27e-5  2 min 32 s
epoch  30/30  train loss 0.008831  validation loss 0.009307  lr 1.00e-5  2 min 38 s
Network saved to v10-net2.nnue
```

Chaque fil a produit à peu près autant de positions par seconde qu'avec
l'évaluation classique (519 contre 498, mais 6 fils occupés au lieu de 8). Les
erreurs ne se comparent pas d'un jeu de données à l'autre : les scores du
premier réseau sont plus tranchés que ceux de l'évaluation classique, et le
nouveau réseau l'est davantage encore (une dame de plus vaut pour lui environ
14 pions, contre 11 pour le premier et 8,8 pour l'évaluation classique).
Seules les parties
départagent les réseaux : le nouveau marque 63,2 % des points contre l'ancien,
environ +94 Elo (voir [Tournois](#tournois)).

**Troisième génération (v1.2).** Le réseau de la v1.2 a appris sur deux fois
plus de positions, tirées de parties jouées par la v1.1 sur les 8 cœurs :

```text
$ prime datagen 20000000 v12-gen3.bin --seed 3
20000000 positions, 8 threads, 5000 nodes per move, network evaluation, seed 3
20668/20000000 positions, 226 games (white 37 %, draws 30 %, black 34 %), 2065 positions/s, 10 s, 2 h 41 min left
…
20000000/20000000 positions, 236998 games (white 36 %, draws 27 %, black 37 %), 2466 positions/s, 2 h 15 min

$ prime train v12-gen3.bin v12-net3.nnue
20000000 positions (white wins 36 %, draws 26 %, black wins 37 %)
30 epochs, batches of 16384, learning rate 0.001, result weight 0.3, 8 threads, seed 0
epoch   1/30  train loss 0.016655  validation loss 0.011824  lr 9.97e-4  7 s
epoch   2/30  train loss 0.011322  validation loss 0.010953  lr 9.89e-4  14 s
…
epoch  29/30  train loss 0.008970  validation loss 0.009265  lr 1.27e-5  3 min 32 s
epoch  30/30  train loss 0.008967  validation loss 0.009263  lr 1.00e-5  3 min 39 s
Network saved to v12-net3.nnue
```

Les parties de la v1.1 finissent plus souvent nulles que celles de la v0.9
(27 % contre 21 %), et chaque position coûte plus cher à produire (308
positions par seconde et par fil, contre 519 pour la v1.0). Contre la v1.1,
le nouveau réseau marque 73,2 % des points sur 151 parties, environ +174 Elo
(voir [Tournois](#tournois)).

**Quatrième génération (v1.4).** Les parties de la v1.3 ont donné 20
millions de nouvelles positions. Le fichier de données n'a pas d'en-tête (32
octets par position) : plusieurs fichiers mis bout à bout en font un seul, et
le réseau retenu a appris sur ces nouvelles positions ajoutées à celles des
deuxième et troisième générations, 50 millions en tout :

```text
$ prime datagen 20000000 v14-gen4.bin --seed 4
20000000 positions, 8 threads, 5000 nodes per move, network evaluation, seed 4
19745/20000000 positions, 229 games (white 39 %, draws 26 %, black 35 %), 1968 positions/s, 10 s, 2 h 49 min left
…
20000000/20000000 positions, 234030 games (white 36 %, draws 27 %, black 37 %), 2791 positions/s, 1 h 59 min

$ cat v10-gen2.bin v12-gen3.bin v14-gen4.bin > v14-gen234.bin
$ prime train v14-gen234.bin v14-net4c.nnue
50000000 positions (white wins 37 %, draws 26 %, black wins 37 %)
30 epochs, batches of 16384, learning rate 0.001, result weight 0.3, 8 threads, seed 0
epoch   1/30  train loss 0.014437  validation loss 0.011759  lr 9.97e-4  20 s
epoch   2/30  train loss 0.011428  validation loss 0.011100  lr 9.89e-4  40 s
…
epoch  29/30  train loss 0.010078  validation loss 0.010222  lr 1.27e-5  9 min 27 s
epoch  30/30  train loss 0.010075  validation loss 0.010222  lr 1.00e-5  9 min 47 s
Network saved to v14-net4c.nnue
```

Trois réseaux ont été appris sur ces données, qui ne diffèrent que par les
positions apprises : les 20 millions de la v1.3 seules, puis avec celles de
la troisième génération (40 millions), puis avec celles des deux précédentes
(50 millions). Les parties les ont départagés (voir [Tournois](#tournois)) :
le premier ne vaut pas mieux que le réseau de la v1.3, le deuxième le bat
d'environ 88 Elo, et le troisième bat le deuxième d'environ 27 Elo. Les
positions des générations précédentes, pourtant tirées de parties plus
faibles, comptent donc beaucoup : c'est la quantité de données qui fait la
force du réseau, plus que la force des parties.

**Cinquième génération (v1.4).** Les parties du moteur doté du quatrième
réseau contre lui-même ont donné 20 millions de nouvelles positions, en deux
fois : la première production
s'est arrêtée à 12,2 millions de positions (le programme qui la lançait a
été fermé), et une seconde, avec une autre graine, a donné le reste. Les
fichiers mis bout à bout, le cinquième réseau a appris sur toutes les
positions, 70 millions en tout :

```text
$ prime datagen 20000000 v14-gen5.bin --seed 5
20000000 positions, 8 threads, 5000 nodes per move, network evaluation, seed 5
15694/20000000 positions, 180 games (white 32 %, draws 36 %, black 32 %), 1563 positions/s, 10 s, 3 h 33 min left
…
12228074/20000000 positions, 140314 games (white 36 %, draws 29 %, black 36 %), 2261 positions/s, 1 h 30 min, 57 min 17 s left

$ mv v14-gen5.bin v14-gen5a.bin
$ prime datagen 7769344 v14-gen5b.bin --seed 6
7769344 positions, 8 threads, 5000 nodes per move, network evaluation, seed 6
26299/7769344 positions, 314 games (white 36 %, draws 30 %, black 34 %), 2629 positions/s, 10 s, 49 min 04 s left
…
7769344/7769344 positions, 89470 games (white 35 %, draws 29 %, black 36 %), 2531 positions/s, 51 min 10 s

$ cat v14-gen5a.bin v14-gen5b.bin > v14-gen5.bin
$ cat v10-gen2.bin v12-gen3.bin v14-gen4.bin v14-gen5.bin > v14-gen2345.bin
$ prime train v14-gen2345.bin v14-net5.nnue
70000000 positions (white wins 36 %, draws 27 %, black wins 37 %)
30 epochs, batches of 16384, learning rate 0.001, result weight 0.3, 8 threads, seed 0
epoch   1/30  train loss 0.014040  validation loss 0.011787  lr 9.97e-4  33 s
epoch   2/30  train loss 0.011502  validation loss 0.011268  lr 9.89e-4  1 min 07 s
…
epoch  29/30  train loss 0.010265  validation loss 0.010371  lr 1.27e-5  16 min 21 s
epoch  30/30  train loss 0.010262  validation loss 0.010368  lr 1.00e-5  16 min 55 s
Network saved to v14-net5.nnue
```

Le fichier de la première production compte 12 230 656 positions, un peu
plus que sa dernière ligne affichée : la seconde a produit exactement le
complément. Les parties du quatrième réseau finissent un peu plus souvent
nulles (29 % contre 27 % pour la v1.3). Contre le quatrième réseau, le
cinquième marque 53,7 % des points sur 916 parties, environ +26 Elo (voir
[Tournois](#tournois)).

**Intégration.** Le réseau est lu à la compilation : il suffit de le copier à
sa place et de recompiler.

```sh
cp data/v09-net1.nnue nets/prime.nnue
cargo build --release
```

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
- `make_move` / `unmake_move` : restauration exacte de la position,
  cohérence du hash incrémental, et échec annoncé par `gives_check` avant le
  coup identique à l'échec constaté après, sur tous les nœuds jusqu'à la
  profondeur 3 ;
- parties aléatoires : aller-retour FEN après chaque coup ;
- magic bitboards comparés à un calcul rayon par rayon, sur 64 000
  occupations aléatoires ; reproduction des nombres magiques par leur
  générateur ;
- cas particuliers de génération (clouages, double échec, prise en passant
  découvrant le roi sur sa rangée, roque à travers une case attaquée, mat,
  pat, promotions), lecture FEN (formes invalides rejetées) et UCI ;
  le générateur des seuls coups tactiques donne exactement les prises et
  promotions en dame du générateur complet, dans le même ordre, et le test
  d'existence d'un coup légal lui est conforme, sur les positions de
  référence et au fil de parties aléatoires ;
- **évaluation** : position initiale à 0, symétrie exacte terme par terme
  (sur 19 positions, une position et sa symétrique couleurs inversées ont des
  termes opposés), changement de signe avec le trait, phase de jeu, roi à
  l'abri en milieu de partie et centralisé en finale, tables vérifiées contre
  les fautes de recopie ; connaissances de finale appliquées au réseau
  (valeur intacte hors des finales particulières, nulle avec roi et cavalier
  contre roi, moitié moins avec des fous de couleurs opposées, évaluation
  classique contre un roi seul sans même consulter le réseau, symétrie) ;
- **termes de l'évaluation**, sur des positions où leur valeur est connue :
  pions doublés, isolés, arriérés et passés (seul le pion de tête de pions
  doublés compte, distance des rois en finale) ; mobilité (cases occupées par
  son camp ou contrôlées par un pion adverse exclues, pièces glissantes
  bloquées) ; paire de fous (pas avec deux fous de même couleur), tours sur
  colonne ouverte ou demi-ouverte ; bouclier de pions, attaque sur le roi (deux
  pièces au moins, bonus plafonné) ; finales nulles (pièce mineure seule, deux
  cavaliers, fou contre pion), finales difficiles et fous de couleurs opposées
  réduits, finales gagnantes intactes ; matériel qui suffit à mater un roi
  seul ; mop-up (roi seul poussé vers le bord, vers le bon coin avec fou et
  cavalier, seulement avec de quoi mater) ; outils
  (attaques d'un ensemble de pions, couleurs des cases, distances) ;
- **recherche** : sans table de transposition ni élagage sélectif,
  l'alpha-bêta avec fenêtres nulles, tri des coups et quiescence donne
  exactement le score d'un minimax sans élagage suivi d'une quiescence
  complète (six positions calmes, jusqu'à la profondeur 4), et le coup choisi
  atteint bien ce score ; élagage et tri visitent plus de dix fois moins de
  nœuds que le minimax, et la table de transposition en retire encore ; avec
  ou sans table, la variante principale de la recherche complète (élagages,
  réductions et extensions compris) est légale et mène à une position calme
  dont l'évaluation est le score annoncé ; le plateau est rendu intact. Ces
  vérifications sont faites avec l'évaluation classique, puis avec un réseau
  de test (le matériel plus un bruit aléatoire) : la recherche, qui met à jour
  le réseau coup par coup, trouve exactement les scores du minimax, qui le
  recalcule entièrement à chaque feuille. Les tests qui supposent une
  évaluation sensée (dame gagnée, pat évité…) utilisent l'évaluation
  classique, qui ne change pas d'un entraînement à l'autre ;
- **élagages sélectifs** : table des réductions (croissante, jamais plus que
  la profondeur moins deux) ; le coup nul et les réductions réduisent chacun
  l'arbre, et ensemble de plus de moitié ; le coup nul n'est jamais tenté en
  finale de pions (recherche identique avec ou sans lui), mais l'est dès
  qu'une pièce est présente ; zugzwang mutuel (trébuchet) reconnu, quel que
  soit le camp au trait ; les élagages près de l'horizon réduisent l'arbre de
  plus de moitié sur quatre positions de référence, et la recherche rend
  toujours un coup légal ;
- **évaluation des échanges** : gain exact d'une prise (le plus haut seuil
  atteint) avec une pièce non défendue, une pièce défendue, des pièces
  cachées derrière les premières (rayons X) ; roi qui ne reprend qu'une pièce
  sans défense ; coup tranquille qui offre sa pièce ; prise en passant, roque
  et promotion comptés comme un échange égal ;
- **coup nul sur le plateau** : trait passé, prise en passant effacée, hash
  juste, annulation exacte ; une répétition ne remonte pas au-delà d'un coup
  nul ;
- **quiescence** : un pion défendu n'est pas pris par la dame, même à la
  profondeur 1 ; après 1.e4 e5, le score reste modeste à la profondeur 5 ;
- **table de transposition** : entrées de 16 octets, enregistrement et
  lecture, hash différent sur la même entrée, scores de mat ramenés à la
  distance de la racine, politique de remplacement, remplissage, table
  désactivée ; une seconde recherche identique visite au moins un quart de
  nœuds de moins (les positions coupées sans recherche, que la table ne
  garde pas, sont visitées de nouveau), et une table vidée oublie tout ; une
  entrée abîmée par deux écritures simultanées est ignorée, et 8 fils qui
  lisent et écrivent sans cesse les mêmes 64 entrées n'y lisent jamais de
  données mêlées ;
- **tri des coups** : ordre MVV-LVA, coup de la table en premier, killers
  après les prises et avant les autres coups tranquilles (un killer illégal
  dans la position est ignoré), coups tranquilles par historique, prises
  perdantes après les coups tranquilles, notes d'historique bornées et
  remises à zéro, historique des suites propre au coup précédent, killers
  gardant les deux coupures les plus récentes, promotions, prise en passant,
  sélection des seuls coups tactiques pour la quiescence ;
- **tactique et règles** : mat en un et en deux, préférence pour le mat le plus
  court, mat subi, racine matée ou pate, dame gagnée, pat évité, répétition
  réclamée par le camp perdant, règle des 50 coups (avec la priorité du mat),
  détection des répétitions sur le plateau et format des scores UCI ;
- **recherche pilotée par des limites** : un rapport par profondeur,
  identique à une recherche isolée à cette profondeur ; arrêt sur mat établi,
  limite de nœuds, délai, ordre d'arrêt (la profondeur 1 étant toujours
  terminée) ; limite de nœuds jamais dépassée, même quand elle tombe pendant
  une recherche qu'il faudrait reprendre (200 limites voisines essayées) ; profondeur interrompue retenue dès que son premier coup est
  cherché ; coup forcé joué tout de suite ; restriction des coups de la
  racine ; budgets de temps de toutes les cadences, borne souple qui
  s'allonge quand le meilleur coup change ou que le score baisse ;
  historiques gardés d'une recherche à l'autre, jusqu'à la partie
  suivante ;
- **recherche parallèle** : nombre de fils borné (de 1 à 256) ; à 2, 4 et 8
  fils, mats en un et en deux trouvés ; à 4 fils, plateau rendu intact et
  variante légale sur toutes les positions de référence, avec l'une et l'autre
  évaluation ; limites de profondeur, de nœuds (tous fils comptés) et de temps
  respectées, arrêt sur ordre venu d'un autre fil ; chaque fil garde ses
  propres historiques d'une recherche à l'autre ;
- **réseau de neurones** : entrées toutes distinctes et retournées d'un camp à
  l'autre ; fichier de réseau écrit puis relu à l'identique, fichiers
  invalides refusés (identifiant, version, taille, poids hors des bornes du
  calcul en entiers) ; mises à jour incrémentales identiques au calcul
  complet sur tous les nœuds jusqu'à la profondeur 2 depuis les positions de
  référence (roques, prises en passant, promotions et coups nuls compris),
  et au fil de longues parties aléatoires ; une position et sa symétrique
  couleurs inversées ont la même évaluation ; calcul en entiers conforme à sa
  formule ; réseau intégré lisible, et réseau par défaut de la recherche ;
- **données d'entraînement** : positions de 32 octets relues à l'identique,
  positions invalides refusées ; la génération écrit exactement le nombre de
  positions demandé, sans score de mat, avec les deux camps au trait, et la
  même graine donne le même fichier ; fins de partie reconnues (mat, pat,
  répétition, 50 coups, matériel insuffisant, longueur maximale) ;
- **entraînement** : cible (mélange du score et du résultat, vue du camp au
  trait), décroissance du taux d'apprentissage, gradients comparés à des
  différences finies, apprentissage de la valeur des pièces sur des positions
  notées par leur seul matériel, réseau arrondi en entiers fidèle au réseau
  flottant (à 15 centipions près) ;
- **tables de finales** (avec les tables à 5 pièces, dans le dossier de la
  variable d'environnement `SYZYGY_PATH` ; sans elle, seuls les calculs
  d'indices sont vérifiés) : 462 placements des deux rois, coefficients
  binomiaux ; matériel lu dans le nom d'une table ; résultats connus (roi
  contre roi, dame, tour, deux cavaliers, fou et cavalier, pat, mat, dame
  prise) et rien avec un droit de roque ou trop de pièces ; distances
  vérifiées sur le serveur de lichess ; dans des positions tirées au hasard
  dans chaque table, le résultat est le meilleur de ceux des coups, la
  distance a le signe du résultat et un coup gagnant ne la rallonge pas ;
  des parties jouées par les tables seules (le camp qui gagne au plus court,
  l'autre au plus long) finissent par le mat, sans jamais laisser filer le
  gain ; recherche à une racine dans les tables (score des tables, coup qui
  garde le gain), gain annulé par la règle des 50 coups (presque nul, et
  gagné si la règle ne compte pas), tables consultées dans l'arbre après une
  prise (6 pièces à la racine) ; en-têtes décodés dès l'ouverture des
  tables, fichiers abîmés (taille inattendue, contenu invalide) écartés dès
  l'ouverture avec la raison, mêmes résultats avec un cache réduit au
  minimum ; le cache de pages rend les octets du fichier, respecte sa
  capacité, et sert plusieurs fils à la fois ;
- **livre d'ouvertures** : les 40 variantes sont légales, de 10 à 15 coups,
  sans doublon ; réponses aux principales ouvertures ; variante réservée à
  un camp ; transpositions ; tirages conformes aux poids ; aller-retour par
  le format Polyglot ; erreurs signalées avec leur ligne ;
- **format Polyglot** : clés des positions de référence de sa
  spécification, coups (roques compris) et fichiers relus à l'identique ;
- **notation algébrique** : tout coup légal de plusieurs positions s'écrit
  puis se relit à l'identique ; ambiguïtés, échecs, mats, promotions ;
- **plusieurs variantes** : chaque variante a le score minimax de son
  premier coup à la même profondeur, sans élagage comme avec ; jamais plus de
  variantes que de coups légaux ; un mat vient en tête, à toutes les
  profondeurs ; lignes UCI numérotées par `multipv` ;
- **niveaux de force** : chaque niveau cherche moins profond et tire parmi
  plus de candidats que le suivant ; une force en Elo donne un niveau entre
  deux niveaux entiers ; aux niveaux élevés, les coups qui perdent plus que
  quelques centipions ne sont jamais tirés ; un mat vu est toujours joué ; à
  faible niveau, le coup tiré est toujours un candidat légal ;
- **partie pour la page web** : position initiale, coups joués, notés et
  repris, coups illégaux refusés sans rien changer ; fins de partie (mat,
  pat, triple répétition, règle des 50 coups, matériel insuffisant) ; coup
  de Prime pris dans le livre ou cherché, profondeur par profondeur ;
  commandes invalides ; version et force des niveaux ;
- **protocole UCI**, commande par commande : `position` (coups, FEN, erreurs),
  `go` sous toutes ses formes, `stop`, `isready` pendant une recherche,
  recherche infinie qui attend `stop`, `quit` pendant une recherche,
  `setoption` (dont `Hash`, `Clear Hash`, `Threads` et `Use NNUE`, différées
  si une recherche est en cours, `MultiPV`, `Skill Level`,
  `UCI_LimitStrength`, `UCI_Elo`, `OwnBook`, `Book File` avec un livre
  Polyglot temporaire, et `SyzygyPath` avec le score des tables et `tbhits`)
  et `ucinewgame`, qui vide la table et les historiques ; le livre,
  désactivé par défaut, ne
  répond qu'aux coups de partie ; un niveau faible cherche peu et n'annonce qu'une variante ;
  recherche à 4 fils, à profondeur fixe puis infinie, arrêtée par `stop` ;
- **UCI de bout en bout** (`tests/uci.rs`) : le programme est lancé comme le
  ferait une interface graphique, et piloté par son entrée et sa sortie
  standard (échange initial, courte partie, `stop` et `isready` pendant une
  recherche infinie, coup à la pendule rendu à temps, fin de l'entrée sans
  `quit`) ;
- **ouvertures** : positions légales, distinctes, sans échec et avec des coups
  à jouer ; même graine, mêmes positions, autre graine, autres positions ;
  seuls les coups proches du meilleur sont tirés ; format EPD ; tirages
  uniformes, réels uniformes entre 0 et 1, mélanges. De bout en bout
  (`tests/openings.rs`), `prime openings` écrit une position EPD par ligne,
  toujours les mêmes pour une graine donnée, et refuse les arguments
  invalides.

### Intégration continue

À chaque envoi sur GitHub, le workflow
[Tests](https://github.com/axl01mng/Prime/actions/workflows/tests.yml)
(`.github/workflows/tests.yml`) vérifie Prime sur les machines de GitHub
Actions :

- sous **Linux, Windows et macOS** : compilation, `cargo test`, Clippy sans
  aucun avertissement, et le benchmark de recherche, dont la signature
  s'affiche dans le résumé de l'exécution ; elle doit être sur les trois
  systèmes celle du fichier `tests/bench-signature.txt`, sinon le job
  échoue. Un changement qui ne doit pas toucher à la recherche (un code plus
  rapide, par exemple) est vérifié ainsi ; un changement qui la modifie, ou un
  nouveau réseau, met le fichier à jour dans le même commit ;
- la mise en forme du code (`cargo fmt --check`) ;
- la compilation avec la plus ancienne version de Rust annoncée dans
  `Cargo.toml` (`rust-version`, 1.70) ;
- la construction de la page pour le navigateur.

Les tests des tables de finales y vérifient seulement la numérotation : les
tables (près d'un gigaoctet pour 5 pièces) ne sont pas téléchargées.

Deux autres workflows publient :
[Release](https://github.com/axl01mng/Prime/actions/workflows/release.yml)
construit, quand on envoie un tag `vX.Y.Z`, les exécutables des cinq
systèmes et la page, puis prépare un brouillon de release avec ces fichiers
et leurs empreintes ; [Page](https://github.com/axl01mng/Prime/actions/workflows/page.yml)
met la page en ligne sur GitHub Pages à chaque envoi sur `main`, qui n'avance
qu'aux nouvelles versions.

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
.github/workflows/
├── tests.yml         intégration continue : compilation et tests sous Linux, Windows et macOS
├── release.yml       exécutables des cinq systèmes et page, brouillon de release à chaque tag
└── page.yml          publication de la page sur GitHub Pages
src/
├── lib.rs            déclaration des modules, nom, version et auteur du moteur
├── main.rs           exécutable : mode UCI, search, eval, perft, perft-suite, bench, openings, datagen, train, syzygy, book
├── types.rs          Color, PieceType, Piece, Square, CastlingRights, description des roques
├── bitboard.rs       Bitboard (u64), constantes de colonnes, rangées et couleurs de cases, itération sur les cases
├── attacks/
│   ├── mod.rs        attaques des pièces sautantes et d'un ensemble de pions, tables between/line
│   └── magic.rs      magic bitboards des fous et des tours
├── zobrist.rs        clés de hachage Zobrist, générées à la compilation
├── board/
│   ├── mod.rs        Board : bitboards et mailbox, attaques, échecs, hash, répétitions
│   ├── fen.rs        lecture et écriture FEN, validation de la position
│   └── makemove.rs   make_move / unmake_move, coup nul, échec donné par un coup avant de le jouer
├── moves.rs          Move (16 bits) et MoveList (tableau sur la pile)
├── movegen.rs        génération des coups légaux, des seuls coups tactiques (quiescence), test d'existence d'un coup légal
├── san.rs            notation algébrique (lecture et écriture)
├── perft.rs          perft, divide, positions de référence
├── eval/
│   ├── mod.rs        évaluation terme par terme : matériel, phase de jeu, interpolation, facteur d'échelle ; connaissances de finale ajoutées au réseau
│   ├── psqt.rs       tables de position, construites à la compilation
│   ├── pawns.rs      pions doublés, isolés, arriérés ; pions passés
│   ├── pieces.rs     mobilité, paire de fous, tours sur colonne ouverte, recensement des attaques sur le roi
│   ├── king.rs       sécurité du roi : bouclier de pions, attaques sur sa zone
│   └── endgame.rs    finales : nulles et finales difficiles (facteur d'échelle), de quoi mater un roi seul, mat d'un roi seul (mop-up)
├── nnue/
│   ├── mod.rs        réseau de neurones : entrées, fichier de réseau, accumulateurs incrémentaux, évaluation en entiers, réseau intégré
│   ├── data.rs       positions d'entraînement (32 octets chacune)
│   ├── datagen.rs    génération des données : parties de Prime contre lui-même, arbitrage, écriture
│   └── train.rs      entraînement en nombres flottants (Adam, lots calculés en parallèle), arrondi en entiers
├── search/
│   ├── mod.rs        approfondissement itératif, fenêtres d'aspiration, alpha-bêta à fenêtre nulle, coup nul, réductions, élagages près de l'horizon, extensions (échecs, coups singuliers), quiescence, plusieurs variantes, tables de finales à la racine et dans l'arbre, limites et arrêt, fils de recherche (Lazy SMP), historiques gardés d'un coup à l'autre
│   ├── tt.rs         table de transposition, partagée entre les fils sans verrou
│   ├── ordering.rs   tri des coups (coup de la table, MVV-LVA et SEE, killers, historique simple et des suites de coups)
│   ├── see.rs        évaluation des échanges (SEE) : gain d'une prise une fois les reprises jouées
│   └── tests.rs      tests de la recherche (comparaison au minimax, tactique, limites, plusieurs fils)
├── syzygy/
│   ├── mod.rs        tables de finales : fichiers, consultation (résultat, distance), coups de la racine classés
│   ├── table.rs      lecture d'une table : en-tête, décompression, index d'une position
│   ├── cache.rs      cache des pages lues dans les fichiers, de taille bornée, partagé par les fils
│   ├── maps.rs       numérotation des placements de pièces (rois, pions, pièces identiques)
│   └── tests.rs      tests des tables (avec SYZYGY_PATH)
├── book/
│   ├── mod.rs        livre intégré (variantes en notation algébrique), tirage pondéré, lecture d'un livre Polyglot
│   ├── lines.txt     les 40 variantes du livre intégré
│   ├── polyglot.rs   format Polyglot : clés, coups, fichiers
│   └── random.rs     les 781 nombres aléatoires de la spécification Polyglot
├── skill.rs          niveaux de force : profondeur bridée, coup tiré au sort parmi les meilleurs
├── timeman.rs        gestion du temps : budget de chaque coup, borne souple adaptée à la recherche
├── clock.rs          horloge de la recherche : celle du système, ou celle de la page dans le navigateur
├── uci.rs            protocole UCI et ses options, recherche dans un fil d'exécution à part
├── play.rs           partie contre Prime pour la page web : commandes texte, réponses JSON
├── web.rs            interface du module WebAssembly avec la page (compilé pour le navigateur seulement)
├── openings.rs       positions d'ouverture équilibrées pour les tournois (EPD)
└── rng.rs            générateur pseudo-aléatoire reproductible (xorshift64, graine dispersée par splitmix64)
nets/
└── prime.nnue        réseau intégré à l'exécutable à la compilation
web/
├── prime.html        la page pour jouer contre Prime : échiquier, réglages, partie en cours
├── capture.png       capture de la page, en tête de ce README
└── build.sh          compile Prime pour WebAssembly et l'insère dans la page (target/web/prime.html)
tests/
├── perft.rs          tests perft (positions CPW et positions pièges)
├── uci.rs            tests UCI de bout en bout, sur le programme compilé
└── openings.rs       tests de la commande prime openings, sur le programme compilé
tournament/
├── match.sh          match entre deux versions de Prime (ou un autre moteur UCI), arbitré par fastchess (ou cutechess-cli)
├── openings.epd      livre de 5000 ouvertures équilibrées
└── results/          parties (PGN) et sorties de l'arbitre, ignorées par git
data/                 données d'entraînement, ignorées par git (plusieurs centaines de Mo)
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
- **Hash et répétitions.** Le hash Zobrist incrémental sert à détecter les
  répétitions et à indexer la table de transposition. La case de
  prise en passant n'est enregistrée que si une prise est réellement possible,
  pour que deux positions identiques aient le même hash. La recherche des
  répétitions ne remonte que jusqu'au dernier coup irréversible (prise ou coup
  de pion), et ne compare qu'une position sur deux (même camp au trait).
- **Évaluation interpolée.** Chaque terme a une valeur de milieu de partie et
  une valeur de finale, mélangées selon la phase de jeu (cavalier et fou 1,
  tour 2, dame 4 ; 24 au départ). Le roi passe ainsi progressivement de sa
  table de milieu de partie à sa table de finale, sans le saut brutal d'un
  critère « finale ou pas » ; de même, la sécurité du roi s'efface à mesure
  que les pièces disparaissent, et les pions passés prennent de la valeur. Les
  tables de position sont calculées à la compilation pour chaque couleur.
- **Évaluation terme par terme.** Chaque terme est calculé pour chaque camp,
  de son propre point de vue (rangées comptées depuis son camp), puis on fait
  la différence : la symétrie est exacte par construction, et les tests la
  vérifient terme par terme. `prime eval` affiche le détail que calcule la
  recherche elle-même quand elle utilise l'évaluation classique : il n'y a
  qu'une fonction d'évaluation classique.
- **Mobilité et attaques en un seul parcours.** Les attaques de chaque
  cavalier, fou, tour et dame servent à la fois à compter sa mobilité et à
  recenser les cases qu'il attaque autour du roi adverse. Le bonus d'attaque
  est le carré du total pondéré (2 par case pour un cavalier ou un fou, 3 pour
  une tour, 5 pour une dame), divisé par 4 et plafonné à 400 : une attaque à
  plusieurs pièces pèse bien plus que la somme des mêmes pièces isolées.
- **Facteur d'échelle.** Plutôt que de corriger chaque terme, une finale nulle
  ou difficile multiplie l'évaluation entière par un facteur sur 64, calculé
  pour le camp qui mène : 0 sans pion avec une pièce mineure seule (ou deux
  cavaliers contre un roi seul), 16 sans pion avec une avance d'au plus un
  fou, 32 avec des fous de couleurs opposées et aucune autre pièce. La
  division tronque vers zéro, ce qui garde la symétrie.
- **Mop-up.** Contre un roi seul, le camp qui a de quoi mater (dame, tour,
  deux fous, ou fou et cavalier) reçoit 10 par pas qui sépare le roi adverse
  du centre, et 4 par pas de rapprochement des deux rois. Avec fou et cavalier
  seuls, s'y ajoutent 20 par pas de rapprochement du roi adverse vers le coin
  de la couleur du fou : il est chassé du mauvais coin vers le bon.
- **Coût de l'évaluation.** Mesuré en retirant un module à la fois, sur le
  benchmark de recherche : les pièces (mobilité, attaques sur le roi, paire de
  fous, tours) prennent environ 13 % du temps, la structure de pions et les
  pions passés environ 7 %, le bouclier du roi presque rien. Une table de
  hachage des pions n'économiserait qu'une partie de ces 7 % ; depuis que le
  réseau évalue les positions (v0.9), elle ne servirait plus guère.
- **Scores de mat relatifs à la racine.** Un mat en n demi-coups vaut
  `31000 - n` : le moteur préfère le mat le plus rapide et, s'il est perdu,
  retarde le mat le plus possible. L'affichage UCI les convertit en coups
  (`mate 2`, `mate -1`).
- **Mats et pats vus jusqu'aux feuilles.** Une feuille sans coup légal est
  reconnue comme mat ou pat au lieu d'être évaluée : sinon, un mat donné au
  dernier demi-coup passerait inaperçu. En échec, la quiescence génère toutes
  les parades, et une position sans parade est mat. Hors échec, elle ne
  génère depuis la v1.4 que les prises et les promotions en dame, avec un
  générateur qui ne produit pas les coups tranquilles et les donne dans le
  même ordre que le générateur complet ; quand il n'y en a aucune, elle
  vérifie qu'il reste un coup légal, ce qu'un coup sûr du roi ou la poussée
  d'un pion non cloué prouve presque toujours sans tout générer. Sans coup
  légal, la position est pat. Jusqu'à la v1.3, la quiescence générait tous
  les coups légaux avant de ne garder que les prises : la recherche est
  exactement la même (même signature du benchmark), environ 4 % plus rapide.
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
  envoyée aussitôt. Avec plusieurs fils de recherche, ce fil dédié est le fil
  principal : il lance les fils auxiliaires, et ne donne son coup qu'une fois
  ceux-ci arrêtés.
- **Approfondissement itératif.** `go` cherche à la profondeur 1, puis 2, 3…
  pour pouvoir s'arrêter à tout moment avec un coup sûr. Chaque profondeur
  profite des précédentes : à la racine, le meilleur coup de la profondeur
  précédente est essayé en premier ; ailleurs, la table de transposition
  fournit le meilleur coup déjà trouvé. Une profondeur interrompue compte dès
  que son premier coup a été entièrement cherché : un coup qui l'a dépassé
  ensuite est meilleur, à une profondeur plus grande. Seul un arrêt avant ce
  premier coup fait perdre le travail de la profondeur en cours.
- **Table de transposition.** Un tableau d'entrées de 16 octets : hash
  complet (pour écarter les collisions d'indice), coup, score, profondeur,
  nature du score (exact, borne inférieure ou supérieure) et génération de la
  recherche. L'indice est fait des bits de poids fort de `hash × taille`, ce
  qui permet n'importe quelle taille de table, pas seulement des puissances de
  deux. Une entrée ne cède sa place qu'à la même position, à une recherche au
  moins aussi profonde, ou si elle date d'une recherche précédente. Les scores
  de mat y sont comptés depuis la position elle-même, puis ramenés à la
  distance de la racine à la lecture.
- **Coupures de table prudentes.** Un score de la table ne sert que si sa
  profondeur suffit. Une borne inférieure coupe si elle atteint bêta, une borne
  supérieure si elle ne dépasse pas alpha. Un score exact n'est repris que
  s'il sort de la fenêtre : à l'intérieur, il arrêterait la variante
  principale sur cette position. La position est donc recherchée, pour que la
  variante affichée aille jusqu'au bout et mène bien au score annoncé (ce que
  vérifient les tests).
- **Tri paresseux.** Chaque coup reçoit une note : coup de la table, puis
  prises et promotions en dame qui ne perdent pas de matériel (par MVV-LVA),
  killers, coups calmes par historique, prises perdantes (par MVV-LVA elles
  aussi), et enfin les sous-promotions sans prise. Les coups ne sont pas
  triés d'avance : à chaque tirage, le meilleur restant est choisi. Après une
  coupure bêta, souvent dès le premier coup, le reste n'est jamais trié. À
  note égale, l'ordre de la génération est conservé.
- **Quiescence économe.** Prises et promotions en dame seulement ; « stand
  pat » hors échec ; toutes les parades en échec, ce qui détecte les mats au
  bout d'une suite de prises. Hors échec, depuis la v1.1, une prise est
  écartée si elle perd du matériel une fois les échanges joués, ou si même le
  gain de la pièce prise, plus une marge de 2 pions, ne ferait pas passer
  l'évaluation au-dessus d'alpha (« delta pruning »). Hors de la variante
  principale, un score de la table qui suffit à trancher coupe la position,
  quelle que soit sa profondeur ; la quiescence, elle, n'écrit rien dans la
  table.
- **Fenêtres nulles (PVS).** Seul le premier coup de chaque nœud est cherché
  avec la fenêtre complète `[alpha, beta]`. Les suivants le sont avec la
  fenêtre nulle `[alpha, alpha + 1]`, qui ne demande que « mieux qu'alpha ou
  non » et coupe beaucoup plus tôt ; un coup qui fait mieux est cherché de
  nouveau avec la fenêtre complète. C'est exact (les tests le vérifient
  contre le minimax), et c'est le cadre des réductions : un coup réduit est
  cherché avec une fenêtre nulle, et seulement s'il surprend, à pleine
  profondeur.
- **Killers et historique.** Après les prises, les coups tranquilles sont
  rangés selon ce qu'a appris la recherche : d'abord les deux killers du
  demi-coup (les derniers coups tranquilles qui y ont coupé), puis les autres
  par note d'historique. Une coupure à la profondeur d rapporte 16 d² au coup
  (plafonné à 1024), et retire autant aux coups tranquilles essayés avant lui
  sans succès ; la note est amortie à l'approche de ±16 384, si bien que les
  coupures récentes comptent plus que les anciennes. Les killers, propres à
  chaque position, repartent de zéro à chaque recherche. Depuis la v1.4,
  l'historique et celui des suites de coups se gardent au contraire d'un coup
  à l'autre, comme la table de transposition : ce qu'ils ont appris vaut
  encore quelques coups plus tard. Chaque fil de recherche garde les siens,
  et `ucinewgame` comme `Clear Hash` les vident. Mesuré par un SPRT : environ
  +33 Elo (voir [Tournois](#tournois)).
- **Historique des suites de coups.** L'historique simple note un coup par
  camp et par cases de départ et d'arrivée, quelle que soit la position. Depuis
  la v1.1, un second historique tient une note par couple (coup précédent,
  coup tranquille), chaque coup étant décrit par la pièce jouée et sa case
  d'arrivée : 768 × 768 notes de 16 bits, soit 1,2 Mo par fil de recherche. Il
  est consulté pour le dernier coup de la ligne, joué par l'adversaire (quelle
  réponse lui convient), et pour l'avant-dernier, joué par le même camp (quel
  coup le prolonge bien). La note d'un coup tranquille est la somme des trois,
  mise à jour à chaque coupure comme l'historique simple. Après un coup nul,
  et près de la racine, les coups manquants ne comptent pas.
- **Réductions des coups tardifs.** À partir du quatrième coup d'un nœud de
  profondeur 3 ou plus, un coup tranquille qui ne donne pas échec, ne pare pas
  un échec et n'est pas un killer est cherché moins profondément :
  `⌊0,75 + ln(profondeur) × ln(rang du coup) / 2,25⌋` demi-coups de moins,
  un de moins sur la variante principale. Depuis la v1.1, la note
  d'historique du coup ajuste cette réduction d'un demi-coup par tranche de
  8192, dans la limite de deux : un coup qui coupe souvent est moins réduit,
  un coup qui échoue souvent l'est davantage. Il reste toujours au moins un
  demi-coup à chercher. S'il fait mieux qu'alpha, le coup est cherché de
  nouveau à pleine profondeur.
- **Coup nul.** Hors variante principale, à partir de la profondeur 3, si
  l'évaluation statique atteint déjà bêta, le camp au trait passe son tour et
  l'adversaire joue avec une recherche réduite. Depuis la v1.1, la réduction
  est de 2 demi-coups, plus un par tranche de 5 demi-coups de profondeur,
  plus un par tranche de 256 centipions d'avance de l'évaluation sur bêta
  (trois au plus) ; elle était de 2 demi-coups, 3 au-delà de la
  profondeur 6. Si le camp au trait garde malgré tout au moins bêta, la
  position est coupée. Pas de coup nul en échec, deux fois de suite, ni en
  finale de pions, où le zugzwang (devoir jouer est un désavantage) le
  rendrait faux. Un mat trouvé après un coup nul n'est pas prouvé : il est
  ramené à bêta. Le coup nul remet à zéro le compteur des 50 coups, pour que
  les répétitions ne remontent pas au-delà.
- **Évaluation affinée par la table.** Depuis la v1.1, chaque nœud est
  évalué avant l'examen de ses coups, sauf en échec. Si la table de
  transposition a pour cette position un score qui borne l'évaluation du bon
  côté (borne inférieure au-dessus d'elle, borne supérieure en dessous, ou
  score exact), c'est ce score qui sert, car il vient d'une recherche : le
  coup nul et les élagages près de l'horizon décident sur cette évaluation
  affinée. Elle « progresse » quand elle dépasse celle du même camp deux
  demi-coups plus tôt.
- **Élagages près de l'horizon.** Hors variante principale et hors échec,
  jusqu'à la profondeur 8, une position dont l'évaluation dépasse bêta d'au
  moins 75 centipions par demi-coup restant (un demi-coup de moins si elle
  progresse) est coupée sans recherche, avec un score à mi-chemin entre
  l'évaluation et bêta (« reverse futility pruning »). Parmi les coups, une
  fois qu'un coup cherché a montré que le camp au trait n'est pas maté,
  certains ne sont pas cherchés du tout : passé les 3 + profondeur² premiers
  coups tranquilles, moitié moins si l'évaluation ne progresse pas, les
  suivants (« late move pruning », jusqu'à la profondeur 8) ; un coup
  tranquille si l'évaluation, augmentée de 90 + 60 × profondeur centipions,
  ne dépasse pas alpha (« futility pruning », jusqu'à la profondeur 6) ; un
  coup tranquille qui perd plus de 64 centipions par demi-coup restant, ou
  une prise qui perd plus de 20 × profondeur² centipions (jusqu'à la
  profondeur 8). Un coup qui donne échec est toujours cherché : sans cette
  exception, des mats en deux coups passaient inaperçus, le coup qui mate
  étant un coup tranquille essayé tard.
- **Évaluation des échanges (SEE).** Pour savoir ce que rapporte une prise,
  Prime simule les reprises sur la case d'arrivée, sans jouer aucun coup :
  chaque camp reprend avec sa pièce la moins précieuse, les pièces à longue
  portée cachées derrière celles qui viennent de prendre entrent en jeu
  (rayons X), et chaque camp peut s'arrêter quand reprendre lui coûterait. Le
  roi ne reprend que si l'adversaire n'a plus de quoi reprendre à son tour.
  La fonction répond seulement à la question « le gain atteint-il tel
  seuil ? », ce qui lui permet de s'arrêter dès que la réponse est acquise.
  Elle ignore les clouages, et compte pour un échange égal la prise en
  passant, le roque et les promotions. Elle sert au tri des coups, aux
  élagages près de l'horizon et à la quiescence.
- **Fenêtres d'aspiration.** À partir de la profondeur 4, la racine est
  cherchée dans la fenêtre [s − 20, s + 20], où s est le score de la
  profondeur précédente : une fenêtre étroite coupe plus tôt. Si le score en
  sort, la recherche reprend avec une marge une fois et demie plus large du
  côté où il est sorti (après un échec par le bas, bêta se rapproche aussi, à
  mi-chemin d'alpha) ; au-delà de 1000 centipions de marge, ou sur un score
  de mat, la fenêtre redevient complète.
- **Extension des échecs.** Un coup qui donne échec est cherché un demi-coup
  plus loin : la réponse est forcée, et la menace doit être tirée au clair.
  Pour que les suites d'échecs ne prolongent pas la recherche sans fin,
  l'extension cesse au-delà du double de la profondeur de l'itération, compté
  en demi-coups depuis la racine. À l'inverse, à partir de la profondeur 4, un
  nœud dont la table ne connaît aucun coup est cherché un demi-coup moins
  profond (« internal iterative reduction ») : sans coup à essayer d'abord, sa
  recherche serait chère et mal ordonnée, et l'itération suivante, qui
  trouvera un coup dans la table, ira plus loin.
- **Extensions singulières.** Depuis la v1.4, à partir de la profondeur 8,
  quand la table de transposition donne pour la position un coup et un score
  s assez sûrs (une borne inférieure ou un score exact, cherchés au plus
  3 demi-coups moins loin), Prime vérifie si ce coup est le seul bon : il
  cherche tous les autres, à profondeur moitié moindre et avec une fenêtre
  nulle, contre le seuil s − 2 × profondeur. Si aucun ne l'atteint, le coup de
  la table est « singulier », presque forcé, et il est cherché un demi-coup
  plus loin, comme un échec (dans la même limite). Si au contraire un autre
  coup atteint ce seuil et que le seuil dépasse bêta, deux coups au moins
  réfutent la ligne : le nœud est coupé sans plus chercher (« multi-cut »).
  La recherche de vérification ne consulte pas la table pour couper, ni les
  tables de finales, et ne fait ni coup nul, ni coupure de la position
  d'après son évaluation (« reverse futility »), ni réduction faute de coup
  dans la table ; elle n'écrit rien dans la table, où la position a déjà son
  entrée. Le benchmark visite environ trois fois plus de nœuds qu'avant
  elles (la recherche suit plus loin les lignes forcées), mais le SPRT
  mesure environ +24 Elo (voir [Tournois](#tournois)). Depuis la v1.5,
  l'extension se dose : hors de la variante principale, un coup très
  singulier, dont les rivaux restent au moins 15 centipions sous le seuil,
  est cherché deux demi-coups plus loin (« extension double », six fois au
  plus sur une même ligne) ; et un coup de la table qui n'est pas singulier,
  mais dont le score connu dépasse déjà bêta, est cherché un demi-coup
  moins loin (« extension négative ») : d'autres coups devraient couper
  aussi, inutile de le creuser autant. Le benchmark visite encore 38 % de
  nœuds de plus, et le SPRT mesure environ +44 Elo, un chiffre sans doute
  flatté par l'arrêt rapide du test.
- **Échec annoncé avant le coup.** Les élagages, les réductions et
  l'extension doivent savoir si un coup donne échec avant de le jouer.
  `Board::gives_check` le déduit des attaques : échec direct de la pièce qui
  arrive (la tour, pour un roque ; la nouvelle pièce, pour une promotion), ou
  échec à la découverte par une pièce à longue portée restée en place, avec
  les cases que le coup libère (dont celle du pion pris en passant). Les
  tests le comparent à l'échec constaté après le coup, sur tous les nœuds
  jusqu'à la profondeur 3 des positions de référence.
- **Réglages mesurés un par un.** Les seuils et formules des élagages sont
  partis de valeurs courantes, et les valeurs des termes de l'évaluation
  classique (v0.6) ont été choisies à la main : jusqu'à la v1.1, seul l'effet
  d'ensemble était mesuré, en parties contre la version précédente. Le
  réseau, lui, est appris (v0.9). Depuis la v1.2, les seuils des élagages
  sont essayés un par un, chacun par un SPRT contre la valeur en place, et
  seul un gain mesuré est gardé (voir [Tournois](#tournois)) ; aucun des cinq
  premiers essais n'en a apporté. Les nouveautés de la v1.1 avaient été mesurées
  en deux lots, chacun par un SPRT contre ce qui précédait : les élagages près
  de l'horizon, la SEE et le nouveau coup nul contre la v1.0 (+68 −4 =14,
  environ +334 ± 93 Elo, à 10 s plus 0,1 s par coup), puis les fenêtres
  d'aspiration, les changements de profondeur et l'historique des suites
  contre ce premier lot (+201 −130 =202, environ +47 ± 23 Elo, à 5 s plus
  0,05 s par coup). Depuis la v1.4, chaque nouveauté de la recherche est
  mesurée seule, dans l'ordre où elle arrive, contre la version qui a gardé
  les précédentes : trois sur cinq ont été gardées.
- **Ouvertures tirées par le moteur.** Chacun des 8 demi-coups est tiré au
  hasard parmi les coups qu'une recherche à la profondeur 4 juge à moins de
  0,40 pion du meilleur : les ouvertures sont variées, sans coup absurde. La
  position obtenue n'est gardée que si une recherche à la profondeur 10 la
  juge équilibrée (à 0,50 pion près) et si elle n'a pas déjà été tirée. Le
  tirage (xorshift64, graine dispersée par splitmix64) ne dépend que de la
  graine, de l'évaluation et de la recherche. Ces recherches utilisent
  toujours l'évaluation classique : un nouveau réseau ne change pas le livre.
  Une nouvelle recherche, si : jusqu'à la v1.0, `prime openings 5000 1`
  redonnait exactement le livre du dépôt, mais la v1.1, qui juge les coups
  autrement, tire d'autres positions. Le livre reste celui de la v0.7, pour
  que les matchs se jouent toujours dans les mêmes conditions.
- **Parties par paires.** Chaque ouverture est jouée deux fois, couleurs
  inversées : une ouverture déséquilibrée profite aux deux moteurs à tour de
  rôle, et l'écart mesuré tient au jeu, pas au tirage des ouvertures.
- **Adjudications prudentes.** L'arbitre déclare nulle une partie où les
  deux moteurs voient moins de 0,10 pion d'écart pendant 8 coups après le
  40ᵉ (prises et coups de pion remettent le compte à zéro), et perdue celle où
  les deux voient le même camp mener de plus de 6 pions pendant 3 coups. Les
  parties dont l'issue ne fait plus de doute sont ainsi écourtées.
- **Révisions compilées depuis git.** `tournament/match.sh` extrait la
  révision demandée (`git archive`) et la compile avec son propre
  `Cargo.toml` ; l'exécutable est gardé sous le hash du commit, dans
  `target/tournament/`. L'arbre de travail est compilé puis copié, pour
  qu'une compilation lancée pendant un match ne remplace pas l'exécutable en
  cours d'utilisation.
- **Lazy SMP.** Pour chercher sur plusieurs fils, on peut se partager l'arbre,
  chaque fil prenant une partie des coups d'un même nœud, au prix d'une
  synchronisation délicate. Prime fait plus simple, comme Stockfish et la
  plupart des moteurs actuels : tous les fils cherchent la même position,
  chacun par approfondissement itératif, avec ses propres killers, ses
  historiques et sa variante principale, et ils ne partagent que la table de
  transposition. Le travail n'est pas réparti : un fil qui a fini de chercher
  une position y laisse son résultat, qu'un autre trouve au lieu de la
  chercher à son tour. Les fils s'écartent vite les uns des autres (résultats
  arrivés dans la table à des moments différents, killers et historiques
  différents) et examinent des coups différents en même temps. Le fil
  principal décide seul : il surveille le temps et la limite de nœuds, envoie
  les lignes `info`, donne le coup et arrête les fils auxiliaires. Ceux-ci
  publient leur nombre de nœuds tous les 1024 nœuds, chacun sur sa propre
  ligne de cache, pour ne pas ralentir les autres.
- **Table sans verrou.** Une entrée est faite de deux mots de 64 bits
  atomiques : les données (coup, score, profondeur, nature et génération) et
  le hash combiné aux données par un « ou exclusif » (technique de Robert
  Hyatt). Deux fils qui écrivent la même entrée en même temps peuvent y
  laisser le hash de l'un et les données de l'autre ; le hash reconstitué ne
  correspond alors à aucune des deux positions, et l'entrée est ignorée,
  comme une entrée vide. Une lecture ne rend donc jamais des données mêlées,
  et aucun fil n'attend jamais un autre. Les accès atomiques « relâchés » ne
  coûtent pas plus cher, sur x86-64, que des accès ordinaires : lancés en
  alternance, trois fois chacun, les benchmarks de recherche de la v0.7 et de
  la v0.8 (un seul fil) durent tous deux de 2,55 à 2,67 s.
- **Pas de profondeurs décalées.** Une variante répandue fait sauter des
  profondeurs aux fils auxiliaires, pour qu'ils ne cherchent pas tous la même
  au même moment. Essayée avec les tables d'une ancienne version de
  Stockfish, elle accélérait le benchmark à profondeur fixe, mais n'allait pas
  plus loin en 2 s par position, à 2 comme à 4 fils : elle n'a pas été gardée.
- **Réseau « 768 → 2 × 256 → 1 ».** C'est l'architecture NNUE la plus simple
  parmi celles qui ont fait leurs preuves. Chaque camp voit la position de son
  côté (l'échiquier est retourné pour les noirs), et ses 768 entrées donnent
  256 valeurs, son « accumulateur ». Les deux accumulateurs passent par
  l'activation SCReLU (valeur ramenée entre 0 et 1, puis élevée au carré), et
  la couche de sortie pèse d'abord celui du camp au trait, puis celui de son
  adversaire. Une position et sa symétrique couleurs inversées ont ainsi
  exactement la même évaluation. Ni compartiments selon la case du roi, ni
  couches supplémentaires : il reste de quoi progresser.
- **Accumulateurs paresseux.** La recherche annonce chaque coup avant de le
  jouer, et la pile du réseau note seulement les entrées qu'il change (deux à
  quatre). L'accumulateur n'est calculé que si la position est évaluée, à
  partir du plus proche accumulateur déjà calculé : une position coupée par
  la table de transposition avant toute évaluation ne coûte presque rien.
  Chaque fil de recherche a sa propre pile.
- **Entiers sans débordement.** Pendant l'entraînement, les poids flottants
  restent entre ±1,98. Ils sont ensuite multipliés par 255 (première couche)
  ou par 64 (sortie) et arrondis. Un accumulateur, somme d'un biais et de 32
  lignes de poids au plus, ne dépasse jamais 33 × 505 = 16 665, loin de la
  limite d'un entier de 16 bits ; le produit d'une activation (255 au plus)
  par un poids de sortie (127 au plus) tient lui aussi sur 16 bits, et la
  somme des 256 termes sur 32 bits. Un fichier de réseau dont un poids sort de
  ces bornes est refusé au chargement.
- **Positions d'entraînement.** Chaque partie commence par 8 ou 9 demi-coups
  joués au hasard ; si la recherche juge la position obtenue trop
  déséquilibrée (plus de 10 pions d'écart), la partie est abandonnée. Prime
  joue ensuite les deux camps, à 5000 nœuds par coup. Les positions en échec,
  et celles dont le meilleur coup est une prise ou une promotion, ne sont pas
  enregistrées : leur évaluation statique dit peu de chose, la quiescence la
  corrige. Les parties jouées d'avance sont arbitrées : victoire sur un mat
  trouvé par la recherche ou après 4 demi-coups à plus de 20 pions d'avance,
  nulle après 12 demi-coups sous 0,10 pion passé le 80ᵉ, à la première
  répétition, par la règle des 50 coups ou faute de matériel. Chaque position
  tient sur 32 octets : cases occupées (64 bits), pièces (4 bits chacune),
  score, résultat et trait.
- **Cible d'apprentissage.** Le réseau apprend à prédire un mélange du score
  de la recherche et du résultat de la partie :
  `0,7 × σ(score / 400) + 0,3 × résultat`, où σ est la fonction logistique
  (une avance de 400 centipions donne une espérance de gain de 73 %) et le
  résultat vaut 1, ½ ou 0 pour le camp au trait. Le score est une note précise
  mais myope, le résultat une note bruitée mais qui voit la partie jusqu'au
  bout. L'erreur à minimiser est le carré de l'écart entre σ(évaluation / 400)
  et cette cible.
- **Entraîneur maison.** En nombres flottants : propagations avant et arrière
  écrites à la main pour cette architecture (seules les lignes des entrées
  actives reçoivent un gradient), optimisation par Adam sur des lots de 16 384
  positions, taux d'apprentissage décroissant en cosinus. Chaque lot est
  réparti entre les cœurs, chaque fil calculant le gradient de sa part dans
  son propre tampon. Un centième des positions (100 000 au plus) est mis de
  côté pour vérifier que le réseau généralise au lieu d'apprendre par cœur.
- **L'évaluation classique reste utile.** Elle a fourni les scores du premier
  jeu de données, elle tire les ouvertures du livre, et elle sert aux tests de
  la recherche qui supposent une évaluation sensée. L'option `Use NNUE` la
  rend disponible en partie.
- **Connaissances de finale gardées.** Le premier réseau (v0.9) donne +364
  centipions à roi et cavalier contre roi, une nulle certaine (l'évaluation
  classique dit 0 ; le réseau de la v1.0 donne +329, celui de la v1.2 +390).
  Il ne sait pas non plus
  mater avec fou et cavalier : le moteur jouant les deux camps à 100 ms par
  coup, depuis les trois positions de l'essai décrit plus haut (voir
  [Benchmark](#benchmark)), les trois parties ont fini nulles
  par la règle des 50 coups, alors que dame et tour mataient (en 8 et 26
  coups). Le mop-up de l'évaluation classique, ajouté à la sortie du réseau,
  n'a sauvé qu'une partie sur trois. D'où deux règles. La sortie du réseau est
  multipliée par le facteur d'échelle de l'évaluation classique, calculé pour
  le camp que le réseau voit mener : 0 pour roi et cavalier contre roi, la
  moitié avec des fous de couleurs opposées. Et contre un roi seul que l'autre
  camp peut mater (dame, tour, deux fous, ou fou et cavalier), l'évaluation
  classique remplace le réseau, qui n'est alors même pas calculé : la v0.9
  mate alors les trois fois.
- **Tables lues sans `unsafe`.** Les moteurs projettent d'ordinaire les
  fichiers des tables en mémoire (mmap), ce que la bibliothèque standard de
  Rust ne sait pas faire sans code `unsafe`. Prime garde en mémoire
  l'en-tête décodé de chaque fichier, lu à l'ouverture, et lit les données à
  la demande, par pages de 4 Ko, avec des lectures à une position donnée
  (`read_exact_at` sous Unix, `seek_read` sous Windows) que plusieurs fils
  peuvent faire en même temps sur un même fichier. Les pages lues restent
  dans un cache de 16 Mo, partagé par les fils et découpé en 16 parties
  verrouillées séparément ; quand il est plein, l'algorithme de l'horloge
  (CLOCK) remplace une page qui n'a pas servi depuis le dernier tour. Jusqu'à
  la v1.3, les fichiers de 64 Mo au plus étaient lus en entier à leur
  première consultation, en pleine recherche.
- **Scores des tables.** Entre les évaluations (au plus ±20 000 centipions)
  et les mats (au-delà de 30 872), une bande de scores est réservée aux gains
  selon les tables : la recherche préfère un mat trouvé à un gain sûr, et un
  gain sûr à la meilleure des évaluations. Les élagages qui parient sur
  l'évaluation ne touchent pas à ces scores, pas plus qu'aux mats.
- **Livre en texte.** Le livre intégré est un fichier texte lisible, en
  notation algébrique, compilé dans l'exécutable : ajouter une variante,
  c'est ajouter une ligne. Ses positions sont rangées par clé Polyglot : le
  même livre s'écrit tel quel dans ce format (`prime book export`).
- **Faiblesse plausible.** Un niveau faible ne joue pas de coups au hasard :
  il voit moins loin, et choisit parfois un coup un peu moins bon que le
  meilleur, comme un joueur. Ses candidats sont cherchés comme les variantes
  d'une recherche à plusieurs variantes : la perte de chacun est mesurée par
  la recherche, pas devinée.
- **WebAssembly sans bibliothèque de liaison.** Le module compilé pour le
  navigateur exporte trois fonctions : la page écrit une commande texte dans
  sa mémoire, l'exécute, puis lit la réponse, en JSON. Il importe l'heure,
  que WebAssembly ne fournit pas, et une fonction qui reçoit les lignes
  `info` pendant la recherche. Les commandes sont celles du module `play`,
  compilé et testé aussi dans l'exécutable : la page ne fait que déplacer les
  pièces affichées, les coups légaux, les échecs et la fin de partie viennent
  du moteur. Le module, encodé en base64, est inséré dans la page, qui le lance
  dans un « worker » créé depuis un Blob : un seul fichier, qui marche même
  ouvert depuis le disque. Le navigateur ne cherche que sur un fil.
- **Prête pour la suite.** Les coups tiennent sur 16 bits (entrées de table
  compactes) et le moteur de recherche (`Searcher`) conserve sa table d'une
  recherche à l'autre.

## Feuille de route

| version | contenu |
|---------|---------|
| v0.1 | plateau en bitboards, FEN, coups légaux, make/unmake, perft |
| v0.2 | évaluation (matériel et tables de position), négamax avec élagage alpha-bêta |
| v0.3 | protocole UCI complet (`uci`, `isready`, `position`, `go`, `stop`, `quit`), gestion du temps |
| v0.4 | approfondissement itératif, tri des coups (MVV-LVA), table de transposition, recherche de quiescence |
| v0.5 | coups killers, historique, réductions des coups tardifs, coup nul |
| v0.6 | évaluation raffinée : structure de pions, pions passés, mobilité, sécurité du roi, finales |
| v0.7 | tournois automatisés avec cutechess-cli : matchs entre versions, SPRT, livre d'ouvertures |
| v0.8 | recherche multithread (Lazy SMP), table de transposition partagée sans verrou, option `Threads` |
| v0.9 | réseau NNUE fait maison : parties de Prime contre lui-même, entraînement en Rust, réseau intégré à l'exécutable |
| v1.0 | finitions : réseau de deuxième génération, force mesurée contre Stockfish, documentation relue, version publiable |
| v1.1 | recherche affinée : élagages près de l'horizon, évaluation des échanges (SEE), fenêtres d'aspiration, extension des échecs, historique des suites de coups |
| v1.2 | réseau de troisième génération, élagages essayés un par un, tables de finales Syzygy, livre d'ouvertures intégré et livres Polyglot, recherche à plusieurs variantes, niveaux de force, page pour jouer dans le navigateur |
| v1.3 | vitrine GitHub : intégration continue sous Linux, Windows et macOS, exécutables des trois systèmes construits par GitHub, page en ligne sur GitHub Pages, arbitre fastchess |
| v1.4 | réseaux de quatrième et cinquième générations, historiques gardés d'un coup à l'autre, extensions singulières, temps adapté à la recherche, quiescence plus rapide, exécutables AVX2, tables de finales lues à la demande |
| **v1.5** | extensions singulières doubles et négatives, réseau calculé en AVX2 dans tous les exécutables x86-64, outil de réglage automatique des paramètres (SPSA), sept essais de la recherche mesurés par SPRT (**cette version**) |

## Licence

Prime est un logiciel libre, distribué sous la licence publique générale GNU
(GPL), version 3 ou toute version ultérieure : chacun peut l'utiliser,
l'étudier, le modifier et le redistribuer, à condition de publier sous la même
licence le code source de toute version modifiée qu'il distribue. Le texte
complet est dans le fichier [`LICENSE`](LICENSE).

Le lecteur de tables Syzygy est une réécriture en Rust de celui de Stockfish
(`tbprobe.cpp`, d'après le code de Ronald de Man), distribué sous la même
licence.

Les pièces de la page pour le navigateur sont celles de
[Colin M. L. Burnett](https://en.wikipedia.org/wiki/User:Cburnett), sous
licence GPL version 2 ou ultérieure, telles que les distribue Lichess
(`public/piece/cburnett` dans
[lichess-org/lila](https://github.com/lichess-org/lila)).

Copyright © 2026 Axel Besombes
