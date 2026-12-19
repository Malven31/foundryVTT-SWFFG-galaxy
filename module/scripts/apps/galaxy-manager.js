// The GM's galaxy manager: import the official appendix (and optionally
// SWGalacticMap's planets.json), create the galaxy scene, place the reference
// map, give common knowledge to the players.

import { MODULE } from '../constants.js';
import { normalizeEntries, parseAppendix } from '../import/appendix.js';
import { enrichFromSWGalacticMap } from '../import/swgalacticmap.js';
import { buildSystems, hashSeed } from '../galaxy/build.js';
import { applyCommonKnowledge, loadCommonKnowledge, players } from '../galaxy/knowledge.js';
import { createGalaxyScene, galaxyScene, referenceTile, setReferenceMap } from '../galaxy/scene.js';
import { meta as galaxyMeta, saveImport, systems as galaxySystems } from '../galaxy/store.js';

const t = (key, data) => (data ? game.i18n.format(`SWFFG_GALAXY.${key}`, data) : game.i18n.localize(`SWFFG_GALAXY.${key}`));
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const GENERATION = 1; // bump when the import or placement rules change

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
    },
  };

  async _renderHTML() {
    await loadCommonKnowledge();
    const m = galaxyMeta();
    const count = Object.keys(galaxySystems()).length;
    const scene = galaxyScene();
    const status = m
      ? t('Manager.Status', { count: count.toLocaleString(), seed: m.masterSeed, date: new Date(m.importedAt).toLocaleString(), enriched: m.enriched ?? 0 })
      : t('Manager.NoGalaxy');
    return `
      <section class="swffg-galaxy-manager-body">
        <p class="status-line">${esc(status)}</p>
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
        <fieldset>
          <legend>${esc(t('Manager.CommonTitle'))}</legend>
          <p class="hint">${esc(t('Manager.CommonHint'))}</p>
          <button type="button" data-action="common" ${m ? '' : 'disabled'}><i class="fas fa-users"></i> ${esc(t('Manager.CommonApply'))}</button>
        </fieldset>
      </section>`;
  }

  _replaceHTML(result, content) {
    content.innerHTML = result;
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
      const built = buildSystems(entries, { masterSeed });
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
    const changed = await applyCommonKnowledge(users, galaxySystems());
    ui.notifications.info(t('Manager.CommonDone', { count: changed }));
  }
}
