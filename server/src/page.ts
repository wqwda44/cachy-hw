// Single-page UI. Served for every non-API path; routes on location.pathname.
// All user-supplied text goes through esc() before reaching innerHTML.
export const PAGE = /* html */ `<!doctype html>
<html lang="ru">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>CachyOS Hardware</title>
<style>
  :root {
    --bg: #f6f7f8; --fg: #16181d; --muted: #5d6470; --card: #fff; --line: #e2e5ea;
    --accent: #0a8f7a; --works: #1e8e3e; --issues: #c47d00; --broken: #c5221f;
  }
  @media (prefers-color-scheme: dark) {
    :root { --bg: #111317; --fg: #e8eaed; --muted: #9aa1ab; --card: #1a1d22; --line: #2a2e35;
            --accent: #3cc9b0; --works: #5bb974; --issues: #f2b33d; --broken: #f28b82; }
  }
  * { box-sizing: border-box; }
  body { margin: 0; background: var(--bg); color: var(--fg);
         font: 15px/1.5 system-ui, -apple-system, "Segoe UI", sans-serif; }
  a { color: var(--accent); text-decoration: none; }
  a:hover { text-decoration: underline; }
  header { border-bottom: 1px solid var(--line); background: var(--card); }
  header .wrap { display: flex; align-items: baseline; gap: 12px; padding-top: 14px; padding-bottom: 14px; }
  header b { font-size: 17px; }
  header span { color: var(--muted); font-size: 13px; }
  .wrap { max-width: 980px; margin: 0 auto; padding: 0 20px; }
  main { padding: 28px 0 60px; }
  h1 { font-size: 24px; margin: 0 0 4px; }
  h2 { font-size: 16px; margin: 32px 0 10px; }
  .sub { color: var(--muted); margin: 0 0 20px; }
  .search { display: flex; gap: 8px; margin: 18px 0 8px; }
  .search input { flex: 1; padding: 10px 12px; font: inherit; border: 1px solid var(--line);
                  border-radius: 8px; background: var(--card); color: var(--fg); }
  .tabs { display: flex; gap: 4px; }
  .tabs button { font: inherit; padding: 8px 14px; border: 1px solid var(--line); border-radius: 8px;
                 background: var(--card); color: var(--muted); cursor: pointer; }
  .tabs button[aria-pressed=true] { color: var(--fg); border-color: var(--accent); }
  table { width: 100%; border-collapse: collapse; background: var(--card); border: 1px solid var(--line);
          border-radius: 10px; overflow: hidden; }
  th, td { text-align: left; padding: 9px 12px; border-bottom: 1px solid var(--line); vertical-align: top; }
  th { font-size: 12px; font-weight: 600; color: var(--muted); text-transform: uppercase; letter-spacing: .03em; }
  tr:last-child td { border-bottom: 0; }
  td.num { font-variant-numeric: tabular-nums; white-space: nowrap; }
  code, .mono { font-family: ui-monospace, "JetBrains Mono", monospace; font-size: 13px; }
  .muted { color: var(--muted); }
  .bar { display: flex; height: 8px; width: 120px; border-radius: 4px; overflow: hidden; background: var(--line); }
  .bar i { display: block; }
  .s { font-weight: 600; white-space: nowrap; }
  .s-works { color: var(--works); } .s-issues { color: var(--issues); } .s-broken { color: var(--broken); }
  .bg-works { background: var(--works); } .bg-issues { background: var(--issues); } .bg-broken { background: var(--broken); }
  .tiles { display: flex; gap: 12px; flex-wrap: wrap; }
  .tile { background: var(--card); border: 1px solid var(--line); border-radius: 10px; padding: 12px 16px; min-width: 140px; }
  .tile b { display: block; font-size: 22px; font-variant-numeric: tabular-nums; }
  .tile span { color: var(--muted); font-size: 13px; }
  dl { display: grid; grid-template-columns: max-content 1fr; gap: 4px 18px; margin: 0;
       background: var(--card); border: 1px solid var(--line); border-radius: 10px; padding: 14px 16px; }
  dt { color: var(--muted); }
  dd { margin: 0; }
  .note { margin-top: 2px; color: var(--muted); font-size: 14px; white-space: pre-wrap; }
  .howto { background: var(--card); border: 1px solid var(--line); border-radius: 10px; padding: 12px 16px; }
  .empty { padding: 24px; text-align: center; color: var(--muted); }
  pre.log { margin: 6px 0 0; padding: 6px 8px; background: var(--bg); border-radius: 6px; font-size: 12px;
            white-space: pre-wrap; word-break: break-word; color: var(--muted); }
</style>
</head>
<body>
<header><div class="wrap"><b><a href="/" style="color:inherit">CachyOS Hardware</a></b><span>отчёты о совместимости железа от пользователей</span></div></header>
<main class="wrap" id="app"></main>
<script>
const app = document.getElementById("app");
const esc = (v) => String(v ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
const LABEL = { works: "работает", issues: "с проблемами", broken: "не работает" };
const CAT = { gpu: "Видеокарта", wifi: "Wi-Fi", ethernet: "Ethernet", bluetooth: "Bluetooth", audio: "Звук",
  webcam: "Веб-камера", storage: "Накопитель", "card-reader": "Картридер", fingerprint: "Отпечатки", input: "Ввод", other: "Другое" };
const CHECK = { suspend: "Сон и пробуждение", brightness: "Яркость экрана", touchpad: "Тачпад", "external-display": "Внешний монитор" };
const date = (ms) => new Date(ms).toLocaleDateString("ru-RU");
const status = (s) => s ? '<span class="s s-' + esc(s) + '">' + esc(LABEL[s] ?? s) + "</span>" : '<span class="muted">не оценено</span>';
const machine = (r) => {
  const v = r.machine_vendor || "", m = r.machine_version || r.machine_product || "";
  return esc((v && m.toLowerCase().startsWith(v.toLowerCase()) ? m : [v, m].filter(Boolean).join(" ")) || "Неизвестная машина");
};
const kernel = (r) => esc(r.kernel_package || "") + ' <span class="muted mono">' + esc(r.kernel) + "</span>";

function bar(r) {
  const rated = (r.works || 0) + (r.issues || 0) + (r.broken || 0);
  if (!rated) return '<span class="muted">нет оценок</span>';
  const seg = (k) => r[k] ? '<i class="bg-' + k + '" style="width:' + (100 * r[k] / rated) + '%"></i>' : "";
  return '<div class="bar" title="' + r.works + " / " + r.issues + " / " + r.broken + '">' + seg("works") + seg("issues") + seg("broken") + "</div>";
}
const log = (lines) => lines && lines.length ? '<pre class="log">' + lines.map(esc).join("\\n") + "</pre>" : "";
const counts = (r) => '<span class="s-works">' + (r.works || 0) + '</span> · <span class="s-issues">' + (r.issues || 0) + '</span> · <span class="s-broken">' + (r.broken || 0) + "</span>";

async function api(path) {
  const res = await fetch(path);
  if (!res.ok) throw new Error(res.status === 404 ? "Не найдено" : "Ошибка сервера: " + res.status);
  return res.json();
}

async function home() {
  const params = new URLSearchParams(location.search);
  let tab = params.get("tab") === "machines" ? "machines" : "devices";
  app.innerHTML =
    '<h1>Работает ли CachyOS на моём железе?</h1>' +
    '<p class="sub">Ищите устройство по названию, драйверу или ID (<code>1002:164c</code>) или ноутбук по модели.</p>' +
    '<div class="tabs"><button data-tab="devices">Устройства</button><button data-tab="machines">Машины</button></div>' +
    '<form class="search"><input name="q" autocomplete="off" placeholder="RTX 4070, iwlwifi, ThinkPad…"></form>' +
    '<div id="results"></div><div id="stats"></div>';
  const input = app.querySelector("input");
  input.value = params.get("q") ?? "";
  const results = app.querySelector("#results");

  async function run() {
    app.querySelectorAll(".tabs button").forEach((b) => b.setAttribute("aria-pressed", b.dataset.tab === tab));
    const q = input.value.trim();
    history.replaceState(null, "", "/?" + new URLSearchParams({ tab, ...(q && { q }) }));
    try {
      if (tab === "devices") {
        const { devices } = await api("/api/devices?q=" + encodeURIComponent(q));
        results.innerHTML = devices.length ? "<table><tr><th>Устройство</th><th>Тип</th><th>ID</th><th>Оценки</th><th></th></tr>" +
          devices.map((d) => "<tr><td><a href=\\"/d/" + d.bus + "/" + d.vendor_id + "/" + d.device_id + "\\">" +
            esc(d.device_name || "Неизвестное устройство") + '</a><div class="muted">' + esc(d.vendor_name) + "</div></td><td>" +
            esc(CAT[d.category] ?? d.category) + '</td><td class="mono">' + d.bus + " " + d.vendor_id + ":" + d.device_id +
            '</td><td class="num">' + counts(d) + "</td><td>" + bar(d) + "</td></tr>").join("") + "</table>"
          : '<div class="empty">Ничего не нашлось</div>';
      } else {
        const { machines } = await api("/api/machines?q=" + encodeURIComponent(q));
        results.innerHTML = machines.length ? "<table><tr><th>Машина</th><th>Тип</th><th>Отчётов</th><th>Общая оценка</th><th></th></tr>" +
          machines.map((m) => '<tr><td><a href="/r/' + esc(m.latest_id) + '">' + machine(m) + '</a><div class="muted mono">' +
            esc(m.machine_product) + "</div></td><td>" + esc(m.chassis) + '</td><td class="num">' + m.reports +
            '</td><td class="num">' + counts(m) + "</td><td>" + bar(m) + "</td></tr>").join("") + "</table>"
          : '<div class="empty">Ничего не нашлось</div>';
      }
    } catch (e) { results.innerHTML = '<div class="empty">' + esc(e.message) + "</div>"; }
  }

  let t;
  input.addEventListener("input", () => { clearTimeout(t); t = setTimeout(run, 250); });
  app.querySelector("form").addEventListener("submit", (e) => { e.preventDefault(); run(); });
  app.querySelectorAll(".tabs button").forEach((b) => b.addEventListener("click", () => { tab = b.dataset.tab; run(); }));
  run();

  const s = await api("/api/stats").catch(() => null);
  if (s) app.querySelector("#stats").innerHTML =
    '<h2>В базе</h2><div class="tiles"><div class="tile"><b>' + s.reports + '</b><span>отчётов</span></div><div class="tile"><b>' +
    s.machines + '</b><span>машин</span></div><div class="tile"><b>' + s.devices + '</b><span>устройств</span></div></div>' +
    '<h2>Как добавить свой отчёт</h2><div class="howto"><code>cachy-hw report</code> — соберёт список устройств, спросит, что работает, ' +
    "покажет весь отчёт и отправит только после подтверждения. Серийные номера, MAC-адреса и имена не собираются.</div>" +
    (s.recent.length ? "<h2>Последние отчёты</h2><table>" + s.recent.map((r) => '<tr><td><a href="/r/' + esc(r.id) + '">' +
      machine(r) + "</a></td><td>" + kernel(r) + "</td><td>" + status(r.overall) + '</td><td class="muted num">' + date(r.created_at) +
      "</td></tr>").join("") + "</table>" : "");
}

async function device(bus, v, d) {
  const x = await api("/api/devices/" + bus + "/" + v + "/" + d);
  document.title = (x.device_name || v + ":" + d) + " — CachyOS Hardware";
  app.innerHTML =
    '<p class="muted">' + esc(CAT[x.category] ?? x.category) + " · " + esc(x.vendor_name) + "</p>" +
    "<h1>" + esc(x.device_name || "Неизвестное устройство") + "</h1>" +
    '<p class="sub mono">' + bus + " " + v + ":" + d + (x.drivers ? " · драйвер: " + esc(x.drivers) : "") + "</p>" +
    '<div class="tiles"><div class="tile"><b class="s-works">' + (x.works || 0) + '</b><span>работает</span></div>' +
    '<div class="tile"><b class="s-issues">' + (x.issues || 0) + '</b><span>с проблемами</span></div>' +
    '<div class="tile"><b class="s-broken">' + (x.broken || 0) + '</b><span>не работает</span></div>' +
    '<div class="tile"><b>' + x.report_count + "</b><span>машин с этим устройством</span></div></div>" +
    (x.by_kernel.length ? "<h2>По версиям ядра</h2><table><tr><th>Ядро</th><th>Оценки</th><th></th></tr>" +
      x.by_kernel.map((k) => "<tr><td>" + kernel(k) + '</td><td class="num">' + counts(k) + "</td><td>" + bar(k) + "</td></tr>").join("") +
      "</table>" : "") +
    "<h2>Отчёты</h2><table><tr><th>Машина</th><th>Ядро</th><th>Оценка</th><th>Дата</th></tr>" +
    x.reports.map((r) => '<tr><td><a href="/r/' + esc(r.id) + '">' + machine(r) + '</a><div class="muted">' +
      esc([r.desktop, r.session_type].filter(Boolean).join(" / ")) + "</div></td><td>" + kernel(r) +
      (r.driver ? '<div class="muted mono">' + esc(r.driver) + "</div>" : "") + "</td><td>" + status(r.status) +
      (r.note ? '<div class="note">' + esc(r.note) + "</div>" : "") + log(r.log) + '</td><td class="muted num">' + date(r.created_at) +
      "</td></tr>").join("") + "</table>";
}

async function report(id) {
  const r = await api("/api/reports/" + id);
  document.title = machine(r) + " — CachyOS Hardware";
  const row = (k, v) => v ? "<dt>" + k + "</dt><dd>" + v + "</dd>" : "";
  const rated = r.devices.filter((d) => d.status);
  const rest = r.devices.filter((d) => !d.status && d.category !== "other");
  const devRow = (d) => "<tr><td>" + esc(CAT[d.category] ?? d.category) + "</td><td><a href=\\"/d/" + d.bus + "/" + d.vendor_id + "/" +
    d.device_id + "\\">" + esc(d.device_name || d.vendor_id + ":" + d.device_id) + '</a><div class="muted">' + esc(d.vendor_name) +
    '</div></td><td class="mono">' + esc(d.driver) + "</td><td>" + status(d.status) + (d.note ? '<div class="note">' + esc(d.note) + "</div>" : "") + log(d.log) + "</td></tr>";
  app.innerHTML =
    "<h1>" + machine(r) + "</h1>" +
    '<p class="sub">' + status(r.overall) + ' · отчёт от ' + date(r.created_at) + "</p>" +
    (r.comment ? '<p class="note">' + esc(r.comment) + "</p>" : "") +
    "<dl>" + row("Модель", esc(r.machine_product)) + row("Плата", esc(r.board_name)) + row("BIOS", esc(r.bios_version)) +
    row("CPU", esc(r.cpu_model) + (r.x86_level ? ' <span class="muted">' + esc(r.x86_level) + "</span>" : "")) +
    row("Ядро", kernel(r)) + row("Сессия", esc([r.desktop, r.session_type].filter(Boolean).join(" / "))) +
    row("Пакеты", r.packages.map((p) => '<span class="mono">' + esc(p.name) + " " + esc(p.version) + "</span>").join("<br>")) + "</dl>" +
    (r.checks.length ? "<h2>Проверки</h2><table>" + r.checks.map((c) => "<tr><td>" + esc(CHECK[c.check_id] ?? c.check_id) + "</td><td>" +
      status(c.status) + (c.note ? '<div class="note">' + esc(c.note) + "</div>" : "") + "</td></tr>").join("") + "</table>" : "") +
    (rated.length ? "<h2>Оценённые устройства</h2><table><tr><th>Тип</th><th>Устройство</th><th>Драйвер</th><th>Оценка</th></tr>" +
      rated.map(devRow).join("") + "</table>" : "") +
    (rest.length ? "<h2>Остальные устройства</h2><table>" + rest.map(devRow).join("") + "</table>" : "");
}

(async () => {
  const p = location.pathname;
  let m;
  try {
    if ((m = p.match(/^\\/d\\/(pci|usb)\\/([0-9a-f]{4})\\/([0-9a-f]{4})$/))) await device(m[1], m[2], m[3]);
    else if ((m = p.match(/^\\/r\\/([0-9a-f]{12})$/))) await report(m[1]);
    else await home();
  } catch (e) {
    app.innerHTML = '<div class="empty">' + esc(e.message) + ' · <a href="/">на главную</a></div>';
  }
})();
</script>
</body>
</html>`;
