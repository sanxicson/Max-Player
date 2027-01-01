/* ==========================================================================
   Max Player – global click actions (data-action="…")
   ========================================================================== */

const DEFAULT_SETTINGS = {
  theme: 'dark', accent: '#7c5cff', enginePreference: 'auto', autoFallback: true,
  embeddedVideo: true, embedVlc: true, hwdec: 'auto-safe', gpuApi: 'auto',
  volume: 80, muted: false, playbackSpeed: 1, rememberPosition: true,
  resumeMinSecs: 15, resumeEndMargin: 0.95, screenshotDir: '', autoLoadSubtitles: true,
  subtitleLanguage: 'en,eng,english', subtitleFontSize: 44, extraMpvArgs: [], extraVlcArgs: [],
  audioDevice: '', alwaysOnTop: false, hardwareDecoding: true, recentStreams: [],
  showEngineBadge: true, seekStepSecs: 5
};

function listItemFromEl(el) {
  const listKey = el.dataset.list || '';
  const list = S.lists[listKey] || [];
  let item = list[Number(el.dataset.index)];
  if (!item && el.dataset.id) item = S.library.items.find((i) => i.id === el.dataset.id);
  return item || null;
}

async function playPaths(paths, opts = {}) {
  if (!paths || !paths.length) return null;
  return call('play_paths', { paths, options: opts.options || {} }, { title: 'Cannot play', warn: true });
}

async function playFromList(listKey, index, shuffle = false) {
  const list = S.lists[listKey] || [];
  if (!list.length) return;
  let items = list.slice(Math.max(0, index || 0));
  if (!items.length) return;
  if (shuffle) items = shuffleCopy(items);
  await playPaths(items.map((i) => i.path));
}

function shuffleCopy(arr) {
  const a = arr.slice();
  for (let i = a.length - 1; i > 0; i -= 1) {
    const j = Math.floor(Math.random() * (i + 1));
    [a[i], a[j]] = [a[j], a[i]];
  }
  return a;
}

async function applyLibraryPayload(payload) {
  if (!payload) return;
  const lib = payload.library && payload.library.items ? payload.library : payload;
  setLibrary(lib);
  if (S.view === 'settings') return;
  renderView(true);
  if (S.sheetOpen) renderSheet(false);
}

async function openItemMenu(el) {
  const item = listItemFromEl(el);
  if (!item) return;
  const isLocal = !isRemotePath(item.path);
  const favLabel = item.favorite ? 'Remove from favourites' : 'Add to favourites';
  const items = [
    { label: 'Play', icon: 'play', action: 'play' },
    { label: 'Play next', icon: 'next', action: 'play-next' },
    { label: 'Add to queue', icon: 'queue', action: 'queue-add' },
    { label: 'Add to playlist…', icon: 'playlist', action: 'add-to-playlist' },
    { separator: true },
    { label: favLabel, icon: 'heart', action: 'favourite' },
    ...(item.cover ? [{ label: 'Reveal cover cache', icon: 'external', action: 'reveal-cover' }] : []),
    ...(isLocal ? [{ label: 'Show in Explorer', icon: 'external', action: 'reveal' }] : []),
    { separator: true },
    ...(item.id ? [{ label: 'Remove from library', icon: 'trash', action: 'remove-library', danger: true }] : [])
  ];
  openMenuAtEl(el, items);
  UI.menuItem = item;
  UI.menuEl._item = item;
}

/* -------------------------------------------------------------------------- */
/* Menu action handlers                                                        */
/* -------------------------------------------------------------------------- */

const MENU_ACTIONS = {
  'play': async (data, pos) => {
    const item = UI.menuItem;
    if (item) await playPaths([item.path]);
  },
  'play-next': async () => {
    const item = UI.menuItem;
    if (item) { await call('queue_add', { paths: [item.path], options: { next: true } }); showToast('Added to play next', 'success', '', 1800); }
  },
  'queue-add': async () => {
    const item = UI.menuItem;
    if (item) { await call('queue_add', { paths: [item.path], options: { next: false } }); showToast('Added to queue', 'success', '', 1800); }
  },
  'add-to-playlist': async () => {
    const item = UI.menuItem;
    if (!item) return;
    await refreshPlaylists();
    choosePlaylistDialog([item.path]);
  },
  'favourite': async () => {
    const item = UI.menuItem;
    if (item && item.id) await toggleFavorite(item.id);
  },
  'reveal': async () => {
    const item = UI.menuItem;
    if (item) await call('reveal_in_explorer', { path: item.path }, { warn: true });
  },
  'reveal-cover': async () => {
    const item = UI.menuItem;
    if (item && item.cover) await call('reveal_in_explorer', { path: item.cover }, { warn: true });
  },
  'remove-library': async () => {
    const item = UI.menuItem;
    if (!item || !item.id) return;
    const ok = await confirmDialog('Remove from library?', `“${item.title}” will be forgotten by Max Player. The file on disk is not touched.`, { confirmLabel: 'Remove' });
    if (!ok) return;
    const lib = await call('remove_from_library', { id: item.id });
    if (lib) { setLibrary(lib); renderView(true); showToast('Removed from library', 'success', '', 1800); }
  },
  'pl-play': async () => {
    const pl = S.playlists.find((p) => p.id === UI.menuPlaylistId);
    if (pl && pl.items.length) await playPaths(pl.items);
  },
  'pl-rename': async () => { await renamePlaylistById(UI.menuPlaylistId); },
  'pl-export': async () => { await exportPlaylistById(UI.menuPlaylistId); },
  'pl-delete': async () => { await deletePlaylistById(UI.menuPlaylistId); }
};

/* -------------------------------------------------------------------------- */
/* Library & playlist helpers                                                  */
/* -------------------------------------------------------------------------- */

async function toggleFavorite(id) {
  const lib = await call('toggle_favorite', { id });
  if (lib) {
    setLibrary(lib);
    if (S.view === 'settings') return;
    renderView(true);
    if (S.sheetOpen) renderSheet(false);
  }
}

async function addFoldersFlow() {
  const path = await call('pick_folder', {}, { silent: true });
  if (!path) return;
  try {
    showToast('Scanning folder…', 'info', '', 1600);
    const payload = await invoke('add_library_folders', { paths: [path] });
    await applyLibraryPayload(payload);
    showToast(`Added ${payload.added} new ${payload.added === 1 ? 'item' : 'items'} · ${payload.total} total`, 'success', 'Library updated');
  } catch (e) { errToast(e, 'Could not add folder'); }
}

async function rescanFlow() {
  try {
    const payload = await invoke('rescan_library');
    await applyLibraryPayload(payload);
    showToast(`Scan complete · ${payload.added} added, ${payload.removed} removed, ${payload.total} total`, 'success', '', 2600);
  } catch (e) { errToast(e, 'Scan failed'); }
}

async function removeFolderFlow(folder) {
  const ok = await confirmDialog('Remove folder from library?', `${folder}\n\nIts files stay on disk. To include them again later, add the folder again.`, { confirmLabel: 'Remove folder' });
  if (!ok) return;
  try {
    const payload = await invoke('remove_library_folder', { folder });
    await applyLibraryPayload(payload);
    showToast('Folder removed', 'success', '', 1800);
  } catch (e) { errToast(e); }
}

async function renamePlaylistById(id) {
  const pl = S.playlists.find((p) => p.id === id);
  if (!pl) return;
  const name = await promptDialog({ title: 'Rename playlist', label: 'Playlist name', value: pl.name, confirmLabel: 'Rename', icon: 'edit' });
  if (!name) return;
  const list = await call('rename_playlist', { id, name });
  if (Array.isArray(list)) { S.playlists = list; renderView(true); }
}

async function deletePlaylistById(id) {
  const pl = S.playlists.find((p) => p.id === id);
  if (!pl) return;
  const ok = await confirmDialog('Delete playlist?', `“${pl.name}” will be deleted. The media files themselves are not touched.`, { confirmLabel: 'Delete playlist' });
  if (!ok) return;
  const list = await call('delete_playlist', { id });
  if (Array.isArray(list)) {
    S.playlists = list;
    if (S.playlistId === id) S.playlistId = null;
    renderView(true);
    showToast('Playlist deleted', 'success', '', 1800);
  }
}

async function exportPlaylistById(id) {
  const pl = S.playlists.find((p) => p.id === id);
  if (!pl) return;
  const safe = pl.name.replace(/[\\/:*?"<>|]+/g, '_') || 'playlist';
  const path = await call('pick_save_path', { defaultName: `${safe}.m3u`, kind: 'm3u' }, { silent: true });
  if (!path) return;
  try {
    await invoke('export_playlist', { id, path });
    showToast(path, 'success', 'Playlist exported');
  } catch (e) { errToast(e, 'Export failed'); }
}

async function newPlaylistFlow() {
  const name = await promptDialog({ title: 'New playlist', text: 'Give your playlist a name. You can add files right after.', label: 'Playlist name', placeholder: 'e.g. Friday night films', confirmLabel: 'Create', icon: 'playlist' });
  if (!name) return;
  const list = await call('create_playlist', { name, paths: [] });
  if (Array.isArray(list)) {
    S.playlists = list;
    const created = list.find((p) => p.name === name);
    S.view = 'playlists';
    S.playlistId = created ? created.id : null;
    renderView(false);
  }
}

async function importPlaylistFlow() {
  const files = await call('pick_files', { kind: 'playlist' }, { silent: true });
  if (!files || !files.length) return;
  try {
    const list = await invoke('import_playlist', { path: files[0] });
    if (Array.isArray(list)) {
      S.playlists = list;
      S.view = 'playlists';
      S.playlistId = null;
      renderView(false);
      showToast(`Imported ${baseName(files[0])}`, 'success', 'Playlist imported');
    }
  } catch (e) { errToast(e, 'Import failed'); }
}

function openUrlModal() {
  openModal({
    title: 'Open network stream',
    text: 'HTTP(S), HLS/DASH, RTSP, RTMP, UDP, SMB, FTP and other protocols supported by mpv or VLC.',
    icon: 'globe',
    body: '<div class="field"><input class="input" id="urlModalInput" type="text" placeholder="https://example.com/stream.m3u8" spellcheck="false" autocomplete="off" style="width:100%"></div>',
    actions: [
      { label: 'Cancel', cls: 'btn', onClick: (close) => close() },
      { label: 'Play', cls: 'btn btn-primary', icon: 'play', onClick: async (close) => {
        const input = $('#urlModalInput');
        const url = input ? input.value.trim() : '';
        if (!url) { input && input.focus(); return; }
        close();
        await openStream(url);
      } }
    ],
    onMount: (modal) => {
      const input = $('#urlModalInput', modal);
      if (!input) return;
      setTimeout(() => input.focus(), 40);
      input.addEventListener('keydown', (ev) => {
        if (ev.key === 'Enter') { ev.preventDefault(); const b = modal.querySelector('[data-modal-action="1"]'); b && b.click(); }
      });
    }
  });
}

async function openStream(url) {
  if (!url) return;
  try {
    await invoke('open_url', { url });
    const st = await call('get_settings', {}, { silent: true, fallback: null });
    if (st) S.settings = st;
    if (S.view === 'network') renderView(true);
  } catch (e) { errToast(e, 'Could not open stream'); }
}

async function pickSubtitleAndAdd() {
  const files = await call('pick_files', { kind: 'subtitle' }, { silent: true });
  if (!files || !files.length) return;
  if (!isActive(S.player.status)) { showToast('Start a video first, then load the subtitle file.', 'info'); return; }
  try { await invoke('add_subtitle', { path: files[0] }); showToast(baseName(files[0]), 'success', 'Subtitle loaded'); }
  catch (e) { errToast(e, 'Could not load subtitle'); }
}

async function pickFilesAndPlay(kind = 'media') {
  const files = await call('pick_files', { kind }, { silent: true });
  if (files && files.length) await playPaths(files);
}

/* -------------------------------------------------------------------------- */
/* Settings helpers                                                            */
/* -------------------------------------------------------------------------- */

async function pickScreenshotDir() {
  const path = await call('pick_folder', {}, { silent: true });
  if (path) await setSetting('screenshotDir', path);
}

async function refreshEngines() {
  const engines = await call('get_engines', {});
  if (engines) { S.engines = engines; buildEngineCard(); }
  if (S.view === 'settings') renderView(true);
  showToast('Engine status refreshed', 'info', '', 1600);
}

function currentConfText() {
  return S.confTab === 'input' ? S.inputConf : S.mpvConf;
}

function stashConfEditor() {
  const ed = $('#confEditor');
  if (!ed) return;
  if (S.confTab === 'input') S.inputConf = ed.value;
  else S.mpvConf = ed.value;
}

function markConfSaved(saved) {
  const pill = $('#confSaved');
  if (pill) pill.innerHTML = `${icon(saved ? 'check' : 'info', 'sm')}${saved ? 'Saved — restart playback to apply' : 'Loaded from disk'}`;
}

const ACTIONS = {
  /* ---- window / navigation ---- */
  'window': (el) => call('window_action', { action: el.dataset.window }, { silent: true }),
  'nav': (el) => {
    const view = el.dataset.view;
    if (S.view === 'settings' && view !== 'settings') stashConfEditor();
    S.view = view;
    S.playlistId = null;
    if (view === 'music') S.musicScope = null;
    if (view !== 'playlists') S.playlistId = null;
    renderView(false);
    if (view === 'settings') { syncSettingsInputs(); }
    if (view === 'network') setTimeout(() => { const i = $('#urlInput'); if (i && !i.value) i.focus(); }, 60);
  },
  'clear-search': () => { S.search = ''; tuneSearch(); renderView(false); },

  /* ---- opening media ---- */
  'open-files': () => pickFilesAndPlay('media'),
  'open-subtitle-file': () => pickSubtitleAndAdd(),
  'open-url': () => openUrlModal(),
  'url-open': () => { const i = $('#urlInput'); const url = i ? i.value.trim() : ''; if (!url) { showToast('Enter a stream URL first.', 'info'); i && i.focus(); return; } openStream(url); },
  'recent-stream': (el) => { const u = (S.settings.recentStreams || [])[Number(el.dataset.index)]; if (u) openStream(u); },
  'forget-stream': async (el) => {
    const list = (S.settings.recentStreams || []).slice();
    list.splice(Number(el.dataset.index), 1);
    await setSetting('recentStreams', list, false);
    renderView(true);
  },
  'disc-play': () => {
    const drive = ($('#discDrive') || {}).value || 'D:';
    const discType = ($('#discType') || {}).value || 'dvd';
    call('open_disc', { drive, discType }, { title: 'Could not open disc', warn: true });
  },
  'open-screen': () => call('open_screen_capture', {}, { title: 'Screen capture failed', warn: true }),

  /* ---- library ---- */
  'add-folder': () => addFoldersFlow(),
  'rescan': () => rescanFlow(),
  'remove-folder': (el) => removeFolderFlow(el.dataset.path),
  'reveal-path': (el) => call('reveal_in_explorer', { path: el.dataset.path }, { warn: true }),
  'play-folder': (el) => {
    const f = S.folders[Number(el.dataset.index)];
    if (!f || !f.items.length) return;
    S.lists.folderTemp = f.items;
    playFromList('folderTemp', 0);
  },
  'play-item': (el) => playFromList(el.dataset.list, Number(el.dataset.index)),
  'play-list': (el) => playFromList(el.dataset.list, Number(el.dataset.index) || 0),
  'shuffle-list': (el) => playFromList(el.dataset.list, 0, true),
  'item-menu': (el, ev) => { ev && ev.stopPropagation(); openItemMenu(el); },
  'toggle-fav': (el) => toggleFavorite(el.dataset.id),
  'video-filter': (el) => { S.videoFilter = el.dataset.value; renderView(true); },
  'music-tab': (el) => { S.musicTab = el.dataset.value; S.musicScope = null; renderView(false); },
  'music-group': (el) => { S.musicScope = { kind: el.dataset.kind, index: Number(el.dataset.index) }; renderView(false); },
  'music-back': () => { S.musicScope = null; renderView(false); },

  /* ---- playlists ---- */
  'playlist-new': () => newPlaylistFlow(),
  'playlist-import': () => importPlaylistFlow(),
  'playlist-export': (el) => exportPlaylistById(el.dataset.id),
  'playlist-rename': (el) => renamePlaylistById(el.dataset.id),
  'playlist-delete': (el) => deletePlaylistById(el.dataset.id),
  'open-playlist': (el) => {
    const id = el.dataset.id;
    const pl = S.playlists.find((p) => p.id === id);
    if (!pl) return;
    if (S.view === 'playlists' && S.playlistId === id) { S.lists.playlist && playFromList('playlist', 0); return; }
    S.view = 'playlists';
    S.playlistId = id;
    renderView(false);
  },
  'playlist-back': () => { S.playlistId = null; renderView(false); },
  'playlist-add-files': async (el) => {
    const files = await call('pick_files', { kind: 'media' }, { silent: true });
    if (!files || !files.length) return;
    const list = await call('add_to_playlist', { id: el.dataset.id, paths: files });
    if (Array.isArray(list)) { S.playlists = list; renderView(true); showToast(`Added ${files.length} ${files.length === 1 ? 'item' : 'items'}`, 'success', '', 1800); }
  },
  'playlist-remove': async (el) => {
    const list = await call('remove_from_playlist', { id: el.dataset.id, path: el.dataset.path });
    if (Array.isArray(list)) { S.playlists = list; renderView(true); }
  },
  'playlist-move': async (el) => {
    const from = Number(el.dataset.from);
    const to = Number(el.dataset.to);
    const list = await call('reorder_playlist', { id: el.dataset.id, from, to });
    if (Array.isArray(list)) { S.playlists = list; renderView(true); }
  },
  'playlist-menu': (el, ev) => {
    ev && ev.stopPropagation();
    const pl = S.playlists.find((p) => p.id === el.dataset.id);
    if (!pl) return;
    UI.menuPlaylistId = pl.id;
    openMenuAtEl(el, [
      { label: 'Play', icon: 'play', action: 'pl-play', disabled: !pl.items.length },
      { separator: true },
      { label: 'Rename…', icon: 'edit', action: 'pl-rename' },
      { label: 'Export M3U…', icon: 'download', action: 'pl-export' },
      { separator: true },
      { label: 'Delete playlist', icon: 'trash', action: 'pl-delete', danger: true }
    ]);
  },

  /* ---- player transport ---- */
  'player-back': () => playerBack(),
  'toggle-on-top': () => toggleOnTop(),
  'open-sheet': (el) => openSheet(el.dataset.sheet),
  'sheet-tab': (el) => { S.sheet = el.dataset.sheet; S.sheetSig = null; renderSheet(true); wakePlayerUi(true); },
  'shuffle': () => toggleShuffle(),
  'repeat': () => cycleRepeat(),
  'prev': () => call('play_previous', {}, { warn: true }),
  'next': () => call('play_next', {}, { warn: true }),
  'seek-rel': (el) => seekRel(Number(el.dataset.delta) || 0),
  'toggle-pause': () => togglePause(),
  'cycle-speed': () => cycleSpeed(),
  'toggle-mute': () => toggleMute(),
  'screenshot': () => screenshotAction(),
  'toggle-fullscreen': () => toggleFullscreen(),
  'replay': () => replayCurrent(),

  /* ---- player panels ---- */
  'set-track': async (el) => {
    const kind = el.dataset.kind;
    const id = el.dataset.off ? null : Number(el.dataset.id);
    await call('set_track', { kind, id }, { warn: true });
  },
  'add-subtitle': () => pickSubtitleAndAdd(),
  'delay-step': async (el) => {
    const kind = el.dataset.kind;
    const delta = Number(el.dataset.delta) || 0;
    const cur = kind === 'audio' ? (S.player.audioDelay || 0) : (S.player.subtitleDelay || 0);
    const next = Math.round((cur + delta) * 10) / 10;
    await call('set_delay', { kind, seconds: next }, { warn: true });
    S.sheetSig = null;
  },
  'set-aspect': async (el) => {
    await call('set_aspect', { aspect: el.dataset.value }, { warn: true });
    S.sheetSig = null;
  },
  'ab-set': async (el) => {
    const st = S.player;
    const t = Math.round((st.position || 0) * 1000) / 1000;
    if (el.dataset.point === 'a') await call('set_ab_loop', { a: t, b: st.abLoopB != null && st.abLoopB > t ? st.abLoopB : null }, { warn: true });
    else await call('set_ab_loop', { a: st.abLoopA, b: st.abLoopA != null && st.abLoopA < t ? t : null }, { warn: true });
    S.sheetSig = null;
  },
  'ab-clear': async () => { await call('set_ab_loop', { a: null, b: null }, { warn: true }); S.sheetSig = null; },
  'frame-step': (el) => call('frame_step', { forward: Number(el.dataset.dir) > 0 }, { warn: true }),
  'goto-chapter': (el) => call('goto_chapter', { index: Number(el.dataset.index) }, { warn: true }),
  'chapter-step': (el) => call('step_chapter', { forward: Number(el.dataset.dir) > 0 }, { warn: true }),

  /* ---- queue ---- */
  'queue-add-files': async () => {
    const files = await call('pick_files', { kind: 'media' }, { silent: true });
    if (!files || !files.length) return;
    await call('queue_add', { paths: files, options: { next: false } });
    S.sheetSig = null;
    showToast(`Added ${files.length} to the queue`, 'success', '', 1800);
  },
  'queue-clear': () => call('queue_clear'),
  'queue-remove': (el) => call('queue_remove', { index: Number(el.dataset.index) }),
  'queue-move': (el) => call('queue_move', { from: Number(el.dataset.from), to: Number(el.dataset.to) }),
  'queue-play': (el) => call('queue_play_index', { index: Number(el.dataset.index) }, { title: 'Cannot play', warn: true }),

  /* ---- settings ---- */
  'set-setting': (el) => {
    const key = el.dataset.key;
    const value = el.dataset.type === 'bool' ? el.dataset.value === 'true' : el.dataset.value;
    setSetting(key, value);
  },
  'pick-screenshot-dir': () => pickScreenshotDir(),
  'clear-screenshot-dir': () => setSetting('screenshotDir', ''),
  'refresh-engines': () => refreshEngines(),
  'open-data-folder': () => call('open_folder', { path: S.paths.dataDir || S.dataDir }, { warn: true }),
  'open-screenshots-folder': () => call('open_folder', { path: S.paths.screenshotDir }, { warn: true }),
  'open-logs-folder': () => call('open_folder', { path: S.paths.logDir }, { warn: true }),
  'settings-reset': async () => {
    const ok = await confirmDialog('Reset all settings?', 'Theme, engine preferences, playback, subtitle settings and mpv.conf / input.conf return to their defaults. Your library and playlists are kept.', { confirmLabel: 'Reset settings' });
    if (!ok) return;
    const clean = await call('update_settings', { settings: { ...DEFAULT_SETTINGS } });
    if (clean) S.settings = clean;
    S.mpvConf = '';
    S.inputConf = '';
    await resetMpvConfFiles(true);
    applyTheme();
    await loadPaths();
    renderView(true);
    showToast('Settings reset to defaults', 'success');
  },
  'conf-tab': (el) => {
    stashConfEditor();
    S.confTab = el.dataset.tab === 'input' ? 'input' : 'mpv';
    renderView(true);
  },
  'conf-save': async () => {
    stashConfEditor();
    try {
      if (S.confTab === 'input') await invoke('write_mpv_input_conf', { content: S.inputConf });
      else await invoke('write_mpv_conf', { content: S.mpvConf });
      markConfSaved(true);
      showToast(S.confTab === 'input' ? 'input.conf saved' : 'mpv.conf saved', 'success', 'Configuration saved');
    } catch (e) { errToast(e, 'Could not save configuration'); }
  },
  'conf-reload': async () => {
    try {
      const [a, b] = await Promise.all([invoke('read_mpv_conf'), invoke('read_mpv_input_conf')]);
      S.mpvConf = a || '';
      S.inputConf = b || '';
      renderView(true);
      showToast('Reloaded from disk', 'info', '', 1600);
    } catch (e) { errToast(e); }
  },
  'conf-reset': async () => {
    const ok = await confirmDialog('Reset mpv configuration?', 'mpv.conf and input.conf will be replaced with Max Player’s defaults. Custom edits and scripts references are lost.', { confirmLabel: 'Reset files' });
    if (!ok) return;
    try {
      await invoke('reset_mpv_conf');
      const [a, b] = await Promise.all([invoke('read_mpv_conf'), invoke('read_mpv_input_conf')]);
      S.mpvConf = a || '';
      S.inputConf = b || '';
      renderView(true);
      showToast('mpv configuration reset', 'success', '', 2000);
    } catch (e) { errToast(e); }
  }
};

async function resetMpvConfFiles(silent) {
  try {
    await invoke('reset_mpv_conf');
    const [a, b] = await Promise.all([invoke('read_mpv_conf'), invoke('read_mpv_input_conf')]);
    S.mpvConf = a || '';
    S.inputConf = b || '';
  } catch (e) { if (!silent) errToast(e); }
}
