/* ==========================================================================
   Max Player – boot, events, keyboard, drag & drop and settings binding
   ========================================================================== */

const SUB_EXT = ['srt', 'ass', 'ssa', 'sub', 'vtt', 'idx', 'sup', 'smi', 'sami', 'mpl2', 'txt'];

/* -------------------------------------------------------------------------- */
/* Settings input reflection                                                   */
/* -------------------------------------------------------------------------- */

function reflectSetting(key) {
  const val = String(S.settings[key]);
  $$(`.segmented [data-action="set-setting"][data-key="${key}"]`).forEach((b) => {
    b.classList.toggle('active', b.dataset.value === val);
  });
  $$(`.swatch[data-action="set-setting"][data-key="${key}"]`).forEach((b) => {
    b.classList.toggle('active', String(b.dataset.value).toLowerCase() === normalizeHex(val));
  });
}

function syncSettingsInputs() {
  const st = S.settings;
  if (!st) return;
  $$('[data-setting]').forEach((el) => {
    const key = el.dataset.setting;
    if (!(key in st)) return;
    const v = st[key];
    if (el.type === 'checkbox') el.checked = !!v;
    else if (el.dataset.type === 'args') el.value = Array.isArray(v) ? v.join(' ') : String(v || '');
    else el.value = v == null ? '' : String(v);
  });
}

function bindSettingsChanges() {
  document.addEventListener('change', async (ev) => {
    const el = ev.target;
    if (!el || !el.dataset) return;

    if (el.dataset.setting) {
      const key = el.dataset.setting;
      const type = el.dataset.type;
      let value;
      if (el.type === 'checkbox') value = el.checked;
      else if (type === 'number') { value = Number(el.value); if (!Number.isFinite(value)) return; }
      else if (type === 'args') value = splitArgs(el.value);
      else value = el.value;
      await setSetting(key, value, false);
      reflectSetting(key);
      return;
    }

    if (el.dataset.select === 'videoSort') { S.videoSort = el.value; renderView(true); return; }
    if (el.dataset.select === 'musicSort') { S.musicSort = el.value; renderView(true); return; }
  });

  document.addEventListener('input', (ev) => {
    const el = ev.target;
    if (el && el.id === 'confEditor') {
      if (S.confTab === 'input') S.inputConf = el.value; else S.mpvConf = el.value;
      markConfSaved(false);
      const pill = $('#confSaved');
      if (pill) pill.innerHTML = `${icon('info', 'sm')}Unsaved changes`;
    }
  });
}

/* -------------------------------------------------------------------------- */
/* Global click / pointer handling                                             */
/* -------------------------------------------------------------------------- */

function bindGlobalClicks() {
  document.addEventListener('click', (ev) => {
    const menu = $('#menu');
    if (menu && menu.contains(ev.target)) { handleMenuClick(ev); return; }

    const el = ev.target.closest('[data-action]');
    if (!el || el.disabled) {
      if (S.menuOpen) closeMenu();
      return;
    }
    const action = el.dataset.action;
    if (action !== 'item-menu' && action !== 'playlist-menu' && S.menuOpen) closeMenu();
    const fn = ACTIONS[action];
    if (!fn) return;
    try {
      const res = fn(el, ev);
      if (res && typeof res.catch === 'function') res.catch((e) => errToast(e));
    } catch (e) { errToast(e); }
  });

  document.addEventListener('pointerdown', (ev) => {
    if (!S.menuOpen) return;
    const menu = $('#menu');
    if (menu && menu.contains(ev.target)) return;
    if (ev.target.closest && ev.target.closest('[data-action="item-menu"],[data-action="playlist-menu"]')) return;
    closeMenu();
  }, true);

  window.addEventListener('blur', () => { if (S.menuOpen) closeMenu(); });
  $('#main').addEventListener('scroll', () => { if (S.menuOpen) closeMenu(); }, { passive: true });
}

/* -------------------------------------------------------------------------- */
/* Top bar / search / title bar                                                */
/* -------------------------------------------------------------------------- */

function bindTopbar() {
  const search = $('#globalSearch');
  if (!search) return;
  const run = debounce(() => {
    S.search = search.value;
    if (S.search.trim() && ['settings', 'network', 'folders'].includes(S.view)) S.view = 'home';
    renderView(false);
  }, 170);
  search.addEventListener('input', run);
  search.addEventListener('keydown', (ev) => {
    if (ev.key === 'Escape') { search.value = ''; S.search = ''; renderView(false); search.blur(); }
    if (ev.key === 'Enter') { S.search = search.value; renderView(false); }
  });
}

async function refreshMaximizedIcon() {
  try {
    const max = await invoke('window_is_maximized');
    document.documentElement.classList.toggle('maximized', !!max);
    const use = $('#btnMaximize use');
    if (use) use.setAttribute('href', max ? '#i-restore' : '#i-maximize');
    const b = $('#btnMaximize');
    if (b) { b.title = max ? 'Restore' : 'Maximize'; b.setAttribute('aria-label', b.title); }
  } catch (_) { /* ignore */ }
}

/* -------------------------------------------------------------------------- */
/* Keyboard shortcuts                                                          */
/* -------------------------------------------------------------------------- */

function isTypingTarget(t) {
  if (!t || !t.tagName) return false;
  const tag = t.tagName.toLowerCase();
  return tag === 'input' || tag === 'textarea' || tag === 'select' || t.isContentEditable;
}

function playerVisible() {
  const p = $('#player');
  return !!p && !p.classList.contains('hidden');
}

function bindKeyboard() {
  document.addEventListener('keydown', (ev) => {
    const key = ev.key;
    const lower = key.length === 1 ? key.toLowerCase() : key;
    const mod = ev.ctrlKey || ev.metaKey;

    /* Ctrl combos work everywhere */
    if (mod && !ev.altKey) {
      if (lower === 'k') { ev.preventDefault(); const s = $('#globalSearch'); if (s) { s.focus(); s.select(); } return; }
      if (lower === 'o') { ev.preventDefault(); if (!UI.modalOpen) pickFilesAndPlay('media'); return; }
      return;
    }

    if (UI.modalOpen) {
      if (key === 'Escape') { ev.preventDefault(); dismissModal(); }
      return;
    }

    if (isTypingTarget(ev.target)) return;

    /* Enter/Space on focused cards & plain role=button elements */
    if ((key === 'Enter' || key === ' ') && ev.target && ev.target.matches && ev.target.matches('.media-card, .playlist-card, [role="button"]')) {
      if (key === ' ' && ev.target.closest('#player')) { /* let global space handle */ } else {
        ev.preventDefault();
        ev.target.click();
        return;
      }
    }

    const inPlayer = playerVisible();
    const st = S.player;

    if (key === 'Escape') {
      if (S.menuOpen) { closeMenu(); ev.preventDefault(); return; }
      if (S.sheetOpen) { closeSheet(); ev.preventDefault(); return; }
      if (inPlayer) { ev.preventDefault(); playerBack(); return; }
      return;
    }

    if (ev.altKey) return;

    if (key === ' ' || key === 'Spacebar') {
      if (inPlayer) { ev.preventDefault(); togglePause(); }
      return;
    }

    if (key === 'ArrowLeft' || key === 'ArrowRight') {
      if (!inPlayer) return;
      ev.preventDefault();
      const step = Number(S.settings.seekStepSecs) || 5;
      seekRel(key === 'ArrowLeft' ? -step : step);
      return;
    }
    if (key === 'ArrowUp' || key === 'ArrowDown') {
      if (!inPlayer) return;
      ev.preventDefault();
      const cur = Number(st.volume) || 0;
      const next = clamp(cur + (key === 'ArrowUp' ? 5 : -5), 0, 150);
      call('set_volume', { volume: next }, { warn: true });
      return;
    }

    /* Remaining shortcuts only apply while the player is open */
    if (!inPlayer) return;

    switch (lower) {
      case 'f': ev.preventDefault(); toggleFullscreen(); break;
      case 'm': ev.preventDefault(); toggleMute(); break;
      case 's': ev.preventDefault(); screenshotAction(); break;
      case 'n': ev.preventDefault(); call('play_next', {}, { warn: true }); break;
      case 'p': ev.preventDefault(); call('play_previous', {}, { warn: true }); break;
      case 'r': ev.preventDefault(); toggleShuffle(); break;
      case 'l': ev.preventDefault(); cycleRepeat(); break;
      case '[': ev.preventDefault(); stepSpeed(-0.25); break;
      case ']': ev.preventDefault(); stepSpeed(0.25); break;
      case ',': ev.preventDefault(); call('frame_step', { forward: false }, { warn: true }); break;
      case '.': ev.preventDefault(); call('frame_step', { forward: true }, { warn: true }); break;
      case 'b': ev.preventDefault(); openSheet('subs'); break;
      case 'a': ev.preventDefault(); openSheet('audio'); break;
      case 'v': ev.preventDefault(); openSheet('video'); break;
      case 'c': ev.preventDefault(); openSheet('chapters'); break;
      case 'q': ev.preventDefault(); openSheet('queue'); break;
      default: break;
    }
  });
}

/* -------------------------------------------------------------------------- */
/* Drag & drop                                                                 */
/* -------------------------------------------------------------------------- */

async function handleDroppedPaths(paths) {
  const list = (paths || []).filter(Boolean);
  if (!list.length) return;
  const subs = list.filter((p) => SUB_EXT.includes(extOf(p)));
  const media = list.filter((p) => !SUB_EXT.includes(extOf(p)));
  if (media.length) {
    if (subs.length) showToast('Subtitle files were dropped together with media — add them from the Subtitles panel.', 'info');
    await playPaths(media);
    return;
  }
  if (subs.length) {
    if (isActive(S.player.status)) {
      try { await invoke('add_subtitle', { path: subs[0] }); showToast(baseName(subs[0]), 'success', 'Subtitle loaded'); }
      catch (e) { errToast(e, 'Could not load subtitle'); }
    } else {
      showToast('Start a video first, then drop the subtitle file onto the player.', 'info');
    }
  }
}

function bindDragDrop() {
  const overlay = $('#dropOverlay');
  const show = () => overlay && overlay.classList.remove('hidden');
  const hide = () => overlay && overlay.classList.add('hidden');
  let depth = 0;

  const tauriWebview = window.__TAURI__ && window.__TAURI__.webview && window.__TAURI__.webview.getCurrentWebview
    ? window.__TAURI__.webview.getCurrentWebview()
    : null;

  if (tauriWebview && typeof tauriWebview.onDragDropEvent === 'function') {
    tauriWebview.onDragDropEvent((event) => {
      const p = event.payload || {};
      if (p.type === 'enter' || p.type === 'over') show();
      else if (p.type === 'drop') { hide(); handleDroppedPaths(p.paths || []).catch((e) => errToast(e)); }
      else hide();
    }).catch(() => {});
  }

  /* HTML5 fallback (also catches drops of files when the native event is unavailable) */
  window.addEventListener('dragenter', (ev) => { ev.preventDefault(); depth += 1; show(); });
  window.addEventListener('dragover', (ev) => { ev.preventDefault(); });
  window.addEventListener('dragleave', (ev) => { ev.preventDefault(); depth = Math.max(0, depth - 1); if (depth === 0) hide(); });
  window.addEventListener('drop', (ev) => {
    ev.preventDefault();
    depth = 0;
    hide();
    const files = Array.from((ev.dataTransfer && ev.dataTransfer.files) || []);
    const paths = files.map((f) => f.path || '').filter(Boolean);
    if (paths.length) handleDroppedPaths(paths).catch((e) => errToast(e));
  });
}

/* -------------------------------------------------------------------------- */
/* Backend events                                                              */
/* -------------------------------------------------------------------------- */

async function bindBackendEvents() {
  const on = (name, fn) => listen(name, (ev) => {
    try { fn(ev.payload); } catch (e) { console.error(`[${name}]`, e); }
  }).catch((e) => console.warn('listen failed', name, e));

  await on('player-state', (state) => { if (state) onPlayerState(state); });

  await on('player-fallback', (message) => {
    showToast(String(message || 'mpv could not play this item — VLC took over.'), 'warn', 'Switched to VLC', 6500);
  });

  await on('library-updated', (lib) => {
    if (!lib || !lib.items) return;
    setLibrary(lib);
    if (S.view === 'settings') return;
    if (S.search.trim() && ['settings', 'network', 'folders'].includes(S.view)) return;
    renderView(true);
    if (S.sheetOpen) renderSheet(false);
  });

  await on('library-scan', (payload) => {
    const lib = payload && payload.items ? payload : null;
    if (!lib) return;
    setLibrary(lib);
    if (S.view !== 'settings') renderView(true);
  });

  await on('library-scanning', (scanning) => {
    S.library.scanning = !!scanning;
    const ind = $('#scanIndicator');
    if (ind) ind.classList.toggle('hidden', !scanning);
  });

  await on('playlists-updated', (list) => {
    if (!Array.isArray(list)) return;
    S.playlists = list;
    S.playlistsLoaded = true;
    if (S.view === 'playlists') {
      if (S.playlistId && !list.some((p) => p.id === S.playlistId)) S.playlistId = null;
      renderView(true);
    }
  });

  await on('settings-updated', (settings) => {
    if (!settings) return;
    const themeChanged = S.settings && (S.settings.theme !== settings.theme || S.settings.accent !== settings.accent);
    S.settings = settings;
    if (themeChanged) applyTheme();
  });
}

async function loadPaths() {
  const paths = await call('get_paths', {}, { silent: true, fallback: null });
  if (paths) S.paths = paths;
}

/* -------------------------------------------------------------------------- */
/* Boot                                                                        */
/* -------------------------------------------------------------------------- */

async function boot() {
  let data;
  try {
    data = await invoke('bootstrap');
  } catch (e) {
    document.body.innerHTML = `<div style="padding:40px;color:#fff;font-family:system-ui"><h1>Max Player could not start</h1><p>${esc(errMsg(e))}</p></div>`;
    return;
  }

  S.settings = data.settings;
  S.playlists = data.playlists || [];
  S.player = data.player || S.player;
  S.engines = data.engines || [];
  S.appVersion = data.appVersion || '';
  S.dataDir = data.dataDir || '';
  S.mpvConf = data.mpvConf || '';
  S.inputConf = data.mpvInputConf || '';
  S.os = data.os || '';
  setLibrary(data.library);

  applyTheme();
  buildEngineCard();
  updateCounts();
  tunelessInit();

  bindGlobalClicks();
  bindTopbar();
  bindSettingsChanges();
  bindKeyboard();
  bindDragDrop();
  bindPlayerUi();

  await loadPaths();
  await bindBackendEvents();

  S.ready = true;
  renderView(false);
  applyPlayerSnapshot(S.player);

  refreshMaximizedIcon();
  let resizeTimer = 0;
  window.addEventListener('resize', () => { clearTimeout(resizeTimer); resizeTimer = setTimeout(refreshMaximizedIcon, 140); });

  if (window.matchMedia) {
    const mq = window.matchMedia('(prefers-color-scheme: light)');
    const onChange = () => { if (S.settings && S.settings.theme === 'system') applyTheme(); };
    if (mq.addEventListener) mq.addEventListener('change', onChange);
  }

  try { await invoke('frontend_ready'); } catch (_) { /* ignore */ }
}

function tunelessInit() {
  document.documentElement.classList.remove('booting');
}

function applyPlayerSnapshot(state) {
  if (!state) return;
  /* During boot there may be active playback (single instance forwarded file). */
  S.player = state;
  renderPlayer(state);
  if (state.status !== 'stopped') wakePlayerUi(true);
}

if (document.readyState === 'loading') {
  document.addEventListener('DOMContentLoaded', () => { boot().catch((e) => console.error(e)); });
} else {
  boot().catch((e) => console.error(e));
}
