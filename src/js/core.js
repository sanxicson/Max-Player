/* ==========================================================================
   Max Player – core helpers, state and small shared utilities
   Classic script (no bundler). Later scripts share this global scope.
   ========================================================================== */

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const { convertFileSrc } = window.__TAURI__.core;

const $ = (sel, root = document) => root.querySelector(sel);
const $$ = (sel, root = document) => Array.from(root.querySelectorAll(sel));

const ESC_MAP = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' };
const esc = (v) => String(v ?? '').replace(/[&<>"']/g, (c) => ESC_MAP[c]);
const icon = (name, cls = '') => `<svg class="icon ${cls}"><use href="#i-${name}"/></svg>`;
const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
const isActive = (s) => ['loading', 'playing', 'paused', 'buffering'].includes(s);

/* -------------------------------------------------------------------------- */
/* Application state                                                          */
/* -------------------------------------------------------------------------- */

const S = {
  ready: false,
  settings: null,
  library: { items: [], folders: [], lastScan: null, scanning: false },
  libByPath: {},
  playlists: [],
  player: { status: 'stopped', queue: [], repeatMode: 'off', aspect: 'auto' },
  engines: [],
  paths: {},
  appVersion: '',
  dataDir: '',
  os: '',

  view: 'home',
  search: '',
  lists: {},
  groups: [],
  folders: [],
  playlistId: null,

  musicTab: 'songs',
  musicScope: null,
  videoFilter: 'all',
  videoSort: 'title',
  musicSort: 'title',

  sheet: null,
  sheetOpen: false,
  sheetSig: null,
  sheetRendered: null,

  confTab: 'mpv',
  mpvConf: '',
  inputConf: '',

  menuOpen: false,
  seeking: false,
  volDragging: false,
  playlistsLoaded: false
};

/* -------------------------------------------------------------------------- */
/* Formatting helpers                                                         */
/* -------------------------------------------------------------------------- */

function errMsg(e) {
  if (!e) return 'Unknown error';
  if (typeof e === 'string') return e;
  if (e.message) return e.message;
  try { return JSON.stringify(e); } catch (_) { return String(e); }
}

function fmtTime(sec) {
  if (!Number.isFinite(sec) || sec < 0) sec = 0;
  sec = Math.floor(sec);
  const h = Math.floor(sec / 3600);
  const m = Math.floor((sec % 3600) / 60);
  const s = sec % 60;
  if (h > 0) return `${h}:${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
  return `${m}:${String(s).padStart(2, '0')}`;
}
const fmtDur = (sec) => (Number.isFinite(sec) && sec > 0 ? fmtTime(sec) : '');

function fmtBytes(n) {
  if (!Number.isFinite(n) || n <= 0) return '';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let i = 0;
  let v = n;
  while (v >= 1024 && i < units.length - 1) { v /= 1024; i += 1; }
  return `${v >= 10 || i === 0 ? Math.round(v) : v.toFixed(1)} ${units[i]}`;
}

function fmtClock(sec) {
  if (!Number.isFinite(sec) || sec < 0) sec = 0;
  const h = Math.floor(sec / 3600);
  const m = Math.floor((sec % 3600) / 60);
  const s = Math.floor(sec % 60);
  return `${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
}

function fmtDate(ts) {
  if (!ts) return '';
  try {
    return new Date(ts * 1000).toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' });
  } catch (_) { return ''; }
}

function fmtRate(rate) {
  const n = Number(rate);
  if (!Number.isFinite(n)) return '1×';
  const r = Math.round(n * 100) / 100;
  return `${Number.isInteger(r) ? r.toFixed(1) : String(r)}×`;
}

function baseName(p) {
  const s = String(p || '').replace(/[\\/]+$/, '');
  const i = Math.max(s.lastIndexOf('\\'), s.lastIndexOf('/'));
  return i >= 0 ? s.slice(i + 1) : s;
}

function pathTitle(p) {
  const s = String(p || '');
  if (/^[a-z][a-z0-9+.-]*:\/\//i.test(s)) return s;
  const name = baseName(s);
  const stem = name.replace(/\.[^.]+$/, '') || name;
  return stem.replace(/[_]+/g, ' ').trim() || s;
}

function extOf(p) {
  const m = /\.([^./\\]+)$/.exec(String(p || ''));
  return m ? m[1].toLowerCase() : '';
}

function isRemotePath(p) {
  return /^[a-z][a-z0-9+.-]*:\/\//i.test(String(p || ''));
}

function isSamePath(a, b) {
  return !!a && !!b && String(a).toLowerCase() === String(b).toLowerCase();
}

function hueFor(text) {
  let h = 0;
  const str = String(text || '');
  for (let i = 0; i < str.length; i += 1) h = (h * 31 + str.charCodeAt(i)) % 360;
  return h;
}

function coverSrc(path) {
  if (!path) return '';
  try {
    if (/^[a-z]+:\/\//i.test(path) && !/^[a-z]:\\/i.test(path)) return path;
    return convertFileSrc(path);
  } catch (_) { return path; }
}

function hexToRgb(hex) {
  let h = String(hex || '').replace('#', '').trim();
  if (h.length === 3) h = h.split('').map((c) => c + c).join('');
  if (!/^[0-9a-fA-F]{6}$/.test(h)) return '124, 92, 255';
  const n = parseInt(h, 16);
  return `${(n >> 16) & 255}, ${(n >> 8) & 255}, ${n & 255}`;
}

function normalizeHex(hex) {
  let h = String(hex || '').trim();
  if (!h.startsWith('#')) h = `#${h}`;
  if (/^#[0-9a-fA-F]{3}$/.test(h)) h = `#${h[1]}${h[1]}${h[2]}${h[2]}${h[3]}${h[3]}`;
  return /^#[0-9a-fA-F]{6}$/.test(h) ? h.toLowerCase() : '#7c5cff';
}

function splitArgs(text) {
  const out = [];
  const re = /"([^"]*)"|(\S+)/g;
  let m;
  while ((m = re.exec(String(text || '')))) out.push(m[1] !== undefined ? m[1] : m[2]);
  return out;
}

function debounce(fn, ms) {
  let t = 0;
  return (...args) => {
    clearTimeout(t);
    t = setTimeout(() => fn(...args), ms);
  };
}

/* -------------------------------------------------------------------------- */
/* Command wrapper & toasts                                                   */
/* -------------------------------------------------------------------------- */

async function call(cmd, args, opts = {}) {
  try {
    return await invoke(cmd, args || {});
  } catch (e) {
    const msg = errMsg(e);
    if (opts.rethrow) throw e;
    if (!opts.silent) {
      if (opts.warn) showToast(msg, 'warn', opts.title || '');
      else showToast(msg, 'error', opts.title || 'Something went wrong');
    }
    return opts.fallback;
  }
}

function errToast(e, title = 'Something went wrong') {
  showToast(errMsg(e), 'error', title);
}

function showToast(message, type = 'info', title = '', timeout = 0) {
  const host = $('#toasts');
  if (!host) return;
  const icons = { info: 'info', success: 'check', warn: 'warning', error: 'warning' };
  const el = document.createElement('div');
  el.className = `toast ${type}`;
  el.innerHTML = `${icon(icons[type] || 'info')}<div class="toast-body">${title ? `<strong>${esc(title)}</strong>` : ''}<div>${esc(message)}</div></div><button class="toast-close" aria-label="Dismiss">${icon('x', 'sm')}</button>`;
  const remove = () => {
    el.classList.add('leaving');
    setTimeout(() => el.remove(), 220);
  };
  el.querySelector('.toast-close').addEventListener('click', remove);
  host.appendChild(el);
  while (host.children.length > 4) host.firstElementChild.remove();
  const life = timeout || (type === 'error' ? 6500 : type === 'warn' ? 5500 : 4000);
  setTimeout(remove, life);
}

/* -------------------------------------------------------------------------- */
/* Settings & theme                                                           */
/* -------------------------------------------------------------------------- */

function applyTheme() {
  const st = S.settings || {};
  const pref = st.theme || 'dark';
  let resolved = pref;
  if (pref === 'system') {
    resolved = window.matchMedia && window.matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark';
  }
  document.documentElement.dataset.theme = resolved === 'light' ? 'light' : 'dark';
  const hex = normalizeHex(st.accent || '#7c5cff');
  document.documentElement.style.setProperty('--accent', hex);
  document.documentElement.style.setProperty('--accent-rgb', hexToRgb(hex));
}

async function saveSettings() {
  try {
    const clean = await invoke('update_settings', { settings: S.settings });
    if (clean) { S.settings = clean; applyTheme(); }
    return clean;
  } catch (e) {
    errToast(e, 'Could not save settings');
    return null;
  }
}

async function setSetting(key, value, rerender = true) {
  if (!S.settings) return;
  S.settings[key] = value;
  if (key === 'theme' || key === 'accent') applyTheme();
  await saveSettings();
  if (rerender && (S.view === 'settings' || key === 'showEngineBadge' || key === 'autoFallback' || key === 'enginePreference')) {
    if (S.view === 'settings') renderView(true);
    else { buildEngineCard(); }
  }
}

/* -------------------------------------------------------------------------- */
/* Library helpers                                                            */
/* -------------------------------------------------------------------------- */

function setLibrary(lib) {
  S.library = lib || { items: [], folders: [], lastScan: null, scanning: false };
  const map = {};
  for (const item of S.library.items || []) map[String(item.path).toLowerCase()] = item;
  S.libByPath = map;
  updateCounts();
}

function itemByPath(path) {
  return S.libByPath[String(path || '').toLowerCase()] || null;
}

/** Build a track-like object for a raw path (playlist / queue entries). */
function pathAsItem(path) {
  const lib = itemByPath(path);
  if (lib) return lib;
  const ext = extOf(path);
  const audioExts = ['mp3', 'flac', 'wav', 'm4a', 'aac', 'ogg', 'opus', 'wma', 'ape', 'mka', 'alac', 'aiff', 'mid', 'midi'];
  return {
    id: '',
    path,
    title: pathTitle(path),
    kind: audioExts.includes(ext) ? 'audio' : 'video',
    ext,
    artist: null,
    album: null,
    cover: null,
    duration: null,
    favorite: false
  };
}

function updateCounts() {
  const items = S.library.items || [];
  const videos = items.filter((i) => i.kind === 'video').length;
  const audio = items.filter((i) => i.kind === 'audio').length;
  const folders = (S.library.folders || []).length;
  const set = (id, v) => { const el = document.getElementById(id); if (el) el.textContent = v ? String(v) : ''; };
  set('countVideos', videos);
  set('countMusic', audio);
  set('countFolders', folders);
}

function tuneSearch() {
  const input = $('#globalSearch');
  if (input && input.value !== S.search) input.value = S.search;
}

/* -------------------------------------------------------------------------- */
/* Engine sidebar card                                                        */
/* -------------------------------------------------------------------------- */

function shortVersion(engine) {
  const v = String(engine.version || '').trim();
  if (!v) return engine.available ? 'available' : '';
  const mpv = /mpv\s+([^\s]+)/i.exec(v);
  if (engine.id === 'mpv' && mpv) return `v${mpv[1]}`;
  const first = v.split(/\r?\n/)[0];
  return first.length > 26 ? `${first.slice(0, 26)}…` : first;
}

function buildEngineCard() {
  const card = $('#engineCard');
  if (!card) return;
  const lines = ['mpv', 'vlc'].map((id) => {
    const e = S.engines.find((x) => x.id === id) || { id, name: id, available: false };
    return `<div class="engine-line"><span class="engine-dot ${e.available ? 'on' : 'off'}"></span><span class="eng-name">${esc(e.name || id)}</span><span class="eng-ver" title="${esc(e.version || '')}">${e.available ? esc(shortVersion(e)) : 'not found'}</span></div>`;
  }).join('');
  card.innerHTML = `<div class="engine-card-title"><span>Playback engines</span>${icon('chevron-right', 'sm')}</div>${lines}`;
}
