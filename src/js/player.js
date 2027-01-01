/* ==========================================================================
   Max Player – now-playing overlay, panels and transport helpers
   ========================================================================== */

let playerRaf = 0;
let pendingPlayerState = null;
let hideTimer = 0;

function onPlayerState(state) {
  pendingPlayerState = state;
  if (playerRaf) return;
  playerRaf = requestAnimationFrame(() => {
    playerRaf = 0;
    const st = pendingPlayerState;
    pendingPlayerState = null;
    if (st) applyPlayerState(st);
  });
}

function applyPlayerState(state) {
  S.player = state;
  renderPlayer(state);
  renderSheet(false);
  wakePlayerUi(true);
}

function armHideTimer() {
  const p = $('#player');
  if (!p) return;
  clearTimeout(hideTimer);
  const st = S.player;
  if (p.classList.contains('hidden')) return;
  if (isActive(st.status) && !st.paused && !S.sheetOpen && !S.menuOpen && S.view !== '__never') {
    hideTimer = setTimeout(() => {
      if (isActive(S.player.status) && !S.player.paused && !S.sheetOpen && !S.menuOpen) p.classList.add('ui-hidden');
    }, 3200);
  }
}

function wakePlayerUi(soft = false) {
  const p = $('#player');
  if (!p) return;
  if (!soft || S.player.paused) p.classList.remove('ui-hidden');
  armHideTimer();
}

function playerMetaHtml(st) {
  const parts = [];
  if (st.kind === 'audio') parts.push('Audio');
  else if (st.kind === 'stream') parts.push('Stream');
  else if (st.kind === 'disc') parts.push('Disc');
  else if (/^screen:/i.test(st.path || '')) parts.push('Screen capture');
  else parts.push('Video');
  if (st.kind === 'audio') {
    if (st.artist) parts.push(st.artist);
    if (st.album) parts.push(st.album);
  } else {
    if (st.resolution) parts.push(st.resolution);
    if (st.videoCodec) parts.push(String(st.videoCodec).toUpperCase());
    if (st.hwdecCurrent && st.hwdecCurrent !== 'no') parts.push(`hwdec: ${st.hwdecCurrent}`);
  }
  if ((st.queue || []).length > 1 && st.queueIndex != null) parts.push(`${st.queueIndex + 1} / ${st.queue.length}`);
  return parts.map((p) => `<span>${esc(p)}</span>`).join('<span class="dot"></span>');
}

function stateContent(st, detached) {
  if (detached) return { title: '', detail: '', actions: '' };
  if (st.status === 'loading' || st.status === 'buffering') {
    const title = st.status === 'buffering' ? 'Buffering…' : 'Opening…';
    let detail = `${engineName(st.engine)} is preparing “${st.title || 'your media'}”`;
    if (st.status === 'buffering') {
      detail = st.bufferingPercent != null ? `${Math.round(st.bufferingPercent)}% cached` : 'Waiting for enough data to continue';
    }
    return { title, detail, actions: '' };
  }
  if (st.status === 'error') {
    return {
      title: 'Couldn’t play this media',
      detail: st.message || 'The playback engine reported an error.',
      actions: `<button class="btn btn-primary" data-action="open-files">${icon('folder')}Open another file</button><button class="btn" data-action="player-back">${icon('back')}Back</button>`
    };
  }
  if (st.status === 'stopped' && st.ended) {
    return {
      title: 'Finished playing',
      detail: st.title || '',
      actions: `<button class="btn btn-primary" data-action="replay">${icon('refresh')}Play again</button><button class="btn" data-action="open-files">${icon('folder')}Open file</button><button class="btn" data-action="player-back">${icon('back')}Back</button>`
    };
  }
  return { title: '', detail: '', actions: '' };
}

function renderPlayer(state) {
  const p = $('#player');
  if (!p) return;
  const active = isActive(state.status);
  const visible = state.status !== 'stopped' || (state.ended && !!state.path);
  p.classList.toggle('hidden', !visible);
  if (!visible) {
    document.documentElement.classList.remove('video-stage');
    document.title = 'Max Player';
    if (S.sheetOpen) closeSheet();
    return;
  }

  const isAudio = state.kind === 'audio';
  const detached = active && !state.embedded && !isAudio && !!state.engine;
  const videoEmbedded = active && state.embedded && !isAudio && !!state.engine;
  const showState = state.status === 'loading' || state.status === 'buffering' || state.status === 'error' || (state.status === 'stopped' && state.ended);

  p.dataset.opaque = videoEmbedded ? 'false' : 'true';
  document.documentElement.classList.toggle('video-stage', videoEmbedded);
  p.classList.toggle('audio-mode', isAudio);
  p.classList.toggle('show-state', showState && !detached);
  p.classList.toggle('detached', detached);
  p.classList.toggle('is-loading', state.status === 'loading' || state.status === 'buffering');
  p.classList.toggle('audio-idle', isAudio && (showState || detached));
  document.title = state.title ? `${state.title} — Max Player` : 'Max Player';

  /* Header */
  $('#pTitle').textContent = state.title || 'Nothing playing';
  $('#pMeta').innerHTML = playerMetaHtml(state);

  const badge = $('#pEngineBadge');
  const showBadge = state.engine && S.settings.showEngineBadge !== false;
  badge.classList.toggle('hidden', !showBadge);
  if (showBadge) {
    badge.textContent = state.engine === 'vlc' ? 'VLC engine' : 'mpv engine';
    badge.classList.toggle('vlc', state.engine === 'vlc');
  }
  const fb = $('#pFallbackBadge');
  fb.classList.toggle('hidden', !(state.fallbackActive && state.engine === 'vlc'));
  $('#btnAlwaysTop').classList.toggle('active', !!state.alwaysOnTop);

  /* Center state */
  const content = stateContent(state, detached);
  $('#stateTitle').textContent = content.title;
  $('#stateDetail').textContent = content.detail;
  $('#stateActions').innerHTML = content.actions;

  /* Audio artwork + backdrop */
  const coverEl = $('#audioCover');
  const cover = isAudio && state.cover ? coverSrc(state.cover) : '';
  if (cover) {
    if (coverEl.dataset.src !== cover) { coverEl.src = cover; coverEl.dataset.src = cover; coverEl.classList.remove('broken'); }
    coverEl.classList.remove('hidden');
  } else {
    coverEl.classList.add('hidden');
    coverEl.removeAttribute('data-src');
  }
  const backdrop = $('#audioBackdrop');
  const bdKey = isAudio && state.cover ? state.cover : '';
  if (backdrop.dataset.key !== bdKey) {
    backdrop.dataset.key = bdKey;
    backdrop.innerHTML = bdKey ? `<img src="${esc(coverSrc(bdKey))}" alt="">` : '';
  }

  /* Transport */
  const playUse = $('#btnPlay use');
  if (playUse) playUse.setAttribute('href', state.paused ? '#i-play' : '#i-pause');
  $('#btnPlay').setAttribute('aria-label', state.paused ? 'Play' : 'Pause');

  const muteUse = $('#btnMute use');
  if (muteUse) muteUse.setAttribute('href', state.muted || state.volume <= 0 ? '#i-volume-x' : state.volume < 50 ? '#i-volume-1' : '#i-volume');
  $('#btnMute').classList.toggle('active', !!state.muted);

  $('#btnSpeed').textContent = fmtRate(state.rate);
  $('#btnShuffle').classList.toggle('active', !!state.shuffle);
  const rep = $('#btnRepeat');
  rep.classList.toggle('active', state.repeatMode !== 'off');
  const repUse = rep.querySelector('use');
  if (repUse) repUse.setAttribute('href', state.repeatMode === 'one' ? '#i-repeat-one' : '#i-repeat');
  rep.title = state.repeatMode === 'one' ? 'Repeat: this item (L)' : state.repeatMode === 'all' ? 'Repeat: all (L)' : 'Repeat: off (L)';

  $('#btnSubs').classList.toggle('active', state.currentSubtitle != null);
  $('#btnQueue').classList.toggle('active', S.sheetOpen && S.sheet === 'queue');
  $('#btnFullscreen').classList.toggle('active', !!state.fullscreen);
  const fsUse = $('#btnFullscreen use');
  if (fsUse) fsUse.setAttribute('href', state.fullscreen ? '#i-exit-fullscreen' : '#i-fullscreen');

  const vol = $('#volumeSlider');
  if (vol && !S.volDragging) vol.value = String(Math.round(clamp(state.volume, 0, 150)));

  if (!S.seeking) updateSeekUi(state.position, state.duration, state.bufferingPercent, state.buffering);
}

function updateSeekUi(position, duration, bufferPercent, buffering) {
  const dur = Number.isFinite(duration) && duration > 0 ? duration : 0;
  const pos = clamp(Number.isFinite(position) ? position : 0, 0, dur || Math.max(0, position || 0));
  const ratio = dur > 0 ? clamp(pos / dur, 0, 1) : 0;
  const played = $('#seekPlayed');
  const thumb = $('#seekThumb');
  if (played) played.style.width = `${(ratio * 100).toFixed(3)}%`;
  if (thumb) thumb.style.left = `${(ratio * 100).toFixed(3)}%`;
  const cur = $('#pCurTime');
  const tot = $('#pDurTime');
  if (cur) cur.textContent = fmtTime(pos);
  if (tot) tot.textContent = dur > 0 ? fmtTime(dur) : '--:--';
  const buf = $('#seekBuffer');
  if (buf) buf.style.width = bufferPercent != null ? `${clamp(bufferPercent, 0, 100).toFixed(1)}%` : '0%';
  const bar = $('#seekbar');
  if (bar) bar.classList.toggle('buffering', !!buffering);
}

/* -------------------------------------------------------------------------- */
/* Panels (sheet)                                                              */
/* -------------------------------------------------------------------------- */

function openSheet(tab) {
  const p = $('#player');
  if (!p || p.classList.contains('hidden')) return;
  if (S.sheetOpen && S.sheet === tab) { closeSheet(); return; }
  S.sheet = tab;
  S.sheetOpen = true;
  S.sheetSig = null;
  $('#sheet').classList.remove('hidden');
  renderSheet(true);
  wakePlayerUi(true);
}

function closeSheet() {
  S.sheetOpen = false;
  S.sheet = null;
  S.sheetSig = null;
  S.sheetRendered = null;
  const sh = $('#sheet');
  if (sh) sh.classList.add('hidden');
  wakePlayerUi(true);
}

function renderSheet(force) {
  if (!S.sheetOpen || !S.sheet) return;
  const st = S.player;
  let sig;
  switch (S.sheet) {
    case 'queue': sig = JSON.stringify([st.queue, st.queueIndex, st.shuffle, st.repeatMode]); break;
    case 'subs': sig = JSON.stringify([st.subtitleTracks, st.currentSubtitle, st.subtitleDelay, st.engine]); break;
    case 'audio': sig = JSON.stringify([st.audioTracks, st.currentAudio, st.audioDelay, st.engine]); break;
    case 'video': sig = JSON.stringify([st.videoTracks, st.currentVideo, st.aspect, st.abLoopA, st.abLoopB, st.engine, st.resolution, st.videoCodec, st.audioCodec, st.fps, st.hwdecCurrent, st.subtitleDelay]); break;
    case 'chapters': sig = JSON.stringify([st.chapters, st.queueIndex, st.currentSubtitle]); break;
    default: sig = '';
  }
  if (!force && sig === S.sheetSig && S.sheetRendered === S.sheet) return;
  S.sheetSig = sig;
  S.sheetRendered = S.sheet;
  $$('#sheetTabs button').forEach((b) => b.classList.toggle('active', b.dataset.sheet === S.sheet));
  const tabs = $('#sheetTabs');
  tabs.style.display = '';
  const body = $('#sheetBody');
  body.innerHTML = sheetHtml(S.sheet);
}

function sheetHtml(tab) {
  switch (tab) {
    case 'queue': return sheetQueueHtml();
    case 'subs': return sheetSubsHtml();
    case 'audio': return sheetAudioHtml();
    case 'video': return sheetVideoHtml();
    case 'chapters': return sheetChaptersHtml();
    default: return '';
  }
}

function sheetQueueHtml() {
  const st = S.player;
  const queue = st.queue || [];
  const head = `<div class="sheet-actions">
      <button class="btn" data-action="queue-add-files">${icon('plus')}Add files</button>
      <button class="btn danger" data-action="queue-clear" ${queue.length ? '' : 'disabled'}>${icon('trash')}Clear queue</button>
    </div>`;
  if (!queue.length) {
    return `${head}<div class="sheet-empty">${icon('queue')}The queue is empty.<br>Open files or add them from any card’s menu.</div>`;
  }
  const rows = queue.map((item, i) => {
    const current = st.queueIndex === i;
    const ic = item.kind === 'audio' ? 'music' : (item.source === 'url' || item.kind === 'stream') ? 'globe' : item.source === 'screen' ? 'monitor' : 'film';
    const subParts = [];
    if (current && isActive(st.status)) subParts.push(st.paused ? 'Paused' : 'Now playing');
    else if (item.artist) subParts.push(item.artist);
    if (item.duration) subParts.push(fmtTime(item.duration));
    if (item.kind === 'audio') subParts.push('Audio');
    return `<div class="sheet-item queue-row ${current ? 'queue-current' : ''}">
      <div class="si-ico">${icon(ic)}</div>
      <button class="si-main" data-action="queue-play" data-index="${i}" title="Play this item">
        <div class="si-title">${esc(item.title || pathTitle(item.path))}</div>
        <div class="si-sub">${esc(subParts.join(' · ') || 'Queued')}</div>
      </button>
      <div class="si-actions">
        <button class="si-mini" data-action="queue-move" data-from="${i}" data-to="${i - 1}" ${i === 0 ? 'disabled' : ''} title="Move up" aria-label="Move up">${icon('arrow-up')}</button>
        <button class="si-mini" data-action="queue-move" data-from="${i}" data-to="${i + 1}" ${i === queue.length - 1 ? 'disabled' : ''} title="Move down" aria-label="Move down">${icon('arrow-down')}</button>
        <button class="si-mini danger" data-action="queue-remove" data-index="${i}" title="Remove from queue" aria-label="Remove from queue">${icon('x')}</button>
      </div>
    </div>`;
  }).join('');
  return `${head}<div class="sheet-label">${queue.length} ${queue.length === 1 ? 'item' : 'items'} · ${st.shuffle ? 'Shuffled' : 'In order'}${st.repeatMode !== 'off' ? ` · Repeat ${st.repeatMode}` : ''}</div>${rows}`;
}

function trackDesc(t) {
  const parts = [];
  if (t.lang) parts.push(String(t.lang).toUpperCase());
  if (t.codec) parts.push(t.codec);
  if (t.channels) parts.push(`${t.channels} ch`);
  if (t.title) parts.push(t.title);
  if (t.external) parts.push('External');
  if (t.default) parts.push('Default');
  if (t.forced) parts.push('Forced');
  return parts.join(' · ') || (t.kind === 'sub' ? 'Subtitle track' : t.kind === 'audio' ? 'Audio track' : 'Video track');
}

function trackRowHtmlSheet(t, kind, selectedId) {
  const sel = selectedId === t.id;
  const ic = kind === 'audio' ? 'audio' : kind === 'sub' ? 'subtitles' : 'film';
  return `<button class="sheet-item ${sel ? 'selected' : ''}" data-action="set-track" data-kind="${kind}" data-id="${t.id}">
    <div class="si-ico">${icon(ic)}</div>
    <div class="si-main"><div class="si-title">${esc(kind === 'audio' ? `Track ${t.id}` : kind === 'sub' ? `Subtitle ${t.id}` : `Video ${t.id}`)}${t.title ? ` — ${esc(t.title)}` : ''}</div><div class="si-sub">${esc(trackDesc(t))}</div></div>
    ${sel ? `<span class="si-check">${icon('check')}</span>` : ''}
  </button>`;
}

function delayStepperHtml(kind, label, sub, value) {
  return `<div class="sheet-stepper">
    <div class="stepper-label"><strong>${esc(label)}</strong><span>${esc(sub)}</span></div>
    <div class="stepper">
      <button data-action="delay-step" data-kind="${kind}" data-delta="-0.5" title="−0.5 s" aria-label="Decrease ${esc(label)}">−</button>
      <em>${value >= 0 ? '+' : ''}${Number(value).toFixed(1)} s</em>
      <button data-action="delay-step" data-kind="${kind}" data-delta="0.5" title="+0.5 s" aria-label="Increase ${esc(label)}">+</button>
    </div>
  </div>`;
}

function sheetSubsHtml() {
  const st = S.player;
  const tracks = st.subtitleTracks || [];
  let html = '';
  if (st.engine === 'vlc') {
    html += `<div class="sheet-note">${icon('info', 'sm')} Track listing and subtitle controls need mpv. VLC handles subtitles itself in fallback mode — use VLC’s own menu, or open the file with mpv.</div>`;
  }
  html += `<div class="sheet-label">Subtitles</div>`;
  html += `<button class="sheet-item ${st.currentSubtitle == null ? 'selected' : ''}" data-action="set-track" data-kind="sub" data-off="1">
    <div class="si-ico">${icon('x')}</div><div class="si-main"><div class="si-title">Off</div><div class="si-sub">Hide subtitles</div></div>${st.currentSubtitle == null ? `<span class="si-check">${icon('check')}</span>` : ''}</button>`;
  html += tracks.map((t) => trackRowHtmlSheet(t, 'sub', st.currentSubtitle)).join('');
  if (!tracks.length) html += `<div class="sheet-empty">${icon('subtitles')}No subtitle tracks found in this media.</div>`;
  html += `<div class="sheet-actions"><button class="btn span-2" data-action="add-subtitle">${icon('plus')}Load subtitle file…</button></div>`;
  html += `<div class="sheet-divider"></div>`;
  html += `<div class="sheet-label">Synchronisation</div>`;
  html += delayStepperHtml('sub', 'Subtitle delay', 'Positive shows subtitles later', st.subtitleDelay || 0);
  html += `<div class="sheet-info">Subtitle look (font, size, colour, outline, ASS styles) is configured in mpv.conf — for example <span class="mono">sub-font-size=${Number(S.settings.subtitleFontSize) || 44}</span>. Automatic subtitle loading is ${S.settings.autoLoadSubtitles ? 'on' : 'off'} in Settings.</div>`;
  return html;
}

function sheetAudioHtml() {
  const st = S.player;
  const tracks = st.audioTracks || [];
  let html = '';
  if (st.engine === 'vlc') {
    html += `<div class="sheet-note">${icon('info', 'sm')} Track listing needs mpv. In VLC fallback mode VLC manages audio tracks itself in its own interface.</div>`;
  }
  html += `<div class="sheet-label">Audio track</div>`;
  html += `<button class="sheet-item ${st.currentAudio == null && tracks.length ? '' : st.currentAudio == null ? 'selected' : ''}" data-action="set-track" data-kind="audio" data-off="1">
    <div class="si-ico">${icon('x')}</div><div class="si-main"><div class="si-title">Off</div><div class="si-sub">Silence the audio track</div></div>${st.currentAudio == null ? `<span class="si-check">${icon('check')}</span>` : ''}</button>`;
  html += tracks.map((t) => trackRowHtmlSheet(t, 'audio', st.currentAudio)).join('');
  if (!tracks.length) html += `<div class="sheet-empty">${icon('audio')}No selectable audio tracks reported.</div>`;
  html += `<div class="sheet-divider"></div>`;
  html += `<div class="sheet-label">Synchronisation</div>`;
  html += delayStepperHtml('audio', 'Audio delay', 'Positive delays audio playback', st.audioDelay || 0);
  html += `<div class="sheet-info">Audio output device, normalisation and filters are controlled through mpv.conf (<span class="mono">audio-device</span>, <span class="mono">af</span>, <span class="mono">audio-normalize-downmix</span>…).</div>`;
  return html;
}

const ASPECT_PRESETS = [['auto', 'Auto'], ['16:9', '16:9'], ['4:3', '4:3'], ['21:9', '21:9'], ['2.35:1', '2.35:1'], ['1:1', '1:1'], ['9:16', '9:16 (portrait)']];

function sheetVideoHtml() {
  const st = S.player;
  const mpvMode = st.engine === 'mpv';
  const current = String(st.aspect || 'auto').replace(/\s+/g, '').replace('/', ':');
  let html = '';
  if (st.engine === 'vlc') {
    html += `<div class="sheet-note">${icon('info', 'sm')} Track selection, A-B loop and frame stepping need mpv. Aspect ratio and some tools work with VLC too.</div>`;
  }
  html += `<div class="sheet-label">Video track</div>`;
  const vids = st.videoTracks || [];
  html += `<button class="sheet-item ${st.currentVideo == null ? 'selected' : ''}" data-action="set-track" data-kind="video" data-off="1">
    <div class="si-ico">${icon('x')}</div><div class="si-main"><div class="si-title">Off</div><div class="si-sub">Disable video (audio only)</div></div>${st.currentVideo == null ? `<span class="si-check">${icon('check')}</span>` : ''}</button>`;
  html += vids.map((t) => trackRowHtmlSheet(t, 'video', st.currentVideo)).join('');
  if (!vids.length) html += `<div class="sheet-empty">${icon('film')}No video tracks reported.</div>`;
  html += `<div class="sheet-divider"></div><div class="sheet-label">Aspect ratio</div>`;
  html += `<div style="padding:4px 6px 10px"><div class="segmented" style="flex-wrap:wrap;max-width:100%;background:rgba(255,255,255,.08)">${ASPECT_PRESETS.map(([v, l]) => `<button class="${current === v ? 'active' : ''}" data-action="set-aspect" data-value="${v}">${l}</button>`).join('')}</div></div>`;
  const a = st.abLoopA;
  const b = st.abLoopB;
  const abText = a == null && b == null ? 'Not set' : `A ${a != null ? fmtTime(a) : '—'} · B ${b != null ? fmtTime(b) : '—'}`;
  html += `<div class="sheet-divider"></div><div class="sheet-label">Loop &amp; frame tools</div>`;
  html += `<div class="sheet-stepper"><div class="stepper-label"><strong>A-B loop</strong><span>${esc(abText)}</span></div>
      <div class="stepper"><button data-action="ab-set" data-point="a" title="Set point A at current position" ${mpvMode ? '' : 'disabled'}>A</button><button data-action="ab-set" data-point="b" title="Set point B at current position" ${mpvMode ? '' : 'disabled'}>B</button><button data-action="ab-clear" title="Clear A-B loop" ${mpvMode ? '' : 'disabled'}>${icon('x', 'sm')}</button></div></div>`;
  html += `<div class="sheet-actions">
      <button class="btn" data-action="frame-step" data-dir="-1">${icon('prev')}Prev frame</button>
      <button class="btn" data-action="frame-step" data-dir="1">Next frame${icon('next')}</button>
      <button class="btn" data-action="screenshot">${icon('camera')}Screenshot</button>
      <button class="btn" data-action="toggle-on-top" id="sheetPin">${icon('pin')}${st.alwaysOnTop ? 'Unpin' : 'On top'}</button>
    </div>`;
  html += `<div class="sheet-divider"></div><div class="sheet-label">Stream information</div>`;
  const rows = [
    ['Engine', engineName(st.engine) + (st.fallbackActive ? ' (fallback)' : '')],
    ['Resolution', st.resolution || '—'],
    ['Video codec', st.videoCodec || '—'],
    ['Audio codec', st.audioCodec || '—'],
    ['Frame rate', st.fps ? `${st.fps.toFixed(3)} fps` : '—'],
    ['Hardware decoding', st.hwdecCurrent || '—'],
    ['Buffering', st.buffering ? `${Math.round(st.bufferingPercent || 0)}%` : 'No']
  ];
  html += rows.map(([k, v]) => `<div class="sheet-stepper" style="padding:5px 9px"><div class="stepper-label"><span style="margin:0">${esc(k)}</span></div><strong style="font-size:12.5px;text-align:right;max-width:62%;overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(v)}</strong></div>`).join('');
  if (st.path) html += `<div class="sheet-info">${esc(st.path)}</div>`;
  return html;
}

function sheetChaptersHtml() {
  const st = S.player;
  const chapters = st.chapters || [];
  let html = `<div class="sheet-actions">
      <button class="btn" data-action="chapter-step" data-dir="-1">${icon('chevron-left')}Previous</button>
      <button class="btn" data-action="chapter-step" data-dir="1">Next${icon('chevron-right')}</button>
    </div>`;
  if (!chapters.length) {
    return `${html}<div class="sheet-empty">${icon('list')}This media has no chapters.${st.engine === 'vlc' ? '<br><br>Note: chapter lists are read from mpv; VLC fallback mode does not expose them.' : ''}</div>`;
  }
  html += `<div class="sheet-label">${chapters.length} ${chapters.length === 1 ? 'chapter' : 'chapters'}</div>`;
  const pos = st.position || 0;
  let curIdx = 0;
  for (let i = 0; i < chapters.length; i += 1) if (chapters[i].time <= pos + 0.4) curIdx = i;
  html += chapters.map((c, i) => `<button class="sheet-item ${i === curIdx ? 'selected' : ''}" data-action="goto-chapter" data-index="${i}">
      <div class="si-ico">${icon(i === curIdx ? 'play' : 'list')}</div>
      <div class="si-main"><div class="si-title">${esc(c.title || `Chapter ${i + 1}`)}</div><div class="si-sub">${fmtTime(c.time)}</div></div>
    </button>`).join('');
  return html;
}

/* -------------------------------------------------------------------------- */
/* Transport helpers                                                           */
/* -------------------------------------------------------------------------- */

async function togglePause() {
  await invoke('toggle_pause').catch((e) => errToast(e));
}

async function toggleMute() {
  await invoke('set_muted', { muted: !S.player.muted }).catch((e) => errToast(e));
}

async function seekRel(delta) {
  await invoke('seek', { seconds: delta, relative: true }).catch((e) => errToast(e));
}

async function seekAbs(seconds) {
  await invoke('seek', { seconds, relative: false }).catch((e) => errToast(e));
}

async function toggleFullscreen(force) {
  const target = typeof force === 'boolean' ? force : !S.player.fullscreen;
  await invoke('set_fullscreen', { fullscreen: target }).catch((e) => errToast(e));
  wakePlayerUi();
}

async function toggleOnTop() {
  await invoke('set_always_on_top', { onTop: !S.player.alwaysOnTop }).catch((e) => errToast(e));
}

async function stopAndClose() {
  try { await invoke('stop_playback'); } catch (e) { errToast(e); }
}

async function replayCurrent() {
  const st = S.player;
  try {
    if (st.queue && st.queueIndex != null && st.queueIndex < st.queue.length) {
      await invoke('queue_play_index', { index: st.queueIndex });
    } else if (st.path) {
      await invoke('play_paths', { paths: [st.path], options: {} });
    }
  } catch (e) { errToast(e); }
}

async function screenshotAction() {
  try {
    const saved = await invoke('screenshot');
    showToast(saved, 'success', 'Screenshot saved');
  } catch (e) { errToast(e, 'Screenshot failed'); }
}

const SPEED_STEPS = [0.25, 0.5, 0.75, 1, 1.25, 1.5, 1.75, 2, 2.5, 3, 4];

async function cycleSpeed() {
  const cur = Number(S.player.rate) || 1;
  const idx = SPEED_STEPS.findIndex((s) => Math.abs(s - cur) < 0.03);
  const next = SPEED_STEPS[(idx + 1 + SPEED_STEPS.length) % SPEED_STEPS.length];
  try { await invoke('set_rate', { rate: next }); } catch (e) { errToast(e); }
}

async function stepSpeed(delta) {
  const cur = Number(S.player.rate) || 1;
  const next = clamp(Math.round((cur + delta) * 20) / 20, 0.25, 4);
  try { await invoke('set_rate', { rate: next }); } catch (e) { errToast(e); }
}

async function cycleRepeat() {
  const cur = S.player.repeatMode || 'off';
  const next = cur === 'off' ? 'all' : cur === 'all' ? 'one' : 'off';
  try { await invoke('set_repeat', { mode: next }); } catch (e) { errToast(e); }
  const label = next === 'one' ? 'Repeat this item' : next === 'all' ? 'Repeat queue' : 'Repeat off';
  showToast(label, 'info', '', 1600);
}

async function toggleShuffle() {
  try { await invoke('set_shuffle', { shuffle: !S.player.shuffle }); } catch (e) { errToast(e); }
}

async function playerBack() {
  const st = S.player;
  if (st.fullscreen) { await toggleFullscreen(false); return; }
  await stopAndClose();
}

/* -------------------------------------------------------------------------- */
/* Pointer bindings for seek bar, volume, auto-hide                            */
/* -------------------------------------------------------------------------- */

function bindPlayerUi() {
  const p = $('#player');
  if (!p) return;

  p.addEventListener('pointermove', () => wakePlayerUi());
  p.addEventListener('pointerdown', () => wakePlayerUi());

  const bar = $('#seekbar');
  const tip = $('#seekTip');
  let dragging = false;

  const ratioFromEvent = (ev) => {
    const r = bar.getBoundingClientRect();
    return clamp((ev.clientX - r.left) / Math.max(1, r.width), 0, 1);
  };
  const preview = (ratio) => {
    const dur = Number(S.player.duration) || 0;
    const t = ratio * dur;
    const played = $('#seekPlayed');
    const thumb = $('#seekThumb');
    if (played) played.style.width = `${(ratio * 100).toFixed(2)}%`;
    if (thumb) thumb.style.left = `${(ratio * 100).toFixed(2)}%`;
    if (tip) { tip.style.left = `${(ratio * 100).toFixed(2)}%`; tip.textContent = fmtTime(t); }
    const cur = $('#pCurTime'); if (cur) cur.textContent = fmtTime(t);
    return t;
  };

  bar.addEventListener('pointerdown', (ev) => {
    if (ev.button !== 0) return;
    const dur = Number(S.player.duration) || 0;
    if (dur <= 0) return;
    dragging = true;
    S.seeking = true;
    bar.classList.add('dragging');
    try { bar.setPointerCapture(ev.pointerId); } catch (_) { /* ignore */ }
    preview(ratioFromEvent(ev));
    ev.preventDefault();
  });
  bar.addEventListener('pointermove', (ev) => {
    const ratio = ratioFromEvent(ev);
    if (dragging) { preview(ratio); return; }
    if (tip) {
      tip.style.left = `${(ratio * 100).toFixed(2)}%`;
      tip.textContent = fmtTime(ratio * (Number(S.player.duration) || 0));
    }
  });
  const finish = (ev) => {
    if (!dragging) return;
    dragging = false;
    bar.classList.remove('dragging');
    S.seeking = false;
    const target = preview(ratioFromEvent(ev));
    try { bar.releasePointerCapture(ev.pointerId); } catch (_) { /* ignore */ }
    seekAbs(target);
    wakePlayerUi();
  };
  bar.addEventListener('pointerup', finish);
  bar.addEventListener('pointercancel', () => { dragging = false; bar.classList.remove('dragging'); S.seeking = false; });

  /* Volume slider: live update while dragging */
  const vol = $('#volumeSlider');
  let volTimer = 0;
  vol.addEventListener('pointerdown', () => { S.volDragging = true; });
  const endVol = () => { S.volDragging = false; };
  vol.addEventListener('pointerup', endVol);
  vol.addEventListener('pointercancel', endVol);
  vol.addEventListener('change', endVol);
  vol.addEventListener('input', () => {
    const v = Number(vol.value);
    clearTimeout(volTimer);
    volTimer = setTimeout(async () => {
      try { await invoke('set_volume', { volume: v }); } catch (e) { errToast(e); }
    }, 45);
  });
}
