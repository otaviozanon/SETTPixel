"""Writes the three timer chimes in res/sounds (16-bit mono PCM WAV).

Run: python scripts/make-sounds.py
"""

import math
import os
import struct
import wave

RATE = 22050
OUT = os.path.join(os.path.dirname(__file__), "..", "res", "sounds")

# Each preset: total seconds, partials (ratio, gain, decay tau), notes
# (frequency Hz, start s, gain, decay tau).
PRESETS = {
    "soft": (
        1.35,
        [(1.0, 1.0, 0.34), (2.0, 0.30, 0.22), (3.0, 0.10, 0.15), (4.2, 0.04, 0.10)],
        [(659.25, 0.00, 0.8, 0.36), (987.77, 0.15, 0.7, 0.40)],
    ),
    "reminder": (
        1.55,
        [(1.0, 1.0, 0.42), (2.76, 0.32, 0.28), (5.40, 0.12, 0.18), (8.93, 0.04, 0.10)],
        [(523.25, 0.00, 0.8, 0.38), (659.25, 0.13, 0.8, 0.40), (783.99, 0.26, 0.9, 0.45)],
    ),
    "chimes": (
        1.70,
        [(1.0, 1.0, 0.50), (2.0, 0.24, 0.34), (2.76, 0.22, 0.26), (5.40, 0.08, 0.16)],
        [(783.99, 0.00, 0.6, 0.42), (1046.50, 0.11, 0.7, 0.46), (1318.51, 0.22, 0.8, 0.50), (1567.98, 0.33, 0.9, 0.55)],
    ),
}


def render(total, partials, notes):
    n = int(RATE * total)
    buf = [0.0] * n
    for freq, start, gain, decay in notes:
        at = int(RATE * start)
        for i in range(at, n):
            t = (i - at) / RATE
            attack = min(1.0, t / 0.004)
            value = 0.0
            for ratio, amp, tau in partials:
                f = freq * ratio
                if f >= RATE / 2:
                    continue
                value += amp * math.exp(-t / tau) * math.sin(2 * math.pi * f * t)
            buf[i] += value * gain * attack
    # A short airy tail: two quiet echoes, like a small room.
    dry = buf[:]
    for delay, gain in ((0.11, 0.16), (0.23, 0.07)):
        shift = int(RATE * delay)
        for i in range(shift, n):
            buf[i] += dry[i - shift] * gain
    peak = max(abs(v) for v in buf) or 1.0
    scale = 0.82 / peak
    fade = int(RATE * 0.035)
    for i in range(n - fade, n):
        buf[i] *= max(0.0, (n - i) / fade)
    return [int(max(-1.0, min(1.0, v * scale)) * 32767) for v in buf]


def main():
    os.makedirs(OUT, exist_ok=True)
    for name, (total, partials, notes) in PRESETS.items():
        pcm = render(total, partials, notes)
        path = os.path.join(OUT, name + ".wav")
        with wave.open(path, "wb") as w:
            w.setnchannels(1)
            w.setsampwidth(2)
            w.setframerate(RATE)
            w.writeframes(struct.pack("<%dh" % len(pcm), *pcm))
        print(name, len(pcm), "samples", os.path.getsize(path), "bytes")


if __name__ == "__main__":
    main()
