const assert = require("node:assert/strict");
const { test } = require("node:test");
const { readFileSync } = require("node:fs");
const { join } = require("node:path");
const vm = require("node:vm");

// Exécuter le code livré avec l'application sans ouvrir de connexion.
const context = vm.createContext({
  document: { addEventListener() {}, querySelector: () => ({}) },
  EventSource: class { addEventListener() {} },
  fetch: () => new Promise(() => {}),
  setInterval() {},
});
vm.runInContext(readFileSync(join(__dirname, "../ui/app.js"), "utf8"), context);

function display(status, { paused = false, others = [], conflicts = [] } = {}) {
  const folder = { id: "local", paused, status, links: [{ accepted: true, online: true }] };
  context.snapshot = { folders: [folder, ...others], conflicts };
  return vm.runInContext("S = snapshot; [globalStatus()[1], ...folderState(S.folders[0]).slice(1)]", context);
}

test("une analyse masque les anciens totaux, même si l’index est déjà rempli", () => {
  for (const files of [0, 44749]) {
    const status = { state: "scanning", files, bytes: 21395648780 };
    const [header, title, initial] = display(status);
    assert.equal(header, "Analyse en cours…");
    assert.equal(title, "Analyse du dossier…");
    assert.equal(initial, "");
    assert.equal(display({ ...status, scan_files: 1, scan_bytes: 0 })[2], "1 fichier parcouru · 0 o");
    assert.equal(display({ ...status, scan_files: 12, scan_bytes: 2048 })[2], "12 fichiers parcourus · 2 Ko");
  }
});

test("l’index terminé remplace les compteurs d’analyse", () => {
  const [header, title, meta] = display({ state: "idle", files: 14, bytes: 4096, scan_files: 12 });
  assert.equal(header, "Tout est à jour");
  assert.equal(title, "À jour");
  assert.equal(meta, "14 fichiers · 4 Ko");
});

test("pause, transfert, conflit et erreur conservent leur priorité", () => {
  const scan = { state: "scanning", files: 10 };
  assert.equal(display(scan, { paused: true })[1], "En pause");
  const transfer = { state: "syncing", done_bytes: 1, need_bytes: 4, need_files: 1 };
  assert.equal(display(transfer)[1], "Synchronisation… 25 %");
  assert.equal(display(scan, { others: [{ status: transfer }] })[0], "Synchronisation…");
  assert.equal(display(scan, { others: [{ status: { state: "error" } }] })[0], "Un problème est survenu");
  assert.equal(display(scan, { conflicts: [{ folder_id: "local" }] })[0], "Conflit à résoudre");
});
