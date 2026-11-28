CREATE TABLE reports (
  id              TEXT PRIMARY KEY,
  created_at      INTEGER NOT NULL,
  machine_hash    TEXT NOT NULL,
  client          TEXT,
  os_build        TEXT,
  kernel          TEXT NOT NULL,
  kernel_package  TEXT,
  cpu_vendor      TEXT,
  cpu_model       TEXT,
  x86_level       TEXT,
  desktop         TEXT,
  session_type    TEXT,
  machine_vendor  TEXT,
  machine_product TEXT,
  machine_version TEXT,
  board_name      TEXT,
  bios_version    TEXT,
  chassis         TEXT,
  overall         TEXT,
  comment         TEXT,
  packages        TEXT NOT NULL DEFAULT '[]'
);
-- One report per machine per kernel: resubmitting replaces the old one.
CREATE UNIQUE INDEX reports_machine_kernel ON reports (machine_hash, kernel);
CREATE INDEX reports_machine_name ON reports (machine_vendor, machine_version, machine_product);
CREATE INDEX reports_created ON reports (created_at DESC);

CREATE TABLE report_devices (
  report_id    TEXT NOT NULL REFERENCES reports (id) ON DELETE CASCADE,
  bus          TEXT NOT NULL,
  vendor_id    TEXT NOT NULL,
  device_id    TEXT NOT NULL,
  subvendor_id TEXT,
  subdevice_id TEXT,
  class        TEXT,
  category     TEXT NOT NULL,
  vendor_name  TEXT,
  device_name  TEXT,
  driver       TEXT,
  status       TEXT,
  note         TEXT
);
CREATE INDEX report_devices_device ON report_devices (bus, vendor_id, device_id);
CREATE INDEX report_devices_report ON report_devices (report_id);

CREATE TABLE report_checks (
  report_id TEXT NOT NULL REFERENCES reports (id) ON DELETE CASCADE,
  check_id  TEXT NOT NULL,
  status    TEXT NOT NULL,
  note      TEXT
);
CREATE INDEX report_checks_report ON report_checks (report_id);
