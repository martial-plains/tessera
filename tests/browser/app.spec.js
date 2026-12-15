const { test, expect } = require('@playwright/test');

async function ensureSignedIn(page) {
  await page.goto('/');
  await expect(page.locator('#gate')).toBeVisible({ timeout: 15_000 }).catch(() => {});
  const me = await page.evaluate(async () => (await fetch('/api/me')).json());
  if (me.signed_in) return;
  if (me.setup) {
    await page.getByPlaceholder('Username').fill('admin');
    await page.getByPlaceholder('Password').fill('browser-test-password');
    await page.getByRole('button', { name: 'Create profile' }).click();
  } else {
    await page.getByPlaceholder('Username').fill('admin');
    await page.getByPlaceholder('Password').fill('browser-test-password');
    await page.getByRole('button', { name: 'Sign in' }).click();
  }
  await expect(page.locator('#app')).toBeVisible();
}

test('setup, signed-in app, and admin authorization', async ({ page }) => {
  await ensureSignedIn(page);
  await expect(page.locator('#view')).toBeVisible();
  await expect(page.locator('#tabs')).toBeAttached();

  const authorized = await page.evaluate(async () => {
    const response = await fetch('/api/admin_overview');
    return { status: response.status, data: await response.json() };
  });
  expect(authorized.status).toBe(200);
  expect(authorized.data).toHaveProperty('active_sessions');
});

test('personal uploads can be streamed and removed', async ({ page }) => {
  await ensureSignedIn(page);
  const uploaded = await page.evaluate(async () => {
    const data = new Uint8Array(44 + 1600), view = new DataView(data.buffer);
    const text = (at, value) => [...value].forEach((c, i) => data[at + i] = c.charCodeAt(0));
    text(0, 'RIFF'); view.setUint32(4, 1636, true); text(8, 'WAVEfmt ');
    view.setUint32(16, 16, true); view.setUint16(20, 1, true); view.setUint16(22, 1, true);
    view.setUint32(24, 8000, true); view.setUint32(28, 16000, true);
    view.setUint16(32, 2, true); view.setUint16(34, 16, true);
    text(36, 'data'); view.setUint32(40, 1600, true);
    const response = await fetch('/api/user_upload', {
      method: 'POST', headers: { 'X-Crate': '1', 'X-Crate-Filename': 'Browser%20Upload.wav' }, body: data,
    });
    return { status: response.status, data: await response.json() };
  });
  expect(uploaded.status).toBe(200);
  const state = await page.evaluate(async () => (await fetch('/api/state')).json());
  expect(state.user.uploads).toHaveLength(1);
  const id = state.user.uploads[0].id;
  const media = await page.evaluate(async fileId => {
    const response = await fetch('/audio/' + fileId);
    return { status: response.status, length: (await response.arrayBuffer()).byteLength };
  }, id);
  expect(media).toEqual({ status: 200, length: 1644 });
  const cached = await page.evaluate(async fileId => {
    const response = await fetch('/audio/' + fileId);
    const blob = await response.blob();
    const cache = await caches.open('crate-media-v1');
    await cache.put(new Request('/offline/audio/' + fileId), new Response(blob));
    const saved = await fetch('/api/download_add', {
      method: 'POST', headers: { 'X-Crate': '1', 'Content-Type': 'application/json' },
      body: JSON.stringify({ file_id: fileId, bytes: blob.size }),
    });
    return { saved: saved.ok, bytes: blob.size };
  }, id);
  expect(cached.saved).toBe(true);
  const downloadedState = await page.evaluate(async () => (await fetch('/api/state')).json());
  expect(downloadedState.user.downloads).toHaveLength(1);
  const downloadRemoved = await page.evaluate(async fileId => (await fetch('/api/download_remove', {
    method: 'POST', headers: { 'X-Crate': '1', 'Content-Type': 'application/json' },
    body: JSON.stringify({ file_id: fileId }),
  })).ok, id);
  expect(downloadRemoved).toBe(true);
  const removed = await page.evaluate(async fileId => (await fetch('/api/user_upload_delete', {
    method: 'POST', headers: { 'X-Crate': '1', 'Content-Type': 'application/json' }, body: JSON.stringify({ id: fileId }),
  })).ok, id);
  expect(removed).toBe(true);
  const after = await page.evaluate(async () => (await fetch('/api/state')).json());
  expect(after.user.uploads).toHaveLength(0);
});

test('uploads enforce storage quotas and stay private between accounts', async ({ page }, testInfo) => {
  await ensureSignedIn(page);
  const username = 'upload-member-' + testInfo.project.name, password = 'upload-member-password';
  const created = await page.evaluate(async ({ username, password }) => {
    const response = await fetch('/api/add_user', {
      method: 'POST', headers: { 'X-Crate': '1', 'Content-Type': 'application/json' },
      body: JSON.stringify({ username, password, name: username, admin: false }),
    });
    const data = await response.json();
    const people = await (await fetch('/api/admin_users')).json();
    return { status: response.status, error: data.error, id: people.users.find(u => u.name === username)?.id };
  }, { username, password });
  expect(created.status).toBe(200);
  expect(created.id).toBeTruthy();
  const saveLimit = async quota => page.evaluate(async ({ id, quota }) => {
    const response = await fetch('/api/admin_user_limits', {
      method: 'POST', headers: { 'X-Crate': '1', 'Content-Type': 'application/json' },
      body: JSON.stringify({ id, library_quota: 0, stream_limit: 0, storage_quota: quota }),
    });
    return response.ok;
  }, { id: created.id, quota });
  expect(await saveLimit(1000)).toBe(true);

  const wav = Buffer.alloc(1644);
  wav.write('RIFF', 0); wav.writeUInt32LE(1636, 4); wav.write('WAVEfmt ', 8);
  wav.writeUInt32LE(16, 16); wav.writeUInt16LE(1, 20); wav.writeUInt16LE(1, 22);
  wav.writeUInt32LE(8000, 24); wav.writeUInt32LE(16000, 28); wav.writeUInt16LE(2, 32);
  wav.writeUInt16LE(16, 34); wav.write('data', 36); wav.writeUInt32LE(1600, 40);
  const login = async (name, secret) => page.evaluate(async ({ name, secret }) => {
    const response = await fetch('/api/login', {
      method: 'POST', headers: { 'X-Crate': '1', 'Content-Type': 'application/json' },
      body: JSON.stringify({ username: name, password: secret, code: '' }),
    });
    return response.status;
  }, { name, secret });
  expect(await login(username, password)).toBe(200);
  const reject = await page.evaluate(async bytes => {
    const response = await fetch('/api/user_upload', {
      method: 'POST', headers: { 'X-Crate': '1', 'X-Crate-Filename': 'Private.wav' }, body: new Uint8Array(bytes),
    });
    return { status: response.status, data: await response.json() };
  }, [...wav]);
  expect(reject.status).toBe(413);
  expect(reject.data.error).toContain('quota');
  expect(await saveLimit(2000)).toBe(false);
  expect(await login('admin', 'browser-test-password')).toBe(200);
  expect(await saveLimit(2000)).toBe(true);
  expect(await login(username, password)).toBe(200);
  const accepted = await page.evaluate(async bytes => {
    const response = await fetch('/api/user_upload', {
      method: 'POST', headers: { 'X-Crate': '1', 'X-Crate-Filename': 'Private.wav' }, body: new Uint8Array(bytes),
    });
    return response.status;
  }, [...wav]);
  expect(accepted).toBe(200);
  const memberState = await page.evaluate(async () => (await fetch('/api/state')).json());
  expect(memberState.user.uploads).toHaveLength(1);
  const fileId = memberState.user.uploads[0].id;
  expect(await login('admin', 'browser-test-password')).toBe(200);
  const adminState = await page.evaluate(async () => (await fetch('/api/state')).json());
  expect(adminState.songs.some(song => song.versions.some(version => version.id === fileId))).toBe(false);
  const denied = await page.evaluate(async id => (await fetch('/audio/' + id)).status, fileId);
  expect(denied).toBe(404);
  expect(await login(username, password)).toBe(200);
  const playable = await page.evaluate(async id => (await fetch('/audio/' + id)).status, fileId);
  expect(playable).toBe(200);
  const removed = await page.evaluate(async id => (await fetch('/api/user_upload_delete', {
    method: 'POST', headers: { 'X-Crate': '1', 'Content-Type': 'application/json' }, body: JSON.stringify({ id }),
  })).ok, fileId);
  expect(removed).toBe(true);
});

test('search page opens and podcasts scope is present', async ({ page }, testInfo) => {
  await ensureSignedIn(page);
  const provider = await page.evaluate(async () => {
    const response = await fetch('/api/provider', {
      method: 'POST',
      headers: { 'X-Crate': '1', 'Content-Type': 'application/json' },
      body: JSON.stringify({ kind: 'metadata', provider: 'iTunes podcast search', key: '', value: true }),
    });
    return response.ok;
  });
  expect(provider).toBe(true);
  await page.reload();
  await expect(page.locator('#app')).toBeVisible();
  await page.route('**/api/podcast_search', route => route.fulfill({
    contentType: 'application/json',
    body: JSON.stringify({ shows: [{
      id: 1, name: 'Crate Test Podcast', by: 'Crate Test Host',
      url: 'https://podcasts.example.test/feed.xml', image: '',
    }] }),
  }));
  await page.route('**/api/podcast_preview**', route => route.fulfill({
    json: {
      show: { title: 'Crate Test Podcast', author: 'Crate Test Host', about: '', image: '' },
      episodes: [{
        id: null, feed: 'https://podcasts.example.test/feed.xml',
        title: 'Episode available before subscribing', date: '', url: 'https://podcasts.example.test/episode.mp3',
        video: false, position: 0, played: 0, seconds: 120,
      }],
    },
  }));
  await page.route('https://podcasts.example.test/episode.mp3', route => route.fulfill({
    status: 200, contentType: 'audio/mpeg', body: Buffer.from([0]),
  }));
  if (testInfo.project.name === 'mobile') {
    await page.locator('#round').click();
  } else {
    await page.locator('#side').getByRole('button', { name: 'Search' }).click();
  }
  await expect(page.getByRole('heading', { name: 'Search' })).toBeVisible();
  const podcastsScope = page.locator('#view').getByRole('button', { name: 'Podcasts' });
  await expect(podcastsScope).toBeVisible();
  await podcastsScope.click();
  await expect(page.locator('#q')).toBeVisible();
  await page.locator('#q').fill('crate test');
  await expect(page.getByRole('button', { name: 'Preview Crate Test Podcast' })).toBeVisible();
  const previewResponse = page.waitForResponse(response =>
    response.url().includes('/api/podcast_preview'));
  await page.getByRole('button', { name: 'Preview Crate Test Podcast' }).click();
  const preview = await previewResponse;
  expect(preview.ok()).toBe(true);
  expect((await preview.json()).episodes).toHaveLength(1);
  await expect(page.getByRole('heading', { name: 'Crate Test Podcast' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Play latest' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Add to Library' })).toBeVisible();
  await page.getByRole('button', { name: 'Play latest' }).click();
  await expect(page.locator('#title')).toHaveText('Episode available before subscribing');
  await expect(page.getByRole('button', { name: 'Add to Library' })).toBeVisible();
  const podcasts = await page.evaluate(async () => (await fetch('/api/podcasts')).json());
  expect(podcasts.feeds).not.toContainEqual(expect.objectContaining({ url: 'https://podcasts.example.test/feed.xml' }));
});

test('desktop or mobile navigation remains usable', async ({ page }, testInfo) => {
  await ensureSignedIn(page);
  if (testInfo.project.name === 'mobile') {
    await expect(page.locator('#tabs')).toBeVisible();
    await expect(page.locator('#tabs button')).toHaveCount(5);
    await expect(page.locator('#tabs')).not.toContainText('Charts');
    await expect(page.locator('#tabs button')).toHaveText(['Home', 'Library', 'Discover', 'Podcasts', 'More']);
    await page.locator('#tabs').getByRole('button', { name: 'More' }).click();
    await expect(page.getByRole('heading', { name: 'Your music' })).toBeVisible();
    await expect(page.locator('#view')).not.toContainText('Administration');
    await expect(page.getByRole('heading', { name: 'Account' })).toBeVisible();
    await expect(page.locator('#view').getByRole('button', { name: 'Radio' })).toBeVisible();
  } else {
    await expect(page.locator('#side')).toBeVisible();
    await expect(page.locator('#side')).not.toContainText('Administration');
    await expect(page.locator('#side').getByRole('button', { name: 'Settings', exact: true })).toBeVisible();
  }
});

test('main pages fit common responsive viewport widths', async ({ page }) => {
  test.setTimeout(60_000);
  await ensureSignedIn(page);
  const widths = [320, 375, 760, 768, 1440];
  const routes = [
    'home', 'discover', 'collection', 'podcasts', 'overview', 'intelligence',
    'usersadmin', 'analytics', 'editorial', 'streaming', 'security',
    'recommendations', 'playlist_intelligence', 'audit', 'integrations',
    'tasks', 'settings', 'more',
  ];
  const problems = [];
  await page.evaluate(() => {
    const replace = history.replaceState.bind(history);
    history.pushState = (...args) => replace(...args);
  });
  for (const width of widths) {
    await page.setViewportSize({ width, height: 900 });
    for (const route of routes) {
      await page.evaluate(route => go(route), route);
      const layout = await page.evaluate(() => {
        const main = document.querySelector('main');
        const inner = document.querySelector('.inner');
        return {
          viewport: document.documentElement.clientWidth,
          mainWidth: main.clientWidth,
          mainScroll: main.scrollWidth,
          innerWidth: inner?.clientWidth || 0,
          innerScroll: inner?.scrollWidth || 0,
          page: document.querySelector('#view').dataset.page,
          offenders: [...(inner?.querySelectorAll('*') || [])].filter(element => {
            const style = getComputedStyle(element);
            return element.scrollWidth > element.clientWidth + 2 &&
              !['auto', 'scroll'].includes(style.overflowX);
          }).map(element => ({
            tag: element.tagName,
            className: typeof element.className === 'string' ? element.className : '',
            scroll: element.scrollWidth,
            client: element.clientWidth,
            text: element.textContent.trim().slice(0, 60),
          })).slice(0, 8),
        };
      });
      if (layout.mainScroll > layout.mainWidth + 2 || layout.innerScroll > layout.innerWidth + 2) {
        problems.push({ width, route, ...layout });
      }
    }
  }
  await page.setViewportSize({ width: 320, height: 700 });
  await page.evaluate(() => go('usersadmin'));
  const limits = page.getByRole('button', { name: 'Limits', exact: true }).first();
  await expect(limits).toBeVisible();
  await limits.click();
  const sheet = await page.evaluate(() => {
    const element = document.querySelector('#sheet');
    const bounds = element.getBoundingClientRect();
    return {
      viewport: document.documentElement.clientWidth,
      width: element.clientWidth,
      scroll: element.scrollWidth,
      left: bounds.left,
      right: bounds.right,
    };
  });
  expect(sheet.width).toBeLessThanOrEqual(sheet.viewport);
  expect(sheet.scroll).toBeLessThanOrEqual(sheet.width + 2);
  expect(sheet.left).toBeGreaterThanOrEqual(0);
  expect(sheet.right).toBeLessThanOrEqual(sheet.viewport);
  expect(problems, JSON.stringify(problems, null, 2)).toEqual([]);
});

test('admin-only API rejects a signed-out request', async ({ request }) => {
  const response = await request.post('/api/task_run', {
    data: { task: 'scan' },
  });
  expect([401, 403]).toContain(response.status());
});

test('signed-in members cannot view or mutate admin resources', async ({ page, browser }) => {
  await ensureSignedIn(page);
  const username = `member-${Date.now()}`;
  const created = await page.evaluate(async username => {
    const response = await fetch('/api/add_user', {
      method: 'POST',
      headers: { 'X-Crate': '1', 'Content-Type': 'application/json' },
      body: JSON.stringify({ username, password: 'member-test-password', admin: false }),
    });
    return { ok: response.ok };
  }, username);
  expect(created.ok).toBe(true);
  const memberId = await page.evaluate(async username => {
    const response = await fetch('/api/admin_users');
    const data = await response.json();
    return data.users.find(user => user.name === username).id;
  }, username);

  const context = await browser.newContext();
  const member = await context.newPage();
  await member.goto('/');
  await member.getByPlaceholder('Username').fill(username);
  await member.getByPlaceholder('Password').fill('member-test-password');
  await member.getByRole('button', { name: 'Sign in' }).click();
  await expect(member.locator('#app')).toBeVisible();
  const results = await member.evaluate(async () => {
    const get = await fetch('/api/admin_overview');
    const post = await fetch('/api/task_run', {
      method: 'POST',
      headers: { 'X-Crate': '1', 'Content-Type': 'application/json' },
      body: JSON.stringify({ task: 'scan' }),
    });
    const control = await fetch('/api/admin_set_curation', {
      method: 'POST',
      headers: { 'X-Crate': '1', 'Content-Type': 'application/json' },
      body: JSON.stringify({ key: 'featured_album', value: 'Not allowed' }),
    });
    return [get.status, post.status, control.status];
  });
  expect(results[0]).toBe(404);
  expect(results[1]).toBe(403);
  expect(results[2]).toBe(403);
  await expect(member.locator('#side')).not.toContainText('Platform overview');
  const revoked = await page.evaluate(async id => {
    const response = await fetch('/api/admin_session_revoke', {
      method: 'POST',
      headers: { 'X-Crate': '1', 'Content-Type': 'application/json' },
      body: JSON.stringify({ user: String(id) }),
    });
    return response.ok;
  }, memberId);
  expect(revoked).toBe(true);
  const afterRevoke = await member.evaluate(async () => (await fetch('/api/state')).status);
  expect(afterRevoke).toBe(401);
  await context.close();
});

test('custom roles expose only assigned admin permissions', async ({ page, browser }) => {
  await ensureSignedIn(page);
  const username = `role-user-${Date.now()}`;
  const roleName = `User manager ${Date.now()}`;
  const setup = await page.evaluate(async ({ username, roleName }) => {
    const request = async (path, body) => {
      const response = await fetch('/api/' + path, {
        method: 'POST',
        headers: { 'X-Crate': '1', 'Content-Type': 'application/json' },
        body: JSON.stringify(body),
      });
      return { status: response.status, data: await response.json() };
    };
    const role = await request('admin_role_save', { name: roleName, permissions: ['users'] });
    const account = await request('add_user', { username, password: 'member-test-password', admin: false });
    const users = await (await fetch('/api/admin_users')).json();
    const target = users.users.find(user => user.name === username);
    const assigned = target && await request('admin_user_role', { user: target.id, role: role.data.id });
    return { role: role.status, account: account.status, assigned: assigned?.status };
  }, { username, roleName });
  expect(setup.role).toBe(200);
  expect(setup.account).toBe(200);
  expect(setup.assigned).toBe(200);
  const context = await browser.newContext({ baseURL: 'http://127.0.0.1:18766' });
  const member = await context.newPage();
  await member.goto('/');
  await member.getByPlaceholder('Username').fill(username);
  await member.getByPlaceholder('Password').fill('member-test-password');
  await member.getByRole('button', { name: 'Sign in' }).click();
  await expect(member.locator('#app')).toBeVisible();
  await expect(member.locator('#side')).toContainText('Users');
  await expect(member.locator('#side')).not.toContainText('Overview');
  await member.evaluate(() => go('usersadmin'));
  await expect(member.locator('#view').getByRole('heading', { name: 'Roles' })).toBeVisible();
  await expect(member.locator('#view')).toContainText(roleName);
  const results = await member.evaluate(async () => {
    const users = await fetch('/api/admin_users');
    const userData = await users.json();
    const ownerId = userData.users.find(user => user.admin).id;
    const analytics = await fetch('/api/admin_overview');
    const task = await fetch('/api/task_run', {
      method: 'POST',
      headers: { 'X-Crate': '1', 'Content-Type': 'application/json' },
      body: JSON.stringify({ task: 'scan' }),
    });
    const escalation = await fetch('/api/admin_role_save', {
      method: 'POST',
      headers: { 'X-Crate': '1', 'Content-Type': 'application/json' },
      body: JSON.stringify({ name: 'Escalation', permissions: ['security'] }),
    });
    const adminAccount = await fetch('/api/add_user', {
      method: 'POST',
      headers: { 'X-Crate': '1', 'Content-Type': 'application/json' },
      body: JSON.stringify({ username: 'forbidden-admin', password: 'member-test-password', admin: true }),
    });
    const resetOwner = await fetch('/api/reset_password', {
      method: 'POST',
      headers: { 'X-Crate': '1', 'Content-Type': 'application/json' },
      body: JSON.stringify({ id: ownerId, password: 'not-allowed-password' }),
    });
    const removeOwner = await fetch('/api/remove_user', {
      method: 'POST',
      headers: { 'X-Crate': '1', 'Content-Type': 'application/json' },
      body: JSON.stringify({ id: ownerId }),
    });
    return [users.status, analytics.status, task.status, escalation.status, adminAccount.status, resetOwner.status, removeOwner.status];
  });
  expect(results).toEqual([200, 404, 403, 400, 400, 400, 400]);
  await context.close();
});

test('desktop admin console sections open', async ({ page }, testInfo) => {
  test.skip(testInfo.project.name !== 'desktop', 'Desktop sidebar navigation only');
  await ensureSignedIn(page);
  await page.locator('#side').getByRole('button', { name: 'Settings', exact: true }).click();
  await page.locator('#view').getByRole('button', { name: 'Administration' }).click();
  for (const [buttonName, headingName] of [
    ['Platform overview', 'Platform overview'],
    ['Music intelligence', 'Music library intelligence'],
    ['User administration', 'User administration'],
    ['Listening analytics', 'Listening analytics'],
    ['Editorial studio', 'Editorial studio'],
    ['Curation', 'Curation'],
    ['Streaming control', 'Streaming control'],
    ['Security', 'Security'],
    ['Recommendation controls', 'Recommendation controls'],
    ['Playlist intelligence', 'Playlist intelligence'],
    ['Security and audit', 'Security and audit'],
    ['Integrations', 'Integrations'],
    ['Server tasks', 'Server tasks'],
  ]) {
    await page.locator('#view .opt').filter({ has: page.getByText(buttonName, { exact: true }) }).getByRole('button', { name: 'Open', exact: true }).click();
    await expect(page.locator('#view').getByRole('heading', { name: headingName, exact: true })).toBeVisible();
    await page.locator('#side').getByRole('button', { name: 'Settings', exact: true }).click();
    await page.locator('#view').getByRole('button', { name: 'Administration' }).click();
  }
  await page.locator('#view .opt').filter({ has: page.getByText('User administration', { exact: true }) }).getByRole('button', { name: 'Open', exact: true }).click();
  await page.getByRole('button', { name: 'Create role' }).click();
  await page.getByLabel('Role name').fill('Browser-created role');
  await page.getByLabel('Analytics and overview').check();
  await page.getByRole('button', { name: 'Save role' }).click();
  await expect(page.locator('#view')).toContainText('Browser-created role');
});
