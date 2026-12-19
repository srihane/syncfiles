"use strict";

// --- Icônes --------------------------------------------------------------------
const svg = (d) => `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${d}</svg>`;
const I = {
  folder: svg('<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>'),
  plus: svg('<path d="M12 5v14M5 12h14"/>'),
  dots: svg('<circle cx="5" cy="12" r="1.5"/><circle cx="12" cy="12" r="1.5"/><circle cx="19" cy="12" r="1.5"/>'),
  laptop: svg('<rect x="4" y="5" width="16" height="11" rx="2"/><path d="M2 19h20"/>'),
  link: svg('<path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1"/><path d="M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"/>'),
  share: svg('<circle cx="18" cy="5" r="3"/><circle cx="6" cy="12" r="3"/><circle cx="18" cy="19" r="3"/><path d="m8.6 13.5 6.8 4M15.4 6.5l-6.8 4"/>'),
  pause: svg('<rect x="6" y="5" width="4" height="14" rx="1"/><rect x="14" y="5" width="4" height="14" rx="1"/>'),
  play: svg('<path d="M7 5v14l11-7z"/>'),
  drive: svg('<rect x="3" y="13" width="18" height="7" rx="2"/><path d="M5 13 7.5 5h9L19 13"/><path d="M17 16.5h.01"/>'),
  refresh: svg('<path d="M21 12a9 9 0 0 1-15.5 6.2M3 12A9 9 0 0 1 18.5 5.8"/><path d="M21 4v5h-5M3 20v-5h5"/>'),
  open: svg('<path d="M14 4h6v6M20 4l-9 9"/><path d="M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/>'),
  trash: svg('<path d="M4 7h16M10 11v6M14 11v6M6 7l1 12a2 2 0 0 0 2 2h6a2 2 0 0 0 2-2l1-12M9 7V4h6v3"/>'),
  edit: svg('<path d="M4 20h4L19 9l-4-4L4 16z"/>'),
  down: svg('<path d="M12 4v12M6 12l6 6 6-6M5 20h14"/>'),
  alert: svg('<path d="M12 3 2 20h20z"/><path d="M12 10v4M12 17v.5"/>'),
  check: svg('<path d="m5 12 5 5 9-10"/>'),
  x: svg('<path d="M6 6l12 12M18 6 6 18"/>'),
  up: svg('<path d="M15 18l-6-6 6-6"/>'),
  home: svg('<path d="M3 11 12 4l9 7v9a1 1 0 0 1-1 1h-5v-6H9v6H4a1 1 0 0 1-1-1z"/>'),
  gear: svg('<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z"/>'),
  power: svg('<path d="M12 3v9"/><path d="M6.3 6.3a8 8 0 1 0 11.4 0"/>'),
  history: svg('<path d="M3 12a9 9 0 1 0 3-6.7L3 8"/><path d="M3 3v5h5"/><path d="M12 7v5l3 2"/>'),
  hand: svg('<path d="M18 11V6a2 2 0 0 0-4 0v5M14 10V4a2 2 0 0 0-4 0v6M10 10.5V6a2 2 0 0 0-4 0v8"/><path d="M18 8a2 2 0 1 1 4 0v6a8 8 0 0 1-8 8h-2c-2.8 0-4.5-.9-6-2.4l-3.6-3.6a2 2 0 0 1 2.8-2.8L7 15"/>'),
  screen: svg('<rect x="3" y="4" width="18" height="12" rx="2"/><path d="M8 20h8M12 16v4"/>'),
  radar: svg('<path d="M5 12a7 7 0 0 1 14 0M8.5 12a3.5 3.5 0 0 1 7 0"/><circle cx="12" cy="12" r="1"/><path d="M12 13v7"/>'),
};

// Les règles « prefer_local / prefer_remote » sont vues depuis cette machine : on affiche toujours
// le NOM de la machine qui gagne, pour qu'il n'y ait pas de doute sur « cette » ou « l'autre ».
const myName = () => S?.me?.name || "Cette machine";
const POLICY_IDS = ["keep_both", "newest", "prefer_local", "prefer_remote", "ask"];

/** Titre et explication d'une règle ; `peer` : nom de l'autre machine (si connu). */
function policyInfo(id, peer) {
  const other = peer ? `« ${esc(peer)} »` : "L'autre machine";
  return {
    keep_both: ["Garder les deux", "La version la plus récente garde son nom. L’autre est enregistrée avec la mention « sync-conflict »."],
    newest: ["La plus récente gagne", "La version modifiée en dernier remplace l'autre."],
    prefer_local: [`« ${esc(myName())} » gagne`, "La version de cette machine est prioritaire."],
    prefer_remote: [`<span data-peer-name>${other}</span> gagne`, "La version de l’autre machine est prioritaire."],
    ask: ["Me demander", "Vous choisissez vous-même à chaque conflit."],
  }[id] || [esc(id), ""];
}

/** La règle en une phrase, en HTML : « « macbook » gagne », « La plus récente gagne »… */
const policyName = (p, peer) => policyInfo(p, peer)[0];

// --- Utilitaires ---------------------------------------------------------------
const $ = (sel, root = document) => root.querySelector(sel);
const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

function bytes(n) {
  if (!n) return "0 o";
  const u = ["o", "Ko", "Mo", "Go", "To"];
  const i = Math.min(u.length - 1, Math.floor(Math.log(n) / Math.log(1024)));
  return `${(n / 1024 ** i).toLocaleString("fr-FR", { maximumFractionDigits: i ? 1 : 0 })} ${u[i]}`;
}
const plural = (n, word) => `${n.toLocaleString("fr-FR")} ${word}${n > 1 ? "s" : ""}`;

function ago(ts) {
  const s = Math.max(0, Date.now() / 1000 - ts);
  if (s < 45) return "à l'instant";
  if (s < 3600) return `il y a ${Math.round(s / 60)} min`;
  if (s < 86400) return `il y a ${Math.round(s / 3600)} h`;
  return new Date(ts * 1000).toLocaleDateString("fr-FR", { day: "numeric", month: "short" });
}

function homeShort(p) {
  const home = S?.home;
  return home && p.startsWith(home) ? "~" + p.slice(home.length) : p;
}

async function api(method, url, body) {
  const res = await fetch(url, {
    method,
    headers: body ? { "Content-Type": "application/json" } : {},
    body: body ? JSON.stringify(body) : undefined,
  });
  const data = await res.json().catch(() => ({}));
  if (!res.ok) throw new Error(data.error || "Erreur inattendue");
  return data;
}

function toast(msg, isErr = false) {
  const el = document.createElement("div");
  el.className = "toast" + (isErr ? " err" : "");
  el.textContent = msg;
  $("#toasts").append(el);
  setTimeout(() => el.remove(), isErr ? 5000 : 2600);
}

async function run(fn, okMsg) {
  try {
    await fn();
    if (okMsg) toast(okMsg);
    refresh();
    return true;
  } catch (e) {
    toast(e.message, true);
    return false;
  }
}

// --- État & rafraîchissement -----------------------------------------------------
let S = null;
let lastJson = "";
let tab = (() => { try { return localStorage.getItem("tab") || "folders"; } catch { return "folders"; } })();
let openMenu = null;
let stopped = false;
let deferredVersion = null;

async function refresh() {
  if (stopped) return;
  try {
    const res = await fetch("/api/state");
    const json = await res.text();
    $("#offline").hidden = true;
    if (json === lastJson) return;
    lastJson = json;
    S = JSON.parse(json);
    render();
  } catch {
    $("#offline").hidden = false;
  }
}

let timer = null;
function scheduleRefresh() {
  clearTimeout(timer);
  timer = setTimeout(refresh, 120);
}

function connectEvents() {
  const es = new EventSource("/api/events");
  es.addEventListener("changed", scheduleRefresh);
  es.onopen = refresh;
  es.onerror = () => { if (stopped) es.close(); else $("#offline").hidden = false; };
}

function showStopped() {
  stopped = true;
  for (const id of ["#requests", "#tabs", "#view", "#offline"]) $(id).hidden = true;
  $("#modals").innerHTML = "";
  $("#stopped").hidden = false;
  const el = $("#global-status");
  el.className = "pill err";
  el.innerHTML = `<span class="dot"></span>Arrêté`;
}

// --- Rendu -------------------------------------------------------------------------
function render() {
  $("#version").textContent = `Version ${S.version}`;
  renderHeader();
  renderRequests();
  renderTabs();
  if (tab === "folders") renderFolders();
  else if (tab === "devices") renderDevices();
  else renderActivity();
}

function globalStatus() {
  const fs = S.folders;
  if (fs.some((f) => f.status.state === "error")) return ["err", "Un problème est survenu"];
  if (S.conflicts.length) return ["warn", "Conflit à résoudre"];
  if (fs.some((f) => f.status.state === "syncing")) return ["syncing", "Synchronisation…"];
  if (fs.some((f) => !f.paused && f.status.state === "scanning")) return ["syncing", "Analyse en cours…"];
  const paused = fs.filter((f) => f.paused).length;
  if (paused) return ["warn", paused > 1 ? `${paused} dossiers en pause` : "Dossier en pause"];
  if (!fs.length) return ["", "Prêt"];
  return ["", "Tout est à jour"];
}

function renderHeader() {
  $("#me").innerHTML = `
    <button class="me-name" data-action="rename" title="Renommer cette machine">${I.laptop.replace("<svg", '<svg width="18" height="18"')} ${esc(S.me.name)}</button>
    <button class="id-chip" data-action="copy-id" title="Copier l'identifiant de cette machine">${esc(S.me.id)}</button>`;
  const [cls, text] = globalStatus();
  const el = $("#global-status");
  el.className = "pill " + cls;
  el.innerHTML = `<span class="dot"></span>${text}`;
}

function renderRequests() {
  const out = [];
  if (S.update?.available && S.update.latest !== deferredVersion) {
    out.push(`<div class="request">
      <div class="r-icon">${I.down}</div>
      <div class="grow"><div class="r-title">SyncFiles ${esc(S.update.latest)} est disponible</div>
        <div class="r-sub">Version installée sur cette machine · ${esc(S.version)}</div></div>
      <div class="actions">
        <button class="btn" data-action="update-later">Plus tard</button>
        <button class="btn primary" data-action="update">${S.update.installable ? "Mettre à jour…" : "Voir la version"}</button>
      </div></div>`);
  }
  for (const p of S.pairings) {
    if (p.incoming) {
      out.push(`<div class="request">
        <div class="r-icon">${I.link}</div>
        <div class="grow"><div class="r-title">« ${esc(p.name)} » souhaite s'associer à cette machine</div>
          <div class="r-sub">Vérifiez que le même code s'affiche sur l'autre machine avant d'accepter.</div></div>
        <span class="code">${esc(p.code)}</span>
        <div class="actions">
          <button class="btn" data-action="pair-respond" data-id="${esc(p.device_id)}" data-accept="0">Refuser</button>
          <button class="btn primary" data-action="pair-respond" data-id="${esc(p.device_id)}" data-accept="1">Accepter</button>
        </div></div>`);
    } else {
      out.push(`<div class="request">
        <div class="r-icon"><span class="spinner"></span></div>
        <div class="grow"><div class="r-title">En attente de « ${esc(p.name)} »…</div>
          <div class="r-sub">Acceptez la demande sur l'autre machine. Le code affiché doit être identique.</div></div>
        <span class="code">${esc(p.code)}</span></div>`);
    }
  }
  for (const d of S.devices) {
    const id = `data-id="${esc(d.id)}"`;
    if (d.control_in === "pending") {
      out.push(`<div class="request">
        <div class="r-icon">${I.hand}</div>
        <div class="grow"><div class="r-title">« ${esc(d.name)} » demande à prendre la main sur cette machine</div>
          <div class="r-sub">Elle pourra parcourir vos dossiers et choisir où enregistrer ceux qu'elle vous partage. Elle ne pourra ni lire ni modifier vos fichiers.</div></div>
        <div class="actions">
          <button class="btn" data-action="control-respond" ${id} data-accept="0">Refuser</button>
          <button class="btn primary" data-action="control-respond" ${id} data-accept="1">Accepter</button>
        </div></div>`);
    } else if (d.control_in === "granted") {
      out.push(`<div class="request">
        <div class="r-icon">${I.hand}</div>
        <div class="grow"><div class="r-title">« ${esc(d.name)} » a la main sur cette machine</div>
          <div class="r-sub">Elle peut choisir où enregistrer les dossiers qu'elle vous partage. Cela s'arrête aussi à la déconnexion.</div></div>
        <div class="actions"><button class="btn" data-action="control-end" ${id}>Reprendre la main</button></div></div>`);
    }
  }
  for (const inv of S.invitations) {
    out.push(`<div class="request">
      <div class="r-icon">${I.share}</div>
      <div class="grow"><div class="r-title">« ${esc(inv.device_name)} » partage le dossier « ${esc(inv.label)} » avec vous</div>
        <div class="r-sub">En cas de conflit : ${policyName(inv.policy, inv.device_name)}</div></div>
      <div class="actions">
        <button class="btn" data-action="inv-decline" data-device="${esc(inv.device_id)}" data-folder="${esc(inv.folder_id)}">Refuser</button>
        <button class="btn primary" data-action="inv-accept" data-device="${esc(inv.device_id)}" data-folder="${esc(inv.folder_id)}">Accepter…</button>
      </div></div>`);
  }
  for (const c of S.conflicts) {
    const side = (x) => (x.deleted ? "supprimé" : `${bytes(x.size)}, ${new Date(x.mtime).toLocaleString("fr-FR", { dateStyle: "short", timeStyle: "short" })}`);
    const data = `data-folder="${esc(c.folder_id)}" data-path="${esc(c.path)}"`;
    out.push(`<div class="request warn">
      <div class="r-icon">${I.alert}</div>
      <div class="grow"><div class="r-title">Conflit : ${esc(c.path)}</div>
        <div class="r-sub">${esc(c.folder)} · ici : ${side(c.local)} — sur ${esc(c.peer)} : ${side(c.remote)}</div></div>
      <div class="actions">
        <button class="btn" data-action="resolve" data-choice="local" ${data}>Garder la mienne</button>
        <button class="btn" data-action="resolve" data-choice="remote" ${data}>Garder l'autre</button>
        <button class="btn primary" data-action="resolve" data-choice="both" ${data}>Garder les deux</button>
      </div></div>`);
  }
  $("#requests").innerHTML = out.join("");
}

function renderTabs() {
  const online = S.devices.filter((d) => d.online).length;
  const near = S.discovered.length;
  const tabs = [
    ["folders", "Dossiers", S.folders.length ? `<span class="soft">${S.folders.length}</span>` : ""],
    ["devices", "Machines", near ? `<span class="badge" title="Machines détectées à proximité">${near}</span>` : (S.devices.length ? `<span class="soft">${online}/${S.devices.length}</span>` : "")],
    ["activity", "Activité", ""],
  ];
  $("#tabs").innerHTML = tabs
    .map(([id, label, extra]) => `<button class="tab ${tab === id ? "active" : ""}" role="tab" data-action="tab" data-tab="${id}">${label} ${extra}</button>`)
    .join("");
}

function folderState(f) {
  const st = f.status;
  if (f.paused) return ["warn", "En pause", "reprenez la synchro depuis le menu ⋯"];
  if (st.state === "error") return ["err", "Erreur", st.error || ""];
  if (st.state === "syncing") {
    const pct = st.need_bytes ? Math.min(99, Math.round((st.done_bytes / st.need_bytes) * 100)) : 0;
    return ["syncing", `Synchronisation… ${pct} %`, `${plural(st.need_files, "fichier")} restant${st.need_files > 1 ? "s" : ""}`, pct];
  }
  if (st.state === "scanning") {
    const n = st.scan_files || 0;
    const progress = n ? `${plural(n, "fichier")} parcouru${n > 1 ? "s" : ""} · ${bytes(st.scan_bytes)}` : "";
    return ["syncing", "Analyse du dossier…", progress];
  }
  const size = `${plural(st.files, "fichier")} · ${bytes(st.bytes)}`;
  const conflicts = S.conflicts.filter((c) => c.folder_id === f.id).length;
  if (conflicts) return ["warn", `${plural(conflicts, "conflit")} à résoudre`, size];
  if (!f.links.length) return ["muted", "Sur cette machine uniquement", size];
  const accepted = f.links.filter((l) => l.accepted);
  if (!accepted.length) return ["warn", "Invitation envoyée", "En attente d'acceptation"];
  if (!accepted.some((l) => l.online)) return ["warn", "Machines hors ligne", size];
  return ["ok", "À jour", size];
}

const hasControl = (deviceId) => S.devices.some((d) => d.id === deviceId && d.control_out === "granted" && d.online);

function renderFolders() {
  const v = $("#view");
  if (!S.folders.length) {
    v.innerHTML = `<div class="card empty">
      <div class="big-icon">${I.folder}</div>
      <h2>Synchronisez votre premier dossier</h2>
      <p>Choisissez un dossier sur cette machine, puis les machines avec lesquelles le garder identique. C'est tout.</p>
      <button class="btn primary lg" data-action="add-folder">${I.plus} Ajouter un dossier</button>
    </div>`;
    return;
  }
  const cards = S.folders.map((f) => {
    const [cls, title, meta, pct] = folderState(f);
    const links = f.links.map((l) => !l.accepted && hasControl(l.device_id)
      ? `<button class="chip on" data-action="remote-accept" data-folder="${f.id}" data-device="${esc(l.device_id)}" title="Vous avez la main sur cette machine">
          <span class="dot ${l.online ? "on" : ""}"></span>${esc(l.name || "Machine")}<span class="soft">· ${I.hand} choisir l'emplacement…</span></button>`
      : `<span class="chip" title="${l.online ? "En ligne" : "Hors ligne"}">
        <span class="dot ${l.online ? "on" : ""}"></span>${esc(l.name || "Machine")}${l.accepted ? "" : `<span class="soft">· invitée</span>`}</span>`).join("");
    const rules = f.links.filter((l) => l.accepted).map((l) =>
      `<button class="rule" data-action="edit-policy" data-folder="${esc(f.id)}" data-device="${esc(l.device_id)}" aria-haspopup="dialog">
        <span>Conflit avec « ${esc(l.name || "Machine")} »</span>
        <strong>${policyName(l.policy, l.name)}</strong>
        <span class="rule-edit">${I.edit} Modifier</span>
      </button>`).join("");
    const menu = openMenu === f.id ? `<div class="menu">
        <button data-action="share" data-id="${f.id}">${I.share} Partager avec une machine</button>
        <button data-action="versions" data-id="${f.id}">${I.history} Historique des versions</button>
        <button data-action="versions-location" data-id="${f.id}">${I.drive} Emplacement des versions</button>
        <button data-action="open" data-id="${f.id}">${I.open} Ouvrir le dossier</button>
        <button data-action="rescan" data-id="${f.id}">${I.refresh} Analyser maintenant</button>
        <button data-action="reset-folder" data-id="${f.id}">${I.refresh} Réinitialiser la synchro</button>
        <button data-action="pause" data-id="${f.id}">${f.paused ? I.play + " Reprendre" : I.pause + " Mettre en pause"}</button>
        ${f.links.filter((l) => l.accepted && hasControl(l.device_id)).map((l) => `
        <button data-action="remote-pause" data-folder="${f.id}" data-device="${esc(l.device_id)}" data-paused="1">${I.pause} Mettre en pause sur « ${esc(l.name)} »</button>
        <button data-action="remote-pause" data-folder="${f.id}" data-device="${esc(l.device_id)}" data-paused="0">${I.play} Reprendre sur « ${esc(l.name)} »</button>`).join("")}
        <button data-action="rename-folder" data-id="${f.id}">${I.edit} Renommer</button>
        <hr><button class="danger" data-action="remove-folder" data-id="${f.id}">${I.trash} Arrêter la synchro</button>
      </div>` : "";
    return `<article class="card folder">
      <div class="folder-head">
        <div class="ficon">${I.folder}</div>
        <div class="folder-title"><h3>${esc(f.label)}</h3><p class="path" title="${esc(f.path)}">&lrm;${esc(homeShort(f.path))}</p></div>
        <button class="icon-btn" data-action="menu" data-id="${f.id}" aria-label="Actions">${I.dots}</button>
      </div>
      <div><div class="state ${cls}"><span class="dot"></span><span class="st-title">${esc(title)}</span> ${meta ? `<span class="meta">· ${esc(meta)}</span>` : ""}</div>
        ${pct !== undefined ? `<div class="progress" style="margin-top:10px"><div style="width:${pct}%"></div></div>` : ""}</div>
      <div class="links">${links}<button class="chip add" data-action="share" data-id="${f.id}">${f.links.length ? "+" : "+ Partager"}</button>
        ${rules ? `<div class="rules">${rules}</div>` : ""}</div>
      ${menu}
    </article>`;
  });
  v.innerHTML = `
    <div class="section-head"><div><h2>Dossiers synchronisés</h2><p>Les fichiers sont copiés automatiquement entre vos machines.</p></div>
      <button class="btn primary" data-action="add-folder">${I.plus} Ajouter un dossier</button></div>
    <div class="grid">${cards.join("")}</div>`;
}

/** Bouton « Prendre la main » d'une machine, selon l'état de la demande. */
function controlButton(d) {
  const id = `data-id="${esc(d.id)}"`;
  if (d.control_out === "granted") return `<span class="chip on">${I.hand} Vous avez la main</span><button class="btn" data-action="control-end" ${id}>Rendre la main</button>`;
  if (d.control_out === "pending") return `<span class="chip"><span class="spinner"></span> En attente de réponse…</span><button class="btn ghost" data-action="control-end" ${id}>Annuler</button>`;
  if (!d.online) return "";
  return `<button class="btn" data-action="control-request" ${id} title="Choisir vous-même où cette machine enregistre les dossiers que vous lui partagez">${I.hand} Prendre la main</button>`;
}

function renderDevices() {
  const mine = S.devices.length
    ? S.devices.map((d) => `<div class="row">
        <div class="avatar">${I.laptop}<span class="dot ${d.online ? "on" : ""}"></span></div>
        <div class="grow"><div class="title">${esc(d.name)}</div>
          <div class="sub">${d.forgotten ? "Ne reconnaît plus cette machine — associez-les à nouveau" : d.online ? "En ligne" : "Hors ligne"}${d.address ? " · " + esc(d.address) : ""}</div></div>
        ${d.forgotten ? `<button class="btn primary" data-action="pair" data-id="${esc(d.id)}">${I.link} Réassocier</button>` : controlButton(d)}
        ${d.address ? `<button class="btn ghost" data-action="desktop" data-id="${esc(d.id)}" title="Voir et contrôler l'écran de cette machine avec RustDesk, le Bureau à distance ou le Partage d'écran">${I.screen} Bureau à distance</button>` : ""}
        <button class="btn ghost danger" data-action="remove-device" data-id="${esc(d.id)}">Retirer</button>
      </div>`).join("")
    : `<div class="list-empty">Aucune machine associée pour l'instant. Lancez SyncFiles sur une autre machine du même réseau : elle apparaîtra ci-dessous.</div>`;

  const near = S.discovered.length
    ? S.discovered.map((d) => `<div class="row">
        <div class="avatar">${I.laptop}</div>
        <div class="grow"><div class="title">${esc(d.name)}</div><div class="sub">${esc(d.address || "")}</div></div>
        <button class="btn primary" data-action="pair" data-id="${esc(d.id)}">${I.link} Associer</button>
      </div>`).join("")
    : `<div class="list-empty scanning"><span class="spinner"></span>Recherche des machines sur le réseau local…</div>`;

  $("#view").innerHTML = `
    <div class="section-head"><div><h2>Vos machines</h2><p>Les machines associées peuvent échanger des dossiers avec celle-ci, de façon chiffrée.</p></div>
      <div class="actions"><button class="btn" data-action="control-code" title="Permet à une autre machine de prendre la main ici sans confirmation">${I.hand} Code d'accès</button>
      <button class="btn" data-action="pair-ip">${I.plus} Associer manuellement</button></div></div>
    <div class="list">${mine}</div>
    <h3 class="sub">À proximité</h3>
    <div class="list">${near}</div>`;
}

function activityIcon(kind) {
  if (/refus|Erreur/i.test(kind)) return ["err", I.x];
  if (/Conflit/.test(kind)) return ["warn", I.alert];
  if (/Supprim|arrêté/.test(kind)) return ["", I.trash];
  if (/Reçu/.test(kind)) return ["ok", I.down];
  return ["ok", I.check];
}

function renderActivity() {
  const rows = S.activity.length
    ? S.activity.map((a) => {
        const [cls, icon] = activityIcon(a.kind);
        const what = a.path || a.folder || a.device;
        const ctx = [a.path ? a.folder : "", what !== a.device ? a.device : ""].filter(Boolean).join(" · ");
        return `<div class="row"><div class="act-icon ${cls}">${icon}</div>
          <div class="grow"><div class="title">${esc(a.kind)} <span style="font-weight:400">${esc(what)}</span></div>
          ${ctx ? `<div class="sub">${esc(ctx)}</div>` : ""}</div>
          <span class="time">${ago(a.time)}</span></div>`;
      }).join("")
    : `<div class="list-empty">Rien pour l'instant. Les fichiers reçus et les événements apparaîtront ici.</div>`;
  $("#view").innerHTML = `<div class="section-head"><div><h2>Activité récente</h2><p>Depuis le démarrage de SyncFiles.</p></div></div><div class="list">${rows}</div>`;
}

// --- Fenêtres modales ----------------------------------------------------------------
function modal(html, { onClose } = {}) {
  const back = document.createElement("div");
  back.className = "backdrop";
  back.innerHTML = `<div class="modal" role="dialog" aria-modal="true">${html}</div>`;
  const close = () => {
    back.remove();
    document.removeEventListener("keydown", onKey);
    onClose && onClose();
  };
  const onKey = (e) => {
    if (e.key === "Escape" && back === $("#modals").lastElementChild) close();
  };
  back.addEventListener("mousedown", (e) => { if (e.target === back) close(); });
  back.addEventListener("click", (e) => { if (e.target.closest("[data-close]")) close(); });
  document.addEventListener("keydown", onKey);
  $("#modals").append(back);
  const first = back.querySelector("input:not([type=radio]):not([type=checkbox])");
  if (first) setTimeout(() => first.focus(), 30);
  return { el: back.firstElementChild, close };
}

const head = (title, sub, steps) => `<div class="modal-head"><div style="flex:1"><h2>${title}</h2>${sub ? `<p>${sub}</p>` : ""}
  ${steps ? `<div class="steps">${steps.map((on) => `<span class="${on ? "on" : ""}"></span>`).join("")}</div>` : ""}</div>
  <button class="icon-btn" data-close aria-label="Fermer">${I.x}</button></div>`;

function policyOptions(name, current, peer) {
  return `<div class="options">${POLICY_IDS.map((id) => [id, ...policyInfo(id, peer)]).map(([id, title, desc]) => `
    <label class="option ${id === current ? "selected" : ""}">
      <input type="radio" name="${name}" value="${id}" ${id === current ? "checked" : ""}>
      <div><div class="o-title">${title}</div><div class="o-desc">${desc}</div></div>
    </label>`).join("")}</div>`;
}

function bindOptions(root) {
  root.querySelectorAll(".option input").forEach((inp) =>
    inp.addEventListener("change", () => {
      root.querySelectorAll(`.option input[name="${inp.name}"]`).forEach((o) => o.closest(".option").classList.toggle("selected", o.checked));
    }));
}

/** Sélecteur de dossier (côté serveur, puisque le navigateur ne donne pas les chemins). */
function pickFolder(start, deviceId) {
  const dev = deviceId && S.devices.find((d) => d.id === deviceId);
  const url = deviceId ? `/api/devices/${encodeURIComponent(deviceId)}/browse?path=` : "/api/browse?path=";
  return new Promise((resolve) => {
    let current = start || "";
    const m = modal(`${head(dev ? `Choisir un dossier sur « ${esc(dev.name)} »` : "Choisir un dossier", dev ? "Vous parcourez les dossiers de l'autre machine." : "")}
      <div class="modal-body"><div class="picker">
        <div class="picker-path"><button class="icon-btn" data-up title="Dossier parent">${I.up}</button>
          <button class="icon-btn" data-home title="Dossier personnel">${I.home}</button><code></code></div>
        <div class="picker-drives"></div>
        <div class="picker-list"></div></div>
        <div class="field" style="margin:14px 0 0"><label>Nouveau sous-dossier (optionnel)</label>
          <input class="input" data-new placeholder="ex. Photos partagées"></div></div>
      <div class="modal-foot"><button class="btn" data-close>Annuler</button><button class="btn primary" data-choose>Choisir ce dossier</button></div>`,
      { onClose: () => resolve(null) });
    let parent = null;
    const load = async (p) => {
      try {
        const d = await api("GET", url + encodeURIComponent(p || ""));
        current = d.path; parent = d.parent;
        $("code", m.el).textContent = "‎" + d.path;
        $("[data-up]", m.el).disabled = !parent;
        const drives = d.drives || [];
        $(".picker-drives", m.el).innerHTML = drives.length > 1
          ? `<span class="soft">Disques</span>${drives.map((x) => `<button class="chip ${current.startsWith(x.path) && !drives.some((y) => y.path.length > x.path.length && current.startsWith(y.path)) ? "on" : ""}"
              data-path="${esc(x.path)}" title="${esc(x.path)}">${I.drive}${esc(x.name)}</button>`).join("")}`
          : "";
        $(".picker-list", m.el).innerHTML = d.dirs.length
          ? d.dirs.map((x) => `<button data-path="${esc(x.path)}">${I.folder}${esc(x.name)}</button>`).join("")
          : `<div class="list-empty">Aucun sous-dossier</div>`;
      } catch (e) { toast(e.message, true); }
    };
    m.el.addEventListener("click", (e) => {
      const b = e.target.closest("[data-path]");
      if (b) load(b.dataset.path);
      if (e.target.closest("[data-up]") && parent) load(parent);
      if (e.target.closest("[data-home]")) load("");
      if (e.target.closest("[data-choose]")) {
        const sep = current.includes("\\") ? "\\" : "/";
        const sub = $("[data-new]", m.el).value.trim().replace(/[\\/]/g, "-");
        const chosen = sub ? current.replace(/[\\/]$/, "") + sep + sub : current;
        resolve(chosen); // avant close(), qui résout à null comme une annulation
        m.close();
      }
    });
    load(start);
  });
}

/** Champ « Emplacement des versions » (vide = par défaut, dans la config de SyncFiles). */
const versionsField = (value) => `<div class="field"><label>Emplacement des versions <span style="font-weight:400;color:var(--muted)">(optionnel)</span></label>
  <div class="input-row"><input class="input" data-snapdir placeholder="Par défaut : avec la configuration de SyncFiles" value="${esc(value || "")}">
  <button class="btn" data-browse-snapdir>Parcourir…</button></div>
  <span class="hint">Où garder l'historique de ce dossier sur cette machine — par exemple un autre disque. Modifiable plus tard.</span></div>`;

async function browseVersionsField(root) {
  const inp = $("[data-snapdir]", root);
  const p = await pickFolder(inp.value);
  if (p) inp.value = homeShort(p);
}

function addFolderWizard() {
  const st = { step: 0, path: "", label: "", snapdir: "", selected: new Set(), policy: "keep_both" };
  const m = modal(`<div data-content></div>`);
  const steps = () => [0, 1, 2].map((i) => i <= st.step);
  const draw = () => {
    let body = "";
    if (st.step === 0) {
      body = `${head("Ajouter un dossier", "Quel dossier voulez-vous synchroniser ?", steps())}
        <div class="modal-body">
          <div class="field"><label>Emplacement</label>
            <div class="input-row"><input class="input" data-path placeholder="~/Documents/Projets" value="${esc(st.path)}">
            <button class="btn" data-browse>Parcourir…</button></div>
            <span class="hint">Le dossier est créé s'il n'existe pas encore.</span></div>
          <div class="field"><label>Nom affiché</label><input class="input" data-label placeholder="ex. Projets" value="${esc(st.label)}"></div>
          ${versionsField(st.snapdir)}
        </div>
        <div class="modal-foot"><button class="btn" data-close>Annuler</button><button class="btn primary" data-next>Continuer</button></div>`;
    } else if (st.step === 1) {
      const devs = S.devices.length
        ? `<div class="options">${S.devices.map((d) => `<label class="option ${st.selected.has(d.id) ? "selected" : ""}">
            <input type="checkbox" value="${esc(d.id)}" ${st.selected.has(d.id) ? "checked" : ""}>
            <div><div class="o-title">${esc(d.name)}</div><div class="o-desc">${d.online ? "En ligne" : "Hors ligne — recevra l'invitation à sa prochaine connexion"}</div></div></label>`).join("")}</div>`
        : `<div class="list-empty" style="padding:0">Aucune machine associée pour l'instant. Vous pourrez partager ce dossier plus tard depuis sa carte.</div>`;
      body = `${head("Avec quelles machines ?", "Elles recevront une invitation à accepter.", steps())}
        <div class="modal-body">${devs}</div>
        <div class="modal-foot"><button class="btn left" data-back>Retour</button>
          <button class="btn primary" data-next>${S.devices.length ? (st.selected.size ? "Continuer" : "Passer") : "Créer le dossier"}</button></div>`;
    } else {
      body = `${head("En cas de conflit ?", "Si un même fichier est modifié sur deux machines en même temps.", steps())}
        <div class="modal-body">${policyOptions("policy", st.policy,
          st.selected.size === 1 ? S.devices.find((d) => st.selected.has(d.id))?.name : null)}</div>
        <div class="modal-foot"><button class="btn left" data-back>Retour</button><button class="btn primary" data-create>Créer le dossier</button></div>`;
    }
    $("[data-content]", m.el).innerHTML = body;
    bindOptions(m.el);
    m.el.querySelectorAll("input[type=checkbox]").forEach((c) => c.addEventListener("change", () => {
      c.checked ? st.selected.add(c.value) : st.selected.delete(c.value);
      c.closest(".option").classList.toggle("selected", c.checked);
      const next = $("[data-next]", m.el);
      if (next) next.textContent = st.selected.size ? "Continuer" : "Passer";
    }));
    const p = $("[data-path]", m.el);
    if (p) setTimeout(() => p.focus(), 30);
  };
  const save0 = () => {
    st.path = $("[data-path]", m.el).value.trim();
    st.label = $("[data-label]", m.el).value.trim();
    st.snapdir = $("[data-snapdir]", m.el).value.trim();
  };
  const create = async () => {
    const shares = [...st.selected].map((device_id) => ({ device_id, policy: st.policy }));
    if (await run(() => api("POST", "/api/folders", { label: st.label, path: st.path, shares, snapshot_dir: st.snapdir }), "Dossier ajouté")) m.close();
  };
  m.el.addEventListener("input", (e) => {
    if (e.target.matches("[data-path]") && !$("[data-label]", m.el).dataset.touched) {
      $("[data-label]", m.el).value = e.target.value.split("/").filter(Boolean).pop() || "";
    }
    if (e.target.matches("[data-label]")) e.target.dataset.touched = "1";
  });
  m.el.addEventListener("keydown", (e) => { if (e.key === "Enter" && st.step === 0) $("[data-next]", m.el).click(); });
  m.el.addEventListener("click", async (e) => {
    if (e.target.closest("[data-browse-snapdir]")) {
      await browseVersionsField(m.el);
    } else if (e.target.closest("[data-browse]")) {
      save0();
      const p = await pickFolder(st.path);
      if (p) {
        st.path = homeShort(p);
        if (!st.label) st.label = p.split("/").filter(Boolean).pop() || "";
        draw();
      }
    } else if (e.target.closest("[data-next]")) {
      if (st.step === 0) {
        save0();
        if (!st.path) return toast("Choisissez un emplacement", true);
        st.step = 1;
      } else if (st.step === 1) {
        if (!st.selected.size) return create();
        st.step = 2;
      }
      draw();
    } else if (e.target.closest("[data-back]")) {
      if (st.step === 2) st.policy = m.el.querySelector("input[name=policy]:checked").value;
      st.step--; draw();
    } else if (e.target.closest("[data-create]")) {
      st.policy = m.el.querySelector("input[name=policy]:checked").value;
      create();
    }
  });
  draw();
}

function shareDialog(folderId) {
  const f = S.folders.find((x) => x.id === folderId);
  if (!f) return;
  const linked = new Map(f.links.map((l) => [l.device_id, l]));
  const others = S.devices.filter((d) => !linked.has(d.id));
  const current = f.links.map((l) => `<div class="row" style="padding:10px 0">
      <div class="avatar">${I.laptop}<span class="dot ${l.online ? "on" : ""}"></span></div>
      <div class="grow"><div class="title">${esc(l.name)}</div><div class="sub">${l.accepted ? "En cas de conflit : " + policyName(l.policy, l.name) : "Invitation en attente"}</div></div>
      <button class="btn ghost" data-edit="${esc(l.device_id)}">Règle</button>
      <button class="btn ghost danger" data-unlink="${esc(l.device_id)}">Retirer</button></div>`).join("");
  const m = modal(`${head(`Partager « ${esc(f.label)} »`, "Choisissez une machine et ce qui se passe en cas de conflit.")}
    <div class="modal-body">
      ${current ? `<div class="field"><label>Déjà partagé avec</label><div>${current}</div></div>` : ""}
      ${others.length ? `<div class="field"><label>Ajouter une machine</label>
          <select class="input" data-device>${others.map((d) => `<option value="${esc(d.id)}">${esc(d.name)}${d.online ? "" : " (hors ligne)"}</option>`).join("")}</select></div>
        <div class="field"><label>En cas de conflit</label>${policyOptions("policy", "keep_both", others[0].name)}</div>`
      : (S.devices.length ? "" : `<div class="list-empty" style="padding:0">Associez d'abord une machine dans l'onglet « Machines ».</div>`)}
    </div>
    <div class="modal-foot"><button class="btn" data-close>Fermer</button>${others.length ? `<button class="btn primary" data-share>Envoyer l'invitation</button>` : ""}</div>`);
  bindOptions(m.el);
  $("[data-device]", m.el)?.addEventListener("change", (e) => {
    const d = others.find((x) => x.id === e.target.value);
    m.el.querySelectorAll(".options [data-peer-name]").forEach((el) => { el.textContent = `« ${d.name} »`; });
  });
  m.el.addEventListener("click", async (e) => {
    const un = e.target.closest("[data-unlink]");
    const ed = e.target.closest("[data-edit]");
    if (un) {
      if (await run(() => api("POST", `/api/folders/${folderId}/unshare`, { device_id: un.dataset.unlink }), "Partage retiré")) m.close();
    } else if (ed) {
      m.close();
      editPolicy(folderId, ed.dataset.edit);
    } else if (e.target.closest("[data-share]")) {
      const device_id = $("[data-device]", m.el).value;
      const policy = m.el.querySelector("input[name=policy]:checked").value;
      if (await run(() => api("POST", `/api/folders/${folderId}/share`, { device_id, policy }), "Invitation envoyée")) {
        m.close();
        if (hasControl(device_id)) remoteAcceptDialog(folderId, device_id);
      }
    }
  });
}

function editPolicy(folderId, deviceId) {
  const folder = S.folders.find((f) => f.id === folderId);
  const link = folder?.links.find((l) => l.device_id === deviceId);
  if (!link) return toast("Ce partage n’existe plus.", true);
  const info = link.online ? "La règle s’applique aux deux machines." : "La règle sera transmise à la reconnexion.";
  const pending = S.conflicts.some((c) => c.folder_id === folderId && c.peer_id === deviceId);
  const m = modal(`${head("Règle en cas de conflit", `« ${esc(folder.label)} » avec « ${esc(link.name)} ». ${info}`)}
    <div class="modal-body">
      ${pending ? '<p class="notice">La nouvelle règle s’appliquera aussi aux conflits en attente avec cette machine.</p>' : ""}
      ${policyOptions("policy", link.policy, link.name)}
    </div>
    <div class="modal-foot"><button class="btn" data-close>Annuler</button><button class="btn primary" data-save disabled>Enregistrer</button></div>`);
  bindOptions(m.el);
  const save = $("[data-save]", m.el);
  const selected = () => $("input[name=policy]:checked", m.el);
  selected().focus();
  m.el.addEventListener("change", () => { save.disabled = selected().value === link.policy; });
  save.addEventListener("click", async () => {
    save.disabled = true;
    const body = { device_id: deviceId, policy: selected().value, previous_policy: link.policy };
    if (await run(() => api("POST", `/api/folders/${encodeURIComponent(folderId)}/share`, body), "Règle enregistrée")) m.close();
    else save.disabled = false;
  });
}

function acceptInvitation(deviceId, folderId) {
  const inv = S.invitations.find((i) => i.device_id === deviceId && i.folder_id === folderId);
  if (!inv) return;
  const existing = S.folders.find((f) => f.id === folderId);
  const m = modal(`${head(`Recevoir « ${esc(inv.label)} »`, `Partagé par « ${esc(inv.device_name)} ».`)}
    <div class="modal-body">
      ${existing ? `<p>Ce dossier existe déjà ici (${esc(homeShort(existing.path))}) : il sera aussi synchronisé avec cette machine.</p>`
      : `<div class="field"><label>Où l'enregistrer sur cette machine ?</label>
          <div class="input-row"><input class="input" data-path value="~/${esc(inv.label)}"><button class="btn" data-browse>Parcourir…</button></div>
          <span class="hint">Si le dossier contient déjà des fichiers, ils seront fusionnés.</span></div>
        ${versionsField("")}`}
      <div class="field"><label>En cas de conflit</label>${policyOptions("policy", inv.policy, inv.device_name)}
        <span class="hint">Proposé par « ${esc(inv.device_name)} » — vous pouvez le changer.</span></div>
    </div>
    <div class="modal-foot"><button class="btn" data-close>Annuler</button><button class="btn primary" data-accept>Accepter</button></div>`);
  bindOptions(m.el);
  m.el.addEventListener("click", async (e) => {
    if (e.target.closest("[data-browse-snapdir]")) {
      await browseVersionsField(m.el);
    } else if (e.target.closest("[data-browse]")) {
      const p = await pickFolder($("[data-path]", m.el).value);
      if (p) $("[data-path]", m.el).value = homeShort(p);
    } else if (e.target.closest("[data-accept]")) {
      const path = existing ? "" : $("[data-path]", m.el).value.trim();
      const snapshot_dir = existing ? "" : $("[data-snapdir]", m.el).value.trim();
      const policy = m.el.querySelector("input[name=policy]:checked").value;
      if (await run(() => api("POST", "/api/invitations/accept", { device_id: deviceId, folder_id: folderId, path, policy, snapshot_dir }), "Dossier ajouté")) m.close();
    }
  });
}

function controlRequestDialog(deviceId) {
  const dev = S.devices.find((d) => d.id === deviceId);
  if (!dev) return;
  const m = modal(`${head(`Prendre la main sur « ${esc(dev.name)} »`, "Vous pourrez choisir où elle enregistre les dossiers que vous lui partagez, et les mettre en pause ou les relancer.")}
    <div class="modal-body">
      <div class="field"><label>Code d'accès <span style="font-weight:400;color:var(--muted)">(optionnel)</span></label>
        <input class="input" data-code placeholder="ex. 482-913" inputmode="numeric" autocomplete="off">
        <span class="hint">Avec un code créé sur l'autre machine (Machines → « Code d'accès », ou <code>syncfiles control code</code>), la main est accordée tout de suite. Sans code, quelqu'un doit accepter la demande là-bas.</span></div>
    </div>
    <div class="modal-foot"><button class="btn" data-close>Annuler</button><button class="btn primary" data-send>Demander</button></div>`);
  $("[data-code]", m.el).focus();
  $("[data-send]", m.el).addEventListener("click", async () => {
    const code = $("[data-code]", m.el).value.trim();
    if (await run(() => api("POST", `/api/devices/${encodeURIComponent(deviceId)}/control`, { code: code || null }),
      code ? "Code envoyé" : "Demande envoyée — acceptez-la sur l'autre machine")) m.close();
  });
}

const DESKTOP_METHODS = [
  ["rustdesk", "RustDesk", "Windows, Mac et Linux. RustDesk doit être installé sur les deux machines."],
  ["rdp", "Bureau à distance Windows", "Vers un PC Windows Pro ou Server, avec le Bureau à distance activé. Sur Mac : application « Windows App »."],
  ["vnc", "Partage d'écran (Mac)", "Vers un Mac avec Réglages Système → Général → Partage → Partage d'écran activé."],
  ["ssh", "Terminal SSH", "Vers un serveur : donne la commande à taper dans un terminal."],
];

/** Mémorise par machine la dernière façon de s'y connecter (confort local, facultatif). */
const desktopPrefs = {
  get(id) { try { return JSON.parse(localStorage.getItem("desktop:" + id) || "{}"); } catch { return {}; } },
  set(id, v) { try { localStorage.setItem("desktop:" + id, JSON.stringify(v)); } catch { /* stockage indisponible */ } },
};

function remoteDesktopDialog(deviceId) {
  const dev = S.devices.find((d) => d.id === deviceId);
  if (!dev) return;
  const pref = desktopPrefs.get(deviceId);
  const method = pref.method || "rustdesk";
  const ip = (dev.address || "").replace(/:\d+$/, "").replace(/^\[|\]$/g, "");
  const m = modal(`${head(`Bureau à distance vers « ${esc(dev.name)} »`, `Ouvre l'outil choisi, déjà dirigé vers ${esc(ip)}. L'image et la souris passent par cet outil, pas par SyncFiles.`)}
    <div class="modal-body">
      <div class="options">${DESKTOP_METHODS.map(([id, title, desc]) => `
        <label class="option ${id === method ? "selected" : ""}">
          <input type="radio" name="method" value="${id}" ${id === method ? "checked" : ""}>
          <div><div class="o-title">${title}</div><div class="o-desc">${desc}</div></div></label>`).join("")}</div>
      <div class="field" data-for="rustdesk" style="margin-top:14px"><label>ID RustDesk de « ${esc(dev.name)} » <span style="font-weight:400;color:var(--muted)">(optionnel)</span></label>
        <input class="input" data-rustdesk value="${esc(pref.rustdesk_id || "")}" placeholder="ex. 123 456 789" autocomplete="off">
        <span class="hint">Affiché dans RustDesk sur l'autre machine. Vide : connexion par adresse IP (${esc(ip)}), à autoriser là-bas dans RustDesk → Paramètres → Sécurité → « Activer l'accès direct par IP ».</span></div>
      <div class="field" data-for="ssh" style="margin-top:14px"><label>Utilisateur <span style="font-weight:400;color:var(--muted)">(optionnel)</span></label>
        <input class="input" data-user value="${esc(pref.user || "")}" placeholder="ex. admin" autocomplete="off">
        <div data-ssh-out></div></div>
    </div>
    <div class="modal-foot"><button class="btn" data-close>Fermer</button><button class="btn primary" data-go>Ouvrir</button></div>`);
  bindOptions(m.el);
  const current = () => m.el.querySelector("input[name=method]:checked").value;
  const sync = () => {
    m.el.querySelectorAll("[data-for]").forEach((el) => { el.hidden = el.dataset.for !== current(); });
    $("[data-go]", m.el).textContent = current() === "ssh" ? "Afficher la commande" : "Ouvrir";
  };
  m.el.addEventListener("change", sync);
  sync();
  m.el.addEventListener("click", async (e) => {
    const copy = e.target.closest("[data-copy]");
    if (copy) {
      try { await navigator.clipboard.writeText(copy.dataset.copy); toast("Commande copiée"); } catch { toast("Copie impossible : sélectionnez le texte", true); }
      return;
    }
    if (!e.target.closest("[data-go]")) return;
    const body = { method: current(), rustdesk_id: $("[data-rustdesk]", m.el).value.trim() || null, user: $("[data-user]", m.el).value.trim() || null };
    desktopPrefs.set(deviceId, body);
    try {
      const r = await api("POST", `/api/devices/${encodeURIComponent(deviceId)}/desktop`, body);
      if (r.command) {
        $("[data-ssh-out]", m.el).innerHTML = `<div class="input-row" style="margin-top:10px"><code class="input" style="display:flex;align-items:center">${esc(r.command)}</code>
          <button class="btn" data-copy="${esc(r.command)}">Copier</button></div>`;
      } else {
        toast(r.message);
        m.close();
      }
    } catch (err) { toast(err.message, true); }
  });
}

async function controlCodeDialog() {
  let r;
  try { r = await api("POST", "/api/control/code"); } catch (e) { return toast(e.message, true); }
  const until = new Date(r.expires * 1000).toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit" });
  modal(`${head("Code d'accès à cette machine", "À donner à la personne qui doit prendre la main sur cette machine.")}
    <div class="modal-body" style="text-align:center">
      <div class="code" style="font-size:32px;padding:14px 22px;display:inline-block">${esc(r.code)}</div>
      <p class="hint" style="margin-top:14px">Valable une seule fois, jusqu'à ${until}. Elle le saisit dans « Prendre la main », ou :<br>
        <code>syncfiles control request "${esc(S.me.name)}" --code ${esc(r.code)}</code></p>
    </div>
    <div class="modal-foot"><button class="btn primary" data-close>Fermer</button></div>`);
}

/** Choisit, sur une machine dont on a la main, où elle enregistre le dossier partagé. */
function remoteAcceptDialog(folderId, deviceId) {
  const f = S.folders.find((x) => x.id === folderId);
  const dev = S.devices.find((d) => d.id === deviceId);
  if (!f || !dev) return;
  const m = modal(`${head(`Où enregistrer « ${esc(f.label)} » sur « ${esc(dev.name)} » ?`, "Vous avez la main sur cette machine : l'invitation y sera acceptée à cet emplacement.")}
    <div class="modal-body">
      <div class="field"><label>Dossier sur « ${esc(dev.name)} »</label>
        <div class="input-row"><input class="input" data-path value="~/${esc(f.label)}"><button class="btn" data-browse>Parcourir…</button></div>
        <span class="hint">« ~ » désigne le dossier personnel de l'autre machine. Si le dossier contient déjà des fichiers, ils seront fusionnés.</span></div>
    </div>
    <div class="modal-foot"><button class="btn" data-close>Annuler</button><button class="btn primary" data-accept>Enregistrer là-bas</button></div>`);
  m.el.addEventListener("click", async (e) => {
    if (e.target.closest("[data-browse]")) {
      const p = await pickFolder($("[data-path]", m.el).value, deviceId);
      if (p) $("[data-path]", m.el).value = p;
    } else if (e.target.closest("[data-accept]")) {
      const path = $("[data-path]", m.el).value.trim();
      if (await run(() => api("POST", `/api/devices/${encodeURIComponent(deviceId)}/accept`, { folder_id: folderId, path }), `Dossier ajouté sur « ${dev.name} »`)) m.close();
    }
  });
}

const KIND = { manual: "Créée à la main", "before-restore": "Juste avant une remise en état" };
const longDate = (ts) => new Date(ts * 1000).toLocaleString("fr-FR", { weekday: "long", day: "numeric", month: "long", hour: "2-digit", minute: "2-digit" });
const hourOf = (ts) => new Date(ts * 1000).toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit" });
function dayLabel(ts) {
  const d = new Date(ts * 1000), today = new Date();
  const days = Math.round((new Date(today.toDateString()) - new Date(d.toDateString())) / 86_400_000);
  if (days === 0) return "Aujourd'hui";
  if (days === 1) return "Hier";
  const s = d.toLocaleDateString("fr-FR", { weekday: "long", day: "numeric", month: "long" });
  return s[0].toUpperCase() + s.slice(1);
}

/** Historique d'un dossier : 1) choisir un moment, 2) le copier ailleurs ou y remettre le dossier. */
async function versionsDialog(folderId) {
  const f = S.folders.find((x) => x.id === folderId);
  if (!f) return;
  const st = { versions: null, usage: 0, pick: null, action: "copy", diff: null };
  const m = modal(`<div data-step style="display: contents"></div>`);
  const p2 = (n) => String(n).padStart(2, "0");
  const sep = f.path.includes("\\") ? "\\" : "/";
  const copyName = (v) => {
    const d = new Date(v.time * 1000);
    return `${f.label} (version du ${p2(d.getDate())}-${p2(d.getMonth() + 1)} ${p2(d.getHours())}h${p2(d.getMinutes())})`;
  };
  const parentOf = (p) => p.replace(/[\\/][^\\/]*$/, "") || "~";

  const drawList = () => {
    let list;
    if (!st.versions) list = `<div class="list-empty scanning" style="padding:0"><span class="spinner"></span>Chargement…</div>`;
    else if (!st.versions.length) list = `<div class="list-empty" style="padding:0">Aucune version pour l'instant. ${S.versions?.enabled
      ? "La première sera enregistrée automatiquement dans quelques minutes, ou cliquez sur « Enregistrer maintenant »."
      : "Les versions automatiques sont désactivées (⚙ Réglages) : cliquez sur « Enregistrer maintenant » pour en créer une."}</div>`;
    else {
      let day = null;
      list = `<div class="timeline">${st.versions.map((v) => {
        const label = dayLabel(v.time);
        const header = label !== day ? `<div class="tl-day">${esc(label)}</div>` : "";
        day = label;
        return `${header}<label class="tl-item ${st.pick === v.id ? "selected" : ""}">
          <input type="radio" name="version" value="${esc(v.id)}" ${st.pick === v.id ? "checked" : ""}>
          <span class="tl-time">${hourOf(v.time)}</span>
          <span class="tl-desc">${plural(v.files, "fichier")} · ${bytes(v.bytes)}${KIND[v.kind] ? ` · ${KIND[v.kind]}` : ""}</span>
        </label>`;
      }).join("")}</div>`;
    }
    $("[data-step]", m.el).innerHTML = `${head(`Historique de « ${esc(f.label)} »`, "Choisissez le moment auquel vous voulez revenir.", [true, false])}
      <div class="modal-body">
        <p class="hint" style="margin:0 0 14px">${S.versions?.enabled
          ? `Cette machine enregistre une version du dossier <b>${esc(everyLabel(S.versions.every_minutes))}</b> s'il a changé, et garde les <b>${S.versions.max_versions} plus récentes</b>. Celles créées avec « Enregistrer maintenant » ou avant une remise en état ne comptent pas dans ce maximum (gardées ${f.snapshot_days} jours).`
          : `Versions automatiques <b>désactivées</b> (⚙ Réglages) : seules celles créées avec « Enregistrer maintenant » ou avant une remise en état existent. Elles sont gardées ${f.snapshot_days} jours.`}
          Ces versions restent sur cette machine et ne sont pas synchronisées.</p>
        <p class="hint" style="margin:-6px 0 14px">Rangées dans <code title="${esc(f.snapshot_dir)}">${esc(homeShort(f.snapshot_dir))}</code> · <a href="#" data-location>Changer d'emplacement…</a></p>
        ${list}
      </div>
      <div class="modal-foot"><span class="left hint">${st.versions?.length ? `Espace utilisé : ${bytes(st.usage)}` : ""}</span>
        <button class="btn" data-create>${I.plus} Enregistrer maintenant</button>
        <button class="btn primary" data-next ${st.pick ? "" : "disabled"}>Continuer</button></div>`;
  };

  const drawAction = () => {
    const v = st.versions.find((x) => x.id === st.pick);
    const copy = st.action === "copy";
    let detail;
    if (copy) {
      detail = `<div class="field" style="margin:14px 0 0"><label>Nouveau dossier</label>
          <div class="input-row"><input class="input" data-path value="${esc(st.path)}"><button class="btn" data-browse>Parcourir…</button></div></div>`;
    } else if (!st.diff) {
      detail = `<div class="list-empty scanning" style="padding:14px 0 0"><span class="spinner"></span>Comparaison avec le dossier actuel…</div>`;
    } else {
      const d = st.diff;
      const group = (items, one, many) => items.length ? `<details class="changes"><summary><b>${items.length}</b> ${items.length > 1 ? many : one}</summary>
        <ul>${items.slice(0, 200).map((p) => `<li>${esc(p)}</li>`).join("")}${items.length > 200 ? `<li>… et ${items.length - 200} autres</li>` : ""}</ul></details>` : "";
      detail = !d.restore.length && !d.replace.length && !d.delete.length
        ? `<p class="hint" style="margin:14px 0 0">Le dossier est déjà exactement dans cet état : rien à changer.</p>`
        : `<div style="margin-top:14px">
            ${group(d.restore, "fichier sera recréé", "fichiers seront recréés")}
            ${group(d.replace, "fichier reviendra à son ancien contenu", "fichiers reviendront à leur ancien contenu")}
            ${group(d.delete, "fichier sera supprimé (il n'existait pas encore)", "fichiers seront supprimés (ils n'existaient pas encore)")}
            <div class="notice">Avant de toucher au dossier, sa version actuelle est enregistrée : vous pourrez annuler.<br>
              <b>La synchro de ce dossier est mise en pause.</b> Si vous la reprenez ensuite, cet état sera envoyé à toutes les autres machines.</div></div>`;
    }
    const nothing = !copy && st.diff && !st.diff.restore.length && !st.diff.replace.length && !st.diff.delete.length;
    $("[data-step]", m.el).innerHTML = `${head("Que voulez-vous faire ?", `Version du ${esc(longDate(v.time))}.`, [true, true])}
      <div class="modal-body">
        <div class="options">
          <label class="option ${copy ? "selected" : ""}"><input type="radio" name="action" value="copy" ${copy ? "checked" : ""}>
            <div><div class="o-title">En faire une copie dans un nouveau dossier <span class="tag">conseillé</span></div>
              <div class="o-desc">Pour reprendre des fichiers. Le dossier synchronisé ne change pas et rien n'est envoyé aux autres machines.</div></div></label>
          <label class="option ${copy ? "" : "selected"}"><input type="radio" name="action" value="restore" ${copy ? "" : "checked"}>
            <div><div class="o-title">Remettre le dossier dans cet état</div>
              <div class="o-desc">Remplace le contenu actuel du dossier sur cette machine.</div></div></label>
        </div>
        ${detail}
      </div>
      <div class="modal-foot"><button class="btn left" data-back>Retour</button>
        <button class="btn ${copy ? "primary" : "danger-solid"}" data-go ${nothing || (!copy && !st.diff) ? "disabled" : ""}>${copy ? "Créer la copie" : "Remettre dans cet état"}</button></div>`;
  };

  const load = async () => {
    try {
      const d = await api("GET", `/api/folders/${folderId}/versions`);
      st.versions = d.versions;
      st.usage = d.disk_usage;
    } catch (e) { toast(e.message, true); st.versions = []; }
    drawList();
  };
  const loadDiff = async () => {
    try {
      st.diff = await api("GET", `/api/folders/${folderId}/versions/${st.pick}/diff`);
    } catch (e) { toast(e.message, true); st.action = "copy"; }
    if (st.step === 1) drawAction();
  };

  m.el.addEventListener("change", (e) => {
    if (e.target.name === "version") { st.pick = e.target.value; drawList(); }
    if (e.target.name === "action") {
      st.action = e.target.value;
      drawAction();
      if (st.action === "restore" && !st.diff) loadDiff();
    }
  });
  m.el.addEventListener("input", (e) => { if (e.target.matches("[data-path]")) st.path = e.target.value; });
  m.el.addEventListener("click", async (e) => {
    const go = e.target.closest("[data-go]");
    if (e.target.closest("[data-location]")) {
      e.preventDefault();
      m.close();
      versionsLocationDialog(folderId);
    } else if (e.target.closest("[data-create]")) {
      e.target.closest("[data-create]").disabled = true;
      if (await run(() => api("POST", `/api/folders/${folderId}/versions`), "Version enregistrée")) await load();
      else drawList();
    } else if (e.target.closest("[data-next]")) {
      const v = st.versions.find((x) => x.id === st.pick);
      st.step = 1; st.action = "copy"; st.diff = null;
      st.path = parentOf(homeShort(f.path)) + sep + copyName(v);
      drawAction();
    } else if (e.target.closest("[data-back]")) {
      st.step = 0; drawList();
    } else if (e.target.closest("[data-browse]")) {
      const p = await pickFolder(parentOf(st.path));
      if (p) { st.path = homeShort(p) + sep + copyName(st.versions.find((x) => x.id === st.pick)); drawAction(); }
    } else if (go) {
      go.disabled = true;
      go.innerHTML = `<span class="spinner"></span> ${st.action === "copy" ? "Copie…" : "Remise en état…"}`;
      try {
        if (st.action === "copy") {
          const r = await api("POST", `/api/folders/${folderId}/versions/${st.pick}/export`, { path: st.path.trim() });
          toast(`Copie créée : ${plural(r.written, "fichier")} dans ${homeShort(r.path)}`);
        } else {
          const r = await api("POST", `/api/folders/${folderId}/versions/${st.pick}/restore`);
          toast(`Dossier remis en état : ${plural(r.written, "fichier")} écrit(s), ${r.deleted} supprimé(s). Synchro en pause.`);
          refresh();
        }
        m.close();
      } catch (err) {
        toast(err.message, true);
        drawAction();
      }
    }
  });
  drawList();
  load();
}

/** Choisit où ranger les versions d'un dossier ; celles qui existent y sont déplacées. */
async function versionsLocationDialog(folderId) {
  const f = S.folders.find((x) => x.id === folderId);
  if (!f) return;
  // L'emplacement choisi est le dossier parent : SyncFiles y crée un sous-dossier par dossier synchronisé.
  const rootOf = (p) => p.replace(/[\\/][^\\/]*$/, "");
  const m = modal(`${head("Emplacement des versions", `Historique de « ${esc(f.label)} » sur cette machine.`)}
    <div class="modal-body">
      <div class="field"><label>Actuellement</label><code title="${esc(f.snapshot_dir)}">${esc(homeShort(f.snapshot_dir))}</code>
        <span class="hint" data-usage>${f.snapshot_dir_custom ? "" : "Emplacement par défaut, avec la configuration de SyncFiles. "}</span></div>
      <div class="field"><label>Nouvel emplacement</label>
        <div class="input-row"><input class="input" data-snapdir value="${esc(f.snapshot_dir_custom ? homeShort(rootOf(f.snapshot_dir)) : "")}" placeholder="ex. D:\\Sauvegardes ou /Volumes/Externe/Versions">
        <button class="btn" data-browse-snapdir>Parcourir…</button></div>
        <span class="hint">Un sous-dossier <code>${esc(f.id)}</code> y sera créé. Choisissez un emplacement en dehors des dossiers synchronisés.</span></div>
      <div class="notice">Les versions existantes sont <b>déplacées</b> (copiées puis effacées de l'ancien emplacement si c'est un autre disque). En cas d'erreur, rien n'est perdu.</div>
    </div>
    <div class="modal-foot">${f.snapshot_dir_custom ? `<button class="btn left" data-default>Revenir à l'emplacement par défaut</button>` : ""}
      <button class="btn" data-close>Annuler</button><button class="btn primary" data-move>Déplacer</button></div>`);
  api("GET", `/api/folders/${folderId}/versions`).then((d) => {
    const u = $("[data-usage]", m.el);
    if (u) u.textContent += `${plural(d.versions.length, "version")} · ${bytes(d.disk_usage)}`;
  }).catch(() => {});
  const move = async (btn, path) => {
    const label = btn.innerHTML;
    m.el.querySelectorAll(".modal-foot .btn").forEach((b) => (b.disabled = true));
    btn.innerHTML = `<span class="spinner"></span> Déplacement…`;
    try {
      const r = await api("POST", `/api/folders/${folderId}/versions/location`, { path });
      toast(`Versions rangées dans ${homeShort(r.path)}`);
      refresh();
      m.close();
    } catch (err) {
      toast(err.message, true);
      m.el.querySelectorAll(".modal-foot .btn").forEach((b) => (b.disabled = false));
      btn.innerHTML = label;
    }
  };
  m.el.addEventListener("click", async (e) => {
    if (e.target.closest("[data-browse-snapdir]")) await browseVersionsField(m.el);
    else if (e.target.closest("[data-default]")) move(e.target.closest("[data-default]"), "");
    else if (e.target.closest("[data-move]")) {
      const path = $("[data-snapdir]", m.el).value.trim();
      if (!path) return toast("Choisissez un emplacement", true);
      move(e.target.closest("[data-move]"), path);
    }
  });
}

function textPrompt(title, sub, label, value, onSave) {
  const m = modal(`${head(title, sub)}
    <div class="modal-body"><div class="field" style="margin:0"><label>${label}</label><input class="input" data-value value="${esc(value)}"></div></div>
    <div class="modal-foot"><button class="btn" data-close>Annuler</button><button class="btn primary" data-save>Enregistrer</button></div>`);
  const save = async () => { if (await onSave($("[data-value]", m.el).value)) m.close(); };
  $("[data-save]", m.el).addEventListener("click", save);
  $("[data-value]", m.el).addEventListener("keydown", (e) => e.key === "Enter" && save());
}

function resetDialog(folderId) {
  const f = S.folders.find((x) => x.id === folderId);
  const m = modal(`${head(`Réinitialiser la synchro de « ${esc(f.label)} » ?`, "Elle repart de zéro, comme pour un nouveau partage.")}
    <div class="modal-body">
      <p style="margin:0">À utiliser si le dossier est indiqué « à jour » alors que des fichiers manquent.
        Cette machine relit tout le dossier puis le compare de nouveau avec les autres.</p>
      <div class="notice" style="margin-top:12px"><b>Aucun fichier n'est supprimé.</b> Les fichiers manquants sont récupérés, les fichiers identiques ne sont pas retéléchargés.</div>
    </div>
    <div class="modal-foot"><button class="btn" data-close>Annuler</button><button class="btn primary" data-ok>${I.refresh} Réinitialiser</button></div>`);
  $("[data-ok]", m.el).addEventListener("click", async (e) => {
    const b = e.currentTarget;
    b.disabled = true;
    b.innerHTML = `<span class="spinner"></span> Lecture du dossier…`;
    if (await run(() => api("POST", `/api/folders/${folderId}/reset`), "Synchro réinitialisée")) m.close();
    else { b.disabled = false; b.innerHTML = `${I.refresh} Réinitialiser`; }
  });
}

function confirmDialog(title, text, okLabel, onOk) {
  const m = modal(`${head(title)}<div class="modal-body"><p style="margin:0;color:var(--muted)">${text}</p></div>
    <div class="modal-foot"><button class="btn" data-close>Annuler</button><button class="btn primary" data-ok style="background:var(--err);border-color:var(--err)">${okLabel}</button></div>`);
  $("[data-ok]", m.el).addEventListener("click", async () => { if (await onOk()) m.close(); });
}

function pairByAddress() {
  const m = modal(`${head("Associer manuellement", "Si l'autre machine n'apparaît pas dans « À proximité ».")}
    <div class="modal-body">
      <div class="field"><label>Identifiant ou adresse IP de l'autre machine</label><input class="input" data-addr placeholder="ABCD-EFGH-… ou 192.168.1.20">
        <span class="hint">L'identifiant est affiché en haut de l'interface de l'autre SyncFiles (les premiers groupes suffisent). Sur un autre réseau ou via VPN, utilisez son adresse IP.</span></div>
      <div class="field" style="margin:0"><label>Cette machine</label><code>${esc(S.me.id)}</code>${S.me.address ? ` <code>${esc(S.me.address)}</code>` : ""}</div>
    </div>
    <div class="modal-foot"><button class="btn" data-close>Annuler</button><button class="btn primary" data-go>${I.link} Associer</button></div>`);
  const go = async () => {
    const address = $("[data-addr]", m.el).value.trim();
    if (!address) return;
    const btn = $("[data-go]", m.el);
    btn.disabled = true;
    if (await run(() => api("POST", "/api/devices/pair", { address }), "Demande envoyée")) m.close();
    else btn.disabled = false;
  };
  $("[data-go]", m.el).addEventListener("click", go);
  $("[data-addr]", m.el).addEventListener("keydown", (e) => e.key === "Enter" && go());
}

const everyShort = (mn) => (mn % 60 === 0 ? `${mn / 60} h` : `${mn} min`);
const everyLabel = (mn) => (mn === 60 ? "chaque heure" : `toutes les ${everyShort(mn)}`);

function updateDialog(update) {
  const version = update.latest;
  const m = modal(`${head(`SyncFiles ${esc(version)} est disponible`, `Version actuelle sur « ${esc(myName())} » · ${esc(S.version)}`)}
    <div class="modal-body">
      <div data-progress role="status">${update.installable
        ? "SyncFiles téléchargera la mise à jour, vérifiera son intégrité puis redémarrera sur cette machine. Vos dossiers et vos réglages seront conservés."
        : "L’installation automatique est indisponible pour cette version sur cette machine."}</div>
      <p><a class="release-link" href="https://github.com/srihane/syncfiles/releases/tag/v${encodeURIComponent(version)}" target="_blank" rel="noopener noreferrer">Notes de version et téléchargement manuel ↗</a></p>
    </div>
    <div class="modal-foot"><button class="btn" data-close>Fermer</button>
      ${update.installable ? '<button class="btn primary" data-install>Installer et redémarrer</button>' : ""}</div>`);
  const install = $("[data-install]", m.el);
  const progress = $("[data-progress]", m.el);
  install?.addEventListener("click", async () => {
    install.disabled = true;
    progress.textContent = "Téléchargement et vérification de la mise à jour…";
    try {
      await api("POST", "/api/update/install", { version });
    } catch (e) {
      progress.textContent = e.message;
      install.disabled = false;
      if (!m.el.isConnected) toast(e.message, true);
      return;
    }
    progress.textContent = "Redémarrage de SyncFiles…";
    for (let i = 0; i < 40; i++) {
      await new Promise((resolve) => setTimeout(resolve, 750));
      try {
        if ((await api("GET", "/api/state")).version === version) {
          location.reload();
          return;
        }
      } catch { /* Le service redémarre. */ }
    }
    progress.textContent = "La mise à jour est installée. Relancez SyncFiles si la connexion ne revient pas.";
  });
}

function settingsDialog() {
  // Fréquence affichée en heures si elle tombe juste, sinon en minutes.
  const every = S.versions?.every_minutes ?? 60;
  const everyUnit = every % 60 === 0 ? 60 : 1;
  const everyValue = every / everyUnit;
  const m = modal(`${head("Réglages")}
    <div class="modal-body" style="padding-top:6px">
      <div class="switch-row">
        <div class="grow"><div class="title">Mises à jour</div>
          <div class="sub" data-update-status role="status">SyncFiles ${esc(S.version)}${S.update?.available ? " · Version " + esc(S.update.latest) + " disponible" : ""}</div></div>
        <button class="btn" data-update>${S.update?.available ? "Voir la version" : "Vérifier"}</button>
      </div>
      <div class="switch-row">
        <div class="grow"><div class="title">Nom de cette machine</div><div class="sub">${esc(S.me.name)}</div></div>
        <button class="btn" data-rename>Renommer</button>
      </div>
      <div class="switch-row">
        <div class="grow"><div class="title">Lancer au démarrage</div>
          <div class="sub">SyncFiles démarre en arrière-plan à chaque ouverture de session.</div></div>
        <label class="switch"><input type="checkbox" data-autostart ${S.autostart ? "checked" : ""}><span></span></label>
      </div>
      <div class="switch-row">
        <div class="grow"><div class="title">Enregistrer les versions</div>
          <div class="sub">Garde automatiquement des points de restauration de chaque dossier, s'il a changé. Désactivé : seules les versions créées à la main existent.</div>
          <div class="every" data-every-row ${S.versions?.enabled ? "" : "hidden"}>
            <span>Toutes les</span>
            <input class="input input-sm" type="number" min="1" data-every value="${everyValue}" style="width:64px">
            <select class="input input-sm" data-unit>
              <option value="1" ${everyUnit === 1 ? "selected" : ""}>minutes</option>
              <option value="60" ${everyUnit === 60 ? "selected" : ""}>heures</option></select>
            <span style="flex-basis:100%;height:0"></span>
            <span>Garder au maximum</span>
            <input class="input input-sm" type="number" min="1" max="1000" data-max value="${S.versions?.max_versions ?? 2}" style="width:64px">
            <span>versions par dossier</span></div></div>
        <label class="switch"><input type="checkbox" data-versions ${S.versions?.enabled ? "checked" : ""}><span></span></label>
      </div>
      <div class="switch-row">
        <div class="grow"><div class="title">Arrêter SyncFiles</div>
          <div class="sub">Coupe la synchronisation sur cette machine jusqu'au prochain lancement.</div></div>
        <button class="btn danger-solid" data-quit>${I.power} Arrêter</button>
      </div>
    </div>`);
  const check = $("[data-update]", m.el);
  check.addEventListener("click", async () => {
    const status = $("[data-update-status]", m.el);
    check.disabled = true;
    status.textContent = "Vérification sur GitHub…";
    try {
      const update = await api("POST", "/api/update/check", {});
      refresh();
      if (!m.el.isConnected) return;
      if (update.available) {
        m.close();
        updateDialog(update);
      } else {
        status.textContent = `SyncFiles ${S.version} est à jour.`;
        check.textContent = "Vérifier";
      }
    } catch (e) {
      status.textContent = e.message;
    } finally {
      check.disabled = false;
    }
  });
  $("[data-autostart]", m.el).addEventListener("change", (e) =>
    run(() => api("POST", "/api/autostart", { enabled: e.target.checked }),
      e.target.checked ? "SyncFiles se lancera au démarrage" : "Lancement au démarrage désactivé"));
  const saveVersions = () => {
    const enabled = $("[data-versions]", m.el).checked;
    $("[data-every-row]", m.el).hidden = !enabled;
    const every_minutes = Math.round(Number($("[data-every]", m.el).value) * Number($("[data-unit]", m.el).value));
    const max_versions = Math.round(Number($("[data-max]", m.el).value));
    run(() => api("POST", "/api/settings/versions", { enabled, every_minutes, max_versions }),
      enabled ? `Versions enregistrées ${everyLabel(every_minutes)}, ${max_versions} au maximum` : "Versions automatiques désactivées");
  };
  ["[data-versions]", "[data-every]", "[data-unit]", "[data-max]"].forEach((sel) => $(sel, m.el).addEventListener("change", saveVersions));
  $("[data-rename]", m.el).addEventListener("click", () => { m.close(); actions.rename(); });
  $("[data-quit]", m.el).addEventListener("click", () => { m.close(); actions.quit(); });
}

// --- Actions -------------------------------------------------------------------------
const actions = {
  tab: (d) => { tab = d.tab; openMenu = null; try { localStorage.setItem("tab", tab); } catch {} render(); },
  menu: (d) => { openMenu = openMenu === d.id ? null : d.id; renderFolders(); },
  "copy-id": async () => {
    try { await navigator.clipboard.writeText(S.me.id); toast("Identifiant copié"); } catch { toast(S.me.id); }
  },
  rename: () => textPrompt("Nom de cette machine", "C'est le nom que verront vos autres machines.", "Nom", S.me.name,
    (name) => run(() => api("POST", "/api/me", { name }), "Nom enregistré")),
  settings: () => settingsDialog(),
  update: () => updateDialog(S.update),
  "update-later": () => { deferredVersion = S.update.latest; renderRequests(); },
  quit: () => confirmDialog("Arrêter SyncFiles ?", "La synchronisation s'arrête sur cette machine jusqu'à ce que vous relanciez SyncFiles.", "Arrêter",
    async () => {
      try { await api("POST", "/api/quit"); } catch { /* le serveur s'arrête : réponse parfois coupée */ }
      showStopped();
      return true;
    }),
  "add-folder": () => addFolderWizard(),
  share: (d) => shareDialog(d.id),
  "edit-policy": (d) => editPolicy(d.folder, d.device),
  open: (d) => run(() => api("POST", `/api/folders/${d.id}/open`)),
  rescan: (d) => run(() => api("POST", `/api/folders/${d.id}/rescan`), "Analyse lancée"),
  "reset-folder": (d) => resetDialog(d.id),
  pause: (d) => {
    const f = S.folders.find((x) => x.id === d.id);
    run(() => api("POST", `/api/folders/${d.id}`, { paused: !f.paused }), f.paused ? "Synchro reprise" : "Synchro en pause");
  },
  versions: (d) => versionsDialog(d.id),
  "versions-location": (d) => versionsLocationDialog(d.id),
  "rename-folder": (d) => {
    const f = S.folders.find((x) => x.id === d.id);
    textPrompt("Renommer le dossier", "Le dossier sur le disque n'est pas renommé.", "Nom affiché", f.label,
      (label) => run(() => api("POST", `/api/folders/${d.id}`, { label }), "Dossier renommé"));
  },
  "remove-folder": (d) => {
    const f = S.folders.find((x) => x.id === d.id);
    confirmDialog(`Arrêter la synchro de « ${esc(f.label)} » ?`, "Vos fichiers restent sur cette machine et sur les autres. Seule la synchronisation s'arrête.", "Arrêter",
      () => run(() => api("DELETE", `/api/folders/${d.id}`), "Synchro arrêtée"));
  },
  pair: (d) => run(() => api("POST", "/api/devices/pair", { device_id: d.id }), "Demande envoyée"),
  "pair-ip": () => pairByAddress(),
  "pair-respond": (d) => run(() => api("POST", `/api/pairings/${encodeURIComponent(d.id)}`, { accept: d.accept === "1" }), d.accept === "1" ? "Machine associée" : null),
  "remove-device": (d) => {
    const dev = S.devices.find((x) => x.id === d.id);
    confirmDialog(`Retirer « ${esc(dev.name)} » ?`, "Elle ne pourra plus synchroniser avec cette machine. Aucun fichier n'est supprimé.", "Retirer",
      () => run(() => api("DELETE", `/api/devices/${encodeURIComponent(d.id)}`), "Machine retirée"));
  },
  "control-request": (d) => controlRequestDialog(d.id),
  "control-code": () => controlCodeDialog(),
  desktop: (d) => remoteDesktopDialog(d.id),
  "remote-pause": (d) => run(() => api("POST", `/api/devices/${encodeURIComponent(d.device)}/pause`, { folder_id: d.folder, paused: d.paused === "1" }),
    d.paused === "1" ? "Mis en pause sur l'autre machine" : "Repris sur l'autre machine"),
  "control-respond": (d) => run(() => api("POST", `/api/devices/${encodeURIComponent(d.id)}/control/respond`, { accept: d.accept === "1" }), d.accept === "1" ? "Prise de main accordée" : null),
  "control-end": (d) => run(() => api("DELETE", `/api/devices/${encodeURIComponent(d.id)}/control`)),
  "remote-accept": (d) => remoteAcceptDialog(d.folder, d.device),
  "inv-accept": (d) => acceptInvitation(d.device, d.folder),
  "inv-decline": (d) => run(() => api("POST", "/api/invitations/decline", { device_id: d.device, folder_id: d.folder })),
  resolve: (d) => run(() => api("POST", "/api/conflicts/resolve", { folder_id: d.folder, path: d.path, choice: d.choice }), "Conflit résolu"),
};

document.addEventListener("click", (e) => {
  const el = e.target.closest("[data-action]");
  if (el && !el.closest(".backdrop")) {
    if (el.dataset.action !== "menu" && openMenu) { openMenu = null; renderFolders(); }
    actions[el.dataset.action]?.(el.dataset, el);
    return;
  }
  if (openMenu && !e.target.closest(".menu")) { openMenu = null; renderFolders(); }
});

$("#btn-settings").innerHTML = I.gear;
$("#btn-quit").innerHTML = I.power;
$("#stopped .big-icon").innerHTML = I.power;
connectEvents();
refresh();
setInterval(() => S && tab === "activity" && renderActivity(), 30000);
