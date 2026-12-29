// Makes a real Riff play a file on this PC, for .github/workflows/players.yml:
//   node tests/riff_play.mjs <file.wav> [debugging port]
// Riff has to run with --remote-debugging-port.
import { pathToFileURL } from "node:url";

const [file, port = "9333"] = process.argv.slice(2);
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
let page;
for (let i = 0; i < 120 && !page; i++) {
  const list = await fetch(`http://127.0.0.1:${port}/json`).then((r) => r.json()).catch(() => []);
  page = list.find((t) => t.type === "page" && /(index|welcome)\.html/.test(t.url));
  if (!page) await wait(500);
}
if (!page) throw new Error("Riff's window never came");
console.log("window:", page.url.split("/").pop());
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((ok, no) => ((ws.onopen = ok), (ws.onerror = no)));
let id = 0;
const open = new Map();
ws.onmessage = (e) => {
  const m = JSON.parse(e.data);
  open.get(m.id)?.(m);
  open.delete(m.id);
};
const send = (method, params = {}) => new Promise((r) => (open.set(++id, r), ws.send(JSON.stringify({ id, method, params }))));
const run = async (expression) => {
  const { result } = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
  if (result?.exceptionDetails) throw new Error(JSON.stringify(result.exceptionDetails));
  return result?.result?.value;
};
// Past the welcome tour.
if (page.url.includes("welcome.html")) await send("Page.navigate", { url: page.url.replace(/welcome\.html.*/, "index.html") });
for (let i = 0; i < 120 && !(await run("typeof window.playTrack === 'function' && !!window.state").catch(() => false)); i++) await wait(500);
await wait(3000);
const track = { id: "statusify-test", title: "Statusify Test Song", artist: "Riff Tester", album: "Album", duration: 180, platform: "local", url: pathToFileURL(file).href };
await run(`void window.playTrack(${JSON.stringify(track)}, [${JSON.stringify(track)}], 0)`);
for (let i = 0; i < 40; i++) {
  await wait(500);
  const v = await fetch("http://127.0.0.1:48321/riff-sync/state").then((r) => r.json()).catch((e) => String(e));
  if (v.isPlaying && v.currentTime > 1) {
    console.log("playing:", JSON.stringify({ ...v, queue: undefined }));
    process.exit(0);
  }
  if (i % 10 === 9) console.log("not yet:", JSON.stringify(v).slice(0, 500), await run("(() => { const a = document.querySelector('audio'); return a && [a.src, a.paused, a.error?.message, a.readyState].join(' ') })()"));
}
process.exit(1);
