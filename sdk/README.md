# Build your own Tessera app

Tessera's web page is one client of an open API. Anything that can make web requests can be another: an Android or iOS app, a Windows program, a car dashboard, a terminal player. You have three ways in.

## 1. Talk to the API (any language)

Full reference: open `http://your-server:8765/api/v1/docs` in a browser, or feed `/api/v1/openapi.json` to an OpenAPI generator.

1. Sign in with `POST /api/v1/app_login` (`username`, `password`, `name`; add `code` if the account uses two-factor). The answer holds a token that starts with `tsr_`. Or make one by hand in Settings, then Connected apps.
2. Send it with every call: `Authorization: Bearer tsr_…`.
3. Audio and covers can't carry headers in `<audio>` or `AVPlayer`, so add `?access_token=tsr_…` to `/audio/<id>` and `/art/<id>`. Seeking works (Range requests).
4. Calls under `/api/v1/` keep their names and fields. New ones may be added; stable ones are never renamed or removed. Calls marked unstable in the reference may change.

Ready-made small clients: `typescript/`, `python/`, `kotlin/` and `csharp/` (all four compiled and run against a live server), and `swift/` (not compiled, because no Swift toolchain was available: a starting point).

Tokens are shown once and stored only as a hash. A `read` token can only make GET calls. No token can change passwords, two-factor or other tokens. An admin can switch all outside apps off in Settings, Security, Allow outside apps.

## 2. Replace the web page

Make a folder called `ui` next to `crate.db` (or point `CRATE_UI_DIR` at any folder). If it holds `index.html`, Tessera serves it instead of the built-in page, with its other files (scripts, styles, fonts). The built-in page is always available at `/classic`. `example-ui/index.html` is a complete working player in one file.

A custom page runs on the server's own address, so it has the same power as the built-in page for whoever is signed in. Only install UIs you trust.

## 3. Host the UI somewhere else

A web page on another address can call the API with a token (CORS is on while outside apps are allowed). Use `?access_token=` for media.
