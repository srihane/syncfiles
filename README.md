# SyncFiles

Un petit exécutable Rust (~5 Mo) qui synchronise des dossiers entre plusieurs machines, à la manière de Syncthing, avec une interface web locale moderne.

## Démarrer

```bash
cargo build --release
./target/release/syncfiles
```

Le navigateur s'ouvre sur `http://localhost:8484`. Lancez SyncFiles sur une autre machine du même réseau :

1. **Machines** → l'autre machine apparaît dans « À proximité » → **Associer**.
2. Sur l'autre machine, vérifiez que le **code à 6 chiffres** est identique, puis **Accepter**.
3. **Dossiers** → **Ajouter un dossier** → choisissez le dossier, les machines, et la règle en cas de conflit.
4. L'autre machine reçoit une invitation et choisit où placer le dossier. C'est tout.

## Options

| Option | Défaut | Rôle |
|---|---|---|
| `--home <dossier>` | `~/Library/Application Support/SyncFiles` (macOS) | Configuration, identité et index |
| `--ui-port <port>` | `8484` | Interface web (écoute uniquement sur 127.0.0.1) |
| `--sync-port <port>` | `22100` | Synchronisation entre machines (TCP, à autoriser dans le pare-feu) |
| `--no-browser` | | Ne pas ouvrir le navigateur |
| `--no-discovery` | | Désactiver la découverte mDNS (association par adresse uniquement) |

Les ports par défaut diffèrent de ceux de Syncthing (8384/22000) pour que les deux puissent tourner ensemble.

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
- Pas d'historique des versions supprimées.

## Développement

```bash
cargo test   # tests unitaires + test d'intégration à deux nœuds (appairage, synchro, conflits)
```

Code : `src/app.rs` (orchestration), `src/net.rs` (TLS et protocole), `src/index.rs` (scan et version vectors), `src/sync.rs` (décisions et conflits), `src/web.rs` (API), `ui/` (interface embarquée dans le binaire).
