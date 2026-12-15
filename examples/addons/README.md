# Writing a Tessera add-on

An add-on is a folder inside the `addons` folder next to Tessera's database. Open Sources > Add-ons and choose
"Open add-ons folder" to see where. The folder name is the add-on's id: lower-case letters, numbers, `-` and `_`.

    addons/my-service/
      manifest.json
      run.py            (any program Tessera can start; it must be inside this folder)

`manifest.json`:

    {
      "name": "My service",
      "version": "1.0",
      "author": "You",
      "run": "run.py",
      "args": [],
      "provides": ["songs", "cover", "photo", "bio", "analysis"],
      "settings": [
        { "key": "token", "label": "Access token", "secret": true },
        { "key": "region", "label": "Region", "required": false }
      ]
    }

Tessera starts the program once per request, writes one line of JSON to its input and reads one line from its output.
The program gets only the settings above, never the database, and runs with an empty environment apart from PATH.

`provides` says what the add-on can do; leave it out and it means `["songs"]`.

Request: `{"method": "test" | "tracks" | "cover" | "photo" | "bio" | "analyze", "params": {...}, "settings": {"token": "..."}}`

* `test` is sent when an admin turns the add-on on. Answer `{"ok": true, "result": {}}`, or `{"error": "What went wrong"}`.
* `tracks` is sent on every library scan. Answer `{"ok": true, "result": [ ...songs ]}`. A song needs `url` (http or https,
  playable audio) and `title`. It may also have `artist`, `album`, `genre`, `duration` (seconds), `format`, `lossless`,
  `bits`, `rate`, `bitrate`, `track_number`, `disc_number`, `isrc`. Songs that match songs from other sources become
  versions of the same song.

* `cover` (params `artist`, `album`) and `photo` (params `artist`) answer `{"ok": true, "result": {"url": "https://..."}}`.
  `bio` (params `artist`) answers `{"ok": true, "result": {"text": "..."}}`. Answer `{"ok": true, "result": {}}` for "nothing found".
  These add-ons join the Metadata sources order under Settings, and an admin can move them up or down.

Limits: 30 seconds for `test`, 5 minutes for `tracks`, 32 MB of output. Searching and radio are not part of this yet. Only admins can turn add-ons on, and nothing runs before that.
See `json-song-list` for a complete example.
* `analyze` (params `path`, `title`, `artist`) answers `{"ok": true, "result": {"tempo": 124, "key": "A minor", "energy": 0.8, "mood": "Warm"}}`. Needs `"analysis"` in `provides`. It may take up to two minutes per song. See `demo-analyser`.
