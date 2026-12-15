#!/usr/bin/env python3
"""A stand-in analyser that shows the add-on format for sound analysis.
It does NOT listen to the song: it makes up steady-looking numbers from the file name.
Replace the body of analyze() with a real tool such as Essentia or librosa."""
import hashlib, json, os, sys

KEYS = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"]
MOODS = ["Warm", "Bright", "Dark", "Calm", "Tense", "Playful"]

def analyze(params):
    path = params.get("path", "")
    if not os.path.isfile(path):
        raise RuntimeError("File not found")
    h = hashlib.sha1(os.path.basename(path).encode()).digest()
    return {
        "tempo": 70 + h[0] % 90,
        "key": KEYS[h[1] % 12] + (" minor" if h[2] % 2 else " major"),
        "energy": (h[3] % 100) / 100,
        "mood": MOODS[h[4] % len(MOODS)],
    }

def main():
    request = json.loads(sys.stdin.readline())
    method = request.get("method")
    try:
        if method == "test":
            result = {"message": "Ready"}
        elif method == "analyze":
            result = analyze(request.get("params", {}))
        else:
            raise RuntimeError("Unknown method")
        print(json.dumps({"ok": True, "result": result}))
    except Exception as e:
        print(json.dumps({"error": str(e)}))

main()
