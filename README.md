# SyncFiles

Un petit exécutable Rust (~5 Mo) qui synchronise des dossiers entre plusieurs machines, à la manière de Syncthing.

Tout se pilote de **deux façons équivalentes** :

- **l'interface web locale** sur `http://localhost:8484`, pour un poste avec écran ;
- **la ligne de commande** `syncfiles …`, pour un serveur sans écran, une connexion SSH ou des scripts.

Les deux parlent au même service en arrière-plan : une action faite dans l'une se voit aussitôt dans l'autre. Vous pouvez donc piloter un serveur en ligne de commande depuis votre PC, dont l'interface est graphique, et inversement.

## Sommaire

1. [Installer et démarrer](#1-installer-et-démarrer)
2. [Premiers pas avec l'interface](#2-premiers-pas-avec-linterface)
3. [Premiers pas en ligne de commande (serveur)](#3-premiers-pas-en-ligne-de-commande-serveur)
4. [Prendre la main sur une autre machine](#4-prendre-la-main-sur-une-autre-machine)
5. [Couper et relancer la synchronisation](#5-couper-et-relancer-la-synchronisation)
   · [Bureau à distance](#bureau-à-distance)
6. [Référence complète des commandes](#6-référence-complète-des-commandes)
7. [Installer sur un serveur (Linux, Windows, macOS)](#7-installer-sur-un-serveur)
8. [Points de restauration et retour en arrière](#8-points-de-restauration-et-retour-en-arrière)
9. [Règles en cas de conflit](#9-règles-en-cas-de-conflit)
10. [Sécurité](#10-sécurité)
11. [Fonctionnement](#11-fonctionnement)
12. [Dépannage](#12-dépannage)
13. [Limites actuelles](#13-limites-actuelles)
14. [Développement](#14-développement)

---

## 1. Installer et démarrer

SyncFiles tourne **en arrière-plan** : aucune fenêtre à garder ouverte.

**macOS, en application** (pas de Terminal, pas d'icône dans le Dock) :

```bash
./scripts/build-macos-app.sh   # crée dist/SyncFiles.app, à glisser dans Applications
```

**En ligne de commande** (macOS, Linux, Windows) :

```bash
cargo build --release
./target/release/syncfiles            # lance en arrière-plan et ouvre l'interface
```

Les exécutables tout prêts (Windows, macOS universel, Linux x64) sont publiés dans les [Releases GitHub](https://github.com/srihane/syncfiles/releases/latest).

### Mettre à jour SyncFiles

À partir de la version 0.10.0, SyncFiles vérifie la dernière version stable sur GitHub au démarrage puis toutes les 12 heures. Si une version plus récente est disponible, cliquez sur **Mettre à jour…**, puis sur **Installer et redémarrer**. Vous pouvez aussi choisir **Plus tard** et revenir dans **Réglages → Mises à jour**. Chaque machine se met à jour séparément.

La vérification contacte GitHub sans jeton et sans envoyer les noms ou le contenu de vos dossiers. Si GitHub est inaccessible, la synchronisation continue. Pour désactiver les vérifications automatiques, définissez la variable d’environnement `SYNCFILES_NO_UPDATE_CHECK=1` avant de lancer le service.

Après confirmation, SyncFiles contrôle la taille et l’empreinte SHA-256 publiées par GitHub et vérifie que les dossiers sont libres avant de remplacer l’application. Si une opération est en cours, réessayez une fois celle-ci terminée. En cas de droits insuffisants, utilisez le lien de téléchargement manuel. Les versions antérieures à la 0.10.0 nécessitent une première installation manuelle.

### Commandes de base

| Commande | Rôle |
|---|---|
| `syncfiles` ou `syncfiles start` | Lance le service en arrière-plan ; le terminal peut être fermé |
| `syncfiles stop` | Arrête le service |
| `syncfiles status` | État complet : dossiers, machines, prises de main, **demandes en attente** |
| `syncfiles open` | Ouvre l'interface dans le navigateur |
| `syncfiles update` | Vérifie la dernière version stable sur GitHub |
| `syncfiles update --install` | Installe la mise à jour disponible et redémarre le service local |
| `syncfiles run` | Lance au premier plan, journaux dans le terminal (débogage, service systemd) |

En arrière-plan, les journaux sont écrits dans `syncfiles.log`, dans le dossier de configuration.

### Options communes

Elles valent pour **toutes** les commandes et se placent avant ou après la commande.

| Option | Défaut | Rôle |
|---|---|---|
| `--home <dossier>` | voir ci-dessous | Configuration, identité, index, points de restauration |
| `--ui-port <port>` | `8484` | Interface web **et** dialogue entre les commandes et le service (uniquement sur 127.0.0.1) |
| `--sync-port <port>` | `22100` | Synchronisation entre machines (TCP, à autoriser dans le pare-feu) |
| `--no-browser` | | Ne pas ouvrir le navigateur (à utiliser sur un serveur) |
| `--no-discovery` | | Désactiver la découverte mDNS (association par adresse IP uniquement) |

Dossier de configuration par défaut :

| Système | Emplacement |
|---|---|
| macOS | `~/Library/Application Support/SyncFiles` |
| Linux | `~/.config/syncfiles` |
| Windows | `%APPDATA%\SyncFiles\config` |

> **Important.** Les commandes (`status`, `device`, `control`…) s'adressent au service lancé sur le **même `--ui-port`**. Si vous avez lancé le service avec `--ui-port 9000`, ajoutez `--ui-port 9000` à chaque commande.

Les ports par défaut diffèrent de ceux de Syncthing (8384 et 22000) pour que les deux puissent tourner ensemble.

---

## 2. Premiers pas avec l'interface

L'interface s'ouvre sur `http://localhost:8484`. Lancez SyncFiles sur une autre machine du même réseau, puis :

1. **Machines** → l'autre machine apparaît dans « À proximité » → **Associer**.
2. Sur l'autre machine, vérifiez que le **code à 6 chiffres** est identique, puis cliquez sur **Accepter**.
3. **Dossiers** → **Ajouter un dossier** → choisissez le dossier, les machines et la règle en cas de conflit.
4. L'autre machine reçoit une invitation et choisit où placer le dossier. Pour le choisir vous-même à sa place, voir [Prendre la main](#4-prendre-la-main-sur-une-autre-machine).
5. Pour changer la [règle de conflit](#9-règles-en-cas-de-conflit), cliquez sur **Modifier** en bas de la carte du dossier, choisissez la nouvelle règle et enregistrez.

Les mêmes réglages existent dans l'interface : ⚙ **Réglages** (nom de la machine, lancement au démarrage) et ⏻ **Arrêter SyncFiles**.

---

## 3. Premiers pas en ligne de commande (serveur)

Exemple complet : un PC « Bureau » (avec ou sans interface) et un serveur « Serveur » (SSH uniquement, adresse `192.168.1.50`).

### Sur le serveur

```bash
syncfiles start --no-browser       # lance le service en arrière-plan
syncfiles status                   # affiche son nom, son identifiant et son adresse (ex. 192.168.1.50:22100)
```

Pour un démarrage automatique au boot, voir [Installer sur un serveur](#7-installer-sur-un-serveur).

### 1) Associer les deux machines

Sur **Bureau** :

```bash
syncfiles device pair 192.168.1.50          # ou son nom, ou le début de son identifiant s'il est sur le même réseau
```

```
Demande envoyée.
Code : 368 530   (doit être identique sur « Serveur »)
Sur l'autre machine : syncfiles device accept "Bureau" --code 368530
En attente de l'acceptation… (Ctrl+C pour arrêter d'attendre)
```

Sur **Serveur** :

```bash
syncfiles device list                        # montre la demande et le code reçu
syncfiles device accept Bureau --code 368530
```

Le code n'est accepté que s'il correspond **exactement** à celui affiché sur Bureau. Cela garantit qu'aucune machine ne s'est intercalée entre les deux. Sans `--code`, la commande affiche le code et demande confirmation (`--yes` pour ne pas demander).

Sur Bureau, la commande se termine par `« Serveur » est associée.`

### 2) Partager un dossier

Sur **Bureau** :

```bash
syncfiles folder add ~/Documents/Compta --share Serveur
```

### 3) Accepter l'invitation sur le serveur

Deux possibilités :

- **sur le serveur lui-même** :

  ```bash
  syncfiles invite list
  syncfiles invite accept Compta --path /srv/data/Compta
  ```

- **depuis Bureau, sans toucher au serveur**, grâce à la [prise de main](#4-prendre-la-main-sur-une-autre-machine).

La synchronisation démarre dès que l'invitation est acceptée.

---

## 4. Prendre la main sur une autre machine

Prendre la main sur une machine associée permet, **depuis votre machine** :

- de **parcourir ses dossiers et ses disques** (noms de dossiers uniquement) ;
- de **choisir où elle enregistre** un dossier que vous lui partagez (cela accepte l'invitation là-bas) ;
- de **mettre en pause et relancer** sur elle un dossier partagé avec vous.

Elle **ne permet pas** de lire, copier, modifier ou supprimer ses fichiers, ni de toucher à ses autres dossiers.

La machine pilotée doit donner son accord, de l'une de ces deux façons :

| Façon | Quand l'utiliser | Côté machine pilotée | Côté machine qui pilote |
|---|---|---|---|
| **Accepter la demande** | Quelqu'un est devant la machine, ou connecté en SSH | Bouton **Accepter**, ou `syncfiles control accept <machine>` | **Prendre la main**, ou `syncfiles control request <machine>` |
| **Code d'accès** | Personne devant la machine au moment voulu : on transmet un code (téléphone, message…) | **Machines → Code d'accès**, ou `syncfiles control code` | Saisir le code dans **Prendre la main**, ou `syncfiles control request <machine> --code <code>` |

Le **code d'accès** :

- fait 6 chiffres (`768-158`, les tirets et espaces sont ignorés) ;
- est valable **10 minutes** et **une seule fois** ;
- est annulé, comme tous les codes en cours, après **5 essais faux** ;
- ne sert qu'avec une machine **déjà associée** : il ne remplace pas l'association.

La prise de main **s'arrête** :

- quand la machine qui pilote clique sur **Rendre la main** (`syncfiles control end <machine>`) ;
- quand la machine pilotée clique sur **Reprendre la main** (`syncfiles control end <machine>` aussi) ;
- à la déconnexion ou au redémarrage de l'une des deux machines : il faut alors la redemander.

### Avec l'interface

1. **Machines** → **Prendre la main** sur la machine voulue (elle doit être en ligne). Saisissez un code d'accès si vous en avez un, puis **Demander**.
2. Sans code, sur l'autre machine, une demande s'affiche → **Accepter**.
3. Partagez un dossier avec elle : la fenêtre « Où enregistrer… sur cette machine ? » s'ouvre aussitôt.
   - **Parcourir…** affiche ses dossiers et ses disques ;
   - **Enregistrer là-bas** accepte l'invitation à cet emplacement.
4. Une invitation déjà envoyée se règle en cliquant sur la machine dans la carte du dossier (« choisir l'emplacement… »).
5. Menu ⋯ du dossier → **Mettre en pause sur « … »** / **Reprendre sur « … »**.

### En ligne de commande

**Avec un code d'accès** (personne n'a besoin d'être sur le serveur au moment de la prise de main) :

```bash
# Sur Serveur (par exemple par la personne qui l'administre, plus tôt) :
syncfiles control code
#   Code de prise de main : 768-158
#   Valable une seule fois, jusqu'à 13:20. Sur l'autre machine :
#     syncfiles control request "Serveur" --code 768-158

# Sur Bureau :
syncfiles control request Serveur --code 768-158
#   Vous avez la main sur « Serveur ».
```

**Sans code** (quelqu'un accepte sur le serveur) :

```bash
# Sur Bureau : la commande attend la réponse (5 minutes au plus ; --no-wait pour ne pas attendre)
syncfiles control request Serveur

# Sur Serveur :
syncfiles control status           # « Bureau » demande la main → syncfiles control accept "Bureau"
syncfiles control accept Bureau    # ou : syncfiles control refuse Bureau
```

**Choisir l'emplacement sur le serveur** (depuis Bureau) :

```bash
syncfiles control browse Serveur                   # son dossier personnel, ses sous-dossiers et ses disques
syncfiles control browse Serveur /srv/data
syncfiles control browse Serveur "~/Documents"     # « ~ » = dossier personnel du SERVEUR : gardez les guillemets

# Partager puis placer en une seule commande :
syncfiles folder share Compta Serveur --place /srv/data/Compta

# Ou, pour une invitation déjà envoyée :
syncfiles control place Serveur Compta /srv/data/Compta
```

> **Attention aux guillemets avec `~`.** Sans guillemets, votre shell remplace `~` par **votre** dossier personnel (ex. `/Users/vous`) avant que SyncFiles ne le voie. Avec des guillemets (`"~/Documents"`), c'est le dossier personnel de **l'autre machine** qui est utilisé.

Le dossier est créé s'il n'existe pas. S'il contient déjà des fichiers, ils sont fusionnés avec ceux du partage, en suivant la règle de conflit.

**Pause, reprise, fin** :

```bash
syncfiles control pause  Serveur Compta     # met « Compta » en pause sur le serveur
syncfiles control resume Serveur Compta     # le relance
syncfiles control end    Serveur            # rend la main
```

---

## 5. Couper et relancer la synchronisation

Plusieurs niveaux, du plus léger au plus définitif :

| Besoin | Interface | Ligne de commande | Effet |
|---|---|---|---|
| Suspendre un dossier **ici** | ⋯ → Mettre en pause | `syncfiles pause Compta` | Cette machine n'envoie plus ses changements et ne télécharge plus ceux des autres. L'échange de ce dossier s'arrête dans les deux sens, avec **toutes** les machines. |
| Le relancer **ici** | ⋯ → Reprendre | `syncfiles resume Compta` | Relit le dossier, envoie ce qui a changé pendant la pause et récupère ce qui a changé ailleurs (règle de conflit en cas de modification des deux côtés). |
| Suspendre / relancer **sur l'autre machine** | ⋯ → Mettre en pause sur « … » | `syncfiles control pause/resume Serveur Compta` | Pareil, mais sur l'autre machine. Demande la prise de main. |
| Arrêter le partage avec **une** machine | Partager → Retirer | `syncfiles folder unshare Compta Serveur` | Les fichiers restent des deux côtés. Pour reprendre : repartager (et, avec la main, `--place`). |
| Arrêter la synchro du dossier | ⋯ → Arrêter la synchro | `syncfiles folder remove Compta` | Le dossier reste sur le disque ; seule la synchro s'arrête. |
| Tout arrêter sur cette machine | ⏻ | `syncfiles stop` | Le service s'arrête ; tout reprend au prochain `syncfiles start`. |

À savoir :

- **Pendant votre pause, les autres machines continuent** d'enregistrer leurs propres modifications. Elles vous arrivent quand vous relancez.
- **Une pause faite sur l'autre machine** (par quelqu'un sur place, ou par vous avec la main) ne peut être relancée que par elle, ou par vous si vous avez la main.
- La pause **survit au redémarrage** : un dossier en pause le reste jusqu'à ce qu'on le relance.

### Bureau à distance

Pour **voir et contrôler l'écran** d'une machine associée (comme TeamViewer), SyncFiles ouvre l'outil installé, déjà dirigé vers l'adresse de cette machine. L'image, le clavier et la souris passent par cet outil, pas par SyncFiles.

**Machines** → **Bureau à distance** sur la machine voulue, ou `syncfiles device desktop <machine> --with <outil>` :

| Outil | `--with` | Vers | À préparer |
|---|---|---|---|
| RustDesk (défaut) | `rustdesk` | Windows, Mac, Linux | [RustDesk](https://rustdesk.com) installé sur les deux machines. Indiquez l'**ID RustDesk** de l'autre machine (`--id 123456789`), ou laissez vide pour passer par son adresse IP : il faut alors activer là-bas RustDesk → Paramètres → Sécurité → « Activer l'accès direct par IP » |
| Bureau à distance Windows | `rdp` | PC Windows Pro / Server | Bureau à distance activé sur le PC (Paramètres → Système → Bureau à distance). Depuis un Mac : application « Windows App » (Mac App Store). SyncFiles écrit un fichier `.rdp` dans `remote-desktop/` du dossier de configuration et l'ouvre |
| Partage d'écran | `vnc` | Mac | Sur le Mac distant : Réglages Système → Général → Partage → Partage d'écran. Depuis Windows ou Linux, il faut un client VNC |
| Terminal SSH | `ssh` | Serveurs | Serveur SSH sur l'autre machine. L'interface affiche la commande à copier ; `syncfiles device desktop Serveur --with ssh --user admin` lance directement la connexion |

L'interface mémorise, pour chaque machine, le dernier outil et l'ID RustDesk utilisés.

---

## 6. Référence complète des commandes

`<dossier>` : le nom affiché (sans tenir compte des majuscules), l'identifiant ou le chemin du dossier.
`<machine>` : le nom de la machine (sans tenir compte des majuscules), son identifiant complet, ou le début de son identifiant (4 caractères au moins).
Toutes les commandes ont une aide : `syncfiles <commande> --help`, par exemple `syncfiles control place --help`.

### Service

| Commande | Rôle |
|---|---|
| `syncfiles start` | Lance le service en arrière-plan (ouvre l'interface, sauf avec `--no-browser`) |
| `syncfiles stop` | Arrête le service |
| `syncfiles run` | Lance le service au premier plan (Ctrl+C pour arrêter) |
| `syncfiles status` | État : dossiers, machines, prises de main, demandes en attente et commande pour y répondre |
| `syncfiles open` | Ouvre l'interface dans le navigateur |
| `syncfiles autostart [on\|off]` | Lancement à l'ouverture de **session** (sur un serveur, préférez systemd ou une tâche planifiée : voir §7) |
| `syncfiles update [--install]` | Vérifie la dernière version stable. Avec `--install`, installe la mise à jour et redémarre le service local. |

### Machines — `syncfiles device …`

| Commande | Rôle |
|---|---|
| `device list` | Cette machine (nom, identifiant, adresse), machines associées, machines à proximité, demandes en attente |
| `device pair <machine\|adresse[:port]>` | Demande l'association, affiche le code et attend l'acceptation (`--no-wait` pour ne pas attendre). Port par défaut : 22100 |
| `device accept <machine> [--code C] [--yes]` | Accepte une demande d'association. Avec `--code`, refuse si le code ne correspond pas |
| `device refuse <machine>` | Refuse une demande d'association |
| `device remove <machine>` | Retire une machine associée (aucun fichier supprimé) |
| `device desktop <machine> [--with rustdesk\|rdp\|vnc\|ssh] [--id ID] [--user U]` | Ouvre le [bureau à distance](#bureau-à-distance) vers la machine ; avec `ssh`, s'y connecte dans ce terminal |

### Dossiers — `syncfiles folder …`

| Commande | Rôle |
|---|---|
| `folder list` | Dossiers, identifiants, machines liées, règle de conflit, invitations en attente |
| `folder add <chemin> [--name N] [--share <machine>]… [--policy P] [--versions-dir D]` | Ajoute un dossier (créé s'il n'existe pas) et l'envoie aux machines indiquées |
| `folder share <dossier> <machine> [--policy P] [--place <chemin-là-bas>]` | Partage un dossier (ou change la règle d'un partage existant). Avec `--place` et la main : accepte aussitôt là-bas |
| `folder unshare <dossier> <machine>` | Arrête le partage avec une machine |
| `folder remove <dossier>` | Arrête la synchro du dossier (fichiers conservés) |
| `pause <dossier>` / `resume <dossier>` | Met en pause / relance la synchro du dossier sur cette machine |

`--policy` : `keep-both` (défaut), `newest`, `prefer-local`, `prefer-remote`, `ask`. Voir [Règles en cas de conflit](#9-règles-en-cas-de-conflit).

### Invitations reçues — `syncfiles invite …`

| Commande | Rôle |
|---|---|
| `invite list` | Invitations en attente (dossier, machine, règle proposée) |
| `invite accept <dossier> [--path P] [--from <machine>] [--policy P]` | Accepte et enregistre le dossier à `P` (par défaut `~/<nom>`). `--from` si deux machines partagent un dossier du même nom |
| `invite refuse <dossier> [--from <machine>]` | Refuse l'invitation |

### Prise de main — `syncfiles control …`

| Commande | Côté | Rôle |
|---|---|---|
| `control code` | piloté | Crée un code d'accès à usage unique, valable 10 minutes |
| `control accept <machine>` | piloté | Accepte une demande de prise de main |
| `control refuse <machine>` | piloté | Refuse une demande de prise de main |
| `control request <machine> [--code C] [--no-wait]` | pilote | Demande la main ; attend la réponse (5 min sans code, 20 s avec) |
| `control browse <machine> [chemin]` | pilote | Liste les sous-dossiers et les disques de l'autre machine |
| `control place <machine> <dossier> <chemin>` | pilote | Choisit où l'autre machine enregistre votre dossier (accepte l'invitation là-bas) |
| `control pause <machine> <dossier>` | pilote | Met le dossier en pause sur l'autre machine |
| `control resume <machine> <dossier>` | pilote | Le relance sur l'autre machine |
| `control end <machine>` | les deux | Met fin à la prise de main, ou annule une demande en attente |
| `control status` | les deux | Prises de main en cours et demandes en attente |

### Points de restauration

| Commande | Rôle |
|---|---|
| `auto-versions` | Affiche si les versions automatiques sont activées, et leur fréquence |
| `auto-versions on [--every 1h] [--max 2]` / `auto-versions off` | Active ou coupe les versions automatiques de tous les dossiers. `--every` : `5m`, `45m`, `1h`, `6h`… (de 5 minutes à 168 heures). `--max` : nombre de versions automatiques gardées par dossier |
| `auto-versions --every 30m` / `auto-versions --max 5` | Change seulement la fréquence, ou le maximum |
| `versions <dossier>` | Liste numérotée des points (1 = le plus récent) |
| `snapshot <dossier>` | Crée un point maintenant |
| `rollback <dossier> <n°\|identifiant> [--yes]` | Rembobine le dossier (aperçu, puis confirmation) |

### Utilisation dans des scripts

- Chaque commande renvoie le **code de sortie 0** si elle a réussi et **1** sinon, avec un message `Erreur : …` sur la sortie d'erreur.
- Les commandes qui demandent une confirmation ont une option pour s'en passer : hors d'un terminal, `device accept` échoue sans `--code` ni `--yes`, et `rollback` s'annule sans `--yes`.
- Les commandes qui attendent une réponse (`device pair`, `control request`) ont `--no-wait`.
- La sortie peut être filtrée sans souci (`syncfiles device list | grep Serveur`).

Exemple : préparer un serveur depuis un PC en une fois, avec un code transmis par l'administrateur :

```bash
#!/bin/sh
set -e
syncfiles control request Serveur --code "$CODE"
syncfiles folder add ~/Projets --name Projets
syncfiles folder share Projets Serveur --policy newest --place /srv/data/Projets
syncfiles control end Serveur
```

---

## 7. Installer sur un serveur

### Ce qu'il faut ouvrir

- **TCP 22100** (ou votre `--sync-port`) en entrée, dans le pare-feu du serveur.
- Rien d'autre : l'interface (8484) n'écoute que sur 127.0.0.1 et n'est **pas** joignable depuis le réseau.

La découverte automatique (mDNS) ne fonctionne que sur un même réseau local. Ailleurs (autre sous-réseau, VPN), associez par adresse : `syncfiles device pair 10.0.0.12`.

### Linux (systemd)

```bash
sudo cp syncfiles /usr/local/bin/
sudo useradd --system --create-home --home-dir /var/lib/syncfiles syncfiles   # facultatif : utilisateur dédié
```

`/etc/systemd/system/syncfiles.service` :

```ini
[Unit]
Description=SyncFiles
After=network-online.target
Wants=network-online.target

[Service]
User=syncfiles
ExecStart=/usr/local/bin/syncfiles run --no-browser
Restart=on-failure

[Install]
WantedBy=multi-user.target
```

```bash
sudo systemctl daemon-reload
sudo systemctl enable --now syncfiles
journalctl -u syncfiles -f            # journaux
syncfiles status                      # dialogue avec le service par 127.0.0.1:8484
```

L'utilisateur du service doit pouvoir écrire dans les dossiers synchronisés. Le dossier « ~ » de la prise de main est son dossier personnel (`/var/lib/syncfiles` dans l'exemple).

### Windows Server

Lancez `syncfiles.exe start --no-browser` à l'ouverture de session (`syncfiles autostart on`), ou créez une tâche planifiée « Au démarrage » qui exécute `syncfiles.exe run --no-browser`. Les commandes s'utilisent ensuite dans PowerShell ou `cmd` comme ailleurs.

> Sous Windows, `syncfiles.exe` est une application sans fenêtre (pour tourner discrètement en arrière-plan). En ligne de commande, il affiche ses messages dans la console qui l'a lancé, mais celle-ci peut réafficher son invite avant la fin du texte. Dans `cmd`, `start /wait syncfiles status` évite ce décalage.

### macOS

`syncfiles autostart on` installe un LaunchAgent (lancement à l'ouverture de session).

### Accéder à l'interface graphique d'un serveur

L'interface n'est jamais exposée sur le réseau. Pour l'utiliser quand même, ouvrez un tunnel SSH depuis votre PC :

```bash
ssh -L 8485:localhost:8484 utilisateur@serveur
```

puis ouvrez `http://localhost:8485` dans votre navigateur. Le plus souvent, la [prise de main](#4-prendre-la-main-sur-une-autre-machine) depuis votre propre interface suffit.

---

## 8. Points de restauration et retour en arrière

Une suppression ou une corruption sur une machine est recopiée sur les autres : c'est le principe de la synchronisation. Pour pouvoir revenir en arrière, **chaque machine peut garder ses propres points de restauration**, celle qui envoie comme celles qui reçoivent.

**Les versions automatiques sont désactivées par défaut.** Pour les activer : ⚙ **Réglages** → **Enregistrer les versions**, puis réglez :

- **Toutes les** *X* **minutes / heures** : 1 heure par défaut, de 5 minutes à 168 heures ;
- **Garder au maximum** *N* **versions par dossier** : **2** par défaut. Quand une nouvelle version automatique est créée, la plus ancienne au-delà de *N* est supprimée.

En ligne de commande :

```bash
syncfiles auto-versions on --every 1h --max 2
syncfiles auto-versions --every 45m      # change seulement la fréquence
syncfiles auto-versions off
```

Le réglage vaut pour tous les dossiers de cette machine, qui décide seule (chaque machine a le sien). Une fois coupées, plus aucune version automatique n'est créée ; celles qui existent restent consultables, dans la limite du maximum.

- un point **automatique** par dossier à la fréquence choisie, si les versions sont activées (seulement s'il y a eu des changements) : seuls les *N* plus récents sont gardés ;
- un point **manuel** quand vous voulez (bouton « Enregistrer maintenant » ou `syncfiles snapshot`) ; les points manuels et ceux créés juste avant une restauration **ne comptent pas** dans le maximum : ils sont gardés **30 jours** ;
- stockés dans le dossier de configuration (`snapshots/`), ou à l'emplacement choisi pour le dossier (⋯ → « Emplacement des versions », ou `--versions-dir`), **pas** dans le dossier synchronisé : ils ne sont pas eux-mêmes synchronisés ;
- contenu découpé en blocs dédupliqués : un fichier inchangé ne coûte rien d'un point à l'autre.

**Récupérer une version sans rien changer** (⋯ → « Historique des versions » → choisir le moment → « En faire une copie dans un nouveau dossier ») : la version choisie est copiée dans un **nouveau dossier**, en dehors du dossier synchronisé. La synchro continue et les autres machines ne reçoivent rien. C'est le bon réflexe si une machine a abîmé des fichiers : on reprend une copie saine depuis n'importe quelle autre.

**Un dossier se dit « à jour » alors que des fichiers manquent ?** ⋯ → « Réinitialiser la synchro » : la machine oublie ce qu'elle savait du dossier (y compris les suppressions passées), relit tous les fichiers et redemande la liste complète aux autres, comme pour un partage neuf. Rien n'est supprimé : les fichiers identiques ne sont pas retéléchargés, les manquants sont récupérés, et chaque différence passe par la règle de conflit.

**Rembobiner un dossier** (⋯ → « Historique des versions » → « Remettre le dossier dans cet état », ou en ligne de commande) :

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

---

## 9. Règles en cas de conflit

Depuis l’une ou l’autre machine, cliquez sur **Modifier** sur la ligne « Conflit avec… » du dossier, sélectionnez une règle et cliquez sur **Enregistrer**. Le menu **Partager → Règle** et la commande `syncfiles folder share <dossier> <machine> --policy …` restent disponibles.

La règle concerne uniquement ce dossier et cette paire de machines. Elle s’applique aussi aux conflits en attente. L’autre machine la reçoit immédiatement si elle est en ligne, sinon à la reconnexion. Si les deux machines ont modifié la règle hors ligne, elles retiennent la modification ayant la date la plus récente. À date identique, l’identifiant des machines les départage.

L'interface et `syncfiles folder list` affichent toujours **le nom de la machine qui gagne** (ex. « Conflit avec « DESKTOP-DKDGA77 » : « macbook-pro » gagne »). Les deux machines montrent donc le même gagnant.

| Interface | `--policy` | Effet |
|---|---|---|
| Garder les deux | `keep-both` | La version perdante devient `fichier.sync-conflict-AAAAMMJJ-HHMMSS-XXXX.ext` |
| La plus récente gagne | `newest` | La version modifiée en dernier remplace l'autre |
| « *nom de cette machine* » gagne | `prefer-local` | La version de la machine où vous faites le réglage est toujours prioritaire |
| « *nom de l'autre machine* » gagne | `prefer-remote` | La version de la machine avec qui le dossier est partagé est toujours prioritaire |
| Me demander | `ask` | Le conflit s'affiche dans l'interface avec « Garder la mienne / l'autre / les deux » (`syncfiles status` le signale) |

Une modification l'emporte toujours sur une suppression concurrente (avec « Garder les deux » et « La plus récente gagne »).

---

## 10. Sécurité

- **Association** : deux machines ne s'échangent rien tant qu'elles ne sont pas associées. Le code à 6 chiffres est calculé à partir des identités des deux machines : s'il est identique des deux côtés, personne ne s'est intercalé.
- **Chiffrement** : tout échange passe par TLS 1.3, avec authentification des deux machines.
- **Prise de main** :
  - seulement entre machines associées, et seulement avec l'accord de la machine pilotée (acceptation ou code) ;
  - limitée aux **noms de dossiers**, à l'acceptation des **dossiers partagés par la machine qui pilote**, et à la pause ou la reprise de **ces dossiers-là** ;
  - jamais conservée : elle disparaît à la déconnexion ou au redémarrage ;
  - les codes d'accès sont à usage unique, valables 10 minutes, et annulés après 5 essais faux ;
  - chaque prise de main, emplacement choisi et pause à distance est inscrit dans l'onglet **Activité** des deux machines.
- **Interface et commandes** : elles écoutent uniquement sur 127.0.0.1 et refusent les pages qui ne sont pas servies en local. Sur une machine partagée (serveur multi-utilisateurs), **tout compte local** peut donc utiliser `syncfiles …` ou l'interface : réservez le serveur aux personnes de confiance.

---

## 11. Fonctionnement

- **Identité** : certificat auto-signé par machine ; l'identifiant (Device ID) est son empreinte SHA-256.
- **Transport** : TLS 1.3 mutuel. Seules les machines associées peuvent échanger.
- **Découverte** : mDNS (`_syncfiles._tcp.local`) sur le réseau local, ou association par adresse IP.
- **Index** : par fichier, taille, date, hash BLAKE3, blocs de 128 Ko et *version vector*. Seuls les blocs manquants sont transférés, puis vérifiés et écrits de façon atomique (fichier temporaire + renommage).
- **Analyse et reprise** — SyncFiles lit jusqu’à quatre petits fichiers en parallèle (128 Kio maximum chacun). Les gros fichiers sont lus un à un. Pendant une analyse normale, les nouvelles empreintes sont enregistrées localement dans le dossier `index` de la configuration, par lots de 512 fichiers, de 256 Mio ou après 5 secondes, au premier seuil atteint à la fin d’un fichier.
- **Après une interruption** — Le compteur repart de zéro pour vérifier les chemins, tailles et dates de modification. SyncFiles réutilise les empreintes des fichiers inchangés. Le journal reste privé et disparaît après l’enregistrement de l’index complet. Une réinitialisation volontaire force une nouvelle lecture.
- **Détection** : surveillance du disque (FSEvents/inotify) + nouvelle analyse toutes les 60 s.
- **Sécurité des données** : un fichier modifié localement mais pas encore analysé n'est jamais écrasé ; une erreur de lecture du disque n'est jamais interprétée comme une suppression.
- **Ligne de commande** : chaque commande `syncfiles …` dialogue avec le service en HTTP sur `127.0.0.1:<ui-port>`, avec la même API que l'interface.
- **Prise de main** : messages dédiés sur la connexion chiffrée existante (demande, réponse, fin, parcours, acceptation à distance, pause à distance).

Fichiers ignorés par défaut : `.DS_Store`, `Thumbs.db`, `desktop.ini`, `~$*`. Ajoutez vos motifs (glob) dans un fichier `.syncignore` à la racine du dossier.

---

## 12. Dépannage

| Message ou symptôme | Cause et solution |
|---|---|
| `SyncFiles n'est pas lancé` | Le service ne tourne pas, ou il tourne sur un autre `--ui-port` : `syncfiles start`, ou ajoutez le bon `--ui-port` |
| L'autre machine n'apparaît pas « à proximité » | Réseau différent, mDNS bloqué ou `--no-discovery` : `syncfiles device pair <adresse IP>` |
| `device pair` : « ne répond pas » | Port 22100 fermé dans le pare-feu de l'autre machine, ou service arrêté là-bas |
| « Ne reconnaît plus cette machine » | L'autre machine vous a retirée : `syncfiles device pair <machine>` puis acceptation là-bas |
| `… est hors ligne` (prise de main) | Les deux machines doivent être connectées : vérifiez `syncfiles device list` des deux côtés |
| `Prenez d'abord la main sur …` | La main n'a pas été accordée, ou a été perdue (déconnexion, redémarrage) : `syncfiles control request …` |
| `Code refusé` | Code faux, expiré (10 min), déjà utilisé, ou annulé après 5 erreurs : en créer un nouveau avec `syncfiles control code` |
| `Invitation introuvable` (`control place`) | L'autre machine n'a pas (encore) reçu l'invitation, ou l'a déjà acceptée ou refusée : `syncfiles folder list` |
| `Ce dossier est déjà synchronisé` | Le chemin choisi est déjà un dossier synchronisé sur cette machine : choisissez-en un autre |
| « Analyse du dossier… » | Le compteur indique les fichiers parcourus depuis le début de cette analyse et leur taille cumulée, y compris les fichiers inchangés. Le total de l’index est actualisé à la fin. |
| Des fichiers semblent manquer | Attendez la fin de l’analyse et des transferts sur les deux machines. Vérifiez le dossier partagé, les règles de `.syncignore` et les journaux avant d’envisager une réinitialisation. |
| La prise de main coupe un instant la connexion | L'autre machine a une version trop ancienne qui ne connaît pas la prise de main : mettez-la à jour |

Journaux : `syncfiles.log` dans le dossier de configuration (ou `journalctl -u syncfiles` avec systemd, ou `syncfiles run` au premier plan).

---

## 13. Limites actuelles

- Les dossiers vides et les liens symboliques ne sont pas synchronisés.
- Pas de relais Internet : les machines doivent pouvoir se joindre directement (même réseau, VPN, ou port ouvert).
- Les versions automatiques sont désactivées par défaut. Activées, une modification faite puis abîmée entre deux points n'est pas récupérable (créez un point manuel avant une opération risquée).
- Le bureau à distance dépend d'un outil externe (RustDesk, Bureau à distance Windows, Partage d'écran) : SyncFiles ne fait que l'ouvrir vers la bonne adresse.
- Les points de restauration d'un dossier retiré de la synchro sont conservés (dossier `snapshots/` de la configuration).
- La prise de main exige que les **deux** machines aient une version qui la gère, et elle doit être redemandée après une déconnexion.
- Les conflits « Me demander » se résolvent dans l'interface (pas encore en ligne de commande).

---

## 14. Développement

```bash
node --test tests/status.test.cjs   # affichage des états de synchronisation
cargo test   # tests unitaires + tests d'intégration à deux nœuds (appairage, synchro, conflits, prise de main)
```

Code :

- `src/app.rs` : orchestration, prise de main ;
- `src/net.rs` : TLS et protocole ;
- `src/index.rs` : analyse des dossiers et *version vectors* ;
- `src/sync.rs` : décisions et conflits ;
- `src/web.rs` : API HTTP locale ;
- `src/remote_desktop.rs` : ouverture du bureau à distance ;
- `src/main.rs` : ligne de commande ;
- `ui/` : interface, embarquée dans le binaire.
