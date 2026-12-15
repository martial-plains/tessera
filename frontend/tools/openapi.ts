// Writes web/openapi.json, the reference for apps that talk to Tessera (served at /api/v1/openapi.json).
// It reads the Rust sources for the action names and the fields each one reads, and adds the descriptions below.
//   deno task openapi         writes ../web/openapi.json
//   deno task openapi check   fails if the file is out of date
const root = new URL("../../", import.meta.url);
const read = (p: string) => Deno.readTextFileSync(new URL(p, root));
const main = read("src/main.rs"), users = read("src/users.rs"), party = read("src/party.rs");
const version = read("Cargo.toml").match(/^version = "([^"]+)"/m)![1];

type Arg = { name: string; type: string };
const ARM = /^[ \t]*((?:"[a-z_0-9]+"[ \t]*\|[ \t]*)*"[a-z_0-9]+")[ \t]*(?:if [^=\n]*)?=>(?![ \t]*")/gm;

/** Action names in a block of Rust, with the fields each arm reads from the request body. */
function arms(text: string): Map<string, Arg[]> {
  const found = [...text.matchAll(ARM)];
  const out = new Map<string, Arg[]>();
  found.forEach((m, i) => {
    const body = text.slice(m.index! + m[0].length, found[i + 1]?.index ?? text.length);
    const args = new Map<string, string>();
    for (const [, k] of body.matchAll(/(?:field|text|int)\("([a-z_0-9]+)"\)/g)) args.set(k, args.get(k) ?? "string");
    for (const [, k, tail] of body.matchAll(/(?:args|a)\["([a-z_0-9]+)"\](\.[a-z_0-9]+)?/g)) {
      const t = tail === ".as_i64" || tail === ".as_u64" ? "integer" : tail === ".as_f64" ? "number" : tail === ".as_bool" ? "boolean"
        : tail === ".as_array" ? "array" : tail === ".as_str" ? "string" : "any";
      if (!args.has(k) || args.get(k) === "any") args.set(k, t);
    }
    for (const [, k] of body.matchAll(/\bint\("([a-z_0-9]+)"\)/g)) args.set(k, "integer");
    for (const n of m[1].matchAll(/"([a-z_0-9]*[a-z][a-z_0-9]*)"/g)) if (!out.has(n[1])) out.set(n[1], [...args].map(([name, type]) => ({ name, type })));
  });
  return out;
}

const result = main.indexOf("let result: Res<Value> = (|| match name.as_str() {");
const fnAction = main.indexOf("\nfn action(");
const usersAction = users.indexOf("pub fn action(");
const partyAct = party.indexOf("pub fn act(");
const actions = new Map<string, Arg[]>();
for (const block of [main.slice(result), fnAction >= 0 ? main.slice(fnAction, result > fnAction ? result : undefined) : "",
  users.slice(usersAction, usersAction + 40000), party.slice(partyAct, partyAct + 12000)]) {
  for (const [k, v] of arms(block)) if (!actions.has(k)) actions.set(k, v);
}
// Fields read before the match, so the arms do not show them.
for (const k of ["favourite", "disliked", "library", "pin", "played", "skipped"]) actions.set(k, [{ name: "id", type: "integer" }, { name: "value", type: "boolean" }]);
actions.set("playback_sync", [{ name: "device", type: "string" }, { name: "state", type: "object" }]);
// Not API calls: match arms that are not actions.
for (const skip of ["lastfm", "listenbrainz", "plex", "bandcamp", "webdav", "WebDAV", "backup", "maintenance"]) actions.delete(skip);
// Handled before the actions: sign-in, tokens and sign-out.
for (const [k, v] of Object.entries({
  token_create: ["name:string", "scope:string", "days:integer"], token_revoke: ["id:integer"], logout: [],
})) actions.set(k, (v as string[]).map((s) => { const [name, type] = s.split(":"); return { name, type }; }));

const D: Record<string, string> = {
  // Reading
  "GET /api/state": "Everything the app needs to start: your profile, songs with their versions, playlists, settings and server options.",
  "GET /api/playback": "The device that is playing for you right now, its state and any pending command, so other devices can follow or take over.",
  "GET /api/progress": "How far you are through each podcast episode.",
  "GET /api/podcasts": "Your podcast feeds and their episodes.",
  "GET /api/recommend": "Recommended songs, Daily Mixes and stations for you.",
  "GET /api/dna": "Your Musical DNA: top genres, moods and listening habits.",
  "GET /api/decades": "Your library grouped by decade.",
  "GET /api/decade/{decade}": "The songs from one decade, such as 1990.",
  "GET /api/calendar": "Upcoming releases from artists you play most.",
  "GET /api/insights": "Your listening totals, top artists, albums and tracks.",
  "GET /api/notifications": "Your notifications, such as new episodes and shared playlists.",
  "GET /api/tokens": "Your access tokens, with their names, scopes and when they were last used. The secrets are never shown again.",
  "GET /api/party": "The listening party you are in, if any.",
  "GET /api/party_time": "The server clock in milliseconds, for keeping a listening party in sync.",
  "GET /api/party_events/{code}": "A server-sent event stream for one listening party. Keep it open to receive its changes.",
  "GET /api/lyrics/{id}": "Timed or plain lyrics for a song, from its file, an .lrc beside it, or a lyrics provider.",
  "GET /api/loudness/{id}": "Loudness measurements for a song, for ReplayGain.",
  "GET /api/episode_info/{id}": "Details for a podcast episode: chapters, links and show notes.",
  "GET /api/transcript/{id}": "The transcript for a podcast episode when its feed provides one.",
  "GET /api/artist/{name}": "Biography and details for an artist.",
  "GET /api/chart/{country}": "The most played songs chart for a two-letter country code, such as tt, us or gb.",
  "GET /api/station/{id}": "Details for a radio station.",
  "GET /api/langs": "The languages the interface is available in, and how complete each one is. Needs no sign-in.",
  "GET /api/lang/{code}": "The interface strings for one language. Needs no sign-in.",
  "GET /api/lang_template": "Every string in the interface in English, for starting a translation. Needs no sign-in.",
  "GET /api/me": "Whether you are signed in, whether the server still needs setting up, and the profile names for the sign-in screen. Needs no sign-in.",
  "GET /api/v1/info": "What this server is: its name, versions, and whether outside apps and a custom web page are on. Needs no sign-in.",
  "GET /api/v1/openapi.json": "This document. Needs no sign-in.",
  "GET /audio/{id}": "The audio or video file for one version of a song. Supports Range requests, so apps can seek. Add ?q=, such as ?q=mp3-192, for a smaller converted copy when the server has one.",
  "GET /art/{id}": "Cover art for a song, as an image.",
  "GET /artistart/{name}": "A picture of an artist, as an image.",
  "GET /api/invite/{code}": "Whether an invite code is valid. Needs no sign-in.",
  "POST /api/app_login": "Sign in with a username and password and get an access token back, for apps with their own sign-in screen. Add `code` if the profile uses two-factor authentication.",
  "POST /api/token_create": "Make an access token. The secret is returned once. `scope` is `full` or `read`, and `days` is 0 for never expires.",
  "POST /api/token_revoke": "Remove one of your tokens by id.",
  "POST /api/logout": "Sign out. With a token, this removes that token.",
  "POST /api/favourite": "Heart or un-heart a song. Send `id` and `value`.",
  "POST /api/disliked": "Mark a song as disliked, so it is skipped in mixes. Send `id` and `value`.",
  "POST /api/library": "Add a song to your personal Library or remove it. Send `id` and `value`.",
  "POST /api/played": "Record that you played a song. Send `id`.",
  "POST /api/skipped": "Record that you skipped a song. Send `id`.",
  "POST /api/new_playlist": "Create a playlist.",
  "POST /api/playlist_add": "Add songs to a playlist.",
  "POST /api/playlist_remove": "Remove a song from a playlist.",
  "POST /api/playback_sync": "Report what this device is playing, so other devices can follow it.",
  "POST /api/playback_command": "Send play, pause, skip or seek to the device that is playing.",
  "POST /api/user_upload": "Upload a music file to your own space. Send the file as the body, with `X-Crate-Filename` and `Content-Length` headers.",
};
const STABLE = new Set([
  "state", "playback", "progress", "podcasts", "recommend", "lyrics", "loudness", "tokens", "langs", "lang", "me", "info", "audio", "art", "artistart",
  "app_login", "token_create", "token_revoke", "logout", "favourite", "disliked", "library", "played", "skipped", "new_playlist", "delete_playlist",
  "rename_playlist", "playlist_add", "playlist_remove", "playlist_move", "playback_sync", "playback_command", "user_upload", "episode", "mood", "follow",
]);

const GETS: [string, string[]][] = [
  ["/api/state", []], ["/api/playback", []], ["/api/progress", []], ["/api/podcasts", []], ["/api/recommend", []], ["/api/dna", []], ["/api/decades", []],
  ["/api/decade/{decade}", ["decade"]], ["/api/calendar", []], ["/api/insights", []], ["/api/notifications", []], ["/api/tokens", []], ["/api/party", []],
  ["/api/party_time", []], ["/api/party_events/{code}", ["code"]], ["/api/lyrics/{id}", ["id"]], ["/api/loudness/{id}", ["id"]],
  ["/api/episode_info/{id}", ["id"]], ["/api/transcript/{id}", ["id"]], ["/api/artist/{name}", ["name"]], ["/api/chart/{country}", ["country"]],
  ["/api/station/{id}", ["id"]], ["/api/langs", []], ["/api/lang/{code}", ["code"]], ["/api/lang_template", []], ["/api/me", []], ["/api/v1/info", []],
  ["/api/v1/openapi.json", []], ["/api/invite/{code}", ["code"]], ["/audio/{id}", ["id"]], ["/art/{id}", ["id"]], ["/artistart/{name}", ["name"]],
];
// Reading calls that only an admin, or a role with the matching permission, may make.
const ADMIN_GETS = ["admin_overview", "admin_users", "admin_roles", "admin_analytics", "admin_audit", "admin_announcement", "admin_security", "admin_streaming",
  "admin_transcoding", "admin_curation", "admin_recommendations", "admin_playlists", "admin_genres", "admin_meta_queue", "admin_health", "tasks", "matches",
  "archive_import", "library_report"];
for (const a of ADMIN_GETS) GETS.push([`/api/${a}`, []]);

const human = (s: string) => s.replace(/^admin_/, "").replace(/_/g, " ").replace(/^./, (c) => c.toUpperCase());
const adminSet = new Set([...users.matchAll(/pub fn admin_only[\s\S]*?\n\}/g)].flatMap((m) => [...m[0].matchAll(/"([a-z_0-9]+)"/g)].map((x) => x[1])));
const paths: Record<string, unknown> = {};
const tags = new Set<string>();

for (const [p, params] of GETS) {
  const name = p.split("/").filter(Boolean).pop()!.replace(/[{}]/g, "");
  const admin = ADMIN_GETS.includes(p.replace("/api/", ""));
  const tag = p.startsWith("/audio") || p.startsWith("/art") ? "Media" : admin ? "Admin" : p.includes("/v1/") ? "Server" : "Reading";
  tags.add(tag);
  const key = `GET ${p}`;
  const open = ["/api/langs", "/api/lang/{code}", "/api/lang_template", "/api/me", "/api/v1/info", "/api/v1/openapi.json", "/api/invite/{code}"].includes(p);
  (paths[p] ??= {}) as Record<string, unknown>;
  (paths[p] as Record<string, unknown>).get = {
    tags: [tag], summary: D[key]?.split(".")[0] ?? human(name), description: D[key] ?? `${human(name)}${admin ? ". Needs an admin, or a role with the matching permission." : "."}`,
    operationId: "get_" + p.replace(/[^a-z0-9]+/gi, "_").replace(/^_|_$/g, ""),
    "x-stability": STABLE.has(name) || STABLE.has(p.split("/")[2]) ? "stable" : "unstable",
    ...(open ? { security: [] } : {}),
    parameters: params.map((n) => ({ name: n, in: "path", required: true, schema: { type: n === "id" ? "integer" : "string" } })),
    responses: { "200": { description: "OK" }, "401": { description: "Not signed in, or the token is not valid" } },
  };
}
for (const [name, args] of [...actions].sort((a, b) => a[0].localeCompare(b[0]))) {
  const p = `/api/${name}`, key = `POST ${p}`;
  const admin = adminSet.has(name);
  const tag = admin ? "Admin" : name.startsWith("playlist") || name.endsWith("playlist") ? "Playlists" : name.startsWith("party_") ? "Listening party"
    : ["token_create", "token_revoke", "app_login", "logout"].includes(name) ? "Sign-in and tokens" : ["favourite", "disliked", "library", "played", "skipped", "pin", "mood"].includes(name) ? "Songs" : "Actions";
  tags.add(tag);
  const open = name === "app_login";
  const props = Object.fromEntries(args.map((a) => [a.name, a.type === "any" ? {} : { type: a.type }]));
  (paths[p] ??= {}) as Record<string, unknown>;
  (paths[p] as Record<string, unknown>).post = {
    tags: [tag], summary: D[key]?.split(".")[0] ?? human(name),
    description: (D[key] ?? `${human(name)}.`) + (admin ? " Needs an admin, or a role with the matching permission." : ""),
    operationId: "post_" + name, "x-stability": STABLE.has(name) ? "stable" : "unstable", ...(open ? { security: [] } : {}),
    requestBody: { required: false, content: { "application/json": { schema: { type: "object", properties: props, description: "The fields this action reads. Which are required depends on the action." } } } },
    responses: { "200": { description: "OK. The body is JSON, `{}` when there is nothing to return." }, "400": { description: "The request was refused. The body is `{\"error\": \"...\"}`." },
      "401": { description: "Not signed in, or the token is not valid" }, "403": { description: "Not allowed: a read-only token, outside apps are off, or this action needs an admin." } },
  };
}
(paths["/api/user_upload"] ??= {}) as Record<string, unknown>;
(paths["/api/user_upload"] as Record<string, unknown>).post = {
  tags: ["Media"], summary: "Upload a music file", description: D["POST /api/user_upload"], operationId: "post_user_upload", "x-stability": "stable",
  parameters: [{ name: "X-Crate-Filename", in: "header", required: true, schema: { type: "string" } }],
  requestBody: { required: true, content: { "application/octet-stream": { schema: { type: "string", format: "binary" } } } },
  responses: { "200": { description: "OK" }, "411": { description: "Content-Length is required" } },
};
tags.add("Media");

const spec = {
  openapi: "3.0.3",
  info: {
    title: "Tessera API", version: "1",
    description: "Everything the built-in web page does goes through this API, so another app can do it too: an Android, iOS, Windows or web player, a script, or a smart-home panel.\n\n" +
      "**Sign in** by making a token under Settings, Connected apps, or with `POST /api/app_login`. Send it as `Authorization: Bearer tsr_…`. A web page that cannot set headers, such as an `<audio>` tag, may add `?access_token=tsr_…` to a GET address.\n\n" +
      "**Versions.** `/api/v1/x` is the same as `/api/x`. Calls marked `x-stability: stable` will not change in version 1: fields may be added, never renamed or removed. Calls marked `unstable` may change between releases.\n\n" +
      "**Errors** are JSON: `{\"error\": \"Message you can show\"}`, with status 400 for a bad request, 401 for no or a bad token, 403 for not allowed.\n\n" +
      "**Scopes.** A `read` token may only make GET calls. A `full` token can do whatever its profile can, except change passwords, two-factor settings and tokens, which need the password on the web page.\n\n" +
      "**Other origins.** Web pages on another address may call the API with a token (CORS is on). An admin can turn outside apps off in Settings > Security.",
    "x-server-version": version,
  },
  servers: [{ url: "/", description: "This server" }],
  security: [{ bearerAuth: [] }],
  tags: [...tags].sort().map((name) => ({ name })),
  paths,
  components: { securitySchemes: { bearerAuth: { type: "http", scheme: "bearer", description: "A token that starts with tsr_" } } },
};
const text = JSON.stringify(spec, null, 1) + "\n";
const target = new URL("web/openapi.json", root);
if (Deno.args[0] === "check") {
  if (Deno.readTextFileSync(target) !== text) { console.error("web/openapi.json is out of date. Run: deno task openapi"); Deno.exit(1); }
  console.log("web/openapi.json is up to date.");
} else {
  Deno.writeTextFileSync(target, text);
  console.log(`Wrote web/openapi.json: ${Object.keys(paths).length} paths, ${actions.size} actions`);
}
