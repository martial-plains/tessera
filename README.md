# Tessera

## Mac
Install Rust (https://rustup.rs), then run `caffeinate -i cargo run --release` here.
For "Find duplicates by sound": `brew install chromaprint`.
Your data is in `target/release/crate.db`. Back it up before updating or `cargo clean`.

## Profiles
Everyone signs in with a username and password. Profiles from earlier versions use their old
name as the username. Under Settings > Your profile you can add your name, gender, birthday,
email, country and a note; only you and admins can see them. Settings > People can show names
to pick from on the sign-in screen (off by default).
The first profile you create is the admin. It takes over the Library, playlists, stations and
podcasts from earlier versions. Admins manage the Collection, providers and people
(Settings > People). Everyone has their own Library, favourites, playlists and podcasts.
Administrators can create custom roles from the Users dashboard and assign them to accounts.
Roles grant only selected capabilities (library, users, analytics, editorial, streaming, security,
automation or integrations); they cannot grant permissions their manager does not hold. The
original administrator remains a full-access account.
Album tracks follow their tagged disc and track numbers; tracks without numbering follow afterward.
Admins can run and review background work under Server tasks, including scans, podcast refreshes,
archive imports, duplicate checks and genre lookups. Recent task history is retained across restarts;
automatic music and podcast refresh schedules are configured there too. Admins can cancel running
work, retry past runs, clear finished history, inspect server/database health, optimize the database
and validate a backup without restoring it. Automatic backups are off by default; when enabled,
they are written with owner-only permissions to a `backups` folder beside the database, with a
configurable retention limit.
The admin-only Music intelligence page summarizes the collection, reports missing tags, groups
audio versions by format and quality, and checks local file and folder availability.
Administrators can search and edit track metadata, update disc/track numbers, apply safe batch
field changes to up to 500 recordings, and clear cached album or artist artwork for refresh.
The admin control centre also includes live streaming activity, login security events and lockouts,
featured curation controls, recommendation weighting and exclusions, and aggregate playlist
intelligence. These areas use aggregate or administrative data only and keep changing controls
server-authorized.
Admins can require authenticator-app two-factor sign-in from Security; accounts that have not
enrolled are limited to completing setup. If someone loses their authenticator, an admin can reset
their 2FA, which also signs out that account. Keep `crate.db.key` beside the database when migrating
if you want saved sign-ins and encrypted TOTP secrets to remain usable.
Per-account limits are available under Users: the library limit counts songs in that person's
Library (not storage bytes), and the simultaneous stream limit applies to authenticated audio
delivery through Tessera. A limit of 0 is unlimited. Speaker links are unauthenticated expiring
links, so speaker playback is not included in the per-user stream counter.
Users can add private tracks from Library > Your uploads. Uploaded files are only listed and
streamable by their owner; the existing admin-managed Collection remains shared. Admins can set
each account's upload storage quota under Users (0 is unlimited); individual uploads are limited
to 100 MB. Removing an account removes its uploaded files as well.
Downloaded tracks are cached in the browser and may be played while the Tessera server is unavailable.
Use a song menu or the Download action on a track list to cache it; Library > Downloads lists and
removes offline copies. Cached audio and the app shell are private browser storage and are not a
replacement for server-side backups.

Streaming activity is approximate: player activity comes from recent heartbeats, and delivery
counts/bytes are process-local response estimates since startup. They are not durable listening
sessions, transcoding metrics, or network-interface bandwidth totals. Tessera currently manages
built-in integrations only; it does not execute installable third-party plugins.

## Release checklist
- [ ] Create a database backup and verify it in Server tasks before upgrading.
- [ ] Run a music scan and confirm new, modified and deleted files behave as expected.
- [ ] Verify desktop and phone layouts for Library, Settings and the admin navigation.
- [ ] Sign in as a member and confirm they cannot open admin APIs or pages.
- [ ] Test session revocation, password reset and failed-login lockout.
- [ ] Test authenticator enrollment/required setup, personal library quotas and stream limits.
- [ ] Play local, remote and podcast media and confirm live delivery/failure reporting.
- [ ] Confirm automatic backup schedules and retention keep private local copies.
- [ ] Run `cargo test --quiet` and the embedded JavaScript syntax check after changes.

## Browser automation
Install Chromium once with `npx playwright install chromium`, then run:

```sh
npm run test:browser
```

The suite starts Tessera with a clean temporary database and covers setup/login, desktop and mobile
navigation, mocked podcast search/preview/play-before-subscribe, admin navigation, and signed-in
member and signed-out API rejection. Podcast search is mocked to avoid external network dependencies.
Use
`npm run test:browser:headed` for a visible browser or `npm run test:browser:ui` for Playwright UI mode.

## Phone (same Wi-Fi)
    CRATE_PASSWORD='choose-a-long-one' caffeinate -i cargo run --release
This lets other devices connect. On the phone open `http://YOUR-MAC-IP:8765`, sign in with your
profile, then use the browser menu > Add to Home screen. This is plain HTTP: use it only on a network you trust, and never
forward the port to the internet. Haptic scrubbing works on Android (Chrome), not on iPhone.

## Home Assistant (OS or Supervised)
The add-on has its own repository, `tessera-home-assistant`. Add it under Settings > Apps (Add-ons on older
versions) > Store > Repositories, then install Tessera, set a setup code in its Configuration tab and start it.
That code is what you type once when creating the first profile. Then, in Settings > Music Providers > Add Provider >
Folder on this computer, add a path such as `/media/music`. Music must be on the Home Assistant machine under media or share.
The `config.yaml` and `Dockerfile` in this folder are the old local add-on and are no longer needed for Home Assistant.
The Dockerfile still works if you want to run Tessera in plain Docker.

## Lyrics, transcripts, artwork
Lyrics come from an `.lrc` file beside the song or the file's tags. Add LRCLIB under metadata
providers to look up the rest online. Customise the lyrics size, Liquid Glass style, alignment,
blur and animation in Settings > Now Playing. Podcast transcripts show when the feed provides one.
Artwork comes from the file, or `cover.jpg` / `folder.jpg` beside it.

## Videos and podcasts
Music videos (.mp4 .m4v .mov .webm) in your folders attach to the matching song when named
"Artist - Title" or tagged. Podcasts: paste the RSS feed link on the Podcasts page, or add the iTunes podcast search provider to search by name.

The Podcasts page has Continue listening, your shows, video episodes and, with iTunes podcast
search added, top shows by country, topics and search. Open a show to preview and play its episodes
before adding it to your Library; use Add to Library when you want to subscribe. Your shows are
also under Library > Shows. Artwork loads from each show's own web address.

## Radio
With RadioBrowser added, Radio has cards for browsing stations by country and genre, and stations
show as cards with their logos where they have one. Logos load from each station's own web address.
Radio tab: search by name, country code or genre (Radio Browser directory), or add a stream link.

## Providers (Settings, admins)
- Plex and WebDAV: Settings > Music Providers > Add Provider, then fill in the form. Files stream through
  Tessera, so the token or password stays on the server (it is stored unencrypted in crate.db).
  A Plex token: https://support.plex.tv/articles/204059436
- TuneIn, Sveriges Radio and ambient sounds appear on the Radio page.
- Covers: Cover Art Archive, iTunes artwork, TheAudioDB, Last.fm. Missing covers are fetched in
  the background and show the next time the screen is drawn. Music files are never changed.
- Artist pages: Wikipedia, TheAudioDB, Last.fm descriptions; fanart.tv and TheAudioDB photos.
- MusicBrainz: Settings > Collection > Missing genres > Fill in.
- fanart.tv and Last.fm need a free API key from your own account.

## Speakers (Home Assistant and Music Assistant)
1. In Home Assistant: your name > Security > Long-lived access tokens > Create token.
2. In Tessera: Settings > Players > Add Player > Home Assistant, then fill in the form.
3. Start Tessera with CRATE_PASSWORD set, so speakers can reach it (allow it if macOS asks).
4. In the player, press the speaker button and pick one.
Anyone with a Tessera profile can use the speakers. The token is stored unencrypted in crate.db.
Speakers fetch each song through a private link that expires after 12 hours.
If Tessera runs as a Home Assistant add-on, fill in "Tessera address for speakers",
such as http://YOUR-HOME-ASSISTANT-IP:8765.

### DLNA and Chromecast speakers

Besides Home Assistant, Tessera can play straight to speakers and TVs on your network. An admin adds them in **Settings > Players > Add Player**:

* **DLNA** finds UPnP/DLNA media renderers (many TVs, receivers and network speakers) with SSDP.
* **Chromecast** finds Google Cast devices with mDNS. If one is on another subnet and cannot be found, type its address in the Chromecast form (several can be separated by commas).

Nothing looks for speakers on your network until one of these is added. Speakers fetch the song from a private, expiring link, so Tessera must be reachable from them: start it with `CRATE_PASSWORD` set, as for Home Assistant. In **Play on**, switch on one speaker, or several to play on a group; they start together but are not kept in sync to the exact moment.

AirPlay, Sendspin and a universal player are not built in; add those speakers to Music Assistant and they appear through Home Assistant.

### Sound analysis (tempo, key, energy, mood)

Tessera does not analyse audio itself. An add-on that lists `"analysis"` in `provides` is given each song file's path, and answers with `{"tempo": 124, "key": "A minor", "energy": 0.8, "mood": "Warm"}` (any part may be left out; energy may also be "low", "medium" or "high"). The answers show in a song's menu under **Sound**. Run it, and choose whether new songs are analysed automatically, in **Settings > Metadata > Analysis**. `examples/addons/demo-analyser` shows the format; it only makes up numbers, so replace it with a real tool such as Essentia or librosa.

### Plugins (from Music Assistant's list)

Music Assistant calls its optional extras plugins. Tessera already covers several of them in its own way: Last.fm and ListenBrainz scrobbling, Party, smart playlists and Discover recommendations. These are new:

* **Subsonic scrobbler** (Settings > Scrobbling): tells a Subsonic, Navidrome or Gonic server that you played a song that came from it. Songs from anywhere else are not reported.
* **Hue lights sync** (Settings > Players > Lights): pair with a Hue bridge, pick the lights, and they take the colour of the cover that is playing. The colour is worked out in the browser that is playing, so it follows whoever is listening. Pairing and the key stay on the server; the key is stored sealed and never sent back to the page.
* **MCP server** (Settings > Connected apps, admins): lets an AI assistant search songs, read a song's details and read recent plays through the Model Context Protocol at `/api/mcp`. It needs a full-access API token, is off until an admin turns it on, and cannot change anything.

Not built, and why: the receiver plugins (AirPlay, Spotify Connect, Plex Connect, VBAN, AriaCast, Yandex Connect) make Music Assistant's own players appear in other apps; Tessera plays in browsers and on speakers, so there is nothing for them to attach to. AI Radio, OpenAI text-to-speech and the OpenAI-compatible provider need an AI service and a design for AI hosts, and Music Quiz and the MilkDrop visualiser are whole new screens; none of these is built yet. Sonic similarity, Yandex Smart Home and Profiler do not fit. Anything else can be written as an add-on.

## Inside the Home Assistant app

With the Home Assistant add-on, Tessera has its own item in the Home Assistant sidebar and opens inside the Home Assistant app on a phone, the way Music Assistant does, with no browser. This uses Home Assistant's "ingress": the add-on tells Tessera it is trusted by setting `CRATE_INGRESS` to the address Home Assistant connects from (`172.30.32.2`), and only requests from that address are believed. Tessera works the same on its own port too. Offline downloads need that direct address, because the app's built-in view can't keep a service worker.

## The icon

`web/icons/icon.svg` is an Inkscape SVG (layers: Background, Mosaic, Note). The PNG sizes, the Android launcher icon and the add-on icon are exported from it. The tiles spell an eighth note, with one tile loose from the mosaic.

## Network shares (SMB)

Settings, Music Providers, Add: pick **Network share**. Type the server (`nas.local` or an address), the share name (`Music`), an optional folder inside it, and a user name and password. You can also paste `\\nas\Music\Rock` into the server box and Tessera splits it up. Tessera reads the share with a built-in SMB 2/3 client and never writes to it. Passwords are stored sealed, like every other source's.

Tested against Samba 4.19 (SMB 3) with a read-only share. Servers that only offer SMB 1 are not supported, which is how Windows and every current NAS ship anyway. Guest access works when the user name is left empty.

## Connecting Jellyfin and Plex

- **Jellyfin.** Type the address however you have it (`192.168.1.10:8096`, a pasted web link, https). Tessera finds the server, follows a move to https, and says what went wrong: nothing listening, not Jellyfin, or the password was refused. "Find Jellyfin" looks for servers on your network, and "Use a code" signs in with Quick Connect (Jellyfin dashboard, General, Quick Connect must be on).
- **Plex.** "Sign in with Plex" opens plex.tv, you approve Tessera, and you pick a server. No token to copy. The token stays on the Tessera server.

## Sources page (admins)

Add-ons (Sources > Add-ons): small programs in `addons/<name>/` next to the database that bring songs in from another service.
See `examples/addons/README.md` for the format and `examples/addons/json-song-list` for a working one. Only admins can turn
them on, nothing runs before that, and an add-on only receives the settings its manifest asks for. They can add songs, covers, artist photos and bios.

Sources, in the sidebar's Administration list (or Settings > Music Providers > Open Sources), shows everything music comes
from in one place, grouped by how it plays: in Tessera, or on this server.
- **Jellyfin**: Add source > Jellyfin. Sign in with a user name and password, or leave the user name empty and paste an API key
  (Jellyfin dashboard > API Keys). With a password, Tessera keeps one Jellyfin session for half an hour and reuses it for every song.
- **Navidrome, Gonic or any Subsonic server**: Add source > Navidrome or Subsonic, with a user name and password made for Tessera.
  The address may be given with or without `/rest`. Tessera sends only a salted fingerprint of the password.
- Both read the whole library into the Collection, stream through Tessera, and can be added more than once (one per account).
  A song that exists on several sources is one song with several versions. Settings > Quality picks which one plays:
  best quality, best quality with your own files first, or save data. "Prefer" in a song's menu overrides it for that song.
- A server can only hand back audio or video: any other type it claims is served as plain bytes, never as a web page.

### Spotify on this server (Spotify Soloist)
Spotify's own headless player, [Spotify Soloist](https://developer.spotify.com/documentation/soloist), plays Spotify on
the computer running Tessera. It plays through that computer's speakers and never gives the audio to Tessera, so it does
not join the queue, crossfade or listening parties. Tessera starts it, shows what it is playing and controls it.
1. Spotify for Developers > Spotify Soloist API Key (needs Premium once), and download Soloist for this computer.
   Spotify does not allow redistributing it, so Tessera cannot bundle it.
2. Sources > Plays on this server > Set up Spotify. Give the path to the program, the key and a speaker name.
   Or leave the path empty and give the address of a Soloist you started yourself (127.0.0.1:9090).
3. Start Soloist, then choose that speaker once in the Spotify app on your phone.
- Builds stop working 90 days after they are made. Tessera shows an "Update by" date (counted from when the file was put
  here, so it is an estimate), tells every admin in their notifications when a week is left or it has expired, and says so
  when Soloist exits as expired. A Soloist left running when Tessera restarts is picked up again, not started twice.
- Anyone who may use speakers gets Spotify on this server in the player's "Play on" list: play and pause, skip, shuffle, volume,
  and "Play on server" with a pasted Spotify link. An admin can attach a Spotify link to a song, and it then shows under
  "Also plays from" in the song's menu.
- Soloist's WebSocket has no sign-in of its own, so Tessera only talks to one on this computer or your home network.
  The key is passed to Soloist on the command line, as Soloist requires, and is stored with the other provider keys.
- Not included: browsing or searching Spotify, or Spotify's own library. Soloist only plays what it is told to play.
- Tidal, Qobuz and YouTube Music are not built in: they need unofficial access that breaks and may not be allowed by their terms.

## Bandcamp
bandcamp.com > Fan Settings > Subsonic: generate a user name and password. In Tessera: Settings > Music Providers >
Add Provider > Bandcamp. Bandcamp's service is a beta
and streams 128 kbps MP3. Large collections take a while to read.

## Queue, playlists and sleep timer
- A song's ••• menu has Play next and Add to queue. Your current song, queue and position sync across devices signed in to the same Tessera server. The mini-player shows playback on another device; use its speaker button to move playback here, or control the active device from the mini-player.
- Devices need to be online and connected to the same Tessera server to hand off or control playback. When a device is offline, its last saved song and position are available to resume.
- Open a playlist to rename it or drag songs into a new order.
- The Collection has Recently added and Recently played; Home shows what you played lately. For songs scanned before this version, "added" is the file's date, and "played" starts filling from now.
- The moon button on Now Playing is the sleep timer. It runs in the page, so keep the page open; a phone that suspends the page may pause late.

## Backup and saved sign-ins (admins)
- Settings > Server downloads a backup or restores one. It does not include your music files. It does include everyone's profiles, so keep it private.
- Before a restore, the old database is kept beside it as `crate.db.before-restore`.
- Saved passwords, tokens and API keys are encrypted. The key is the `crate.db.key` file beside the database and is not part of a backup. Restoring on another computer keeps everything else, but you enter those sign-ins again (or copy the key file across first).
- This protects a copy of the database. It does not protect against someone who can read the whole folder.

## Android app
The Android app (Android 8 or later, built with `android/build.sh`) shows your Tessera server and adds lock-screen and
notification controls. It does not work on its own: Tessera must be running on your Mac or Home
Assistant, with other devices allowed (see Phone above).
1. Build the app, copy the APK to the phone, open it, and allow installing from that source.
2. Enter the server's address, such as `192.168.1.20`.
No offline downloads yet. To change server: Settings > Your profile.
Rebuild with `ANDROID_JAR=/path/to/android-34/android.jar android/build.sh`.
The build creates `android/personal.keystore` to sign the app the first time. Keep it private; it is not stored in the repository.

## Discover and your stations
- Discover has featured cards, recommendations, stations, new albums, top charts and more.
  Edit chooses the sections and their order, and adds top charts for other countries. The
  choice is saved on that device. Charts are Apple Music's most played and need the internet.
- Recommendations and the "Made for you" stations on Radio come from your own plays, favourites,
  Library, early skips and dislikes, and only use music in your Collection. This is worked out on
  your server; nothing about your listening is sent anywhere. Lists change day to day.
- A station plays up to 200 songs. A song's ••• menu can start a station from it.

## Home and your Library
- Home is the start page: pinned items, Up next, Recently played, New for you and your stations.
  Customise turns sections on or off and reorders them. Recommended for you, Top charts and
  Recently added are there too, switched off.
- Pin an album, artist, show or playlist with "Pin to Home" on its page.
- Your Library is a section of the side menu (on a phone, a list on Home), with music and
  podcasts together. Edit chooses what is in it.
- On a phone, editing happens in the page itself; on a computer it opens a popup.
- Reorder by dragging the ≡ handle (mouse or finger), or focus it and use the arrow keys. This works
  for Home, pins, Library, Discover and playlists.
- Home, pins and Library order are saved with your profile, so every device matches.
- Charts are reached from the Charts button on Discover. Music videos is an optional Library item.

## Not built
Direct AirPlay, Chromecast, DLNA, Sendspin and speaker groups (use Music Assistant), Genius
lyrics (Genius does not hand out lyrics text), Spotify inside Tessera's own player (it plays on the server instead, see Sources), Apple Music playback, offline downloads on the phone.

## Name and screens
The app is called Tessera. Internal names that your setup may depend on are unchanged: the `crate.db` database
file, the `CRATE_*` settings, the `crate` sign-in cookie and the Android package id.
Album, artist, playlist and podcast pages open with a cover header and a ••• menu for pinning, downloading and
playlist tools. Admin pages use summary tiles, ranked bars and timelines, and Insights, Journal, Social and
Charts have proper empty states. Notices appear above the player, never over page titles.

## Frontend

The interface lives in `frontend/`, and the Rust server embeds the finished page, `web/index.html`, which is committed so `cargo build` needs nothing else. Edit the pieces, then rebuild the page with [Deno](https://deno.com):

```
cd frontend
deno task build       # writes ../web/index.html
deno task watch       # rebuilds as you save
deno task check       # fails if web/index.html is out of date
deno task typecheck   # type errors may only go down (see typecheck-baseline.txt)
```

- `src/*.ts` run as one script, in file-name order, sharing one global scope. Each file is a section of the app (player, Now Playing, settings and so on). Add a number prefix to put a new file where you want it.
- `styles.css` holds all the styling and `index.template.html` the page shell.
- Add types a file at a time. After fixing some, run `deno task typecheck update` to lower the baseline.

## Server

Tessera serves pages with tokio and hyper. Connections, request bodies and audio streams are async, so idle connections cost no threads. Route handlers run on a blocking pool of up to 256 threads because they use SQLite and the disk.

## Credits

The genre tile icons are from [Lucide](https://lucide.dev), used under the ISC licence (Copyright (c) for Lucide Contributors, 2022; portions Copyright (c) Cole Bemis 2013-2022, MIT).

## Build your own app or interface

Tessera has a documented, versioned API (`/api/v1/docs`), per-app access tokens (Settings, Connected apps), CORS, and a folder (`ui/`) that replaces the web page. Small clients for TypeScript, Python, Kotlin, Swift and C# and a one-file example UI are in `sdk/`; see `sdk/README.md`. After changing actions in the server, run `deno task openapi` in `frontend/` to refresh `web/openapi.json` (`deno task openapi check` verifies it).

## Federation (early)

Servers can have an identity, connect to each other, trade weekly play counts to make network charts (global, regional, community, genre, rising), and find and play each other's shared music from Search, album pages and Home when admins allow it. People can opt in to a profile (`name@server`) that connected servers can follow, with live views of their public playlists. Listeners opt in to charts; only song counts are shared. Turn it on in Settings, Federation. The protocol is in `FEDERATION.md`.


## Metadata sources

Settings > Metadata: Cover Art Archive, iTunes artwork, fanart.tv, Deezer (no key), Wikipedia (bios and photos), TheAudioDB, Last.fm
(covers, bios, similar artists and tags), Genius (a short description of a song under "About this song"; needs a free token,
never lyrics) and MusicBrainz (genres). "Order..." sets which source is asked first for covers, photos and bios; your own files
always come first. Changing the order makes Tessera look pictures and bios up again.

## Apple Music, ListenBrainz picks and Wikidata

Apple Music (Sources > Plays in your browser): an admin pastes a developer token made from their own MusicKit key. Each listener signs
in once in their browser. Songs are matched by ISRC, or by exact title and artist, and play in the browser through Apple's MusicKit,
so they do not join the queue, crossfade, listening parties or scrobbles. It needs an Apple Developer account and a listener with
Apple Music, and it has only been tested against a stand-in for MusicKit.

ListenBrainz picks: with ListenBrainz connected (Settings > Scrobbling), Discover shows its recommendations. Songs you own play, the
rest are only named.

Wikidata (Settings > Metadata): a one-line summary under an artist's name.
