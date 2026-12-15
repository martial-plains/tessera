"""Tessera client for Python 3. No dependencies."""
import json, urllib.request, urllib.error


class Tessera:
    def __init__(self, base, token=""):
        self.base = base.rstrip("/")
        self.token = token

    @classmethod
    def login(cls, base, username, password, name="Python app", code=""):
        t = cls(base)
        t.token = t.call("app_login", {"username": username, "password": password, "name": name, "code": code})["token"]
        return t

    def call(self, action, args=None):
        """GET when args is None, POST with a JSON body otherwise."""
        headers = {}
        if self.token:
            headers["Authorization"] = "Bearer " + self.token
        data = None
        if args is not None:
            data = json.dumps(args).encode()
            headers["Content-Type"] = "application/json"
        req = urllib.request.Request(f"{self.base}/api/v1/{action}", data=data, headers=headers)
        try:
            with urllib.request.urlopen(req) as r:
                body = r.read()
        except urllib.error.HTTPError as e:
            try:
                msg = json.loads(e.read()).get("error")
            except Exception:
                msg = None
            raise RuntimeError(msg or f"HTTP {e.code}") from None
        return json.loads(body) if body else {}

    def audio_url(self, song_id):
        return f"{self.base}/audio/{song_id}?access_token={self.token}"

    def state(self):
        return self.call("state")

    def favourite(self, song_id, value=True):
        return self.call("favourite", {"id": song_id, "value": value})
