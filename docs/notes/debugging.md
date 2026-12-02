# Отладка прошивки (план, ещё не настроено)

## Что есть сейчас
- **USB-C платы → CH343P → UART0 (GPIO37/38).** Только прошивка и логи (`just flash`, `just monitor`). JTAG через него не работает.

## JTAG: встроенный USB-Serial-JTAG
- **Пины:** GPIO24 = D−, GPIO25 = D+ (`USB_USJ_INT_PHY_D[MP]_GPIO_NUM` в `soc/esp32p4/.../io_mux_reg.h`, IDF v5.5.6). На гребёнке ETH это пины 19/20, в распиновке они оставлены свободными (`02-eth-proto-pinmap.md`).
- **Железо:** USB-кабель, подпаянный к гребёнке: D− → пин 19, D+ → пин 20, GND → любой GND платы. VBUS не подключать: плата питается от своего USB-C. Отдельный JTAG-адаптер не нужен.
- **Внешний JTAG (ESP-Prog и т.п.) не вариант:** пины MTCK/MTDO/MTDI/MTMS (GPIO2–5) заняты под RGB-шину DLP.

## Софт
- `openocd-esp32` `v0.12.0-esp32-20260831` и `riscv32-esp-elf-gdb` `17.1_20260402`. Версии зафиксированы в `tools/tools.json` нашей ESP-IDF v5.5.6 и ставятся по запросу через `idf_tools.py` в `firmware/.embuild/espressif/tools`, то есть так же воспроизводимо, как остальное окружение.
- **План рецептов `just`:**
  - `debug-server`: OpenOCD с `board/esp32p4-builtin.cfg`, GDB-порт 3333;
  - `gdb`: `riscv32-esp-elf-gdb` с ELF прошивки, `target remote :3333`.
- **IDE:** в RustRover Remote GDB к `localhost:3333`, symbol file = ELF из `firmware/target/riscv32imafc-esp-espidf/debug/`.

## Без пайки, через UART (CH343)
- **GDB-стаб.** GDB подключается к плате через тот же порт: при панике (`CONFIG_ESP_SYSTEM_PANIC_GDBSTUB`) или в рантайме по Ctrl+C (`CONFIG_ESP_SYSTEM_GDBSTUB_RUNTIME`). Включается в `sdkconfig.defaults`. Точек останова меньше, чем через JTAG.
- **Core dump во flash** (`CONFIG_ESP_COREDUMP_ENABLE_TO_FLASH`). После падения снимаем дамп с платы и разбираем на хосте (`espcoredump.py`): стек всех задач, регистры, переменные. Нужен раздел `coredump` в таблице разделов, то есть переход со `SINGLE_APP_LARGE` на свой `partitions.csv`.

## Оговорки
- **Оптимизация.** Dev-профиль сейчас `opt-level = "z"`, в отладчике многие переменные будут `<optimized out>`. Для отладки попробовать `opt-level = 1`, если влезет по размеру и скорости.
- **GPIO26/27.** Это второй встроенный USB PHY (USB OTG Full-Speed), а у нас на них R6/R7. Пока USB OTG FS не включён, конфликта нет. Если включить, RGB-шина сломается.

## Порядок, когда дойдём
1. Без железа: GDB-стаб + core dump (только конфиг и `partitions.csv`).
2. Подпаять USB-кабель к пинам 19/20 гребёнки.
3. Поставить OpenOCD и gdb через `idf_tools.py`, добавить рецепты `just`, записать версии в `toolchain.md`.
