const SHELL_CACHE = 'crate-shell-v1';
const STATE_CACHE = 'crate-state-v1';
const MEDIA_CACHE = 'crate-media-v1';

self.addEventListener('install', event => {
  event.waitUntil(caches.open(SHELL_CACHE).then(cache => cache.addAll(['/','/manifest.json','/sw.js'])));
  self.skipWaiting();
});

self.addEventListener('activate', event => {
  event.waitUntil(self.clients.claim());
});

self.addEventListener('fetch', event => {
  const request = event.request;
  const url = new URL(request.url);
  if (request.method !== 'GET' || url.origin !== self.location.origin) return;

  if (url.pathname === '/' || url.pathname === '/manifest.json') {
    event.respondWith(fetch(request).then(response => {
      const copy = response.clone();
      caches.open(SHELL_CACHE).then(cache => cache.put(request, copy));
      return response;
    }).catch(() => caches.match(request).then(cached => cached || new Response('Crate is offline', { status: 503 }))));
    return;
  }

  if (url.pathname === '/api/state') {
    event.respondWith(fetch(request).then(response => {
      const copy = response.clone();
      caches.open(STATE_CACHE).then(cache => cache.put(request, copy));
      return response;
    }).catch(() => caches.match(request).then(cached => cached || new Response(JSON.stringify({}), { status: 503, headers: { 'Content-Type': 'application/json' } }))));
    return;
  }

  if (url.pathname.startsWith('/audio/')) {
    event.respondWith(caches.open(MEDIA_CACHE).then(async cache => {
      const offline = await cache.match(new Request('/offline' + url.pathname));
      if (offline) return offline;
      const response = await fetch(request);
      if (response.ok) {
        const copy = response.clone();
        cache.put(new Request('/offline' + url.pathname), copy);
      }
      return response;
    }));
  }
});
