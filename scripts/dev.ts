// Serve the site locally and reload it when web/ changes.
// It talks to the deployment `bunx convex dev` wrote to .env.local, or to the
// one named in web/layout.html if there is none.
import { existsSync, readFileSync, statSync, watch } from "node:fs";
import { createServer } from "node:net";
import { parseEnv } from "node:util";
import { compile, files, layout, made, pages, render, scripts } from "./site-files.ts";

process.chdir(new URL("..", import.meta.url).pathname);

// Read on every load, so it does not matter which command starts first.
const convexUrl = () => (existsSync(".env.local") ? parseEnv(readFileSync(".env.local", "utf8")).CONVEX_URL : undefined);

const open = new Set<ReadableStreamDefaultController<string>>();
const reloads = (request: Request, server: Bun.Server<undefined>) => {
  server.timeout(request, 0);
  let page: ReadableStreamDefaultController<string>;
  const stream = new ReadableStream<string>({
    start(controller: ReadableStreamDefaultController<string>) {
      page = controller;
      open.add(page);
      page.enqueue(": connected\n\n");
    },
    cancel() {
      open.delete(page);
    },
  });
  return new Response(stream, { headers: { "content-type": "text/event-stream", "cache-control": "no-store" } });
};

const text = (body: string, type: string) =>
  new Response(body, { headers: { "content-type": type, "cache-control": "no-store" } });

const show = (path: string) => {
  const url = convexUrl();
  const html = new HTMLRewriter()
    .on("body", {
      element(body) {
        if (url) body.setAttribute("data-convex", url);
        body.append(`<script>new EventSource("/__reload").onmessage = () => location.reload()</script>`, { html: true });
      },
    })
    .transform(render(path));
  return text(html, "text/html; charset=utf-8");
};

// Bun can share a port that is already in use, so look for a free one first.
const isFree = (port: number) =>
  new Promise<boolean>((resolve) => {
    const probe = createServer();
    probe.once("error", () => resolve(false));
    probe.listen(port, "127.0.0.1", () => probe.close(() => resolve(true)));
  });
let port = Number(process.env.PORT ?? 3000);
while (!(await isFree(port))) {
  if (process.env.PORT || port === 3010) {
    console.error(`Port ${port} is in use.`);
    process.exit(1);
  }
  port++;
}

Bun.serve({
  port,
  hostname: "127.0.0.1",
  fetch(request, server) {
    const { pathname } = new URL(request.url);
    if (pathname === "/__reload") return reloads(request, server);
    if (Object.hasOwn(pages, pathname)) return show(pathname);
    const path = pathname.slice(1);
    if (Object.hasOwn(made, path)) return text(made[path], "image/svg+xml");
    if (Object.hasOwn(scripts, path)) return text(compile(path), "text/javascript; charset=utf-8");
    if (!Object.hasOwn(files, path)) return new Response("Not found", { status: 404 });
    return new Response(Bun.file(files[path]), { headers: { "cache-control": "no-store" } });
  },
});

// Compare times, because macOS also reports files that were only read.
const version = () =>
  [layout, ...Object.values(pages), ...Object.values(files), ...Object.values(scripts)]
    .map((file) => statSync(file, { throwIfNoEntry: false })?.mtimeMs)
    .join();
let current = version();
let pending: ReturnType<typeof setTimeout> | undefined;
watch("web", { recursive: true }, () => {
  clearTimeout(pending);
  pending = setTimeout(() => {
    const next = version();
    if (next === current) return;
    current = next;
    for (const page of open) page.enqueue("data: reload\n\n");
  }, 50);
});

console.log(`Page:   http://localhost:${port}`);
console.log(`Convex: ${convexUrl() ?? "the deployment in web/layout.html (run `bunx convex dev` to use your own)"}`);
