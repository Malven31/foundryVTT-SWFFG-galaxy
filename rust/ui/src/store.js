// The document being edited, with undo/redo.
//
// The config is immutable from the outside: every change goes through
// `update`, which works on a copy. Successive edits with the same `key`
// (a slider being dragged) merge into one undo step. A transaction (the
// planet editor) gathers all its edits into one step, or rolls them back;
// inside it, undo and redo walk the transaction's own edits.

export class Store extends EventTarget {
  constructor(config) {
    super();
    this.config = config;
    this.past = [];
    this.future = [];
    this.tx = null;
    this.lastKey = null;
    this.lastTime = 0;
    this.revision = 0;
    this.savedRevision = 0;
  }

  get() {
    return this.config;
  }

  get dirty() {
    return this.revision !== this.savedRevision;
  }

  markSaved() {
    this.savedRevision = this.revision;
    this.emit('saved');
  }

  /** Applies `fn` to a copy of the config (mutate it, or return a new one). */
  update(fn, { key = null, label = 'edit' } = {}) {
    const draft = structuredClone(this.config);
    const out = fn(draft);
    this.commit(out === undefined ? draft : out, { key, label });
  }

  /** Replaces the whole config (one undo step). */
  replace(config, label = 'replace') {
    this.commit(config, { key: null, label });
  }

  /** Starts over with `config`: history is cleared. */
  reset(config, label = 'open') {
    this.config = config;
    this.past = [];
    this.future = [];
    this.tx = null;
    this.lastKey = null;
    this.revision++;
    this.savedRevision = this.revision;
    this.emit(label);
  }

  /** The undo stacks in use: the transaction's while one is open. */
  get history() {
    return this.tx ?? this;
  }

  commit(config, { key, label }) {
    const now = performance.now();
    const merge = key != null && key === this.lastKey && now - this.lastTime < 1500;
    if (!merge) {
      const h = this.history;
      h.past.push(this.config);
      if (h.past.length > 200) h.past.shift();
      h.future = [];
    }
    this.lastKey = key;
    this.lastTime = now;
    this.config = config;
    this.revision++;
    this.emit(label);
  }

  begin() {
    if (!this.tx) this.tx = { start: this.config, revision: this.revision, past: [], future: [] };
    this.lastKey = null;
  }

  get inTransaction() {
    return !!this.tx;
  }

  /** Ends the transaction: its edits become one undo step. */
  commitTx(label = 'edit') {
    if (!this.tx) return;
    if (this.tx.start !== this.config) {
      this.past.push(this.tx.start);
      this.future = [];
    }
    this.tx = null;
    this.lastKey = null;
    this.emit(label);
  }

  /** Ends the transaction, undoing its edits. */
  rollback() {
    if (!this.tx) return;
    const { start, revision } = this.tx;
    this.tx = null;
    this.lastKey = null;
    if (start !== this.config) {
      this.config = start;
      this.revision = revision;
      this.emit('rollback');
    }
  }

  get canUndo() {
    return this.history.past.length > 0;
  }

  get canRedo() {
    return this.history.future.length > 0;
  }

  undo() {
    if (!this.canUndo) return;
    const h = this.history;
    h.future.push(this.config);
    this.config = h.past.pop();
    this.lastKey = null;
    this.revision++;
    this.emit('undo');
  }

  redo() {
    if (!this.canRedo) return;
    const h = this.history;
    h.past.push(this.config);
    this.config = h.future.pop();
    this.lastKey = null;
    this.revision++;
    this.emit('redo');
  }

  emit(reason) {
    this.dispatchEvent(new CustomEvent('change', { detail: { reason } }));
  }
}

/** Reads `a.b[2].c` from an object. */
export function getPath(obj, path) {
  let v = obj;
  for (const k of splitPath(path)) {
    if (v == null) return undefined;
    v = v[k];
  }
  return v;
}

/** Writes `a.b[2].c`, creating plain objects on the way. `undefined` deletes. */
export function setPath(obj, path, value) {
  const keys = splitPath(path);
  let v = obj;
  for (const k of keys.slice(0, -1)) {
    if (v[k] == null || typeof v[k] !== 'object') v[k] = {};
    v = v[k];
  }
  const last = keys[keys.length - 1];
  if (value === undefined) delete v[last];
  else v[last] = value;
}

function splitPath(path) {
  return String(path)
    .split(/[.[\]]/)
    .filter((s) => s !== '')
    .map((s) => (/^\d+$/.test(s) ? Number(s) : s));
}
