// Tessera client for Kotlin (Android and JVM). Needs no libraries beyond the JDK and org.json,
// which Android already has.
import java.net.HttpURLConnection
import java.net.URL
import org.json.JSONObject

class Tessera(base: String, var token: String = "") {
    private val base = base.trimEnd('/')

    /** Call from a background thread (a coroutine on Dispatchers.IO). */
    fun call(action: String, args: JSONObject? = null): JSONObject {
        val c = URL("$base/api/v1/$action").openConnection() as HttpURLConnection
        if (token.isNotEmpty()) c.setRequestProperty("Authorization", "Bearer $token")
        if (args != null) {
            c.requestMethod = "POST"; c.doOutput = true
            c.setRequestProperty("Content-Type", "application/json")
            c.outputStream.use { it.write(args.toString().toByteArray()) }
        }
        val stream = if (c.responseCode in 200..299) c.inputStream else c.errorStream
        val text = stream.bufferedReader().use { it.readText() }
        val json = if (text.isEmpty()) JSONObject() else JSONObject(text)
        if (c.responseCode !in 200..299) throw RuntimeException(json.optString("error", "HTTP ${c.responseCode}"))
        return json
    }

    fun login(username: String, password: String, name: String = "Android app") {
        token = call("app_login", JSONObject().put("username", username).put("password", password).put("name", name)).getString("token")
    }

    /** Give this address to ExoPlayer or MediaPlayer. */
    fun audioUrl(id: Long) = "$base/audio/$id?access_token=$token"
}
