// ブラウザ版の検証用の入口。ロビーとゲーム画面のファイルを GitHub の配信用ブランチ (web-dist) から
// 取って返し、部屋の人数の問い合わせを試合サーバーへ中継する。
const FILES = {
  "/": ["lobby.html", "text/html; charset=utf-8"],
  "/play": ["play.html", "text/html; charset=utf-8"],
  "/check": ["check.html", "text/html; charset=utf-8"],
  "/pkg/edge_client.js": ["edge_client.js", "application/javascript; charset=utf-8"],
  // wasm は gzip で置き、圧縮したままブラウザへ渡す。
  "/pkg/edge_client_bg.wasm": ["edge_client_bg.wasm.gz", "application/wasm", "gzip"],
};

export default {
  async fetch(request, env) {
    if (request.method !== "GET" && request.method !== "HEAD") {
      return new Response("Method Not Allowed", { status: 405 });
    }
    const url = new URL(request.url);

    const room = url.pathname.match(/^\/api\/room\/([A-Za-z0-9_-]{1,64})\/info$/);
    if (room) {
      const response = await env.MATCH.fetch(`https://match.internal/room/${room[1]}/info`);
      return new Response(response.body, {
        status: response.status,
        headers: { "content-type": "application/json", "cache-control": "no-store" },
      });
    }

    const file = FILES[url.pathname];
    if (!file) return new Response("Not Found", { status: 404 });
    const [name, type, encoding] = file;
    const upstream = await fetch(`${env.ASSET_BASE}/${name}`, {
      cf: { cacheEverything: true, cacheTtl: 600 },
    });
    if (!upstream.ok) return new Response(`upstream ${upstream.status}`, { status: 502 });
    const headers = { "content-type": type, "cache-control": "public, max-age=300" };
    if (encoding) {
      headers["content-encoding"] = encoding;
      return new Response(upstream.body, { headers, encodeBody: "manual" });
    }
    return new Response(upstream.body, { headers });
  },
};
