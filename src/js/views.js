/* ==========================================================================
   Max Player – library views (Home, Videos, Music, Playlists, Folders,
   Network, Search). Settings view lives in settings.js.
   ========================================================================== */

const VIEW_TITLES = {
  home: ['Home', 'Your media, beautifully organised'],
  videos: ['Videos', 'Movies, series, recordings and everything else you can watch'],
  music: ['Music', 'Albums, artists and tracks from your library'],
  playlists: ['Playlists', 'Collections that play in the order you choose'],
  folders: ['Folders', 'Where Max Player looks for your media'],
  network: ['Network & devices', 'Streams, optical discs and screen capture'],
  settings: ['Settings', 'Make Max Player feel like yours']
};

function renderView(preserveScroll = false) {
  if (!S.ready) return;
  const main = $('#main');
  const viewEl = $('#view');
  if (!main || !viewEl || !S.settings) return;

  const scroll = main.scrollTop;
  const q = S.search.trim().toLowerCase();
  let html = '';
  let title = '';
  let subtitle = '';
  let key = '';

  if (q && !['settings', 'network', 'folders'].includes(S.view)) {
    html = viewSearch(q);
    const n = (S.lists.search || []).length;
    title = 'Search';
    subtitle = `Results for “${S.search.trim()}” · ${n} ${n === 1 ? 'item' : 'items'}`;
    key = `search|${q}`;
  } else {
    switch (S.view) {
      case 'videos': html = viewVideos(); break;
      case 'music': html = viewMusic(); break;
      case 'playlists': html = viewPlaylists(); break;
      case 'folders': html = viewFolders(); break;
      case 'network': html = viewNetwork(); break;
      case 'settings': html = viewSettings(); break;
      default: html = viewHome();
    }
    const t = VIEW_TITLES[S.view] || ['Max Player', ''];
    title = t[0];
    subtitle = t[1];
    key = [S.view, S.playlistId || '', S.musicTab, S.musicScope ? `${S.musicScope.kind}:${S.musicScope.index}` : ''].join('|');
    if (S.view === 'playlists' && S.playlistId) {
      const pl = S.playlists.find((p) => p.id === S.playlistId);
      if (pl) { title = pl.name; subtitle = `Playlist · ${pl.items.length} ${pl.items.length === 1 ? 'item' : 'items'}`; }
    }
    if (S.view === 'music' && S.musicScope) {
      const g = S.groups[S.musicScope.index];
      if (g) { title = g.name; subtitle = S.musicScope.kind === 'album' ? `Album · ${g.artist || 'Unknown artist'}` : 'Artist'; }
    }
  }

  const prevKey = renderView._key;
  viewEl.innerHTML = html;
  const titleEl = $('#pageTitle');
  const subEl = $('#pageSubtitle');
  if (titleEl) titleEl.textContent = title;
  if (subEl) subEl.textContent = subtitle;
  $$('#nav .nav-item[data-view]').forEach((b) => {
    b.classList.toggle('active', b.dataset.view === S.view && !(q && !['settings', 'network', 'folders'].includes(S.view)));
  });
  renderView._key = key;
  if (preserveScroll && prevKey === key) main.scrollTop = scroll;
  else main.scrollTop = 0;
}

/* -------------------------------------------------------------------------- */
/* Home                                                                        */
/* -------------------------------------------------------------------------- */

function heroHtml() {
  const items = S.library.items || [];
  const has = items.length > 0;
  return `<section class="hero">
    <div class="hero-copy">
      <div class="hero-kicker">${icon('sparkles')}Screenbox-inspired · mpv primary · VLC fallback</div>
      <h2>${has ? 'Your media, all in one place.' : 'A beautiful home for your media.'}</h2>
      <p>${has
        ? 'Pick up where you left off, browse your library or open a file, disc or network stream. mpv does the heavy lifting; VLC steps in automatically if something cannot play.'
        : 'Open a file or point Max Player at your folders. Playback is powered by mpv, with automatic VLC fallback when mpv cannot start or cannot play the current media.'}</p>
      <div class="hero-actions">
        <button class="btn btn-primary btn-lg" data-action="open-files">${icon('play')}Open files</button>
        <button class="btn btn-lg" data-action="add-folder">${icon('folder')}Add folders</button>
        <button class="btn btn-lg" data-action="open-url">${icon('globe')}Stream URL</button>
      </div>
    </div>
    <div class="hero-art" aria-hidden="true">
      <div class="hero-orb">${icon('play')}</div>
      <div class="hero-orb b">${icon('music')}</div>
    </div>
  </section>`;
}

function quickTilesHtml() {
  const tiles = [
    ['open-files', 'play', 'Open files', 'Play anything straight away'],
    ['add-folder', 'folder', 'Add folders', 'Build your library'],
    ['open-url', 'globe', 'Network stream', 'HTTP, RTSP, RTMP and friends'],
    ['open-screen', 'monitor', 'Screen capture', 'Record or preview your desktop']
  ];
  return `<div class="quick-tiles">${tiles.map(([action, ic, title, sub]) => `<button class="quick-tile" data-action="${action}"><span class="qt-ico">${icon(ic)}</span><span><strong>${title}</strong><span>${sub}</span></span>${icon('chevron-right', 'chev')}</button>`).join('')}</div>`;
}

function viewHome() {
  const items = S.library.items || [];
  const videos = items.filter((i) => i.kind === 'video');
  const audio = items.filter((i) => i.kind === 'audio');
  const now = Date.now() / 1000;
  const inProgress = items
    .filter((i) => i.resume && i.kind === 'video' && (!i.duration || i.resume / i.duration < 0.97))
    .sort((a, b) => (b.lastPlayed || 0) - (a.lastPlayed || 0));
  const recent = [...items].sort((a, b) => (b.addedAt || 0) - (a.addedAt || 0)).slice(0, 12);
  const favs = items.filter((i) => i.favorite).slice(0, 12);
  const recentMusic = [...audio].sort((a, b) => (b.addedAt || 0) - (a.addedAt || 0)).slice(0, 12);

  const stats = [
    ['video', videos.length, 'Videos'],
    ['music', audio.length, 'Music tracks'],
    ['playlist', S.playlists.length, 'Playlists'],
    ['clock', inProgress.length, 'Continue watching']
  ];
  const statsHtml = `<div class="stats-strip">${stats.map(([ic, n, label]) => `<button class="stat" data-action="nav" data-view="${label === 'Playlists' ? 'playlists' : label === 'Music tracks' ? 'music' : 'videos'}" style="text-align:left"><span class="stat-icon">${icon(ic)}</span><span><strong>${n}</strong><span>${label}</span></span></button>`).join('')}</div>`;

  let html = heroHtml() + statsHtml;
  if (!items.length) {
    html += quickTilesHtml();
    html += `<section class="section">${emptyHtml({
      iconName: 'folder',
      title: 'Your library is empty',
      text: 'Add the folders where your films, series and music live. Max Player scans them for tags and cover art, remembers where you stopped and keeps everything playable from one place.',
      actions: `<button class="btn btn-primary" data-action="add-folder">${icon('plus')}Add folders</button><button class="btn" data-action="open-files">${icon('play')}Play a file</button><button class="btn" data-action="nav" data-view="settings">${icon('sliders')}Check engines</button>`
    })}</section>`;
    return html;
  }

  if (inProgress.length) {
    html += railSection('Continue watching', 'clock', inProgress, 'homeContinue', { wide: true, sub: 'Pick up exactly where you stopped' });
  }
  html += railSection('Recently added', 'sparkles', recent, 'homeRecent', { wide: true });
  if (favs.length) html += railSection('Favourites', 'heart', favs, 'homeFav', { wide: true });
  if (recentMusic.length) html += railSection('Recently added music', 'music', recentMusic, 'homeMusic', {});
  return html;
}

/* -------------------------------------------------------------------------- */
/* Videos                                                                      */
/* -------------------------------------------------------------------------- */

function viewVideos() {
  const all = (S.library.items || []).filter((i) => i.kind === 'video');
  let list = all.slice();
  switch (S.videoFilter) {
    case 'fav': list = list.filter((i) => i.favorite); break;
    case 'progress': list = list.filter((i) => i.resume && (!i.duration || i.resume / i.duration < 0.97)); break;
    case 'unseen': list = list.filter((i) => !i.playCount); break;
    default: break;
  }
  const sorters = {
    title: (a, b) => a.title.localeCompare(b.title, undefined, { sensitivity: 'base' }),
    added: (a, b) => (b.addedAt || 0) - (a.addedAt || 0),
    played: (a, b) => (b.lastPlayed || 0) - (a.lastPlayed || 0),
    duration: (a, b) => (b.duration || 0) - (a.duration || 0),
    size: (a, b) => (b.size || 0) - (a.size || 0)
  };
  list.sort(sorters[S.videoSort] || sorters.title);
  S.lists.videos = list;

  if (!all.length) {
    return emptyHtml({
      iconName: 'video',
      title: 'No videos yet',
      text: 'Add folders containing your films and series, or open a video file directly to start watching.',
      actions: `<button class="btn btn-primary" data-action="add-folder">${icon('plus')}Add folders</button><button class="btn" data-action="open-files">${icon('play')}Open file</button>`
    });
  }

  const filters = [['all', 'All'], ['progress', 'In progress'], ['fav', 'Favourites'], ['unseen', 'Not started']];
  const tools = `<div class="segmented">${filters.map(([v, l]) => `<button class="${S.videoFilter === v ? 'active' : ''}" data-action="video-filter" data-value="${v}">${l}</button>`).join('')}</div>
    <select class="input" style="width:164px;height:34px" data-select="videoSort" aria-label="Sort videos">
      ${[['title', 'Sort: Title'], ['added', 'Sort: Recently added'], ['played', 'Sort: Recently played'], ['duration', 'Sort: Duration'], ['size', 'Sort: File size']].map(([v, l]) => `<option value="${v}" ${S.videoSort === v ? 'selected' : ''}>${l}</option>`).join('')}
    </select>`;

  const playAll = `<button class="btn btn-primary btn-sm" data-action="play-list" data-list="videos" data-index="0">${icon('play')}Play all</button>
    <button class="btn btn-sm" data-action="shuffle-list" data-list="videos">${icon('shuffle')}Shuffle</button>`;

  let body = '';
  if (!list.length) {
    body = emptyHtml({ iconName: 'video', title: 'Nothing matches this filter', text: 'Try another filter or clear the search.', actions: `<button class="btn" data-action="video-filter" data-value="all">Show all videos</button>` });
  } else {
    body = `<div class="grid">${list.map((item, i) => cardHtml(item, 'videos', i)).join('')}</div>`;
  }

  return `<section class="section">
    <div class="section-head">
      <div><h2>${icon('video')}${list.length} ${list.length === 1 ? 'video' : 'videos'}</h2><p>${esc(S.library.folders.length ? `${S.library.folders.length} library ${S.library.folders.length === 1 ? 'folder' : 'folders'} · last scan ${fmtDate(S.library.lastScan) || 'never'}` : 'Files opened directly are remembered in your history')}</p></div>
      <div class="section-tools">${playAll}</div>
    </div>
    <div style="display:flex;flex-wrap:wrap;gap:10px;align-items:center;justify-content:space-between;margin-bottom:16px">${tools}<span class="hint">Double-click a card or press Enter to play</span></div>
    ${body}
  </section>`;
}

/* -------------------------------------------------------------------------- */
/* Music                                                                       */
/* -------------------------------------------------------------------------- */

function buildGroups(kind) {
  const audio = (S.library.items || []).filter((i) => i.kind === 'audio');
  const map = new Map();
  for (const item of audio) {
    const name = kind === 'album' ? (item.album || 'Unknown album') : (item.artist || 'Unknown artist');
    const key = kind === 'album' ? `${name.toLowerCase()}\u0000${(item.artist || '').toLowerCase()}` : name.toLowerCase();
    if (!map.has(key)) map.set(key, { name, artist: kind === 'album' ? (item.artist || 'Unknown artist') : '', items: [], albums: new Set() });
    const g = map.get(key);
    g.items.push(item);
    if (item.album) g.albums.add(item.album.toLowerCase());
  }
  const groups = Array.from(map.values());
  for (const g of groups) {
    g.items.sort((a, b) => (a.album || '').localeCompare(b.album || '') || a.title.localeCompare(b.title, undefined, { sensitivity: 'base' }));
    g.cover = g.items.find((i) => i.cover) || null;
  }
  groups.sort((a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: 'base' }));
  S.groups = groups;
  return groups;
}

function groupCardHtml(g, kind, idx) {
  const covers = g.items.filter((i) => i.cover).slice(0, 4);
  const sub = kind === 'album'
    ? `${g.artist} · ${g.items.length} ${g.items.length === 1 ? 'track' : 'tracks'}`
    : `${g.items.length} ${g.items.length === 1 ? 'track' : 'tracks'} · ${g.albums.size} ${g.albums.size === 1 ? 'album' : 'albums'}`;
  return `<article class="playlist-card" data-action="music-group" data-kind="${kind}" data-index="${idx}" tabindex="0" role="button">
    <div class="playlist-mosaic">${mosaicHtml(covers.length ? covers : g.items)}</div>
    <h3>${esc(g.name)}</h3>
    <p>${esc(sub)}</p>
  </article>`;
}

function viewMusic() {
  const all = (S.library.items || []).filter((i) => i.kind === 'audio');
  if (!all.length) {
    return emptyHtml({
      iconName: 'music',
      title: 'No music yet',
      text: 'Add folders with MP3, FLAC, M4A, OGG, WAV and other audio files. Max Player reads titles, artists, albums and embedded cover art automatically.',
      actions: `<button class="btn btn-primary" data-action="add-folder">${icon('plus')}Add music folders</button><button class="btn" data-action="open-files">${icon('play')}Play audio file</button>`
    });
  }

  const tabs = [['songs', 'Songs', 'music'], ['albums', 'Albums', 'layers'], ['artists', 'Artists', 'microphone']];
  const tabsHtml = `<div class="segmented">${tabs.map(([v, l, ic]) => `<button class="${S.musicTab === v ? 'active' : ''}" data-action="music-tab" data-value="${v}">${icon(ic)}${l}</button>`).join('')}</div>`;

  if (S.musicScope) {
    const g = S.groups[S.musicScope.index];
    if (!g) { S.musicScope = null; return viewMusic(); }
    const list = g.items.slice();
    S.lists.musicScope = list;
    const scoped = `<div class="playlist-hero">
      <div class="mosaic">${mosaicHtml(g.items.filter((i) => i.cover).slice(0, 4).length ? g.items.filter((i) => i.cover) : g.items, false)}</div>
      <div class="playlist-hero-info">
        <div class="eyebrow">${S.musicScope.kind === 'album' ? 'Album' : 'Artist'}</div>
        <h2>${esc(g.name)}</h2>
        <p>${esc(S.musicScope.kind === 'album' ? (g.artist || 'Unknown artist') : 'Artist')} · ${g.items.length} ${g.items.length === 1 ? 'track' : 'tracks'} · ${fmtDur(g.items.reduce((n, i) => n + (i.duration || 0), 0)) || '—'}</p>
        <div class="playlist-hero-actions">
          <button class="btn btn-primary" data-action="play-list" data-list="musicScope" data-index="0">${icon('play')}Play</button>
          <button class="btn" data-action="shuffle-list" data-list="musicScope">${icon('shuffle')}Shuffle</button>
          <button class="btn" data-action="music-back">${icon('back')}Back</button>
        </div>
      </div>
    </div>`;
    return scoped + trackTableHtml(list, 'musicScope', { showFav: true });
  }

  if (S.musicTab === 'albums' || S.musicTab === 'artists') {
    const kind = S.musicTab === 'albums' ? 'album' : 'artist';
    const groups = buildGroups(kind);
    return `<section class="section">
      <div class="section-head"><div><h2>${icon(kind === 'album' ? 'layers' : 'microphone')}${kind === 'album' ? 'Albums' : 'Artists'}</h2><p></p></div></div>
      <div style="margin-bottom:18px">${tabsHtml}</div>
      <div class="playlist-grid">${groups.map((g, i) => groupCardHtml(g, kind, i)).join('')}</div>
    </section>`;
  }

  const sorters = {
    title: (a, b) => a.title.localeCompare(b.title, undefined, { sensitivity: 'base' }),
    artist: (a, b) => (a.artist || '').localeCompare(b.artist || '', undefined, { sensitivity: 'base' }) || a.title.localeCompare(b.title, undefined, { sensitivity: 'base' }),
    album: (a, b) => (a.album || '').localeCompare(b.album || '', undefined, { sensitivity: 'base' }) || a.title.localeCompare(b.title, undefined, { sensitivity: 'base' }),
    added: (a, b) => (b.addedAt || 0) - (a.addedAt || 0),
    duration: (a, b) => (b.duration || 0) - (a.duration || 0)
  };
  const list = all.slice().sort(sorters[S.musicSort] || sorters.title);
  const tools = `<div class="segmented">${tabsHtml.slice(0, 0)}</div>`;
  const controls = `<div class="segmented">${tabs.map(([v, l, ic]) => `<button class="${S.musicTab === v ? 'active' : ''}" data-action="music-tab" data-value="${v}">${icon(ic)}${l}</button>`).join('')}</div>
    <select class="input" style="width:170px;height:34px" data-select="musicSort" aria-label="Sort music">
      ${[['title', 'Sort: Title'], ['artist', 'Sort: Artist'], ['album', 'Sort: Album'], ['added', 'Sort: Recently added'], ['duration', 'Sort: Duration']].map(([v, l]) => `<option value="${v}" ${S.musicSort === v ? 'selected' : ''}>${l}</option>`).join('')}
    </select>`;
  return `<section class="section">
    <div class="section-head">
      <div><h2>${icon('music')}${list.length} ${list.length === 1 ? 'track' : 'tracks'}</h2><p>${fmtDur(list.reduce((n, i) => n + (i.duration || 0), 0)) || '—'} of music in your library</p></div>
      <div class="section-tools">
        <button class="btn btn-primary btn-sm" data-action="play-list" data-list="music" data-index="0">${icon('play')}Play all</button>
        <button class="btn btn-sm" data-action="shuffle-list" data-list="music">${icon('shuffle')}Shuffle</button>
      </div>
    </div>
    <div style="display:flex;flex-wrap:wrap;gap:10px;align-items:center;justify-content:space-between;margin-bottom:16px">${controls}</div>
    ${trackTableHtml(list, 'music', { showFav: true })}
  </section>`;
}

/* -------------------------------------------------------------------------- */
/* Playlists                                                                   */
/* -------------------------------------------------------------------------- */

function viewPlaylists() {
  if (S.playlistId) {
    const pl = S.playlists.find((p) => p.id === S.playlistId);
    if (!pl) { S.playlistId = null; return viewPlaylists(); }
    const items = playlistItems(pl);
    const total = items.reduce((n, i) => n + (i.duration || 0), 0);
    const covers = items.filter((i) => i.cover).slice(0, 4);
    const hero = `<div class="playlist-hero">
      <div class="mosaic">${mosaicHtml(covers.length ? covers : items)}</div>
      <div class="playlist-hero-info">
        <div class="eyebrow">Playlist</div>
        <h2>${esc(pl.name)}</h2>
        <p>${pl.items.length} ${pl.items.length === 1 ? 'item' : 'items'}${total ? ` · ${fmtDur(total)}` : ''} · updated ${esc(fmtDate(pl.updatedAt))}</p>
        <div class="playlist-hero-actions">
          <button class="btn btn-primary" data-action="play-list" data-list="playlist" data-index="0" ${items.length ? '' : 'disabled'}>${icon('play')}Play</button>
          <button class="btn" data-action="shuffle-list" data-list="playlist" ${items.length ? '' : 'disabled'}>${icon('shuffle')}Shuffle</button>
          <button class="btn" data-action="playlist-add-files" data-id="${esc(pl.id)}">${icon('plus')}Add files</button>
          <button class="btn" data-action="playlist-export" data-id="${esc(pl.id)}">${icon('download')}Export M3U</button>
          <button class="btn" data-action="playlist-rename" data-id="${esc(pl.id)}">${icon('edit')}Rename</button>
          <button class="btn btn-danger" data-action="playlist-delete" data-id="${esc(pl.id)}">${icon('trash')}Delete</button>
          <button class="btn btn-ghost" data-action="playlist-back">${icon('back')}All playlists</button>
        </div>
      </div>
    </div>`;
    if (!items.length) {
      return hero + emptyHtml({
        iconName: 'playlist',
        title: 'This playlist is empty',
        text: 'Add media files to the playlist, or use “Add to playlist” from any media card’s menu.',
        actions: `<button class="btn btn-primary" data-action="playlist-add-files" data-id="${esc(pl.id)}">${icon('plus')}Add files</button>`
      });
    }
    const rowActions = (item, i) => {
      const idx = pl.items.indexOf(item.path);
      return `<button class="icon-btn sm plain" data-action="playlist-move" data-id="${esc(pl.id)}" data-from="${idx}" data-to="${idx - 1}" ${idx <= 0 ? 'disabled' : ''} title="Move up" aria-label="Move up">${icon('arrow-up')}</button>
        <button class="icon-btn sm plain" data-action="playlist-move" data-id="${esc(pl.id)}" data-from="${idx}" data-to="${idx + 1}" ${idx >= pl.items.length - 1 ? 'disabled' : ''} title="Move down" aria-label="Move down">${icon('arrow-down')}</button>
        <button class="icon-btn sm plain danger" data-action="playlist-remove" data-id="${esc(pl.id)}" data-path="${esc(item.path)}" title="Remove from playlist" aria-label="Remove from playlist">${icon('x')}</button>`;
    };
    return hero + trackTableHtml(items, 'playlist', { showFav: false, showMore: false, actions: rowActions });
  }

  const newTile = `<button class="playlist-card" data-action="playlist-new" style="display:flex;flex-direction:column;align-items:center;justify-content:center;text-align:center;min-height:180px;border-style:dashed;border:1px dashed var(--border-strong);background:transparent">
      <span class="stat-icon" style="margin-bottom:10px">${icon('plus')}</span>
      <h3>New playlist</h3>
      <p>Collect videos and music into your own mixes</p>
    </button>`;
  const head = `<div class="section-head">
      <div><h2>${icon('playlist')}${S.playlists.length} ${S.playlists.length === 1 ? 'playlist' : 'playlists'}</h2><p>Playlists are stored as simple lists of files — import and export M3U</p></div>
      <div class="section-tools">
        <button class="btn btn-primary btn-sm" data-action="playlist-new">${icon('plus')}New playlist</button>
        <button class="btn btn-sm" data-action="playlist-import">${icon('upload')}Import M3U</button>
      </div>
    </div>`;
  if (!S.playlists.length) {
    return head + emptyHtml({
      iconName: 'playlist',
      title: 'No playlists yet',
      text: 'Create a playlist for your favourite films, a party mix or a series marathon. You can also import an existing .m3u file.',
      actions: `<button class="btn btn-primary" data-action="playlist-new">${icon('plus')}New playlist</button><button class="btn" data-action="playlist-import">${icon('upload')}Import M3U</button>`
    });
  }
  return `${head}<div class="playlist-grid">${S.playlists.map((pl, i) => playlistCardHtml(pl, i)).join('')}${newTile}</div>`;
}

/* -------------------------------------------------------------------------- */
/* Folders                                                                     */
/* -------------------------------------------------------------------------- */

function viewFolders() {
  const items = S.library.items || [];
  const folders = (S.library.folders || []).map((path) => {
    const prefix = path.replace(/[\\/]+$/, '').toLowerCase();
    const list = items.filter((i) => {
      const p = String(i.path).toLowerCase();
      return p.startsWith(`${prefix}\\`) || p.startsWith(`${prefix}/`);
    });
    return { path, items: list, videos: list.filter((i) => i.kind === 'video').length, audio: list.filter((i) => i.kind === 'audio').length };
  });
  S.folders = folders;

  const head = `<div class="section-head">
      <div><h2>${icon('folder')}${folders.length ? `${folders.length} ${folders.length === 1 ? 'folder' : 'folders'}` : 'Library folders'}</h2><p>${S.library.lastScan ? `Last scan ${esc(fmtDate(S.library.lastScan))} · ${items.length} items indexed` : 'Folders are scanned for video and audio files, including tags and cover art'}</p></div>
      <div class="section-tools">
        <button class="btn btn-primary btn-sm" data-action="add-folder">${icon('plus')}Add folder</button>
        <button class="btn btn-sm" data-action="rescan">${icon('refresh')}Scan library</button>
      </div>
    </div>`;

  if (!folders.length) {
    return head + emptyHtml({
      iconName: 'folder',
      title: 'No library folders yet',
      text: 'Point Max Player at the folders where your media lives. Scanning reads titles, artists, albums and embedded artwork, and leaves your files untouched.',
      actions: `<button class="btn btn-primary" data-action="add-folder">${icon('plus')}Add folder</button><button class="btn" data-action="open-files">${icon('play')}Open a file instead</button>`
    });
  }

  const rows = folders.map((f, i) => `<div class="folder-row">
      <div class="folder-ico">${icon('folder')}</div>
      <div class="folder-main"><strong>${esc(baseName(f.path))}</strong><span>${esc(f.path)} · ${f.items.length} ${f.items.length === 1 ? 'item' : 'items'} (${f.videos} video${f.videos === 1 ? '' : 's'}, ${f.audio} audio)</span></div>
      <div class="folder-actions">
        <button class="icon-btn sm plain" data-action="play-folder" data-index="${i}" title="Play folder" aria-label="Play folder" ${f.items.length ? '' : 'disabled'}>${icon('play')}</button>
        <button class="icon-btn sm plain" data-action="reveal-path" data-path="${esc(f.path)}" title="Show in Explorer" aria-label="Show in Explorer">${icon('external')}</button>
        <button class="icon-btn sm plain danger" data-action="remove-folder" data-path="${esc(f.path)}" title="Remove from library" aria-label="Remove folder from library">${icon('trash')}</button>
      </div>
    </div>`).join('');

  return head + `<div class="list-card">${rows}</div>
    <div class="card" style="margin-top:18px">
      <div class="card-head"><span class="card-ico">${icon('info')}</span><h3>What gets indexed?</h3></div>
      <p class="card-desc">Video: MKV, MP4, M4V, MOV, AVI, WMV, WebM, FLV, MPG, MPEG, M2TS, TS, 3GP, OGV, VOB, RM, ASF, MXF and more. Audio: MP3, FLAC, WAV, M4A, AAC, OGG, OPUS, WMA, APE, MKA and more. Removing a folder only forgets it in Max Player — your files are never deleted or modified.</p>
    </div>`;
}

/* -------------------------------------------------------------------------- */
/* Network & devices                                                           */
/* -------------------------------------------------------------------------- */

function viewNetwork() {
  const recent = (S.settings && S.settings.recentStreams) || [];
  const letters = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ'.split('');
  const drives = letters.map((l) => `<option value="${l}:" ${l === 'D' ? 'selected' : ''}>${l}:</option>`).join('');
  const recentHtml = recent.length
    ? `<div class="chip-list">${recent.map((u, i) => `<div class="stream-chip">${icon('link', 'sm')}<span title="${esc(u)}">${esc(u)}</span><button class="icon-btn sm plain" data-action="recent-stream" data-index="${i}" title="Play stream" aria-label="Play stream">${icon('play')}</button><button class="icon-btn sm plain danger" data-action="forget-stream" data-index="${i}" title="Forget" aria-label="Forget stream">${icon('x')}</button></div>`).join('')}</div>`
    : `<p class="hint" style="margin-top:12px">Streams you open are remembered here for quick access.</p>`;

  return `<div class="two-col">
    <div class="card network-card">
      <div class="card-head"><span class="card-ico">${icon('globe')}</span><h3>Open network stream</h3></div>
      <p class="card-desc">Paste an HTTP(S), RTSP, RTMP, UDP, SMB, FTP or HLS/DASH URL. mpv handles the network side; VLC takes over automatically if mpv cannot play it.</p>
      <div class="input-row">
        <input class="input" id="urlInput" type="text" placeholder="https://example.com/stream.m3u8  ·  rtsp://…" spellcheck="false" autocomplete="off">
        <button class="btn btn-primary" data-action="url-open">${icon('play')}Open</button>
      </div>
      ${recentHtml}
    </div>

    <div class="card network-card">
      <div class="card-head"><span class="card-ico">${icon('disc')}</span><h3>Optical disc</h3></div>
      <p class="card-desc">Play DVDs, Blu-ray discs, audio CDs and VCDs. Insert the disc, choose its drive letter and press play. Decryption of protected Blu-ray discs requires extra mpv/VLC libraries.</p>
      <div class="input-row" style="margin-bottom:10px">
        <select class="input" id="discDrive" aria-label="Drive">${drives}</select>
        <select class="input" id="discType" aria-label="Disc type">
          <option value="dvd">DVD video</option>
          <option value="bluray">Blu-ray</option>
          <option value="audio-cd">Audio CD</option>
          <option value="vcd">Video CD</option>
        </select>
      </div>
      <button class="btn" data-action="disc-play">${icon('disc')}Play disc</button>
    </div>

    <div class="card network-card">
      <div class="card-head"><span class="card-ico">${icon('monitor')}</span><h3>Screen capture</h3></div>
      <p class="card-desc">Preview or record what is on your desktop. Powered by mpv’s screen input on Windows; audio capture depends on your system’s loopback device.</p>
      <button class="btn" data-action="open-screen">${icon('monitor')}Start screen capture</button>
    </div>

    <div class="card network-card">
      <div class="card-head"><span class="card-ico">${icon('play')}</span><h3>Play something local</h3></div>
      <p class="card-desc">Skip the library and open files straight from disk (or drag and drop them anywhere on the window). Subtitle files with matching names are loaded automatically by mpv.</p>
      <div style="display:flex;flex-wrap:wrap;gap:9px">
        <button class="btn" data-action="open-files">${icon('video')}Open video or audio</button>
        <button class="btn" data-action="open-subtitle-file">${icon('subtitles')}Open subtitle alone?</button>
      </div>
    </div>
  </div>`;
}

/* -------------------------------------------------------------------------- */
/* Search                                                                      */
/* -------------------------------------------------------------------------- */

function viewSearch(q) {
  const items = (S.library.items || []).filter((i) => {
    const hay = `${i.title} ${i.artist || ''} ${i.album || ''} ${i.genre || ''} ${i.path}`.toLowerCase();
    return q.split(/\s+/).every((part) => hay.includes(part));
  });
  const playlists = (S.playlists || []).filter((p) => p.name.toLowerCase().includes(q));
  S.lists.search = items;

  let html = '';
  if (items.length) {
    html += `<section class="section"><div class="section-head"><div><h2>${icon('play')}Media</h2><p>${items.length} ${items.length === 1 ? 'match' : 'matches'}</p></div><div class="section-tools"><button class="btn btn-primary btn-sm" data-action="play-list" data-list="search" data-index="0">${icon('play')}Play all</button><button class="btn btn-sm" data-action="shuffle-list" data-list="search">${icon('shuffle')}Shuffle</button></div></div><div class="grid">${items.map((i, idx) => cardHtml(i, 'search', idx)).join('')}</div></section>`;
  }
  if (playlists.length) {
    html += `<section class="section"><div class="section-head"><div><h2>${icon('playlist')}Playlists</h2><p>${playlists.length} ${playlists.length === 1 ? 'match' : 'matches'}</p></div></div><div class="playlist-grid">${playlists.map((p) => playlistCardHtml(p)).join('')}</div></section>`;
  }
  if (!html) {
    html = emptyHtml({
      iconName: 'search',
      title: `Nothing found for “${S.search.trim()}”`,
      text: 'Try a shorter search, or add more folders to your library in Folders.',
      actions: `<button class="btn" data-action="clear-search">Clear search</button><button class="btn" data-action="nav" data-view="folders">${icon('folder')}Manage folders</button>`
    });
  }
  return html;
}
