// Tessera client for TypeScript. Works in browsers, Deno, Bun and Node 18+.
export class Tessera {
  base: string;
  token: string;
  constructor(base: string, token = "") { this.base = base.replace(/\/+$/, ""); this.token = token; }
  /** Sign in with a username and password. Returns a client that holds a new token. */
  static async login(base: string, username: string, password: string, name = "TypeScript app", code = ""): Promise<Tessera> {
    const t = new Tessera(base);
    const r = await t.call("app_login", { username, password, name, code });
    t.token = r.token;
    return t;
  }
  async call(action: string, args?: Record<string, unknown>): Promise<any> {
    const headers: Record<string, string> = {};
    if (this.token) headers["Authorization"] = "Bearer " + this.token;
    const post = args !== undefined;
    if (post) headers["Content-Type"] = "application/json";
    const res = await fetch(`${this.base}/api/v1/${action}`, { method: post ? "POST" : "GET", headers, body: post ? JSON.stringify(args) : undefined });
    const text = await res.text();
    const data = text ? JSON.parse(text) : {};
    if (!res.ok) throw new Error(data.error || `HTTP ${res.status}`);
    return data;
  }
  /** Address for an <audio> element. The token goes in the address because audio elements cannot send headers. */
  audioUrl(id: number): string { return `${this.base}/audio/${id}?access_token=${encodeURIComponent(this.token)}`; }
  artUrl(id: number): string { return `${this.base}/art/${id}?access_token=${encodeURIComponent(this.token)}`; }
  state() { return this.call("state"); }
  favourite(id: number, value = true) { return this.call("favourite", { id, value }); }
  logout() { return this.call("logout", {}); }
}
