# Tessera

A self-hosted music server. Run it, then open `http://127.0.0.1:8765`.

## Run

Install [Rust](https://rustup.rs), then:

```sh
caffeinate -i cargo run --release
```

For "Find duplicates by sound": `brew install chromaprint`.

Data is stored in `target/release/crate.db`. Back it up before updating or running `cargo clean`.

## Accounts and access

Everyone signs in with a username and password. Profiles from earlier versions keep their old name as the username.

- The first profile is the admin. It takes over the Library, playlists, stations, and podcasts from earlier versions.
- Admins manage the Collection, providers, and people (Settings > People). Everyone has their own Library, favourites, playlists, and podcasts.
- Profiles can store name, gender, birthday, email, country, and a note (Settings > Your profile); only you and admins can see them.
- Settings > People can show names on the sign-in screen (off by default).
- Admins can create custom roles with selected capabilities (library, users, analytics, editorial, streaming, security, automation, or integrations). Roles cannot grant permissions the manager does not hold. The original administrator keeps full access.
- Admins can require authenticator-app 2FA from Security. Accounts that have not enrolled are limited to completing setup. Resetting 2FA also signs that account out.
- Keep `crate.db.key` beside the database when migrating if you want saved sign-ins and encrypted TOTP secrets to remain usable.

Per-account limits (Users):
- Library limit counts songs in that person's Library (not storage bytes).
- Simultaneous stream limit applies to authenticated audio delivery. `0` means unlimited.
- Speaker links are unauthenticated expiring links and are not counted in per-user stream limits.
- Upload storage quota is set per account (`0` unlimited); individual uploads are limited to 100 MB. Removing an account removes its uploaded files.

## Library and uploads

- Album tracks follow tagged disc/track numbers; unnumbered tracks come after.
- Users can add private tracks from Library > Your uploads. Uploaded files are only visible/streamable by their owner; the admin-managed Collection remains shared.
- Downloaded tracks are cached in the browser for offline playback. Use a song menu or Download on a track list; Library > Downloads lists/removes offline copies. Cached audio and the app shell are private browser storage, not a server backup.

## Admin tools

- **Server tasks**: scans, podcast refreshes, archive imports, duplicate checks, genre lookups, cancel/retry/history, schedules, health checks, database optimize, and backup validation. Task history is retained across restarts.
- **Music intelligence**: collection summary, missing tags, audio versions by format/quality, and local file/folder availability.
- **Metadata**: search/edit track metadata, update disc/track numbers, batch field changes (up to 500 recordings), clear cached album/artist artwork.
- **Control centre**: live streaming activity, login security events/lockouts, featured curation, recommendation weighting/exclusions, aggregate playlist intelligence.
- **Backups**: automatic backups are off by default. When enabled, they are written with owner-only permissions to `backups/` beside the database with a configurable retention limit.

Streaming activity is approximate (recent heartbeats and process-local delivery counts/bytes since startup). It is not durable listening history, transcoding metrics, or network bandwidth.

## Phone (same Wi-Fi)

```sh
CRATE_PASSWORD='choose-a-long-one' caffeinate -i cargo run --release
```

This allows other devices to connect. On the phone open `http://YOUR-MAC-IP:8765`, sign in, then use the browser menu > Add to Home screen.

This is plain HTTP. Use it only on a trusted network and do not forward the port to the internet.

## Home Assistant

Use the `tessera-home-assistant` add-on repository. Add it under Settings > Apps > Store > Repositories, install Tessera, set a setup code in the Configuration tab, and start it. Use that code when creating the first profile.

Add music with Settings > Music Providers > Add Provider > Folder on this computer (for example `/media/music`). Music must be under `media` or `share` on the Home Assistant machine.

`config.yaml` and `Dockerfile` in this folder are legacy local add-on files; the Dockerfile still works for plain Docker.

## Media

- **Lyrics**: from an `.lrc` file beside the song or embedded tags. Add LRCLIB to look up missing lyrics. Lyrics display can be configured in Settings > Now Playing.
- **Podcast transcripts**: shown when the feed provides one.
- **Artwork**: from the file, or `cover.jpg` / `folder.jpg` beside it.
- **Videos**: `.mp4`, `.m4v`, `.mov`, `.webm` in your folders attach to the matching song when named `Artist - Title` or tagged.
- **Podcasts**: paste an RSS feed URL on Podcasts, or add iTunes podcast search. Shows can be previewed before adding to Library.
- **Radio**: with RadioBrowser added, browse by country/genre or search by name/country code/genre. Stream URLs can be added directly.

## Sources and providers

Settings > Music Providers / Sources:

- **Plex/WebDAV**: files stream through Tessera; tokens/passwords stay on the server (stored unencrypted in `crate.db`).
- **Jellyfin**: sign in with username/password, or leave username empty and use an API key. Sessions are reused for 30 minutes.
- **Subsonic/Navidrome/Gonic**: use a dedicated username/password; URL may include or omit `/rest`. Passwords are sent as salted fingerprints.
- **Bandcamp**: generate Subsonic credentials in Bandcamp Fan Settings. Beta service, 128 kbps MP3 streams; large collections may take time to import.
- Remote sources can be added multiple times (one per account). Duplicate songs across sources are grouped as versions. Settings > Quality controls playback preference; "Prefer" in a song menu overrides it per song.
- Remote servers may only return audio/video content.

## Metadata

Settings > Metadata configures source order for covers, photos, and bios (local files always come first). Changing order refreshes lookups.

- Covers: Cover Art Archive, iTunes artwork, TheAudioDB, Last.fm, Deezer.
- Artist pages: Wikipedia, TheAudioDB, Last.fm descriptions; fanart.tv and TheAudioDB photos.
- MusicBrainz: genre fill-in (Settings > Collection > Missing genres).
- Genius: short song descriptions (token required; no lyrics text).
- fanart.tv and Last.fm require your own API keys.

## Speakers and playback

### Home Assistant / Music Assistant
1. In Home Assistant: your name > Security > Long-lived access tokens > Create token.
2. In Tessera: Settings > Players > Add Player > Home Assistant.
3. Start Tessera with `CRATE_PASSWORD` set.
4. Use the speaker button in the player.

Speakers fetch songs through a private link that expires after 12 hours. If Tessera runs as a Home Assistant add-on, set "Tessera address for speakers" (for example `http://YOUR-HOME-ASSISTANT-IP:8765`).

### DLNA and Chromecast
Admins can add DLNA/UPnP renderers (SSDP) and Chromecast devices (mDNS, or manual IP) in Settings > Players. Discovery only runs after one of these is added. Group playback starts devices together but does not keep them sample-accurate in sync.

### Spotify Soloist
[Spotify Soloist](https://developer.spotify.com/documentation/soloist) can play Spotify on the Tessera host machine (output stays on that machine). Configure it in Sources > Plays on this server. Requires a Spotify developer Soloist API key and a local Soloist binary/address. Soloist builds expire 90 days after build time; Tessera surfaces expiry warnings.

Not included: Spotify browsing/search/library import. Tidal/Qobuz/YouTube Music are not built in.

## Add-ons and integrations

- **Add-ons** (`addons/<name>/` next to the database): admin-enabled programs that can provide tracks, covers, artist photos/bios, or analysis. See `examples/addons/README.md`.
- **Sound analysis**: an analysis add-on can return tempo/key/energy/mood for songs (Settings > Metadata > Analysis).
- **Subsonic scrobbler**: reports plays of Subsonic-sourced songs back to that server.
- **Hue lights sync**: optional Hue bridge pairing; lights follow cover colour from the playing browser.
- **MCP server**: admin-enabled read-only Model Context Protocol endpoint at `/api/mcp` (requires a full-access API token).

## Queue, playlists, and sync

- Song menu supports Play next / Add to queue.
- Current song, queue, and position sync across devices signed in to the same server. The mini-player can move/control playback.
- Handoff/control requires devices to be online and connected to the same server; offline devices keep the last saved position.
- Playlists can be renamed and reordered by drag.
- Collection includes Recently added/Recently played; Home shows recent listening. Pre-existing scans use file date for "added".
- Sleep timer runs in the page; keep the page open.

## Discover and Home

- Discover includes featured cards, recommendations, stations, new albums, charts, and more. Sections/country charts can be customized per device.
- Recommendations and "Made for you" stations are computed locally from your plays/favourites/library/skips/dislikes. No listening data is sent out.
- Home shows pinned items, Up next, Recently played, New for you, and stations (sections configurable). Pin albums/artists/shows/playlists from their page.
- Home/pins/Library order are saved to your profile.

## Backup and restore

Settings > Server can download or restore a backup. Backups do not include music files, but do include profiles; keep them private.

Before restore, the existing database is kept as `crate.db.before-restore`. Saved passwords/tokens/API keys are encrypted with `crate.db.key` (not included in backups). Restoring on another machine requires re-entering secrets or copying the key file.

## Android app

`android/crate.apk` (Android 8+) is a client for an existing Tessera server. It adds lock-screen/notification controls but does not run standalone.

1. Copy the APK to the phone and allow installation from that source.
2. Enter the server address (for example `192.168.1.20`).

No offline downloads yet. Rebuild with `ANDROID_JAR=/path/to/android-34/android.jar android/build.sh`. Keep `android/personal.keystore` private.

## Browser tests

```sh
npx playwright install chromium
npm run test:browser
```

The suite starts Tessera with a clean temporary database. Use `npm run test:browser:headed` or `npm run test:browser:ui` for debugging.

## Development

The frontend lives in `frontend/` and the server embeds the built `web/index.html`.

```sh
cd frontend
deno task build      # writes ../web/index.html
deno task watch
deno task check
deno task typecheck
```

`src/*.ts` files are loaded in filename order and share one global scope. `styles.css` holds styles; `index.template.html` is the page shell.

Server routes run on a blocking pool (SQLite/disk access). Connections, request bodies, and audio streams are async.

After changing server actions, run `deno task openapi` in `frontend/` to refresh `web/openapi.json`.

## API and custom UI

Tessera exposes a versioned API (`/api/v1/docs`), per-app access tokens (Settings > Connected apps), CORS, and a `ui/` folder that can replace the web page. SDKs and a small example UI are in `sdk/`.

## Federation

Federation is off by default. Servers can connect, trade weekly play counts for network charts, and (when allowed by admins) expose/search/stream shared collections across servers. People can opt into discoverable profiles. See [FEDERATION.md](FEDERATION.md).

## Notes

- Internal names remain unchanged for compatibility: `crate.db`, `CRATE_*` settings, `crate` sign-in cookie, Android package id.
- Not built: AirPlay, Sendspin, speaker groups, Genius lyrics text, native Spotify/Apple Music playback inside Tessera's queue, offline phone downloads.
