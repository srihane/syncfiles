# SyncFiles

Un petit exécutable Rust (~5 Mo) qui synchronise des dossiers entre plusieurs machines, à la manière de Syncthing, avec une interface web locale moderne.

## Démarrer

SyncFiles tourne **en arrière-plan** : aucune fenêtre à garder ouverte.

**macOS — application** (aucun Terminal, aucune icône dans le Dock) :

```bash
./scripts/build-macos-app.sh   # crée dist/SyncFiles.app, à glisser dans Applications
```

**Ligne de commande** (macOS, Linux, Windows) :

```bash
cargo build --release
./target/release/syncfiles            # lance en arrière-plan et ouvre l'interface
```

| Commande | Rôle |
|---|---|
| `syncfiles` ou `syncfiles start` | Lance en arrière-plan ; le terminal peut être fermé |
| `syncfiles stop` | Arrête SyncFiles |
| `syncfiles status` | État : dossiers, machines, lancement au démarrage |
| `syncfiles open` | Ouvre l'interface dans le navigateur |
| `syncfiles autostart on\|off` | Lancement automatique à l'ouverture de session |
| `syncfiles pause <dossier>` / `resume <dossier>` | Suspend / reprend la synchro d'un dossier |
| `syncfiles versions <dossier>` | Liste les points de restauration |
| `syncfiles snapshot <dossier>` | Crée un point de restauration maintenant |
| `syncfiles rollback <dossier> <n°>` | Rembobine le dossier vers un point (voir ci-dessous) |
| `syncfiles run` | Au premier plan, journaux dans le terminal (débogage) |

`<dossier>` : le nom affiché, l'identifiant ou le chemin du dossier.

Les mêmes actions existent dans l'interface : ⚙ **Réglages** (nom, lancement au démarrage) et ⏻ **Arrêter SyncFiles**.
En arrière-plan, les journaux sont écrits dans `syncfiles.log` du dossier de configuration.

## Premiers pas

L'interface s'ouvre sur `http://localhost:8484`. Lancez SyncFiles sur une autre machine du même réseau :

1. **Machines** → l'autre machine apparaît dans « À proximité » → **Associer**.
2. Sur l'autre machine, vérifiez que le **code à 6 chiffres** est identique, puis **Accepter**.
3. **Dossiers** → **Ajouter un dossier** → choisissez le dossier, les machines, et la règle en cas de conflit.
4. L'autre machine reçoit une invitation et choisit où placer le dossier. C'est tout.

## Options

Valables pour toutes les commandes.

| Option | Défaut | Rôle |
|---|---|---|
| `--home <dossier>` | `~/Library/Application Support/SyncFiles` (macOS) | Configuration, identité et index |
| `--ui-port <port>` | `8484` | Interface web (écoute uniquement sur 127.0.0.1) |
| `--sync-port <port>` | `22100` | Synchronisation entre machines (TCP, à autoriser dans le pare-feu) |
| `--no-browser` | | Ne pas ouvrir le navigateur |
| `--no-discovery` | | Désactiver la découverte mDNS (association par adresse uniquement) |

Les ports par défaut diffèrent de ceux de Syncthing (8384/22000) pour que les deux puissent tourner ensemble.

## Points de restauration et retour en arrière

Une suppression ou une corruption sur une machine est recopiée sur les autres : c'est le principe de la synchronisation. Pour pouvoir revenir en arrière, **chaque machine garde ses propres points de restauration**, celle qui envoie comme celles qui reçoivent :

- un point **automatique par heure** et par dossier (seulement s'il y a eu des changements) : tous gardés **48 h**, puis **un par jour** pendant **30 jours** ;
- un point **manuel** quand vous voulez (bouton « Créer un point maintenant » ou `syncfiles snapshot`) ;
- stockés dans le dossier de configuration (`snapshots/`), **pas** dans le dossier synchronisé : ils ne sont pas eux-mêmes synchronisés ;
- contenu découpé en blocs dédupliqués : un fichier inchangé ne coûte rien d'un point à l'autre.

**Récupérer une version sans rien changer** (menu ⋯ → « Historique des versions » → choisir le moment → « En faire une copie dans un nouveau dossier ») : la version choisie est copiée dans un **nouveau dossier**, en dehors du dossier synchronisé. La synchro continue et les autres machines ne reçoivent rien. C'est le bon réflexe si une machine a abîmé des fichiers : on reprend une copie saine depuis n'importe quelle autre.

**Un dossier se dit « à jour » alors que des fichiers manquent ?** Menu ⋯ de la carte du dossier → « Réinitialiser la synchro » : la machine oublie ce qu'elle savait du dossier (y compris les suppressions passées), relit tous les fichiers et redemande la liste complète aux autres, comme pour un partage neuf. Rien n'est supprimé : les fichiers identiques ne sont pas retéléchargés, les manquants sont récupérés, et chaque différence passe par la règle de conflit.

**Rembobiner un dossier** (menu ⋯ → « Historique des versions » → « Remettre le dossier dans cet état », ou en ligne de commande) :

```bash
syncfiles versions Compta         # liste numérotée, 1 = la plus récente
syncfiles rollback Compta 3       # aperçu des changements, puis confirmation
# … vérifiez le dossier …
syncfiles resume Compta           # envoie la version restaurée aux autres machines
```

1. La synchro du dossier est **mise en pause** : les autres machines ne sont pas touchées.
2. Un point **« avant restauration »** est créé : la restauration peut elle-même être annulée.
3. Le dossier est remis exactement dans l'état choisi (fichiers recréés, remplacés, ou supprimés s'ils n'existaient pas). Tous les fichiers sont relus, ce qui détecte aussi une corruption silencieuse.
4. À la **reprise**, la version restaurée devient la plus récente et remplace la version abîmée sur les autres machines.

## Règles en cas de conflit

Choisies à chaque partage (dossier ↔ machine), modifiables ensuite ; l'autre machine est mise à jour automatiquement.

- **Garder les deux** : la version perdante devient `fichier.sync-conflict-AAAAMMJJ-HHMMSS-XXXX.ext`.
- **La plus récente gagne**.
- **Cette machine gagne** / **L'autre machine gagne**.
- **Me demander** : le conflit s'affiche dans l'interface avec « Garder la mienne / l'autre / les deux ».

Une modification l'emporte toujours sur une suppression concurrente (avec « Garder les deux » et « La plus récente gagne »).

## Fonctionnement

- **Identité** : certificat auto-signé par machine ; le Device ID est son empreinte SHA-256.
- **Transport** : TLS 1.3 mutuel. Seules les machines associées peuvent échanger ; le code d'appairage est dérivé des deux empreintes, ce qui déjoue une interception.
- **Découverte** : mDNS (`_syncfiles._tcp.local`) sur le réseau local, ou association par adresse IP.
- **Index** : par fichier, taille, date, hash BLAKE3, blocs de 128 Ko et *version vector*. Seuls les blocs manquants sont transférés, puis vérifiés et écrits de façon atomique (fichier temporaire + renommage).
- **Détection** : surveillance du disque (FSEvents/inotify) + rescan toutes les 60 s.
- **Sécurité des données** : un fichier modifié localement mais pas encore analysé n'est jamais écrasé ; une erreur de lecture du disque n'est jamais interprétée comme une suppression.

Fichiers ignorés par défaut : `.DS_Store`, `Thumbs.db`, `desktop.ini`, `~$*`. Ajoutez vos motifs (glob) dans un fichier `.syncignore` à la racine du dossier.

## Limites actuelles

- Les dossiers vides et les liens symboliques ne sont pas synchronisés.
- Pas de relais Internet : les machines doivent pouvoir se joindre directement (même réseau, VPN, ou port ouvert).
- Les points de restauration sont quotidiens : une modification faite puis abîmée dans la même journée, avant le point suivant, n'est pas récupérable (créez un point manuel avant une opération risquée).
- Les points de restauration d'un dossier retiré de la synchro sont conservés (dossier `snapshots/` de la configuration).

## Développement

```bash
cargo test   # tests unitaires + test d'intégration à deux nœuds (appairage, synchro, conflits)
```

Code : `src/app.rs` (orchestration), `src/net.rs` (TLS et protocole), `src/index.rs` (scan et version vectors), `src/sync.rs` (décisions et conflits), `src/web.rs` (API), `ui/` (interface embarquée dans le binaire).
