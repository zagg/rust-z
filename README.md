![release](https://img.shields.io/github/v/release/zagg/rust-z?style=for-the-badge&label=release&color=2e7bf0)
![licence](https://img.shields.io/badge/licence-MIT-22b8cf?style=for-the-badge)
![plateforme](https://img.shields.io/badge/Windows-x86--64-0b1a33?style=for-the-badge)
![rust](https://img.shields.io/badge/Rust-edition%202024-dea584?style=for-the-badge&logo=rust&logoColor=white)
![téléchargements](https://img.shields.io/github/downloads/zagg/rust-z/total?style=for-the-badge&color=4ade80)

# Rust-Z

### Le clone de CPU-Z écrit en Rust pour Windows — et il ne triche pas.

**Rust-Z** lit votre machine à la source : l'instruction `CPUID` du processeur, la table `SMBIOS` du firmware, le registre Windows et quelques API Win32. Zéro WMI, zéro PowerShell, zéro pilote noyau, zéro installation : **un seul exécutable de 6,7 Mo**, sept onglets à la CPU-Z, une interface soignée — et un benchmark maison qui mesure vraiment le processeur.

![Onglet UC de Rust-Z](assets/uc.png)

> Captures prises sur la machine de test : Intel Core i5-7600K, ASUS PRIME Z270-A, 4 × 8 Go Corsair DDR4-3200, NVIDIA T1000 8 Go + Intel HD Graphics 630, Windows 11 Pro 24H2.

| **6,7 Mo** | **0** | **7 + 1** | **30** |
|---|---|---|---|
| un seul `.exe`, aucun installateur | WMI, PowerShell, pilote noyau, dépendance à copier | onglets à la CPU-Z + compagnon console | tests unitaires qui passent (`cargo test --lib`) |

## En 10 secondes

1. Téléchargez l'archive de la dernière release : **[Releases](/zagg/rust-z/releases)** → `rust-z-v1.0.0-windows-x86_64.zip`.
2. Décompressez, double-cliquez sur **`rust-z.exe`**.
3. C'est tout : pas d'installateur, pas de runtime à installer, pas de redémarrage.

```powershell
.\rust-z.exe                       # l'interface graphique (sans console)
.\rust-z-cli.exe --dump            # le rapport matériel complet en texte
.\rust-z-cli.exe --json            # le même rapport en JSON
.\rust-z-cli.exe --bench           # le benchmark, en console
```

> Windows 10 / 11 en 64 bits (testé sur Windows 11 Pro 24H2). Le premier lancement peut afficher l'avertissement SmartScreen d'un exécutable sans signature : « Informations complémentaires » → « Exécuter quand même ».

## Pourquoi Rust-Z

- **Des vraies données, pas des estimations déguisées.** Ce qui est lu est lu ; ce qui est estimé porte la mention « indicatif » ; ce qui est inaccessible affiche « Non accessible ». Pas de timings SPD inventés, pas de TDP sorti d'un chapeau.
- **Une détection 100 % native.** CPUID, SMBIOS, registre, API Win32. Rien à installer, aucun service en arrière-plan, aucun script caché.
- **Une interface qui ressemble à quelque chose.** Thème clair bleu nuit, Segoe UI / Consolas, cartes arrondies, puces colorées, jauges, graphique d'historique peint à la main, toasts discrets. En français, virgule décimale comprise.
- **Un benchmark qui ne triche pas.** Quatre charges réelles (entiers, AVX2/FMA, AES-NI, SHA-256), calibrées puis mesurées en mono et en multi-thread, avec détail par test et historique.
- **Un compagnon console.** `rust-z-cli` expose les mêmes données en texte ou en JSON, exploitable dans un script ou un courriel.

## La galerie

| Carte mère | Mémoire | SPD |
|---|---|---|
| ![Carte mère](assets/carte-mere.png) | ![Mémoire](assets/memoire.png) | ![SPD](assets/spd.png) |

| Graphismes | Bench | À propos |
|---|---|---|
| ![Graphismes](assets/graphismes.png) | ![Bench](assets/bench.png) | ![À propos](assets/a-propos.png) |

## Les sept onglets

| Onglet | Ce qu'on y trouve |
|---|---|
| **UC** | Nom commercial, nom de code, famille / modèle / stepping, microarchitecture, socket, TDP et technologie de gravure (explicitement *indicatifs*), jeux d'instructions et extensions lus dans CPUID, caches L1d / L1i / L2 / L3 (voies, lignes, ensembles), et **horloge en direct** rafraîchie toutes les 0,5 s : fréquence courante, multiplicateur, plafond observé, plage entre cœurs. |
| **Carte mère** | Fabricant, modèle, révision, numéro de série (SMBIOS type 2), chipset et pont sud identifiés par leurs identifiants PCI, contrôleur LPC/eSPI, BIOS (marque, version, date au format français, taille de ROM, version SMBIOS), système et Windows, mode de démarrage UEFI / BIOS. |
| **Mémoire** | Capacité installée et utilisable, type, modules, canaux, vitesse configurée, fréquence DRAM, ratio bus:DRAM, tension, bande passante théorique, jauge d'occupation vue par Windows. La carte « Timings fins » affiche honnêtement *Non accessible*. |
| **SPD** | Tuiles des emplacements mémoire décrits par le SMBIOS (occupés ou vides) ; pour l'emplacement sélectionné : fabricant, référence, capacité, type, facteur de forme, vitesses déclarée et configurée, tension, rang, largeur de bus, ECC, numéro de série. Les timings fins (CAS#, tRCD, tRP, tRAS, XMP/JEDEC) sont indiqués *non accessibles* plutôt qu'estimés. |
| **Graphismes** | Sélecteur de carte (l'adaptateur actif est présélectionné), type dédié ou intégré, mémoire dédiée, ID PCI et Plug and Play, pilote et date, fichier pilote OpenGL, BIOS graphique, mode d'affichage courant (résolution, fréquence, profondeur, adaptateurs actifs) et sources de détection. |
| **Bench** | Scores mono, multi et passage à l'échelle, lancement du benchmark avec barre de progression, graphique de l'historique en barres groupées (info-bulles au survol), tableau détaillé par test et score total pondéré. |
| **À propos** | Présentation, limites assumées, état de la détection (avertissements éventuels), copie du rapport matériel complet au format texte ou JSON dans le presse-papiers, chemin de l'historique, mentions légales. |

L'en-tête affiche en permanence le nom du processeur, le nom de code, les cœurs / threads et la **fréquence courante** ; la barre d'état résume l'état de la détection. Chaque onglet conserve sa propre position de défilement.

## Ce que Rust-Z voit sur la machine de test

Sortie réelle de `rust-z-cli.exe --dump` sur la machine de test (extrait ; la ligne de date a été retirée) :

```text
Rust-Z 1.0.0 — Rapport matériel
Système : Windows 11 Pro 24H2 · build 26100.9711 — 64 bits (x86_64)

=== Processeur =====================================================
Nom                       : Intel(R) Core(TM) i5-7600K CPU @ 3.80GHz
Nom de code               : Kaby Lake
Fabricant                 : GenuineIntel
TDP (indicatif)           : 91 W
Socket                    : LGA1151
Technologie (indicative)  : 14 nm
Spécification             : Intel(R) Core(TM) i5-7600K CPU @ 3.80GHz
Famille / Modèle / Step   : 6 / 158 (0x9E) / 9
Cœurs / Threads           : 4 / 4
Fréquence de base         : 3,8 GHz (bus 100 MHz, multiplicateur x38)
Fréquence turbo max       : 4,2 GHz
Fréquence courante        : 3792 MHz (x38,0, bus 100 MHz), plafond 3792 MHz
Cache L1 données : 4 × 32 Ko (8 voies, ligne 64 o)
Cache L1 instructions : 4 × 32 Ko (8 voies, ligne 64 o)
Cache L2 : 4 × 256 Ko (4 voies, ligne 64 o)
Cache L3 : 6 Mo (12 voies, ligne 64 o)
Instructions              : MMX, SSE, SSE2, SSE3, SSSE3, SSE4.1, SSE4.2, AVX, AVX2
Extensions                : VT-x, FMA3, AES-NI, PCLMULQDQ, MOVBE, POPCNT, F16C, RDRAND, XD/NX, EM64T, LZCNT, SGX, BMI1, HLE, SMEP, BMI2, ERMS, RTM, MPX, RDSEED, ADX, SMAP, CLFLUSHOPT

=== Carte mère & BIOS ===============================================
Fabricant carte mère      : ASUSTeK COMPUTER INC.
Modèle carte mère         : PRIME Z270-A
Révision                  : Rev 1.xx
Chipset                   : Intel Z270
  → Intel Z270 [8086:A2C5]
Southbridge / PCH         : Intel Z270
  → Z270 Chipset LPC/eSPI Controller
  → Source : Pont LPC/eSPI ou contrôleur de chipset (PCI)
Marque BIOS               : American Megatrends Inc.
Version BIOS              : 1302
Date BIOS                 : 15/03/2018
Version SMBIOS            : 3.0
Mode de démarrage         : UEFI
Système                   : Non renseigné

=== Mémoire =========================================================
Type                      : DDR4
Taille installée          : 32 Go
Mémoire utilisable (OS)   : 31,94 Go
Modules installés         : 4
Canaux                    : Canal double (2 × 64 bits)
Fréquence DRAM            : 1600,0 MHz
Vitesse configurée        : 3200 MT/s
Tension DRAM              : 1,2 V
Ratio bus:DRAM            : 1:16
Bande passante théorique  : 51,2 Go/s
```

La suite du rapport détaille chaque barrette (SMBIOS type 17), les cartes graphiques, l'affichage courant, le système d'exploitation et un rappel sur les timings SPD non accessibles.

## Benchmark « Rust-Z Bench 1.0 »

### Quatre charges réelles

| Test | Ce qui est mesuré | Unité | Poids |
|---|---|---|---|
| Entiers (ALU) | 4 chaînes xorshift64\* indépendantes, additions et multiplications | Gops/s | 30 % |
| Virgule flottante (AVX2 + FMA) | 8 accumulateurs AVX2, FMA enchaînés indépendamment (repli scalaire si AVX2 absent) | GFLOP/s | 30 % |
| Chiffrement AES-128 (AES-NI) | 8 blocs parallèles, 10 tours AES par bloc (si AES-NI présent) | GB/s | 20 % |
| Hachage SHA-256 (logiciel) | SHA-256 logiciel sur un tampon de 16 Ko (64 passes par hash) | Mo/s | 20 % |

Chaque test est d'abord **calibré** pour viser environ 0,38 s de mesure, puis exécuté sur **un seul thread**, puis sur **tous les threads logiques** (synchronisés par barrière). Sans AES-NI, le test AES est omis et les poids des autres tests sont renforcés automatiquement.

### Calcul du score

```text
score_test  = 1000 × poids × débit_mesuré / débit_de_référence
score_total = somme des scores pondérés des tests
```

Les débits de référence de l'échelle Rust-Z sont ceux mesurés sur l'Intel Core i5-7600K (4 cœurs à 3,80 GHz, DDR4-3200) avec la version 1.0 du benchmark : **14,75 Gops/s** (ALU), **129,0 GFLOP/s** (FPU), **6,65 GB/s** (AES), **242 Mo/s** (SHA). Un i5-7600K mono-thread obtient donc environ 1 000 points ; un processeur plus rapide dépasse cette valeur, un processeur plus lent reste en dessous.

Le **passage à l'échelle** vaut `score multi ÷ score mono × 100` : il approche 400 % sur un processeur à 4 cœurs / 4 threads sans avantage de fréquence en charge partielle, davantage avec SMT ou des fréquences turbo plus élevées en mono.

> ⚠️ **Échelle maison** : les points Rust-Z ne sont pas comparables aux scores officiels de CPU-Z. Aucun score de référence externe n'est intégré.

### Résultats de référence (machine de test)

Mesure en build `--release` sur l'Intel Core i5-7600K à 3,80 GHz (4 cœurs / 4 threads, DDR4-3200), le 24/12/2026 :

| | Mono-thread | Multi-thread |
|---|---|---|
| Entiers (ALU) | 14,02 Gops/s — 285 pts | 51,20 Gops/s — 1 042 pts |
| Virgule flottante (AVX2 + FMA) | 121,62 GFLOP/s — 283 pts | 453,37 GFLOP/s — 1 054 pts |
| Chiffrement AES-128 (AES-NI) | 6,47 GB/s — 195 pts | 23,26 GB/s — 699 pts |
| Hachage SHA-256 (logiciel) | 242 Mo/s — 200 pts | 840 Mo/s — 694 pts |
| **Score total pondéré** | **963 pts** | **3 490 pts** |

**Passage à l'échelle : 362,4 %.**

Exemple de sortie de `rust-z-cli.exe --bench` (même passage) :

```text
Rust-Z Bench 1.0 — 24/12/2026 10:01
Processeur : Intel(R) Core(TM) i5-7600K CPU @ 3.80GHz (4 threads)

Score mono-thread : 963 pts
Score multi-thread : 3 490 pts
Passage à l'échelle : 362,4 %

Test                                             Mono          Multi   Mono pts  Multi pts
Entiers (ALU)                            14,02 Gops/s   51,20 Gops/s        285      1 041
Virgule flottante (AVX2 + FMA)         121,62 GFLOP/s 453,37 GFLOP/s        283      1 054
Chiffrement AES-128 (AES-NI)                6,47 GB/s     23,26 GB/s        195        699
Hachage SHA-256 (logiciel)                   242 Mo/s       840 Mo/s        200        694

Échelle Rust-Z maison (1 000 pts = référence i5-7600K), non comparable aux scores CPU-Z.
```

Les scores varient de quelques pourcents d'un passage à l'autre selon la charge système, la température et les limites de puissance — un passage multi-thread mesuré pendant qu'une autre tâche occupe le processeur peut chuter nettement. Fermez les applications gourmandes pour une mesure représentative.

### Historique

Chaque passage terminé (interface graphique ou `rust-z-cli --bench`) est enregistré dans :

```text
%APPDATA%\Rust-Z\bench_history.json
```

Les 25 derniers passages sont conservés ; chaque résultat est estampillé avec le nom du processeur, affiché dans l'info-bulle du graphique. Le bouton **Effacer l'historique** supprime le fichier.

## Ligne de commande

`rust-z-cli.exe` expose les mêmes données sans interface graphique :

```text
Rust-Z — clone de CPU-Z en Rust (Windows x64)

USAGE :
    rust-z-cli [OPTION]

OPTIONS :
    --dump, -d      Affiche le rapport matériel complet en texte
    --json, -j      Affiche le rapport matériel complet en JSON
    --bench, -b     Lance le benchmark CPU (mono + multi) et l'enregistre
    --gui, -g       Lance l'interface graphique
    --help, -h      Affiche cette aide
    --version, -V   Affiche la version
```

## Sources de détection

| Information | Source native |
|---|---|
| Processeur, caches, jeux d'instructions, fréquences de base / turbo | Instruction `CPUID` : feuilles 0, 1, 4, 7 (sous-feuilles 0 et 1), 0x16, 0x80000000 à 0x80000008 et 0x8000001D (repli registre `ProcessorNameString` pour le nom) |
| Nombre de cœurs physiques et de threads logiques | `GetLogicalProcessorInformationEx` |
| BIOS, carte mère, système, emplacements et modules mémoire | Table brute `SMBIOS` fournie par le firmware (`GetSystemFirmwareTable`), types 0, 1, 2, 16 et 17 |
| Mode de démarrage | `GetFirmwareType`, avec repli sur la valeur registre `PEFirmwareType` |
| Chipset et pont sud | Clé registre `HKLM\SYSTEM\CurrentControlSet\Enum\PCI`, résolution par table `pci.ids` embarquée |
| Mémoire installée / utilisable | `GlobalMemoryStatusEx` et agrégation des modules SMBIOS |
| Fréquence courante des cœurs | `CallNtPowerInformation` (`ProcessorInformation`) |
| Cartes graphiques, pilotes, mémoire dédiée | Classe de périphériques « Display » du registre Windows + `EnumDisplayDevicesW` |
| Affichage courant | `EnumDisplaySettingsW` |
| Système d'exploitation | Registre Windows : nom du produit, version d'affichage, build (`CurrentBuild` + `UBR`) et architecture |
| Horodatage local | `GetLocalTime` |

L'identification du chipset repose sur une table `pci.ids` embarquée dans le binaire (une sélection des couples vendor:device utiles) ; elle ne remplace pas une base externe.

## Limites assumées

Rust-Z n'affiche que ce qu'il peut réellement lire. Quand une valeur n'est pas accessible, elle est signalée comme telle au lieu d'être inventée.

- **Timings SPD fins (CAS#, tRCD, tRP, tRAS, Command Rate, tRFC, profils XMP/JEDEC)** : Windows n'expose pas les registres SMBus des barrettes depuis l'espace utilisateur, et Rust-Z n'installe aucun pilote noyau. L'onglet SPD décrit donc les modules à partir du SMBIOS (type 17) : taille, type, vitesses, tension, rang, largeur de bus, fabricant, référence. Les timings fins sont affichés « Non accessible ».
- **TDP et technologie de gravure** : valeurs *indicatives*, déduites du nom commercial et du nom de code du processeur, jamais lues sur le silicium.
- **Canaux mémoire** : déduits de l'emplacement des modules (ChannelA/B-DIMMx) et de leur nombre ; l'interface le signale par la mention « déduit ».
- **Fréquence en direct** : lue via le limiteur de puissance Windows ; le plafond observé dépend de la charge, de la température et du refroidissement. Le multiplicateur et le bus sont dérivés de cette lecture.
- **Graphismes** : aucune fréquence GPU, température ou consommation n'est affichée, car le registre Windows ne les expose pas sans pilote dédié. La mémoire dédiée manque pour les cartes intégrées (mémoire partagée).
- **SMBIOS partiel** : si le firmware fournit des champs génériques ou absents (par exemple les informations système de type 1), l'onglet Carte mère l'indique et n'affiche pas de valeurs creuses.
- **Champs absents** : chaque champ non détecté affiche « Non détecté », « Non renseigné » ou « Non accessible » selon le cas ; les avertissements de collecte sont listés dans l'onglet À propos et dans le rapport exporté.
- **Cible** : Windows x86-64 uniquement (CPUID, SMBIOS, registre et API Win32) ; le projet refuse de compiler sur une autre cible.

## Compiler soi-même

Prérequis : Rust stable (édition 2024, `rustc` ≥ 1.95) et une cible Windows x86-64 (`stable-x86_64-pc-windows-gnu` ou `stable-x86_64-pc-windows-msvc`).

```powershell
cargo run --release --bin rust-z          # interface graphique
cargo run --release --bin rust-z-cli -- --dump
cargo run --release --bin rust-z-cli -- --json
cargo run --release --bin rust-z-cli -- --bench
cargo test --lib                          # 30 tests (parsing, calculs, benchmark, collecte réelle)
cargo build --release                     # produit target\release\rust-z.exe et rust-z-cli.exe
.\scripts\package.ps1                     # → dist\rust-z-v1.0.0-windows-x86_64.zip (binaires + README + LICENSE)
```

> **Important** : le benchmark est calibré pour les builds `--release`. En profil `debug`, les charges de calcul sont plus lentes et les scores ne sont pas représentatifs (environ 887 / 3 381 pts au lieu de 963 / 3 490 pts sur la machine de test).

Les deux exécutables produits ne dépendent que des DLL système de Windows (aucune DLL à copier, aucun runtime à installer).

## Structure du projet

```text
src/
├── main.rs            binaire graphique rust-z.exe (sous-système Windows, sans console)
├── bin/cli.rs         binaire console rust-z-cli.exe (--dump, --json, --bench, --gui)
├── lib.rs             constantes de l'application et modules
├── app.rs             interface egui : état, en-tête, onglets, benchmark en arrière-plan
├── theme.rs           thème visuel : palette, polices Segoe UI / Consolas, cartes, puces, boutons, icône
├── bench.rs           benchmark (ALU, FPU AVX2/FMA, AES-NI, SHA-256), échelle, historique
├── report.rs          rapports texte / JSON / benchmark
├── format.rs          mise en forme française (unités, virgule décimale, dates, tailles)
└── hardware/
    ├── mod.rs         collecte et assemblage du rapport
    ├── model.rs       structures de données (CPU, carte mère, mémoire, SPD, GPU, OS…)
    ├── cpuid.rs       CPUID brut, décodage, noms de code, caches, jeux d'instructions
    ├── smbios.rs      lecture et analyse des tables SMBIOS (types 0, 1, 2, 16, 17)
    ├── chipset.rs     identification du chipset et du pont sud via les appareils PCI
    ├── chipset_ids.rs table pci.ids embarquée
    ├── memory.rs      mémoire système, canaux, fréquence courante des cœurs
    ├── gpu.rs         cartes graphiques et affichage
    ├── registry.rs    accès registre Windows (Chaîne, DWORD, Multi-SZ, QWORD)
    └── system.rs      topologie CPU, mode de démarrage, version de Windows
scripts/
└── package.ps1        construit l'archive de release Windows x86-64
assets/                captures d'écran des sept onglets
```

## Licence

MIT — voir [LICENSE](LICENSE).

Rust-Z est un projet indépendant, sans affiliation avec CPUID. CPU-Z est une marque de CPUID ; Rust-Z ne reprend ni son code, ni ses ressources graphiques, ni sa base de données. Les noms de produits cités appartiennent à leurs propriétaires respectifs. Les informations sont fournies telles quelles, sans garantie.

---

Fait avec 🦀 et beaucoup de `cpuid_count`.
