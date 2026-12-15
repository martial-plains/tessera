# Translating Tessera

Tessera ships in English, Danish, German, Icelandic, Japanese, Korean, Russian and Swedish. Every language is one plain JSON file that pairs the English text with its translation.

1. In Tessera, open **Settings → Language** and choose **Download template**. (The same file is at `web/lang/template.json`.)
2. Fill in the values you want to translate. Leave a value empty to keep English for that text.
3. Save it as `<code>.json` (for example `de.json`, `sv.json`, `ja.json`) in a `lang` folder next to the database. Settings → Language shows the exact folder.
4. Choose **Reload translations**, or reopen the app.

Languages the picker lists: Danish `da`, German `de`, Icelandic `is`, Japanese `ja`, Korean `ko`, Russian `ru`, Swedish `sv`. The bundled translations were machine-written and have not been reviewed by native speakers, so corrections are welcome: put a corrected file in your `lang` folder (it overrides the bundled one) or edit the file in `web/lang/`. To contribute one to the build, put the file in `web/lang/` instead and rebuild.

## Rules

* Keys are the English text exactly as shown. Do not edit the keys.
* `{0}`, `{1}` stand for a number or a name. Keep them in the translation, in whatever position the language needs: `"{0} songs": "{0} Lieder"`.
* Singular and plural are separate keys (`"{0} song"` and `"{0} songs"`), so each can have its own form.
* Anything without a translation shows in English, so a partial file is fine.
* Names of songs, artists, people and server-provided messages are never translated.
* Dates and numbers follow the language automatically.
