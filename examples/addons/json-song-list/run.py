#!/usr/bin/env python3
"""Example Tessera add-on: reads a list of songs from a web address.

The address must answer with a JSON list like:
  [{"url": "https://example.com/a.mp3", "title": "A song", "artist": "Someone", "album": "Something"}]
Tessera writes one line of JSON to this program's input and reads one line from its output.
"""
import json, sys, urllib.request

def fetch(address):
    if not address.startswith(("http://", "https://")):
        raise ValueError("Enter an address starting with http")
    with urllib.request.urlopen(address, timeout=20) as r:
        songs = json.loads(r.read(20_000_000))
    if not isinstance(songs, list):
        raise ValueError("The address did not answer with a list")
    return songs

request = json.loads(sys.stdin.readline())
try:
    songs = fetch(request["settings"].get("list", ""))
    if request["method"] == "test":
        print(json.dumps({"ok": True, "result": {"songs": len(songs)}}))
    elif request["method"] == "tracks":
        print(json.dumps({"ok": True, "result": songs}))
    else:
        print(json.dumps({"error": "Unknown request"}))
except Exception as e:
    print(json.dumps({"error": str(e)}))
