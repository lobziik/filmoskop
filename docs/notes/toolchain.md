# Прошивка: окружение и сборка

## Структура репозитория
| Путь | Что | Где собирается |
|---|---|---|
| `Cargo.toml` | хост-workspace: `crates/*` + таблица линтов | хост, `cargo test` из корня |
| `crates/film-core/` | `no_std`: логика сессии и скролла | хост + таргет |
| `crates/dlpc2607/` | `no_std` драйвер I2C-команд DLPC2607 поверх `embedded-hal` 1.0 | хост + таргет |
| `firmware/` | отдельный workspace, IDF-приложение (`esp-idf-svc`) | только `riscv32imafc-esp-espidf` |
| `scripts/bootstrap.sh` | ставит утилиты фиксированных версий в `.tools/` | |
| `scripts/flash.sh` | cargo runner: прошивка + монитор | |
| `scripts/check_lints.py` | сверяет таблицы линтов хоста и прошивки, проверяет границу `unsafe` | |

`firmware` вынесен в отдельный workspace: у него свой таргет и `build-std`, которые не должны попадать в хостовые сборки и тесты.

## Что зафиксировано и где
| Что | Версия | Где зафиксировано | Куда ставится |
|---|---|---|---|
| Rust | `nightly-2026-10-14` + `rust-src` | `rust-toolchain.toml` | `~/.rustup`, rustup ставит сам |
| ESP-IDF | `v5.5.6` | `firmware/.cargo/config.toml` (`ESP_IDF_VERSION`) | `firmware/.embuild/`, ставит `esp-idf-sys` при первой сборке |
| Python для IDF и скриптов | 3.13.3 | `.python-version` | pyenv, ставит `just bootstrap` |
| `espflash` | 4.7.0 | `scripts/bootstrap.sh` | `.tools/bin` |
| `ldproxy` | 0.3.5 | `scripts/bootstrap.sh` | `.tools/bin` |
| `typos-cli` | 1.53.0 | `scripts/bootstrap.sh` | `.tools/bin` |
| `cargo-deny` | 0.22.2 | `scripts/bootstrap.sh` | `.tools/bin` |
| `cargo-mutants` | 27.1.0 | `scripts/bootstrap.sh` | `.tools/bin` |
| Freerouting (автотрассировка `hardware/carrier`) | 2.1.0, SHA-256 в скрипте | `scripts/bootstrap.sh` | `.tools/freerouting/` |
| KiCad (схема, плата, `kicad-cli`, `pcbnew`) | 10.0.x | ставится руками | `/Applications/KiCad` |
| Rust-зависимости | | `Cargo.lock`, `firmware/Cargo.lock` | |
| Конфиг IDF | | `firmware/sdkconfig.defaults` | |

- **Freerouting 2.1.0, а не новее:** версии 2.2–2.6 собраны под Java 25, а 2.1.0 работает на Java 21–24. Для этого релиза GitHub не публикует хеш, поэтому в `bootstrap.sh` записан SHA-256 файла, проверенного 2026-12-09. Запуск без GUI, без API-сервера и без телеметрии (флаги в `hardware/carrier/gen/route.py`).

`.tools/`, `target/`, `firmware/.embuild/` в `.gitignore`. `just` ставит `.tools/bin` первым в `PATH`. `ldproxy` прописан в `firmware/.cargo/config.toml` относительным путём.

## Предусловия (ставятся руками один раз)
`rustup`, `pyenv`, `just`, `git`, `cmake`, `ninja`. Python ставит `just bootstrap` через pyenv.
Для `just carrier` (плата): KiCad 10 в `/Applications/KiCad` и Java 21 или новее.
- **Почему pyenv, а не uv:** `embuild` вызывает голый `python3` из `PATH` и по его версии называет окружение IDF. Shim-ы pyenv читают `.python-version` везде: в `just`, в голом `cargo`, в IDE. Venv от uv был бы виден только через `just`, а IDE создала бы второе окружение IDF на системном 3.14.
- Python 3.14 не используем: ESP-IDF 5.5 вышел раньше него.

## Команды
Всё через `just` (`justfile` в корне), список рецептов: `just`.
```sh
just bootstrap     # nightly, Python (pyenv), утилиты в .tools/
just check         # гейт хоста: check_lints, fmt, clippy, тесты, typos
just check-fw      # гейт прошивки: fmt, clippy
just ci            # все гейты + cargo-deny
just mutants       # мутационные тесты crates/
just build         # прошивка; первая сборка 10–20 мин: качает IDF и собирает std
just flash         # сборка + прошивка + монитор (scripts/flash.sh)
just monitor       # только монитор
just board-info    # чип, ревизия, flash
ESPPORT=/dev/cu.usbmodemXXXX just flash   # принудительно задать порт
```
Порт платы espflash находит сам по VID/PID из `espflash_ports.toml` в корне (CH343P на ETH: `1a86:55d3`). Для другой платы добавить туда её `[[usb_device]]`.
`flash.sh` прошивает загрузчик и таблицу разделов, собранные IDF из нашего `sdkconfig`, а не встроенные в espflash.

## Плата
- Waveshare ESP32-P4-ETH, кремний **v3.2** (`espflash board-info`, 2026-12-02), flash 32 МБ, PSRAM 32 МБ.
- На macOS видна как `/dev/cu.usbmodem…`.
- Кремний ≥ v3, поэтому `CONFIG_ESP32P4_SELECTS_REV_LESS_V3` не нужен. Для платы с v1.x его нужно добавить в `sdkconfig.defaults`, иначе загрузчик откажется стартовать.

## Почему std и почему такой nightly
- Таргет tier 3: готовых `core`/`alloc`/`std` под него нет, nightly и `build-std` нужны в любом случае, даже без std. std даёт `std::fs` по SD через VFS, потоки на FreeRTOS и полный `esp-idf-svc`. Логика для хостовых тестов живёт в `no_std` крейтах.
- Nightly новее 2026-10-15 не собирает std под espidf: в std подняли `libc` до 0.2.191 (rust-lang/rust `b728431fca`), а там у espidf `stat` с полями `st_mtim`, std же ждёт `st_mtime`. Дату поднимать, только когда это починят в upstream.

## Линты
- Таблица `[workspace.lints]` в корневом `Cargo.toml`, копия в `firmware/Cargo.toml` (у прошивки свой workspace, наследовать нельзя). `check_lints.py` падает, если копии разошлись. Единственное отличие: `unsafe_code` в прошивке `deny`, а не `forbid`, иначе не работает `#[expect]` на `mod ffi`.
- `clippy.toml`, `rustfmt.toml` в корне действуют и на прошивку: инструменты ищут их вверх по каталогам. Опции `rustfmt.toml` нестабильные, работают на nightly.
- `crates/*` дополнительно запрещают неявную арифметику, индексацию и float (`#![cfg_attr(not(test), deny(...))]`).
- Miri не используем: в `crates/` `unsafe_code = "forbid"`, UB взяться неоткуда, а FFI прошивки Miri не исполняет.

## Обновление версий
Версии поднимать осознанно, по одной: дата nightly в `rust-toolchain.toml`, `ESP_IDF_VERSION` (после смены: `cargo clean` в `firmware/`), версии в `bootstrap.sh` и в таблице выше.

