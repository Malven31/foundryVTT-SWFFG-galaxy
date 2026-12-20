// The GM's galaxy manager: import the official appendix (and optionally
// SWGalacticMap's planets.json), create the galaxy scene, place the reference
// map, manage the hyperspace routes, edit and give the common knowledge,
// reveal in bulk, save the galaxy to a file and load it back.

import { MODULE, MODULE_PATH } from '../constants.js';
import { normalizeEntries, parseAppendix } from '../import/appendix.js';
import { enrichFromSWGalacticMap } from '../import/swgalacticmap.js';
import { exportGalaxy, importGalaxy } from '../galaxy/backup.js';
import { buildSystems, hashSeed } from '../galaxy/build.js';
import {
  applyCommonKnowledge,
  commonEdited,
  commonPack,
  commonPopulous,
  knownSet,
  loadCommonKnowledge,
  players,
  resetKnowledge,
  saveCommonPopulous,
} from '../galaxy/knowledge.js';
import { addShippedRoutes, deleteRoute, routeColor, routeName, routes as galaxyRoutes, shippedRouteLists } from '../galaxy/routes.js';
import { createGalaxyScene, galaxyScene, referenceTile, setReferenceMap } from '../galaxy/scene.js';
import { CHANGED_HOOK, meta as galaxyMeta, saveImport, systems as galaxySystems } from '../galaxy/store.js';
import { openBulkReveal } from './bulk-reveal.js';
import { openCommonEditor } from './knowledge-editor.js';
import { openRouteEditor } from './route-editor.js';

const t = (key, data) => (data ? game.i18n.format(`SWFFG_GALAXY.${key}`, data) : game.i18n.localize(`SWFFG_GALAXY.${key}`));
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
// Bump when the import or placement rules change. 2: systems lined up on the
// major routes. 3: each sector's systems grouped together in their square.
// 4: the systems labelled on the official map placed on their dot.
const GENERATION = 4;
const hex = (c) => `#${(c ?? 0).toString(16).padStart(6, '0')}`;
/** The populated worlds everyone may know: none, or from 10^min inhabitants. */
const POPULOUS_CHOICES = [0, 9, 10, 11, 12];

/**
 * The famous systems, whose SWGalacticMap position is kept on import (the
 * others are regrouped by sector): the common knowledge, the famous list and
 * the worlds the lore describes.
 */
const readData = (file) =>
  fetch(`${MODULE_PATH}/data/${file}`)
    .then((r) => (r.ok ? r.json() : {}))
    .catch(() => ({}));

async function landmarkIds() {
  const [common, lore] = await Promise.all([readData('common-knowledge.json'), readData('lore.json')]);
  return [...new Set([...Object.keys(common.systems ?? {}), ...(common.famous ?? []), ...Object.keys(lore.systems ?? {})])];
}

/** The positions measured on the official map: {id: [x, y]} in grid squares. */
async function officialPositions() {
  return (await readData('positions.json')).systems ?? {};
}

let instance = null;

export function openManager() {
  if (!game.user.isGM) return ui.notifications.warn(t('Manager.GmOnly'));
  instance ??= new GalaxyManager();
  return instance.render({ force: true });
}

/** A "Galaxy" button in the scene directory header (GM). */
export function registerManagerEntryPoints() {
  Hooks.on('renderSceneDirectory', (_app, html) => {
    if (!game.user.isGM) return;
    const root = html instanceof HTMLElement ? html : html?.[0];
    const actions = root?.querySelector('.header-actions');
    if (!actions || actions.querySelector('.swffg-galaxy-manager-open')) return;
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'swffg-galaxy-manager-open';
    b.innerHTML = `<i class="fas fa-galaxy"></i> <span>${esc(t('Manager.Button'))}</span>`;
    b.title = t('Manager.Title');
    b.addEventListener('click', () => openManager());
    actions.append(b);
  });
}

class GalaxyManager extends foundry.applications.api.ApplicationV2 {
  static DEFAULT_OPTIONS = {
    id: 'swffg-galaxy-manager',
    classes: ['swffg-galaxy-manager'],
    window: { title: 'SWFFG_GALAXY.Manager.Title', icon: 'fas fa-galaxy', resizable: true },
    position: { width: 520, height: 'auto' },
    actions: {
      import: GalaxyManager.#onImport,
      scene: GalaxyManager.#onScene,
      reference: GalaxyManager.#onReference,
      common: GalaxyManager.#onCommon,
      resetKnowledge: GalaxyManager.#onResetKnowledge,
      editCommon: () => openCommonEditor(),
      bulk: () => openBulkReveal(),
      exportGalaxy: GalaxyManager.#onExport,
      importGalaxy: GalaxyManager.#onImportBackup,
      newRoute: () => openRouteEditor(),
      editRoute: (_event, target) => openRouteEditor(target.dataset.id),
      deleteRoute: GalaxyManager.#onDeleteRoute,
      restoreRoutes: GalaxyManager.#onRestoreRoutes,
    },
  };

  #hook = null;

  _onFirstRender(context, options) {
    super._onFirstRender?.(context, options);
    // The route list follows the galaxy (the route editor saves while this is open).
    this.#hook = Hooks.on(CHANGED_HOOK, (change) => {
      const keys = ['routes', 'meta', 'common', '-=common', 'commonPopulous', '-=commonPopulous'];
      if (change && (keys.some((k) => k in change) || change.systems === null)) this.render();
    });
  }

  _onClose(options) {
    Hooks.off(CHANGED_HOOK, this.#hook);
    this.#hook = null;
    super._onClose?.(options);
  }

  async _renderHTML() {
    await loadCommonKnowledge();
    const m = galaxyMeta();
    const count = Object.keys(galaxySystems()).length;
    const scene = galaxyScene();
    const status = m
      ? t('Manager.Status', { count: count.toLocaleString(), seed: m.masterSeed, date: new Date(m.importedAt).toLocaleString(), enriched: m.enriched ?? 0 })
      : t('Manager.NoGalaxy');
    const outdated = m && (m.version ?? 1) < GENERATION ? `<p class="notification warning">${esc(t('Manager.Outdated'))}</p>` : '';
    return `
      <section class="swffg-galaxy-manager-body">
        <p class="status-line">${esc(status)}</p>
        ${outdated}
        <fieldset>
          <legend>${esc(t('Manager.ImportTitle'))}</legend>
          <p class="hint">${t('Manager.ImportHint')}</p>
          <div class="form-group"><label>${esc(t('Manager.Appendix'))}</label><input type="file" name="appendix" accept=".pdf,application/pdf"></div>
          <div class="form-group"><label>${esc(t('Manager.Planets'))}</label><input type="file" name="planets" accept=".json,application/json"></div>
          <p class="hint">${t('Manager.PlanetsHint')}</p>
          <div class="form-group"><label>${esc(t('Manager.Seed'))}</label><input type="text" name="seed" value="${esc(m?.masterSeed ?? '')}" placeholder="${esc(t('Manager.SeedRandom'))}"></div>
          <button type="button" data-action="import"><i class="fas fa-file-import"></i> ${esc(t(m ? 'Manager.Reimport' : 'Manager.Import'))}</button>
          <p class="progress"></p>
        </fieldset>
        <fieldset>
          <legend>${esc(t('Manager.SceneTitle'))}</legend>
          <button type="button" data-action="scene" ${m ? '' : 'disabled'}><i class="fas fa-map"></i> ${esc(t(scene ? 'Manager.ViewScene' : 'Manager.CreateScene'))}</button>
        </fieldset>
        <fieldset>
          <legend>${esc(t('Manager.ReferenceTitle'))}</legend>
          <p class="hint">${t('Manager.ReferenceHint')}</p>
          <div class="form-group"><label>${esc(t('Manager.ReferenceFile'))}</label><input type="file" name="reference" accept="image/*"></div>
          <button type="button" data-action="reference" ${scene ? '' : 'disabled'}><i class="fas fa-crosshairs"></i> ${esc(t(referenceTile(scene) ? 'Manager.ReferenceReplace' : 'Manager.ReferencePlace'))}</button>
        </fieldset>
        ${m ? this.#routesHTML() : ''}
        <fieldset>
          <legend>${esc(t('Manager.CommonTitle'))}</legend>
          <p class="hint">${esc(t('Manager.CommonHint'))}</p>
          <p class="status-line">${esc(t(commonEdited() ? 'Manager.CommonOwn' : 'Manager.CommonShipped', { n: commonPack().sys.filter(([id]) => galaxySystems()[id]).length }))}</p>
          <div class="form-group"><label>${esc(t('Manager.CommonPopulous'))}</label>
            <select name="commonPopulous" ${m ? '' : 'disabled'}>${POPULOUS_CHOICES.map((min) => `<option value="${min}" ${min === commonPopulous().min ? 'selected' : ''}>${esc(t(`Manager.Populous${min}`))}</option>`).join('')}</select></div>
          <div class="buttons">
            <button type="button" data-action="editCommon" ${m ? '' : 'disabled'}><i class="fas fa-pen"></i> ${esc(t('Manager.CommonEdit'))}</button>
            <button type="button" data-action="common" ${m ? '' : 'disabled'}><i class="fas fa-users"></i> ${esc(t('Manager.CommonApply'))}</button>
          </div>
          <p class="hint">${esc(t('Manager.ResetHint'))}</p>
          <button type="button" data-action="resetKnowledge" ${m ? '' : 'disabled'}><i class="fas fa-rotate-left"></i> ${esc(t('Manager.Reset'))}</button>
        </fieldset>
        <fieldset>
          <legend>${esc(t('Bulk.Title'))}</legend>
          <p class="hint">${esc(t('Manager.BulkHint'))}</p>
          <button type="button" data-action="bulk" ${m ? '' : 'disabled'}><i class="fas fa-eye"></i> ${esc(t('Bulk.Open'))}</button>
        </fieldset>
        <fieldset class="backup">
          <legend>${esc(t('Backup.Title'))}</legend>
          <p class="hint">${esc(t('Backup.Hint'))}</p>
          <label class="checkbox"><input type="checkbox" name="backupKnowledge" checked> ${esc(t('Backup.WithKnowledge'))}</label>
          <div class="buttons">
            <button type="button" data-action="exportGalaxy" ${m ? '' : 'disabled'}><i class="fas fa-file-export"></i> ${esc(t('Backup.Export'))}</button>
          </div>
          <div class="form-group"><label>${esc(t('Backup.File'))}</label><input type="file" name="backup" accept=".json,application/json"></div>
          <button type="button" data-action="importGalaxy"><i class="fas fa-file-import"></i> ${esc(t('Backup.Import'))}</button>
        </fieldset>
      </section>`;
  }

  _replaceHTML(result, content) {
    content.innerHTML = result;
  }

  /** The hyperspace routes: each with its color, systems and the players who know it. */
  #routesHTML() {
    const users = players();
    const rows = Object.entries(galaxyRoutes())
      .sort(([a, ra], [b, rb]) => (rb.major ?? 0) - (ra.major ?? 0) || routeName(a, ra).localeCompare(routeName(b, rb)))
      .map(([id, r]) => {
        const knownBy = users.filter((u) => knownSet(u, 'routes')[id]).length;
        const color = routeColor(r);
        return `<li>
          <span class="swatch" style="background:${hex(color)}"></span>
          <span class="name">${esc(routeName(id, r))}${r.major ? ` <small>${esc(t('Routes.Major'))}</small>` : ''}</span>
          <span class="count">${esc(`${t('Routes.Systems', { n: r.sys?.length ?? 0 })} · ${knownBy > 1 ? t('Routes.KnownBy', { n: knownBy }) : t(knownBy ? 'Routes.KnownByOne' : 'Routes.KnownByNone')}`)}</span>
          <button type="button" class="icon fas fa-pen" data-action="editRoute" data-id="${esc(id)}" data-tooltip="${esc(t('Routes.Edit'))}"></button>
          <button type="button" class="icon fas fa-trash" data-action="deleteRoute" data-id="${esc(id)}" data-tooltip="${esc(t('Routes.Delete'))}"></button>
        </li>`;
      })
      .join('');
    return `<fieldset class="routes">
        <legend>${esc(t('Routes.Title'))}</legend>
        <p class="hint">${esc(t('Routes.Hint'))}</p>
        <ul class="route-list">${rows || `<li class="empty">${esc(t('Routes.None'))}</li>`}</ul>
        <div class="buttons">
          <button type="button" data-action="newRoute"><i class="fas fa-route"></i> ${esc(t('Routes.New'))}</button>
          <button type="button" data-action="restoreRoutes"><i class="fas fa-rotate-left"></i> ${esc(t('Routes.Restore'))}</button>
        </div>
      </fieldset>`;
  }

  #progress(text) {
    const p = this.element?.querySelector('.progress');
    if (p) p.textContent = text;
  }

  static async #onImport(_event, button) {
    const root = this.element;
    const pdf = root.querySelector('input[name=appendix]').files[0];
    if (!pdf) return ui.notifications.warn(t('Manager.NeedAppendix'));
    const planetsFile = root.querySelector('input[name=planets]').files[0];
    const seedText = root.querySelector('input[name=seed]').value.trim();
    const masterSeed = !seedText ? Math.floor(Math.random() * 2 ** 31) : /^\d{1,15}$/.test(seedText) ? Number(seedText) : hashSeed(seedText);
    button.disabled = true;
    try {
      this.#progress(t('Manager.Reading'));
      const pdfjs = await import(foundry.utils.getRoute('scripts/pdfjs/build/pdf.mjs'));
      pdfjs.GlobalWorkerOptions.workerSrc = foundry.utils.getRoute('scripts/pdfjs/build/pdf.worker.mjs');
      const { entries, problems } = await parseAppendix(pdfjs, await pdf.arrayBuffer(), {
        onProgress: (page, pages) => this.#progress(t('Manager.Page', { page, pages })),
      });
      normalizeEntries(entries, problems);
      if (entries.length < 100) throw new Error(t('Manager.NotAppendix'));
      let enrich = { matched: 0, placed: 0 };
      if (planetsFile) enrich = enrichFromSWGalacticMap(entries, JSON.parse(await planetsFile.text()));
      // Positions the GM set stay; the systems of the major routes line up on them.
      const fixed = {};
      for (const [id, s] of Object.entries(galaxySystems())) if (s.m) fixed[id] = { x: s.x, y: s.y };
      const built = buildSystems(entries, {
        masterSeed,
        routes: await shippedRouteLists(),
        fixed,
        official: await officialPositions(),
        landmarks: await landmarkIds(),
      });
      this.#progress(t('Manager.Saving'));
      await saveImport(built, {
        version: GENERATION,
        masterSeed,
        importedAt: Date.now(),
        count: entries.length,
        enriched: enrich.matched,
        placed: enrich.placed,
        sources: { appendix: pdf.name, planets: planetsFile?.name ?? null },
      });
      await addShippedRoutes();
      if (problems.length) console.warn(`${MODULE} | appendix lines not read:`, problems);
      ui.notifications.info(t('Manager.Imported', { count: entries.length.toLocaleString(), matched: enrich.matched }));
      this.render();
    } catch (err) {
      console.error(`${MODULE} | import failed`, err);
      ui.notifications.error(`${t('Manager.ImportFailed')} ${err.message}`);
      this.#progress('');
      button.disabled = false;
    }
  }

  static async #onScene() {
    const scene = galaxyScene() ?? (await createGalaxyScene());
    await scene.view();
    this.render();
  }

  static async #onReference(_event, button) {
    const file = this.element.querySelector('input[name=reference]').files[0];
    if (!file) return ui.notifications.warn(t('Manager.NeedReference'));
    const scene = galaxyScene();
    if (!scene) return;
    button.disabled = true;
    try {
      await setReferenceMap(scene, file);
      ui.notifications.info(t('Manager.ReferenceDone'));
      this.render();
    } catch (err) {
      console.error(`${MODULE} | reference map failed`, err);
      ui.notifications.error(err.message);
      button.disabled = false;
    }
  }

  static async #onCommon() {
    const users = players();
    const changed = await applyCommonKnowledge(users, galaxySystems(), galaxyRoutes());
    ui.notifications.info(t('Manager.CommonDone', { count: changed }));
  }

  /** Every player forgets all they know and gets the common knowledge again (confirmed first). */
  static async #onResetKnowledge(_event, button) {
    const users = players();
    if (!users.length) return;
    const ok = await foundry.applications.api.DialogV2.confirm({
      window: { title: t('Manager.Reset') },
      content: `<p>${esc(t('Manager.ResetConfirm', { names: users.map((u) => u.name).join(', ') }))}</p>`,
      rejectClose: false,
    });
    if (!ok) return;
    button.disabled = true;
    try {
      const count = await resetKnowledge(users, galaxySystems(), galaxyRoutes());
      ui.notifications.info(t('Manager.ResetDone', { count }));
    } finally {
      button.disabled = false;
    }
  }

  _onRender(context, options) {
    super._onRender?.(context, options);
    this.element.querySelector('select[name=commonPopulous]')?.addEventListener('change', (event) => saveCommonPopulous(Number(event.target.value)));
  }

  static #onExport() {
    const knowledge = !!this.element.querySelector('input[name=backupKnowledge]')?.checked;
    if (exportGalaxy({ knowledge })) ui.notifications.info(t('Backup.Exported'));
  }

  static async #onImportBackup(_event, button) {
    const file = this.element.querySelector('input[name=backup]').files[0];
    if (!file) return ui.notifications.warn(t('Backup.NeedFile'));
    const knowledge = !!this.element.querySelector('input[name=backupKnowledge]')?.checked;
    let data;
    try {
      data = JSON.parse(await file.text());
    } catch {
      return ui.notifications.error(t('Backup.NotBackup'));
    }
    const confirmed = await foundry.applications.api.DialogV2.confirm({
      window: { title: t('Backup.Import') },
      content: `<p>${esc(t(knowledge ? 'Backup.ImportConfirmKnowledge' : 'Backup.ImportConfirm'))}</p>`,
      rejectClose: false,
    });
    if (!confirmed) return;
    button.disabled = true;
    try {
      const done = await importGalaxy(data, { knowledge });
      ui.notifications.info(t('Backup.Imported', { systems: done.systems.toLocaleString(), pages: done.pages, users: done.users }));
      this.render();
    } catch (err) {
      console.error(`${MODULE} | galaxy import failed`, err);
      ui.notifications.error(`${t('Backup.ImportFailed')} ${err.message}`);
      button.disabled = false;
    }
  }

  static async #onDeleteRoute(_event, target) {
    const id = target.dataset.id;
    const name = routeName(id);
    const confirmed = await foundry.applications.api.DialogV2.confirm({
      window: { title: t('Routes.Delete') },
      content: `<p>${esc(t('Routes.DeleteConfirm', { name }))}</p>`,
      rejectClose: false,
    });
    if (confirmed) await deleteRoute(id);
  }

  static async #onRestoreRoutes() {
    const confirmed = await foundry.applications.api.DialogV2.confirm({
      window: { title: t('Routes.Restore') },
      content: `<p>${esc(t('Routes.RestoreConfirm'))}</p>`,
      rejectClose: false,
    });
    if (!confirmed) return;
    const count = (await addShippedRoutes({ restore: true })).length;
    ui.notifications.info(t('Routes.Restored', { count }));
  }
}
