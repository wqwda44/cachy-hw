# cachy-hw

Публичная база совместимости железа для CachyOS: пользователи отправляют анонимные отчёты о том,
что работает на их машине, а сайт позволяет найти устройство или ноутбук и посмотреть,
как оно ведёт себя на разных версиях ядра.

```
client/   cachy-hw — CLI на Rust: собирает данные, спрашивает оценки, отправляет отчёт
server/   Cloudflare Worker + D1: API и сайт с поиском
```

## Клиент

```sh
cd client
cargo build --release
./target/release/cachy-hw probe            # что будет собрано (ничего не отправляет)
./target/release/cachy-hw probe --json
./target/release/cachy-hw report           # оценить устройства и отправить
./target/release/cachy-hw report --save r.json
./target/release/cachy-hw submit r.json
```

Адрес сервера задаётся через `--server URL` или `CACHY_HW_SERVER` (по умолчанию `https://cachy-hw.cachy-hw-server.workers.dev`; для локального сервера — `--server http://127.0.0.1:8787`).

### Что собирается

- PCI и USB устройства: vendor/device/subsystem ID, класс, привязанный драйвер, названия из `hwdata`.
- DMI: производитель, модель, плата, версия BIOS, тип корпуса.
- Ядро и пакет ядра, модель CPU и уровень x86-64, DE и тип сессии, версии ключевых пакетов
  (mesa, linux-firmware, nvidia-utils, pipewire…).
- `machine_hash` — sha256 от `/etc/machine-id` с солью. Нужен только для того, чтобы повторный
  отчёт с той же машины на том же ядре заменял предыдущий.

**Не собирается:** серийные номера, MAC-адреса, hostname, имя пользователя, строки,
которые устройства сообщают о себе. Перед отправкой клиент показывает весь JSON.

## Сервер

```sh
cd server
npm install
npm run db:migrate:local
npm run dev                                 # http://localhost:8787
```

Деплой:

```sh
npx wrangler d1 create cachy-hw             # вписать database_id в wrangler.toml
npm run db:migrate:remote
npm run deploy
```

### API

| Метод | Путь | Что делает |
|---|---|---|
| POST | `/api/reports` | принять отчёт, вернуть `{id, url}` |
| GET | `/api/reports/:id` | отчёт целиком |
| GET | `/api/devices?q=&category=` | поиск устройств (по названию, драйверу или `vvvv:dddd`) |
| GET | `/api/devices/:bus/:vendor/:device` | сводка по устройству, разбивка по ядрам, отчёты |
| GET | `/api/machines?q=` | поиск машин по модели |
| GET | `/api/stats` | счётчики и последние отчёты |

### Защита от спама

- Не больше 5 отчётов в минуту с одного IP (Cloudflare Rate Limiting binding `SUBMIT_LIMITER`).
- Не больше 20 отчётов в сутки с одной машины (`machine_hash`).
- Повторный отчёт с той же машины на том же ядре заменяет предыдущий.

## Журнал ядра

Клиент берёт предупреждения и ошибки ядра текущей загрузки (`journalctl -k -b -p warning`) и
прикладывает к устройству только строки, которые начинаются с его драйвера и адреса
(`amdgpu 0000:04:00.0: …`), а для Bluetooth — строки `Bluetooth: hci0: …`. Остальное, например
логи файрвола, в отчёт не попадает. Из оставшихся строк вычищаются MAC и IP адреса, UUID и
серийные номера; не больше 8 строк на устройство.

## Пакет

`packaging/PKGBUILD` собирает `cachy-hw-git` из репозитория: `cd packaging && makepkg -si`.

## Что дальше

- Модерация заметок и кнопка «пожаловаться».
- Вывод `chwd --list` в отчёте и подсказки «какой профиль chwd поставить» на странице устройства.
- Предложить проект команде CachyOS (например, как пункт в CachyOS Hello).
