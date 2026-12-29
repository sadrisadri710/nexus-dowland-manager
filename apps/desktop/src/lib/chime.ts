/** Kısa, yumuşak "indirme bitti" sesi: iki sinüs notası (Mi5 → La5), ~0,45 sn, düşük ses. */
let ctx: AudioContext | null = null;
let last = 0;

export function playChime() {
  const now = Date.now();
  if (now - last < 3000) return; // arka arkaya biten indirmelerde üst üste çalmasın
  last = now;
  try {
    ctx ??= new AudioContext();
    if (ctx.state === "suspended") void ctx.resume();
    const t0 = ctx.currentTime + 0.02;
    for (const [freq, at] of [[659.25, 0], [880, 0.12]] as const) {
      const o = ctx.createOscillator();
      const g = ctx.createGain();
      o.type = "sine";
      o.frequency.value = freq;
      g.gain.setValueAtTime(0, t0 + at);
      g.gain.linearRampToValueAtTime(0.12, t0 + at + 0.012);
      g.gain.exponentialRampToValueAtTime(0.0001, t0 + at + 0.4);
      o.connect(g).connect(ctx.destination);
      o.start(t0 + at);
      o.stop(t0 + at + 0.45);
    }
  } catch { /* ses aygıtı yoksa sessiz geç */ }
}
