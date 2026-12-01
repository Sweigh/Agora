/**
 * Alert sounds for live searches: original retro / chiptune-style sounds,
 * synthesized with WebAudio (no audio files).
 *
 * The 8-bit feel comes from the old console sound chips' building blocks:
 * pulse waves at 12.5% / 25% duty (the classic lead tone), a triangle bass,
 * noise bursts, fast arpeggios, pitch sweeps, vibrato and echo. Every melody
 * here is original: no sound or jingle from a specific game is recreated
 * (those are copyrighted).
 */

export type SoundId =
  | "treasure"
  | "levelup"
  | "powerup"
  | "loot"
  | "quest"
  | "crystal"
  | "blip"
  | "soft"
  | "alert";

export const SOUNDS: ReadonlyArray<{ id: SoundId; label: string }> = [
  { id: "treasure", label: "Treasure Chest" },
  { id: "levelup", label: "Level Up" },
  { id: "powerup", label: "Power-Up" },
  { id: "loot", label: "Loot Sparkle" },
  { id: "quest", label: "Quest Complete" },
  { id: "crystal", label: "Crystal Chime" },
  { id: "blip", label: "Menu Blip" },
  { id: "soft", label: "Soft Bell" },
  { id: "alert", label: "Retro Alarm" },
];

export const DEFAULT_SOUND: SoundId = "treasure";

/** A built-in sound, or one of the user's own files ("custom:<file name>",
 *  stored in %APPDATA%\Agora\Sounds by alert_sound_service.rs) */
export type AlertSound = SoundId | `custom:${string}`;

export const customSound = (fileName: string): AlertSound => `custom:${fileName}`;
export const customFileName = (id: string): string | null => (id.startsWith("custom:") && id.length > 7 ? id.slice(7) : null);

/** Display name: "Treasure Chest", or the file name without its extension */
export function alertSoundLabel(id: string): string {
  const file = customFileName(id);
  if (file) return file.replace(/\.[^.]+$/, "");
  return SOUNDS.find((s) => s.id === id)?.label ?? id;
}

export const isSoundId = (v: unknown): v is SoundId => SOUNDS.some((s) => s.id === v);

/** Settings saved before the retro set (Dec 2026) map to the closest new sound */
const RENAMED: Record<string, SoundId> = {
  chime: "crystal",
  bell: "soft",
  ping: "blip",
  coin: "treasure",
  rise: "powerup",
  alarm: "alert",
};

/** A stored sound id, migrated; null when unknown */
export function toSoundId(v: unknown): SoundId | null {
  if (isSoundId(v)) return v;
  return typeof v === "string" && RENAMED[v] ? RENAMED[v] : null;
}

/** A stored alert sound (built-in, migrated, or custom); null when unknown */
export function toAlertSound(v: unknown): AlertSound | null {
  if (typeof v === "string" && customFileName(v)) return v as AlertSound;
  return toSoundId(v);
}

// ---- Synthesis ---------------------------------------------------------------

type Voice = "pulse12" | "pulse25" | "square" | "triangle" | "sine" | "noise";

interface Note {
  /** start (s) */
  at: number;
  /** length (s) */
  dur: number;
  /** frequency (Hz); for noise, the high-pass cut-off */
  freq: number;
  /** glide to this frequency over the note */
  to?: number;
  voice: Voice;
  /** relative loudness (default 1) */
  level?: number;
  /** vibrato depth in semitones (6 Hz) */
  vibrato?: number;
}

interface Pattern {
  notes: Note[];
  /** echo (delay feedback) for a shimmering tail */
  echo?: boolean;
}

/** Note name → frequency, e.g. "C5", "F#4" */
function hz(name: string): number {
  const m = /^([A-G])(#?)(\d)$/.exec(name);
  if (!m) return 440;
  const semis: Record<string, number> = { C: -9, D: -7, E: -5, F: -4, G: -2, A: 0, B: 2 };
  const n = semis[m[1]] + (m[2] ? 1 : 0) + (Number(m[3]) - 4) * 12;
  return 440 * Math.pow(2, n / 12);
}

/** A run of notes, one after another */
function run(names: string[], start: number, step: number, voice: Voice, level = 1, lastDur?: number, vibrato?: number): Note[] {
  return names.map((n, i) => {
    const last = i === names.length - 1;
    return {
      at: start + i * step,
      dur: last && lastDur ? lastDur : step * 0.95,
      freq: hz(n),
      voice,
      level,
      vibrato: last ? vibrato : undefined,
    };
  });
}

const PATTERNS: Record<SoundId, Pattern> = {
  // Bright rising arpeggio with a ringing top note, over a triangle bass
  treasure: {
    notes: [
      ...run(["C5", "E5", "G5", "C6"], 0, 0.06, "pulse25", 0.9, 0.32, 0.25),
      { at: 0, dur: 0.5, freq: hz("C3"), voice: "triangle", level: 0.9 },
    ],
  },
  // Quick scale up, then a held two-voice chord with vibrato
  levelup: {
    notes: [
      ...run(["G4", "A4", "B4", "D5", "E5"], 0, 0.05, "pulse12", 0.8),
      { at: 0.25, dur: 0.42, freq: hz("G5"), voice: "pulse25", level: 0.8, vibrato: 0.3 },
      { at: 0.25, dur: 0.42, freq: hz("D5"), voice: "pulse12", level: 0.55, vibrato: 0.3 },
      { at: 0.25, dur: 0.45, freq: hz("G3"), voice: "triangle", level: 0.9 },
    ],
  },
  // Stepped climbing triads, the "getting stronger" feel
  powerup: {
    notes: [
      ...run(["C5", "E5", "G5", "D5", "F#5", "A5", "E5", "G#5", "B5", "F#5", "A#5", "C#6"], 0, 0.032, "square", 0.55, 0.12),
      { at: 0.03, dur: 0.38, freq: hz("C3"), to: hz("C4"), voice: "triangle", level: 0.8 },
    ],
  },
  // High pentatonic twinkle with a noise sparkle and an echo tail
  loot: {
    echo: true,
    notes: [
      ...run(["E6", "B6", "G#6", "E7"], 0, 0.055, "triangle", 1, 0.18),
      { at: 0, dur: 0.12, freq: 6000, voice: "noise", level: 0.25 },
      { at: 0.16, dur: 0.1, freq: 8000, voice: "noise", level: 0.18 },
    ],
  },
  // Short two-voice fanfare ending on a held note
  quest: {
    notes: [
      ...run(["G4", "C5", "E5", "G5"], 0, 0.1, "pulse25", 0.8, 0.4, 0.3),
      ...run(["E4", "G4", "C5", "E5"], 0, 0.1, "pulse12", 0.45, 0.4),
      { at: 0, dur: 0.18, freq: hz("C3"), voice: "triangle", level: 0.9 },
      { at: 0.3, dur: 0.45, freq: hz("C3"), voice: "triangle", level: 0.9 },
    ],
  },
  // Glassy high bell notes with echo
  crystal: {
    echo: true,
    notes: [
      { at: 0, dur: 0.5, freq: hz("C6"), voice: "sine", level: 0.9 },
      { at: 0, dur: 0.3, freq: hz("C7"), voice: "triangle", level: 0.25 },
      { at: 0.11, dur: 0.5, freq: hz("G6"), voice: "sine", level: 0.8 },
      { at: 0.22, dur: 0.6, freq: hz("E7"), voice: "sine", level: 0.6 },
    ],
  },
  // A crisp menu-select double blip
  blip: {
    notes: [
      { at: 0, dur: 0.045, freq: hz("A5"), voice: "pulse25", level: 0.8 },
      { at: 0.055, dur: 0.08, freq: hz("E6"), voice: "pulse25", level: 0.8 },
    ],
  },
  // Gentle, quiet: for searches that shouldn't startle
  soft: {
    echo: true,
    notes: [
      { at: 0, dur: 0.7, freq: hz("E5"), voice: "triangle", level: 0.8 },
      { at: 0.12, dur: 0.6, freq: hz("B5"), voice: "sine", level: 0.35 },
    ],
  },
  // Urgent two-tone alarm: for the listings you can't miss
  alert: {
    notes: [
      ...[0, 0.16, 0.32].flatMap((t) => [
        { at: t, dur: 0.075, freq: hz("A5"), voice: "square" as Voice, level: 0.5 },
        { at: t + 0.08, dur: 0.075, freq: hz("E5"), voice: "square" as Voice, level: 0.5 },
      ]),
    ],
  },
};

let ctx: AudioContext | null = null;
const waves = new Map<string, PeriodicWave>();
let noiseBuffer: AudioBuffer | null = null;

/** A pulse wave with the given duty cycle (the classic sound-chip lead tone) */
function pulseWave(ac: AudioContext, duty: number): PeriodicWave {
  const key = `pulse${duty}`;
  const cached = waves.get(key);
  if (cached) return cached;
  const N = 64;
  const real = new Float32Array(N);
  const imag = new Float32Array(N);
  for (let n = 1; n < N; n++) {
    real[n] = (2 / (n * Math.PI)) * Math.sin(n * Math.PI * duty);
  }
  const w = ac.createPeriodicWave(real, imag);
  waves.set(key, w);
  return w;
}

function noise(ac: AudioContext): AudioBuffer {
  if (noiseBuffer) return noiseBuffer;
  const len = Math.floor(ac.sampleRate * 0.5);
  const buf = ac.createBuffer(1, len, ac.sampleRate);
  const data = buf.getChannelData(0);
  for (let i = 0; i < len; i++) data[i] = Math.random() * 2 - 1;
  noiseBuffer = buf;
  return buf;
}

/** Per-voice loudness, so pulse/square (harmonically rich) don't drown the rest */
const VOICE_GAIN: Record<Voice, number> = {
  pulse12: 0.55,
  pulse25: 0.6,
  square: 0.5,
  triangle: 1,
  sine: 1,
  noise: 0.6,
};

/** A sound that is playing: stop it, or wait for it to end */
export interface Playback {
  stop: () => void;
  ended: Promise<void>;
}

/** Build a Playback that ends at `endTime` (AudioContext time) unless stopped */
function playback(ac: AudioContext, endTime: number, stopNodes: () => void): Playback {
  let done: () => void = () => {};
  const ended = new Promise<void>((r) => { done = r; });
  let finished = false;
  const finish = () => {
    if (finished) return;
    finished = true;
    clearTimeout(timer);
    done();
  };
  const timer = setTimeout(finish, Math.max(0, (endTime - ac.currentTime) * 1000) + 30);
  return {
    stop: () => {
      if (finished) return;
      stopNodes();
      finish();
    },
    ended,
  };
}

// ---- The user's own sound files ---------------------------------------------

/** Longest a custom sound may play (a whole song must not take over) */
const CUSTOM_MAX_SECONDS = 5;
const decoded = new Map<string, Promise<AudioBuffer>>();

/** Forget a decoded file (after it was removed or replaced) */
export function forgetCustomSound(fileName: string) {
  decoded.delete(fileName);
}

async function playCustom(fileName: string, volume: number, readFile: (name: string) => Promise<ArrayBuffer>): Promise<Playback> {
  ctx ??= new AudioContext();
  const ac = ctx;
  if (ac.state === "suspended") void ac.resume();
  let buffer = decoded.get(fileName);
  if (!buffer) {
    buffer = readFile(fileName).then((bytes) => ac.decodeAudioData(bytes));
    decoded.set(fileName, buffer);
    buffer.catch(() => decoded.delete(fileName));
  }
  const audio = await buffer;
  const src = ac.createBufferSource();
  src.buffer = audio;
  const gain = ac.createGain();
  const v = Math.max(0, Math.min(1, volume / 100));
  const t0 = ac.currentTime + 0.01;
  const length = Math.min(audio.duration, CUSTOM_MAX_SECONDS);
  gain.gain.setValueAtTime(v, t0);
  if (audio.duration > CUSTOM_MAX_SECONDS) {
    // Fade out at the cap instead of cutting off
    gain.gain.setValueAtTime(v, t0 + length - 0.3);
    gain.gain.linearRampToValueAtTime(0, t0 + length);
  }
  src.connect(gain).connect(ac.destination);
  src.start(t0);
  src.stop(t0 + length + 0.02);
  return playback(ac, t0 + length + 0.02, () => {
    try { src.stop(); } catch { /* already stopped */ }
    gain.disconnect();
  });
}

/**
 * Play any alert sound. A custom file that can't be played (removed, or not
 * decodable) falls back to the default built-in sound, so an alert is never
 * silent by accident.
 */
export async function playAlertSound(
  id: AlertSound,
  volume: number,
  readFile: (name: string) => Promise<ArrayBuffer>,
): Promise<Playback | null> {
  const file = customFileName(id);
  if (!file) return playSound(id as SoundId, volume);
  try {
    return await playCustom(file, volume, readFile);
  } catch (e) {
    console.error(`Alert sound "${file}" can't be played:`, e);
    return playSound(DEFAULT_SOUND, volume);
  }
}

export function playSound(id: SoundId, volume: number): Playback | null {
  const v = Math.max(0, Math.min(100, volume)) / 100;
  if (v <= 0) return null;
  try {
    ctx ??= new AudioContext();
    const ac = ctx;
    if (ac.state === "suspended") void ac.resume();
    const pattern = PATTERNS[id] ?? PATTERNS[DEFAULT_SOUND];
    const t0 = ac.currentTime + 0.02;

    // Master: volume, then an optional echo
    const master = ac.createGain();
    master.gain.value = 0.32 * v;
    master.connect(ac.destination);
    const sources: AudioScheduledSourceNode[] = [];
    const echoNodes: AudioNode[] = [];
    if (pattern.echo) {
      const delay = ac.createDelay(1);
      delay.delayTime.value = 0.13;
      const feedback = ac.createGain();
      feedback.gain.value = 0.32;
      const wet = ac.createGain();
      wet.gain.value = 0.45;
      master.connect(delay);
      delay.connect(feedback).connect(delay);
      delay.connect(wet).connect(ac.destination);
      echoNodes.push(delay, feedback, wet);
    }

    for (const note of pattern.notes) {
      const start = t0 + note.at;
      const end = start + note.dur;
      const peak = Math.max(0.0002, (note.level ?? 1) * VOICE_GAIN[note.voice]);
      const env = ac.createGain();
      // Short attack, then a decay to silence: a plucked, chip-like envelope
      env.gain.setValueAtTime(0.0001, start);
      env.gain.exponentialRampToValueAtTime(peak, start + 0.006);
      env.gain.setValueAtTime(peak, start + Math.min(0.03, note.dur * 0.3));
      env.gain.exponentialRampToValueAtTime(0.0001, end);
      env.connect(master);

      if (note.voice === "noise") {
        const src = ac.createBufferSource();
        src.buffer = noise(ac);
        const hp = ac.createBiquadFilter();
        hp.type = "highpass";
        hp.frequency.value = note.freq;
        src.connect(hp).connect(env);
        src.start(start);
        src.stop(end + 0.02);
        sources.push(src);
        continue;
      }

      const osc = ac.createOscillator();
      if (note.voice === "pulse12") osc.setPeriodicWave(pulseWave(ac, 0.125));
      else if (note.voice === "pulse25") osc.setPeriodicWave(pulseWave(ac, 0.25));
      else osc.type = note.voice;
      osc.frequency.setValueAtTime(note.freq, start);
      if (note.to) osc.frequency.exponentialRampToValueAtTime(note.to, end);
      if (note.vibrato) {
        // 6 Hz vibrato, starting after the attack
        const lfo = ac.createOscillator();
        const depth = ac.createGain();
        lfo.frequency.value = 6;
        depth.gain.setValueAtTime(0, start);
        depth.gain.linearRampToValueAtTime(note.freq * (Math.pow(2, note.vibrato / 12) - 1), start + 0.08);
        lfo.connect(depth).connect(osc.frequency);
        lfo.start(start);
        lfo.stop(end + 0.02);
        sources.push(lfo);
      }
      osc.connect(env);
      osc.start(start);
      osc.stop(end + 0.02);
      sources.push(osc);
    }
    const last = Math.max(...pattern.notes.map((n) => n.at + n.dur));
    // (the echo rings on for about a second)
    return playback(ac, t0 + last + (pattern.echo ? 0.9 : 0.05), () => {
      for (const s of sources) {
        try { s.stop(); } catch { /* already stopped */ }
      }
      master.disconnect();
      for (const n of echoNodes) n.disconnect();
    });
  } catch {
    /* no audio device */
    return null;
  }
}
