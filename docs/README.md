# Фильмоскоп — пакет документации (2026-12-02)

## Документы
- `01-filmoskop-outline.md`: аутлайн проекта.
- `02-eth-proto-pinmap.md`: распиновка прототипа на ESP32-P4-ETH (v1).
- `03-dlp2000-startup.md`: старт DLPC2607 и подача видео.
- `04-carrier.md`: переходник ETH ↔ EVM (rev A): механика, питание, сигналы, открытые вопросы.
- `wiring/index.html`: интерактивная схема проводов прототипа (две макетки, EVM, цвета дюпонов). Открыть в браузере.

## notes/
- `toolchain.md`: окружение прошивки: версии, сборка, прошивка, почему std и такой nightly.
- `debugging.md`: план отладки: USB-Serial-JTAG на GPIO24/25, OpenOCD + gdb, GDB-стаб и core dump через UART.
- `content.md`: контент на SD-карте: диафильмы, видео MJPEG, ограничения JPEG-декодера P4.

## datasheets/
- `PN532_C1_NXP_datasheet.pdf`: NXP PN532, даташит чипа.
- `adafruit-pn532-rfid-nfc_guide.pdf`: гайд Adafruit по PN532 (протокол, примеры).
- `AS5600_ams_datasheet.pdf`: ams AS5600.
- `ES8311_codec_datasheet.pdf`: аудиокодек на плате ESP32-P4-ETH.
- `beaglebone-black-srm.pdf`: BeagleBone Black SRM. Рис. 70 (с. 90): разметка кейпа, по ней стоят P1/P2 и отверстия EVM.
- `tidrs03.pdf`: сборочный чертёж EVM (TI): стойки M2.5, крепёж движка. Размеров платы нет.
- `ESP32-P4-ETH-details-size-…webp`: чертёж ETH с размерами (Waveshare).
- `ESP32-P4-ETH-details-intro-…webp`: фото ETH сверху и снизу: microSD, кнопки, разъём динамика.
- `ESP32-P4-ETH-mechanical.pdf`: механический чертёж ETH (Waveshare, 2025-12-19): отверстия, высоты RJ45, USB-C и гребёнки.

## dlp2000-reference/
- `ti-python-scripts/`: официальные скрипты TI для EVM и библиотека `dlp_lightcrafter` (`lib/.../dpp2607.py`): полный набор регистров DLPC2607 с кодировкой полей. Лицензия BSD (TI).
- `rpi-dpi-example/`: Raspberry Pi DPI18 → DLP2000: тайминги (`config.projector`) и последовательность I2C (`rc.local`). BSD-2.
- `dlpc2607-cpp-driver/`: минимальный C++ драйвер (park → reset → источник/разрешение/формат → LED). GPL-3.
- `piprojector-adapter/`: схема адаптера Pi Zero ↔ DLP2000EVM (MickMake, rev 2.1). Пример разводки HOST_PRESENTZ, I2C и питания. GPL-3.

## Не скачалось
Скачать отсюда не удалось: хосты TI, Waveshare, Espressif, Adafruit CDN, Vishay и Elechouse закрыты для этой сессии. Эти документы нужно забрать руками:
- **DLPDLCR2000EVM User's Guide (DLPU049):** https://www.ti.com/lit/pdf/dlpu049. Нужен рис. 13 с распиновкой P1/P2. -  скачал
- **DLPC2607 datasheet (DLPS030):** https://www.ti.com/lit/pdf/dlps030 - 404
- **DLPC2607 Programmer's Guide (DLPU013):** https://www.ti.com/lit/pdf/dlpu013 - скаачал
- **Схема EVM (TIDRS01):** https://www.ti.com/lit/pdf/tidrs01 - скачал
- **DLP2000 DMD datasheet:** https://www.ti.com/product/DLP2000 (раздел Technical documentation) - 404
- **ESP32-P4-ETH, схема Waveshare:** https://files.waveshare.com/wiki/ESP32-P4-ETH/ESP32-P4-ETH-datasheet.pdf - скачал
- **ESP32-P4-ETH, распиновка гребёнки (chiptron):** https://chiptron.cz/pinouty/waveshare-esp32-p4-eth-pinout/
- **ESP32-P4 datasheet и TRM:** https://www.espressif.com/en/support/documents/technical-documents (фильтр ESP32-P4)
- **Adafruit AS5600, гайд:** https://learn.adafruit.com/adafruit-as5600-magnetic-angle-sensor (там же раздел Downloads со схемой) - скчал
- **PN532 V3, мануал Elechouse:** https://www.elechouse.com/elechouse/images/product/PN532_module_V3/PN532_%20Manual_V3.pdf
- **TSOP4838:** даташит Vishay серии TSOP48.. (документ 82459) на vishay.com
