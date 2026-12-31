// Host layer: loads the WebAssembly game and gives it a clock, buttons,
// a canvas, sound and storage. All URLs are relative to this file, so the
// site works from any sub-path (GitHub Pages serves it under /<repo>/).
const canvas = document.getElementById('screen');
const status = document.getElementById('status');
const muteButton = document.getElementById('mute');
const ctx = canvas.getContext('2d');
const SAVE_KEY = 'tiltbound-save';
const MUTE_KEY = 'tiltbound-mute';
const [LEFT, RIGHT, UP, DOWN, ACT, START] = [1, 2, 4, 8, 16, 32];

// Storage can be blocked (private windows, strict settings); play on without it.
const store = {
  get(k) { try { return localStorage.getItem(k); } catch { return null; } },
  set(k, v) { try { localStorage.setItem(k, v); } catch { /* not saved */ } },
};

function fail(err) {
  console.error(err);
  status.className = 'bad';
  status.textContent = `The game stopped: ${err.message}. Your progress is saved; reload to continue.`;
}

// ---- Input -----------------------------------------------------------------
const KEYMAP = {
  ArrowLeft: LEFT, KeyZ: LEFT, KeyA: LEFT, ShiftLeft: LEFT,
  ArrowRight: RIGHT, KeyM: RIGHT, KeyD: RIGHT, Slash: RIGHT, ShiftRight: RIGHT,
  ArrowUp: UP, KeyW: UP, ArrowDown: DOWN, KeyS: DOWN,
  Space: ACT, Enter: ACT, KeyX: ACT, Escape: START, KeyP: START,
};
const held = new Map(); // input source -> button bit
let tapped = 0; // presses since the last tick, so quick taps are never lost
function press(source, bit) { if (held.get(source) !== bit) { held.set(source, bit); tapped |= bit; } startAudio(); }
function release(source) { held.delete(source); }
function buttons() {
  let mask = tapped;
  tapped = 0;
  for (const bit of held.values()) mask |= bit;
  return mask;
}
addEventListener('keydown', (e) => {
  const bit = KEYMAP[e.code];
  if (!bit || e.ctrlKey || e.metaKey || e.altKey) return;
  // Space and Enter on a focused page button should still work that button.
  if (bit === ACT && e.target instanceof HTMLButtonElement) return;
  e.preventDefault();
  press(e.code, bit);
});
addEventListener('keyup', (e) => release(e.code));
addEventListener('blur', () => held.clear());
for (const pad of document.querySelectorAll('#pads button')) {
  const bit = Number(pad.dataset.key);
  pad.addEventListener('pointerdown', (e) => {
    e.preventDefault();
    pad.setPointerCapture(e.pointerId);
    pad.classList.add('down');
    press(`p${e.pointerId}`, bit);
  });
  for (const end of ['pointerup', 'pointercancel']) {
    pad.addEventListener(end, (e) => { pad.classList.remove('down'); release(`p${e.pointerId}`); });
  }
  pad.addEventListener('contextmenu', (e) => e.preventDefault());
}

// ---- Picture ---------------------------------------------------------------
function fit() {
  const dpr = devicePixelRatio || 1;
  let below = 0;
  for (const el of document.querySelectorAll('#pads, footer')) {
    const s = getComputedStyle(el);
    if (s.display !== 'none' && s.position !== 'fixed') below += el.offsetHeight + 16;
  }
  const room = Math.min((innerWidth - 24) / 240, (innerHeight - below - 28) / 160) * dpr;
  // Whole multiples keep pixels square; tiny screens fall back to a fraction.
  const scale = (room >= 2 ? Math.floor(room) : Math.max(room, 0.5)) / dpr;
  canvas.style.width = `${240 * scale}px`;
  canvas.style.height = `${160 * scale}px`;
}
addEventListener('resize', fit);

// ---- Sound -----------------------------------------------------------------
let audio = null;
let master = null;
let muted = store.get(MUTE_KEY) === '1';
function showMute() {
  muteButton.textContent = muted ? 'Sound off' : 'Sound on';
  muteButton.setAttribute('aria-pressed', String(muted));
  if (master) master.gain.value = muted ? 0 : 0.5;
}
muteButton.addEventListener('click', () => {
  muted = !muted;
  store.set(MUTE_KEY, muted ? '1' : '0');
  startAudio();
  showMute();
  canvas.focus();
});
function startAudio() {
  if (audio) { if (audio.state === 'suspended' && !document.hidden) audio.resume(); return; }
  const Ctor = window.AudioContext || window.webkitAudioContext;
  if (!Ctor) return;
  audio = new Ctor();
  master = audio.createGain();
  master.connect(audio.destination);
  showMute();
}
function tone(type, from, to, dur, vol, at = audio.currentTime) {
  const osc = audio.createOscillator();
  const gain = audio.createGain();
  osc.type = type;
  osc.frequency.setValueAtTime(from, at);
  osc.frequency.exponentialRampToValueAtTime(Math.max(to, 20), at + dur);
  gain.gain.setValueAtTime(vol, at);
  gain.gain.exponentialRampToValueAtTime(0.001, at + dur);
  osc.connect(gain).connect(master);
  osc.start(at);
  osc.stop(at + dur + 0.02);
}
const run = (notes, step, vol, type = 'square') =>
  notes.forEach((f, i) => tone(type, f, f, step * 1.7, vol, audio.currentTime + i * step));
// Same order as the Sfx enum in src/sim.rs.
const SFX = [
  () => tone('square', 190, 90, 0.05, 0.16),
  () => tone('square', 420, 900, 0.09, 0.2),
  () => tone('triangle', 170, 90, 0.05, 0.3),
  () => run([988, 1319], 0.05, 0.14),
  () => run([784, 1175, 1568], 0.06, 0.16),
  () => run([523, 659, 784, 1047, 1319], 0.08, 0.2),
  () => tone('square', 600, 1200, 0.08, 0.18),
  () => tone('sawtooth', 320, 80, 0.14, 0.24),
  () => tone('sawtooth', 700, 60, 0.16, 0.22),
  () => run([392, 523, 659], 0.07, 0.18),
  () => tone('sine', 220, 1100, 0.3, 0.3),
  () => tone('sawtooth', 420, 50, 0.5, 0.22),
  () => tone('square', 120, 260, 0.18, 0.2),
  () => run([523, 523, 659, 784, 659, 784, 1047], 0.1, 0.22),
  () => tone('square', 660, 880, 0.06, 0.16),
  () => run([196, 147], 0.09, 0.2),
  () => run([330, 440, 554, 880], 0.05, 0.2),
  () => tone('sawtooth', 150, 45, 0.6, 0.28),
];
// One loop per world, then the boss tune: semitones from the root, 99 = rest.
const R = 99;
const TUNES = [
  { bpm: 132, root: 60, lead: [0, R, 4, 7, 9, R, 7, 4, 5, R, 9, 12, 7, R, R, R, 2, R, 5, 9, 11, R, 9, 5, 7, 4, 2, 4, 0, R, R, R], bass: [0, 5, 2, 7] },
  { bpm: 112, root: 57, lead: [0, 1, 4, R, 5, 4, 1, R, 0, R, 7, 8, 7, 5, 4, R, 5, R, 4, 1, 0, R, 1, 4, 1, 0, -2, R, 0, R, R, R], bass: [0, 0, 5, 1] },
  { bpm: 104, root: 67, lead: [0, R, 7, R, 12, R, 11, 7, 9, R, 4, R, 7, R, R, R, 5, R, 9, R, 12, R, 9, 5, 7, R, 2, R, 4, R, R, R], bass: [0, 9, 5, 7] },
  { bpm: 88, root: 62, lead: [0, R, 3, R, 7, R, 10, R, 8, R, 7, R, 3, R, R, R, 5, R, 8, R, 12, R, 10, R, 7, R, 5, R, 2, R, R, R], bass: [0, 8, 5, 7] },
  { bpm: 144, root: 55, lead: [0, 0, R, 7, 6, R, 7, R, 3, 3, R, 5, 3, R, 0, R, 0, 0, R, 7, 8, R, 10, R, 7, 5, 3, 5, 3, R, 0, R], bass: [0, 0, 8, 10] },
  { bpm: 120, root: 53, lead: [0, R, R, 3, 6, R, 5, R, 3, R, 1, R, 0, R, R, R, 8, R, R, 6, 5, R, 3, R, 5, R, 1, R, 0, R, R, R], bass: [0, 1, 8, 7] },
  { bpm: 118, root: 62, lead: [0, 4, 7, R, 9, 7, 4, R, 5, 9, 12, R, 11, R, 7, R, 9, 7, 5, R, 4, 5, 7, R, 5, 4, 2, R, 0, R, R, R], bass: [0, 5, 9, 7] },
  { bpm: 156, root: 52, lead: [0, R, 0, 3, R, 0, 6, 5, 0, R, 0, 3, R, 7, 6, 3, 0, R, 0, 3, R, 0, 8, 7, 10, 8, 7, 6, 5, 3, 1, R], bass: [0, 0, 1, 6] },
];
const hz = (midi) => 440 * 2 ** ((midi - 69) / 12);
let tuneId = -1;
let step = 0;
let nextNote = 0;
function music(id) {
  if (!audio || audio.state !== 'running') return;
  if (id !== tuneId) { tuneId = id; step = 0; nextNote = audio.currentTime + 0.1; }
  if (nextNote < audio.currentTime) nextNote = audio.currentTime;
  const t = TUNES[id];
  const len = 30 / t.bpm;
  while (nextNote < audio.currentTime + 0.12) {
    const n = t.lead[step % 32];
    if (n !== R) tone('square', hz(t.root + n), hz(t.root + n), len * 1.1, 0.045, nextNote);
    const b = t.root - 24 + t.bass[(step >> 3) % 4];
    if (step % 2 === 0) tone('triangle', hz(b + (step % 4 ? 12 : 0)), hz(b), len * 0.9, 0.16, nextNote);
    step++;
    nextNote += len;
  }
}

// ---- Main loop ---------------------------------------------------------------
async function load() {
  const url = new URL('./tiltbound.wasm', import.meta.url);
  const res = await fetch(url);
  if (!res.ok) throw new Error(`could not download the game (${res.status})`);
  // Compiling from bytes avoids depending on the server's MIME type for .wasm.
  const { instance } = await WebAssembly.instantiate(await res.arrayBuffer(), {});
  return instance.exports;
}

function saveBytes(game) { return new Uint8Array(game.memory.buffer, game.save_ptr(), game.save_len()); }
function store_save(game) {
  if (game.take_save()) store.set(SAVE_KEY, btoa(String.fromCharCode(...saveBytes(game))));
}

async function main() {
  fit();
  showMute();
  const game = await load();
  const old = store.get(SAVE_KEY);
  if (old) {
    try {
      const bytes = Uint8Array.from(atob(old), (c) => c.charCodeAt(0));
      if (bytes.length === game.save_len()) saveBytes(game).set(bytes);
    } catch { /* unreadable save: start fresh */ }
  }
  game.boot((Date.now() ^ (Math.random() * 2 ** 31)) >>> 0);
  status.textContent = '';
  fit();
  canvas.focus();

  const STEP = 1000 / 60;
  let last = performance.now();
  let debt = 0;
  let frames = 0;
  function frame(now) {
    try {
      debt = Math.min(debt + now - last, STEP * 5);
      last = now;
      let ticked = false;
      // The small slack stops a 60 Hz display from beating against the timer.
      while (debt >= STEP - 1) {
        game.tick(buttons());
        debt -= STEP;
        ticked = true;
      }
      if (ticked) {
        const pixels = game.render();
        // Memory can move when it grows, so take a fresh view every frame.
        const view = new Uint8ClampedArray(game.memory.buffer, pixels, 240 * 160 * 4);
        ctx.putImageData(new ImageData(view, 240, 160), 0, 0);
        const played = new Set();
        for (let s = game.next_sfx(); s >= 0; s = game.next_sfx()) {
          if (audio && audio.state === 'running' && !played.has(s)) { played.add(s); SFX[s](); }
        }
        music(game.tune());
        if (++frames % 60 === 0) store_save(game);
      }
      requestAnimationFrame(frame);
    } catch (err) { fail(err); }
  }
  document.addEventListener('visibilitychange', () => {
    if (document.hidden) { held.clear(); store_save(game); audio?.suspend(); } else { last = performance.now(); audio?.resume(); }
  });
  addEventListener('pagehide', () => store_save(game));
  requestAnimationFrame(frame);
}
main().catch(fail);
