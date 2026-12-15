// Tessera client for C# (.NET 6+, WinUI, WPF, MAUI). Compiles on .NET 8 and works without implicit usings.
using System;
using System.Net.Http;
using System.Net.Http.Headers;
using System.Threading.Tasks;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;

public sealed class Tessera
{
    private readonly HttpClient http = new();
    private readonly string baseUrl;
    public string Token { get; set; } = "";

    public Tessera(string baseUrl, string token = "") { this.baseUrl = baseUrl.TrimEnd('/'); Token = token; }

    public async Task<JsonNode> CallAsync(string action, JsonObject? args = null)
    {
        var req = new HttpRequestMessage(args == null ? HttpMethod.Get : HttpMethod.Post, $"{baseUrl}/api/v1/{action}");
        if (Token.Length > 0) req.Headers.Authorization = new AuthenticationHeaderValue("Bearer", Token);
        if (args != null) req.Content = new StringContent(args.ToJsonString(), Encoding.UTF8, "application/json");
        var res = await http.SendAsync(req);
        var text = await res.Content.ReadAsStringAsync();
        var json = text.Length == 0 ? new JsonObject() : JsonNode.Parse(text)!;
        if (!res.IsSuccessStatusCode) throw new Exception(json["error"]?.ToString() ?? $"HTTP {(int)res.StatusCode}");
        return json;
    }

    public async Task LoginAsync(string user, string password, string name = "Windows app")
    {
        var r = await CallAsync("app_login", new JsonObject { ["username"] = user, ["password"] = password, ["name"] = name });
        Token = r["token"]!.ToString();
    }

    /// <summary>Give this address to MediaPlayer or MediaElement.</summary>
    public string AudioUrl(long id) => $"{baseUrl}/audio/{id}?access_token={Token}";
}
