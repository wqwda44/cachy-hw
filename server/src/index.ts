import { PAGE } from "./page";

export interface Env {
  DB: D1Database;
  SUBMIT_LIMITER: RateLimit;
}

const MAX_BODY = 256 * 1024;
const MAX_DEVICES = 300;
const STATUSES = new Set(["works", "issues", "broken"]);
const CATEGORIES = new Set([
  "gpu", "wifi", "ethernet", "bluetooth", "audio", "webcam",
  "storage", "card-reader", "fingerprint", "input", "other",
]);
const HEX4 = /^[0-9a-f]{4}$/;
/** Reports accepted from one machine per day, on top of the per-IP rate limit. */
const MAX_REPORTS_PER_MACHINE_PER_DAY = 20;

class BadRequest extends Error {}
class TooManyRequests extends Error {}

export default {
  async fetch(req: Request, env: Env): Promise<Response> {
    const url = new URL(req.url);
    const path = url.pathname;
    try {
      if (path === "/api/reports" && req.method === "POST") return await createReport(req, env, url);
      if (req.method !== "GET") return json({ error: "method not allowed" }, 405);

      let m: RegExpMatchArray | null;
      if (path === "/api/devices") return await searchDevices(env, url);
      if ((m = path.match(/^\/api\/devices\/(pci|usb)\/([0-9a-f]{4})\/([0-9a-f]{4})$/)))
        return await getDevice(env, m[1], m[2], m[3]);
      if (path === "/api/machines") return await searchMachines(env, url);
      if (path === "/api/stats") return await stats(env);
      if ((m = path.match(/^\/api\/reports\/([0-9a-f]{12})$/))) return await getReport(env, m[1]);
      if (path.startsWith("/api/")) return json({ error: "not found" }, 404);

      // Everything else is the single-page UI; it routes on location.pathname.
      return new Response(PAGE, {
        headers: {
          "content-type": "text/html; charset=utf-8",
          "content-security-policy": "default-src 'self'; script-src 'unsafe-inline'; style-src 'unsafe-inline'",
        },
      });
    } catch (e) {
      if (e instanceof BadRequest) return json({ error: e.message }, 400);
      if (e instanceof TooManyRequests) return json({ error: e.message }, 429);
      console.error(e);
      return json({ error: "internal error" }, 500);
    }
  },
} satisfies ExportedHandler<Env>;

function json(data: unknown, status = 200): Response {
  return new Response(JSON.stringify(data), {
    status,
    headers: { "content-type": "application/json", "access-control-allow-origin": "*" },
  });
}

// ---------- validation ----------

function str(v: unknown, max = 200): string | null {
  if (v === null || v === undefined) return null;
  if (typeof v !== "string") throw new BadRequest("expected string");
  const s = v.trim().slice(0, max);
  return s === "" ? null : s;
}

function req_str(v: unknown, field: string, max = 200): string {
  const s = str(v, max);
  if (!s) throw new BadRequest(`${field} is required`);
  return s;
}

function status(v: unknown): string | null {
  if (v === null || v === undefined) return null;
  if (typeof v !== "string" || !STATUSES.has(v)) throw new BadRequest("bad status");
  return v;
}

function hex4(v: unknown, field: string, optional = false): string | null {
  if (optional && (v === null || v === undefined)) return null;
  if (typeof v !== "string" || !HEX4.test(v)) throw new BadRequest(`bad ${field}`);
  return v;
}

function deviceLog(v: unknown): string | null {
  if (v === null || v === undefined) return null;
  if (!Array.isArray(v)) throw new BadRequest("bad device log");
  const lines = v.slice(0, 10).map((l) => str(l, 300)).filter((l): l is string => l !== null);
  return lines.length ? JSON.stringify(lines) : null;
}

// ---------- write ----------

async function createReport(req: Request, env: Env, url: URL): Promise<Response> {
  const ip = req.headers.get("cf-connecting-ip") ?? "local";
  const { success } = await env.SUBMIT_LIMITER.limit({ key: ip });
  if (!success) throw new TooManyRequests("слишком много отчётов, попробуйте через минуту");

  const text = await req.text();
  if (text.length > MAX_BODY) throw new BadRequest("report too large");
  let r: any;
  try {
    r = JSON.parse(text);
  } catch {
    throw new BadRequest("invalid json");
  }
  if (r?.schema !== 1) throw new BadRequest("unsupported schema version");
  const machineHash = req_str(r.machine_hash, "machine_hash", 64);
  if (!/^[0-9a-f]{64}$/.test(machineHash)) throw new BadRequest("bad machine_hash");

  const sys = r.system ?? {};
  const mach = r.machine ?? {};
  const devices: any[] = Array.isArray(r.devices) ? r.devices : [];
  const checks: any[] = Array.isArray(r.checks) ? r.checks : [];
  if (devices.length > MAX_DEVICES) throw new BadRequest("too many devices");
  if (checks.length > 20) throw new BadRequest("too many checks");

  const packages = (Array.isArray(sys.packages) ? sys.packages : [])
    .slice(0, 50)
    .map((p: any) => ({ name: req_str(p?.name, "package.name", 80), version: req_str(p?.version, "package.version", 80) }));

  const recent = await env.DB.prepare("SELECT COUNT(*) AS n FROM reports WHERE machine_hash = ?1 AND created_at > ?2")
    .bind(machineHash, Date.now() - 86_400_000)
    .first<number>("n");
  if ((recent ?? 0) >= MAX_REPORTS_PER_MACHINE_PER_DAY) throw new TooManyRequests("дневной лимит отчётов для этой машины исчерпан");

  const id = crypto.randomUUID().replace(/-/g, "").slice(0, 12);
  const kernel = req_str(sys.kernel, "system.kernel", 100);

  const stmts: D1PreparedStatement[] = [
    // Resubmitting from the same machine on the same kernel replaces the earlier report.
    env.DB.prepare(
      "DELETE FROM report_devices WHERE report_id IN (SELECT id FROM reports WHERE machine_hash = ?1 AND kernel = ?2)",
    ).bind(machineHash, kernel),
    env.DB.prepare(
      "DELETE FROM report_checks WHERE report_id IN (SELECT id FROM reports WHERE machine_hash = ?1 AND kernel = ?2)",
    ).bind(machineHash, kernel),
    env.DB.prepare("DELETE FROM reports WHERE machine_hash = ?1 AND kernel = ?2").bind(machineHash, kernel),
    env.DB.prepare(
      `INSERT INTO reports (id, created_at, machine_hash, client, os_build, kernel, kernel_package,
         cpu_vendor, cpu_model, x86_level, desktop, session_type, machine_vendor, machine_product,
         machine_version, board_name, bios_version, chassis, overall, comment, packages)
       VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21)`,
    ).bind(
      id, Date.now(), machineHash, str(r.client, 50), str(sys.os_build, 50), kernel, str(sys.kernel_package, 80),
      str(sys.cpu_vendor, 50), str(sys.cpu_model), str(sys.x86_level, 20), str(sys.desktop, 50), str(sys.session_type, 20),
      str(mach.vendor), str(mach.product), str(mach.version), str(mach.board_name), str(mach.bios_version, 100),
      str(mach.chassis, 20), status(r.overall), str(r.comment, 2000), JSON.stringify(packages),
    ),
  ];

  for (const d of devices) {
    if (d?.bus !== "pci" && d?.bus !== "usb") throw new BadRequest("bad bus");
    const category = typeof d.category === "string" && CATEGORIES.has(d.category) ? d.category : "other";
    stmts.push(
      env.DB.prepare(
        `INSERT INTO report_devices (report_id, bus, vendor_id, device_id, subvendor_id, subdevice_id, class,
           category, vendor_name, device_name, driver, status, note, log)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)`,
      ).bind(
        id, d.bus, hex4(d.vendor_id, "vendor_id"), hex4(d.device_id, "device_id"),
        hex4(d.subvendor_id, "subvendor_id", true), hex4(d.subdevice_id, "subdevice_id", true),
        str(d.class, 40), category, str(d.vendor_name), str(d.device_name), str(d.driver, 60),
        status(d.status), str(d.note, 1000), deviceLog(d.log),
      ),
    );
  }
  for (const c of checks) {
    const s = status(c?.status);
    if (!s) throw new BadRequest("check without status");
    stmts.push(
      env.DB.prepare("INSERT INTO report_checks (report_id, check_id, status, note) VALUES (?1, ?2, ?3, ?4)").bind(
        id, req_str(c.id, "check.id", 40), s, str(c.note, 1000),
      ),
    );
  }

  await env.DB.batch(stmts); // D1 runs a batch as one transaction
  return json({ id, url: `${url.origin}/r/${id}` }, 201);
}

// ---------- read ----------

const STATUS_COUNTS = `
  COUNT(DISTINCT d.report_id) AS reports,
  SUM(d.status = 'works') AS works,
  SUM(d.status = 'issues') AS issues,
  SUM(d.status = 'broken') AS broken`;

async function searchDevices(env: Env, url: URL): Promise<Response> {
  const q = (url.searchParams.get("q") ?? "").trim().toLowerCase().slice(0, 100);
  const category = url.searchParams.get("category");
  const where: string[] = [];
  const args: unknown[] = [];

  const idMatch = q.match(/^([0-9a-f]{4}):([0-9a-f]{4})$/);
  if (idMatch) {
    where.push("d.vendor_id = ? AND d.device_id = ?");
    args.push(idMatch[1], idMatch[2]);
  } else if (q) {
    for (const word of q.split(/\s+/).slice(0, 6)) {
      where.push("(lower(d.vendor_name) LIKE ? OR lower(d.device_name) LIKE ? OR d.driver LIKE ?)");
      const like = `%${word.replace(/[%_]/g, "")}%`;
      args.push(like, like, like);
    }
  }
  if (category && CATEGORIES.has(category)) {
    where.push("d.category = ?");
    args.push(category);
  } else {
    where.push("d.category NOT IN ('other', 'storage', 'input')");
  }

  const { results } = await env.DB.prepare(
    `SELECT d.bus, d.vendor_id, d.device_id, MAX(d.vendor_name) AS vendor_name, MAX(d.device_name) AS device_name,
            MAX(d.category) AS category, ${STATUS_COUNTS}
       FROM report_devices d
      WHERE ${where.join(" AND ")}
      GROUP BY d.bus, d.vendor_id, d.device_id
      ORDER BY reports DESC
      LIMIT 50`,
  ).bind(...args).all();
  return json({ devices: results });
}

async function getDevice(env: Env, bus: string, vendor: string, device: string): Promise<Response> {
  const key = [bus, vendor, device];
  const [summary, byKernel, reports] = await env.DB.batch([
    env.DB.prepare(
      `SELECT MAX(vendor_name) AS vendor_name, MAX(device_name) AS device_name, MAX(category) AS category,
              GROUP_CONCAT(DISTINCT driver) AS drivers, ${STATUS_COUNTS}
         FROM report_devices d WHERE bus = ?1 AND vendor_id = ?2 AND device_id = ?3`,
    ).bind(...key),
    env.DB.prepare(
      `SELECT r.kernel_package, r.kernel, ${STATUS_COUNTS}
         FROM report_devices d JOIN reports r ON r.id = d.report_id
        WHERE d.bus = ?1 AND d.vendor_id = ?2 AND d.device_id = ?3 AND d.status IS NOT NULL
        GROUP BY r.kernel ORDER BY MAX(r.created_at) DESC LIMIT 30`,
    ).bind(...key),
    env.DB.prepare(
      `SELECT r.id, r.created_at, r.kernel, r.kernel_package, r.machine_vendor, r.machine_product, r.machine_version,
              r.desktop, r.session_type, d.driver, d.status, d.note, d.log
         FROM report_devices d JOIN reports r ON r.id = d.report_id
        WHERE d.bus = ?1 AND d.vendor_id = ?2 AND d.device_id = ?3
        ORDER BY (d.status IS NULL), r.created_at DESC LIMIT 100`,
    ).bind(...key),
  ]);
  const s = summary.results[0] as any;
  if (!s || !s.reports) return json({ error: "not found" }, 404);
  const { reports: report_count, ...rest } = s;
  const list = reports.results.map((r: any) => ({ ...r, log: r.log ? JSON.parse(r.log) : [] }));
  return json({ bus, vendor_id: vendor, device_id: device, ...rest, report_count, by_kernel: byKernel.results, reports: list });
}

async function searchMachines(env: Env, url: URL): Promise<Response> {
  const q = (url.searchParams.get("q") ?? "").trim().toLowerCase().slice(0, 100);
  const where: string[] = ["1"];
  const args: unknown[] = [];
  for (const word of q.split(/\s+/).filter(Boolean).slice(0, 6)) {
    where.push("(lower(machine_vendor) LIKE ? OR lower(machine_product) LIKE ? OR lower(machine_version) LIKE ? OR lower(board_name) LIKE ?)");
    const like = `%${word.replace(/[%_]/g, "")}%`;
    args.push(like, like, like, like);
  }
  const { results } = await env.DB.prepare(
    `SELECT machine_vendor, machine_product, machine_version, MAX(chassis) AS chassis,
            COUNT(*) AS reports, SUM(overall = 'works') AS works, SUM(overall = 'issues') AS issues,
            SUM(overall = 'broken') AS broken, MAX(id) AS latest_id
       FROM reports WHERE ${where.join(" AND ")}
      GROUP BY machine_vendor, machine_product, machine_version
      ORDER BY reports DESC LIMIT 50`,
  ).bind(...args).all();
  return json({ machines: results });
}

async function getReport(env: Env, id: string): Promise<Response> {
  const [report, devices, checks] = await env.DB.batch([
    env.DB.prepare(
      `SELECT id, created_at, client, os_build, kernel, kernel_package, cpu_vendor, cpu_model, x86_level, desktop,
              session_type, machine_vendor, machine_product, machine_version, board_name, bios_version, chassis,
              overall, comment, packages
         FROM reports WHERE id = ?1`,
    ).bind(id),
    env.DB.prepare(
      `SELECT bus, vendor_id, device_id, subvendor_id, subdevice_id, class, category, vendor_name, device_name,
              driver, status, note, log
         FROM report_devices WHERE report_id = ?1 ORDER BY (status IS NULL), category`,
    ).bind(id),
    env.DB.prepare("SELECT check_id, status, note FROM report_checks WHERE report_id = ?1").bind(id),
  ]);
  const r = report.results[0] as any;
  if (!r) return json({ error: "not found" }, 404);
  r.packages = JSON.parse(r.packages);
  const devs = devices.results.map((d: any) => ({ ...d, log: d.log ? JSON.parse(d.log) : [] }));
  return json({ ...r, devices: devs, checks: checks.results });
}

async function stats(env: Env): Promise<Response> {
  const [totals, recent] = await env.DB.batch([
    env.DB.prepare(
      `SELECT (SELECT COUNT(*) FROM reports) AS reports,
              (SELECT COUNT(DISTINCT machine_hash) FROM reports) AS machines,
              (SELECT COUNT(*) FROM (SELECT 1 FROM report_devices GROUP BY bus, vendor_id, device_id)) AS devices`,
    ),
    env.DB.prepare(
      `SELECT id, created_at, machine_vendor, machine_product, machine_version, kernel_package, kernel, overall
         FROM reports ORDER BY created_at DESC LIMIT 10`,
    ),
  ]);
  return json({ ...(totals.results[0] as object), recent: recent.results });
}
