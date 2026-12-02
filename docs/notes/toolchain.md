# Прошивка: окружение и сборка

## Структура репозитория
| Путь | Что | Где собирается |
|---|---|---|
| `Cargo.toml` | хост-workspace: `core`, `dlpc2607` | хост, `cargo test` из корня |
| `core/` | `filmoskop-core`, `no_std`: логика сессии и скролла | хост + таргет |
| `dlpc2607/` | `no_std` драйвер I2C-команд DLPC2607 поверх `embedded-hal` 1.0 | хост + таргет |
| `firmware/` | отдельный workspace, IDF-приложение (`esp-idf-svc`) | только `riscv32imafc-esp-espidf` |
| `scripts/bootstrap.sh` | ставит утилиты фиксированных версий в `.tools/` | |
| `scripts/flash.sh` | cargo runner: прошивка + монитор | |

`firmware` вынесен в отдельный workspace: у него свой таргет и `build-std`, которые не должны попадать в хостовые сборки и тесты.

## Что зафиксировано и где
| Что | Версия | Где зафиксировано | Куда ставится |
|---|---|---|---|
| Rust | `nightly-2026-10-14` + `rust-src` | `rust-toolchain.toml` | `~/.rustup`, rustup ставит сам |
| ESP-IDF | `v5.5.6` | `firmware/.cargo/config.toml` (`ESP_IDF_VERSION`) | `firmware/.embuild/`, ставит `esp-idf-sys` при первой сборке |
| Python для IDF | 3.13.3 | `.python-version` (pyenv) | системный pyenv |
| `espflash` | 4.7.0 | `scripts/bootstrap.sh` | `.tools/bin` |
| `ldproxy` | 0.3.5 | `scripts/bootstrap.sh` | `.tools/bin` |
| Rust-зависимости | | `Cargo.lock`, `firmware/Cargo.lock` | |
| Конфиг IDF | | `firmware/sdkconfig.defaults` | |

`.tools/`, `target/`, `firmware/.embuild/` в `.gitignore`. Путь к утилитам прописан в `firmware/.cargo/config.toml` относительно проекта, `PATH` менять не нужно.

## Предусловия (ставятся руками один раз)
`rustup`, `just`, `git`, `cmake`, `ninja`, `pyenv` с Python 3.13.3 (`pyenv install 3.13.3`). Python 3.14 не используем: ESP-IDF 5.5 вышел раньше него.

## Команды
Всё через `just` (`justfile` в корне), список рецептов: `just`.
```sh
just bootstrap     # nightly + espflash/ldproxy в .tools/
just test          # хостовые тесты core и dlpc2607
just build         # прошивка; первая сборка 10–20 мин: качает IDF и собирает std
just flash         # сборка + прошивка + монитор (scripts/flash.sh)
just monitor       # только монитор
just board-info    # чип, ревизия, flash
just check         # тесты + clippy + fmt --check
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

## Обновление версий
Версии поднимать осознанно, по одной: дата nightly в `rust-toolchain.toml`, `ESP_IDF_VERSION` (после смены: `cargo clean` в `firmware/`), версии в `bootstrap.sh` и в таблице выше.

