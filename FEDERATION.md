# Tessera federation, protocol 1

Status: steps one to four. Servers have an identity, peer with each other, trade weekly play counts to make network charts (global, regional, community, genre and rising), and can show and stream their shared collections to each other when their admins allow it. People can opt in to a profile that connected servers can find and follow. No listening history crosses between servers. Later steps (discovery, shared playlists) will be added as new capabilities listed in `/federation/v1/info`, without changing what is described here.

Federation is off by default. An admin turns it on in Settings, Federation, sets the server's public address, and then connects to other servers.

## Identity

Each server makes an Ed25519 key pair the first time federation is used. The private key stays in the server's database, encrypted with the same key as the other stored secrets.

* `public_key`: the 32-byte public key, base64url without padding.
* `node_id`: the first 16 hex characters of the SHA-256 of the public key bytes. An id can't be claimed for someone else's key.
* Fingerprint: the first 32 hex characters of that hash, in groups of four. It is shown in Settings so two admins can compare it by voice before accepting each other.

## Public description

`GET /federation/v1/info` (404 while federation is off):

```json
{ "software": "tessera", "version": "0.1.0", "protocol": 1, "node_id": "5472c0989f9043c4",
  "public_key": "…", "name": "Node A", "description": "…", "capabilities": [], "created": 1765600000,
  "signature": "…" }
```

`signature` signs the text `tessera-node-v1\n<node_id>\n<public_key>\n<name>`. A reader checks that `node_id` matches the key and that the signature verifies.

## Signed requests

Calls between servers are `POST /federation/v1/<call>` with a JSON body and three headers:

* `X-Tessera-Node`: the sender's node id.
* `X-Tessera-Date`: Unix seconds. Requests more than 5 minutes off are refused.
* `X-Tessera-Signature`: base64url Ed25519 signature of
  `tessera-v1\nPOST\n<path>\n<date>\n<sha256 hex of the body>\n<receiver node id>`.

The receiver's id is inside the signed text, so a request can't be replayed to a different server.

| Call | Meaning | Answer |
| --- | --- | --- |
| `request` | "Please trust me." Body: `{ "url": "<sender's public address>", "info": <sender's info> }` | `{ "status": "pending" }`, or `"trusted"` if the receiver had already asked the sender |
| `accepted` | "I accepted your request." | `{ "status": "trusted" }` |
| `ping` | "How do you see me?" | `{ "status": "trusted" or "pending" }` |
| `removed` | "I removed you." | `{}` |

Status codes: 401 bad signature or clock, 403 blocked or key mismatch, 404 unknown server or federation off, 429 too many waiting requests.

## Trust

* An address typed by an admin is fetched, and its description is checked, before anything is stored.
* An incoming `request` is stored as "waiting" without Tessera contacting the sender. When an admin accepts, Tessera fetches the sender's `/federation/v1/info` at the address it gave, and accepts only if the key and id match the ones that signed the request.
* If both admins ask each other, they become connected without a second step.
* Blocking a server makes every call from it fail. At most 50 requests can wait, and 200 servers can be listed.

## Network charts (`charts-v1`)

Listeners opt in, each on their own account (Charts, Network, Include my plays). Opting in is off by default.

**Weeks.** A week runs Monday 00:00 UTC to the next Monday. A report covers one week. Servers keep this week's and last week's.

**Song identity.** `isrc:<12 characters>` when the song has an ISRC, otherwise `t:<artist>|<title>` where both are lower-cased, keep letters and digits only, drop anything in brackets, and the artist stops at the first "feat", "ft.", "&", "x", "with", comma or semicolon. Songs that one server tags with an ISRC and another doesn't will not be merged yet.

**Report.** `POST /federation/v1/charts` with `{ "start": <Monday, Unix seconds> }`, signed as above, from a connected server only. The answer is:

```json
{ "node_id": "…", "start": 1797033600, "tracks": [ { "id": "t:ana|sunsong", "title": "Sun Song", "artist": "Ana", "plays": 7, "listeners": 2 } ] }
```

* A listener counts at most 5 plays of one song per week.
* A song is left out unless at least `fed_min_listeners` (default 2) opted-in listeners played it.
* At most 500 songs, highest plays first.

**Checks on a received report.** The node id and week must match what was asked for. A song is dropped when its plays exceed 5 times its listeners, when it has no listeners, when its id repeats, or when the text is too long. A server whose report is refused shows an error in the list.

**Ranking.** Every server adds up the reports it has, its own included, the same way:

1. A server counts at most 1,000 plays of one song.
2. Network plays = the sum of those counts. Order by network plays, then network listeners, then the song id.
3. A song's title and artist come from the server that counted the most plays of it, the lower node id on a tie.

Servers that hold the same reports compute the same chart. Reports are fetched about every 30 minutes, and an admin can refresh at any time, so charts can differ briefly between servers.

**Privacy.** Only song counts leave a server: never names, accounts, or times of play. With a minimum of 1 listener, a song's count can be one person's plays, so keep it at 2 or more for any group where people know each other.

**Scopes.** A chart can use all reports (`global`), only this server (`node`), the servers that report the same `region` (`region:<name>`), or a community an admin made (`group:<id>`: a named list of connected servers, with or without this one). Regions and communities are chosen locally, so two servers can group the same peers differently. A genre filter narrows any scope by the song's genre (taken from the server that counted the most plays, or the first by name if that one has none). **Rising** ranks songs by their plays this week minus the week before, in the same scope.

## Discovery (`catalog-v1`)

Off until an admin turns on "Share my collection" in Settings, Federation. Only the shared Collection is visible: never a member's uploads or personal library.

`POST /federation/v1/catalog`, signed, from a connected server. `kind` is one of:

| kind | body | answer |
| --- | --- | --- |
| `artists` | `q` | `results: [{ name, albums, tracks }]` |
| `albums` | `q` | `results: [{ album, artist, tracks, year, genre }]` |
| `album` | `album`, `artist` | `tracks: [{ id, title, artist, track, disc, seconds }]` |
| `playlists` | `q` | `results: [{ id, name, description, tracks, updated }]` (public playlists only) |
| `playlist` | `id` | `tracks: [{ id, title, artist, album }]` |

`id` is a file id and is `null` unless streaming is allowed for that file. Search text is matched literally (wildcards are escaped) and answers hold at most 40 results.

`GET /federation/v1/audio/<id>`, signed (the signature covers the method, path, date and an empty body), from a connected server, answers like `/audio/<id>` with Range support. It needs "Allow streaming", the file must be in the shared Collection and on that server's own disk. A listener on another server plays it through their own server (`/fedaudio/<node id>/<file id>`), which relays the bytes, so listeners never need an account on the other server and their address is not shared with it.

## People (`social-v1`)

A person is `name@host`, where host is their server's public address. Profiles are **off until the person turns theirs on** (Social, Your profile), and are visible only to connected servers. Follows are one-way: the other person sees them on their Social page and doesn't have to answer.

`POST /federation/v1/social`, signed, from a connected server. `kind` is one of:

| kind | body | answer |
| --- | --- | --- |
| `profile` | `user` | `{ name, bio, followers, playlists: [{ id, name, description, tracks, updated }] }` (public playlists the person owns, not smart playlists) |
| `playlist` | `user`, `id` | `{ name, tracks: [{ id, title, artist, album, isrc }] }`, `id` is a file id and `null` unless streaming is allowed |
| `follow` / `unfollow` | `user`, `from` (the follower's name; the server is the signer) | `{}` |

A person who hasn't turned on their profile answers 404 for every kind, the same as a person who doesn't exist. A followed playlist is a live view: it is fetched each time it is opened. "Copy to my playlists" makes a playlist of the viewer's own from the songs their server already has (matched as in the charts), and says how many of the songs it found. Removing an account removes its follows and followers.

## Not yet

A signature shows which server sent a request. It doesn't show that anything that server reports is true. The chart rules above (caps, minimum listeners, consistency checks) limit what a dishonest server can do, but can't remove it. Sending a playlist to a person, notifications of new follows or playlists, and moving an account between servers come later.

## Where it shows up in the app

Nothing sits behind a separate screen. Network charts are on **Charts** (Network or Apple Music), the people you follow and your own profile are on **Social**, and Home can show "Top on the network" and "From people you follow". Songs on connected servers appear in **Search** (All music) next to the server's name, and an album page says "Also on <server>" when a connected server has it. Remote songs join the normal queue, so skip, play next and crossfade work. They are never counted as plays, favourites or library items on your server.

The catalog call also accepts `kind: "tracks"` (title or artist contains the term, at least two characters, only from the shared Collection; `id` is null when streaming is off).

## Running across real machines

- **Public address.** Set this server's public address in Settings, Federation (for example `https://music.example.org`). A reverse proxy in front of Tessera works: server-to-server calls under `/federation/v1/` are signed and carry no cookies, so they are accepted even when the proxy passes its own host name. The rest of the app still only answers on `127.0.0.1` or `localhost` unless LAN mode is on.
- **Clocks.** Signed calls are refused when the two clocks differ by more than five minutes. The error now says how far apart they are and which one is ahead, so the fix is clear: set both servers to automatic time.
- **Lyrics.** The catalog call accepts `kind: "lyrics"` with a shared file id. It returns only lyrics stored with that file (embedded tags or a `.lrc` next to it) and never looks anything up on the internet.

## Keeping songs from other servers

The heart on a song from a connected server saves it to **Library, From other servers**. The list is kept with your profile, so every device sees it, and a song stays playable while that server is connected and still sharing it. "Download for offline" keeps a copy in the same browser store as your other downloads, and an offline copy plays without the other server being reachable. Plays of remote songs are announced to webhooks and your scrobbling services (`scrobble_remote`), but they never create a play history row here.

## Playlists with songs from other servers

A playlist can hold songs from connected servers next to your own. Each such entry stores the song's title, artist, album, server name and its relay address (`/fedaudio/<node>/<file>`), never the audio. If that server is later disconnected the entry stays and greys out, and it plays again when the server is back. Smart playlists fill themselves from your own music, so they never hold remote entries. Only your own songs are counted or shown when someone on another server opens a public playlist.
