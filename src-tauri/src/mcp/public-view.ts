import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { setTimeout as delay } from 'node:timers/promises';

// No navigation leaves the isolated profile. The Rust gate owns the single
// approved request. Only a main-frame GET of that exact address gets a body.
export default async ({ page }) => {
  await page.context().route('**/*', route => route.abort());
  await page.setViewportSize({ width: 1120, height: 720 });
  const escape = value =>
    String(value)
      .replaceAll('&', '&amp;')
      .replaceAll('<', '&lt;')
      .replaceAll('>', '&gt;')
      .replaceAll('"', '&quot;');
  const nonce = process.env.PILOT_PUBLIC_PAGE;
  if (nonce) {
    if (!/^[a-f0-9]{32}$/.test(nonce)) throw new Error('Invalid page id');
    const base = 'page-' + nonce;
    const payload = JSON.parse(readFileSync(base + '.json', 'utf8'));
    const destination = new URL(payload.source);
    const keys = [...destination.searchParams.keys()];
    const field = keys[0];
    if (
      destination.protocol !== 'https:' ||
      destination.username ||
      destination.password ||
      destination.hash ||
      Boolean(destination.search) !== payload.search ||
      (payload.search &&
        (payload.follow ||
          keys.length !== 1 ||
          !/^(q|query|search|term|keyword|keywords|searchTerm)$/.test(field)))
    )
      throw new Error('Invalid page URL');
    let available = true;
    await page.route('**/*', async route => {
      const r = route.request();
      if (
        !available ||
        r.method() !== 'GET' ||
        !r.isNavigationRequest() ||
        r.frame() !== page.mainFrame() ||
        r.url() !== destination.href
      )
        return route.abort();
      available = false;
      writeFileSync(base + '.requested', '', { flag: 'wx' });
      const end = Date.now() + 30000;
      while (!existsSync(base + '.ready')) {
        if (Date.now() >= end) return route.abort();
        await delay(50);
      }
      const body = readFileSync(base + '.html', 'utf8');
      await route.fulfill({
        status: 200,
        headers: {
          'Content-Type': 'text/html; charset=utf-8',
          'Cache-Control': 'no-store',
          'Referrer-Policy': 'no-referrer',
          'X-DNS-Prefetch-Control': 'off',
          'Content-Security-Policy':
            "default-src 'none'; style-src 'unsafe-inline'; object-src 'none'; form-action 'none'; base-uri 'none'; sandbox allow-same-origin",
        },
        body: `<!doctype html><html><head><meta charset="utf-8"><style>
         body { margin: 24px; font: 16px/1.45 system-ui,sans-serif; overflow-wrap: anywhere; color: rgb(23,25,27); background:white; }
         a { color:rgb(44,77,189); } table { border-collapse:collapse; }
         td,th { padding:6px 10px; border:1px solid rgb(215,216,210); }
         th { background:rgb(245,246,242); }
         [data-reading] { outline:2px solid rgb(44,77,189); outline-offset:2px; }
         .stamp{position:absolute;clip-path:inset(50%);width:1px;height:1px;overflow:hidden}
         </style></head><body><h1 class="stamp">captured-${nonce}</h1>${body}</body></html>`,
      });
    });
    page.on('domcontentloaded', async () => {
      if (page.url() === destination.href)
        await page
          .evaluate(() =>
            document
              .querySelector('[data-reading]')
              ?.scrollIntoView({ block: 'start' }),
          )
          .catch(() => {});
    });
    // Show just the selected link or a blank, single-field GET form.
    // No original page buttons, event handlers, or form controls survive.
    const link = payload.follow
      ? `<a href="${escape(destination.href)}" id="open-${nonce}">Open approved public link</a>`
      : '';
    const action = new URL(destination.href);
    action.search = '';
    const form = payload.search
      ? `<form method="get" action="${escape(action.href)}" accept-charset="UTF-8"><input type="search" autocomplete="off" id="term-${nonce}" name="${escape(field)}" aria-label="Public register search"></form>`
      : '';
    const allowedForm = payload.search ? escape(destination.origin) : "'none'";
    await page.setContent(
      `<!doctype html><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; base-uri 'none'; form-action ${allowedForm}"><h1>ready-${nonce}</h1>${link}${form}`,
    );
    return;
  }
  const encoded = process.env.PILOT_PUBLIC_VIEW;
  if (!encoded) return;
  const data = JSON.parse(Buffer.from(encoded, 'base64').toString('utf8'));
  const rows = data.rows
    .map(
      row =>
        '<tr>' +
        row.map(value => '<td dir="auto">' + escape(value) + '</td>').join('') +
        '</tr>',
    )
    .join('');
  await page.setContent(`<!DOCTYPE html><html lang="en"><head>
    <meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; form-action 'none'; base-uri 'none'">
    <style>
      body { font: 16px/1.45 system-ui, sans-serif; margin: 32px; color: rgb(23,25,27); background: white; }
      h1 { margin: 0; font-size: 20px; }
      small,code { color: rgb(80,86,93); overflow-wrap: anywhere; }
      table { margin-top: 20px; width: 100%; border-collapse: collapse; }
      td { padding: 10px 14px; white-space: pre-wrap; overflow-wrap: anywhere; vertical-align: top; border: 1px solid rgb(220,220,215); }
      tr:nth-child(odd) { background: rgb(248,248,246); }
    </style></head><body>
    <h1>${escape(data.title)}</h1>
    <code>${escape(data.source)}</code><br>
    <small>Public page extract · ${escape(data.marker)}</small>
    <table><tbody>${rows}</tbody></table></body></html>`);
};
