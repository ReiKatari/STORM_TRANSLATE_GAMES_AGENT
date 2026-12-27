# Сторонние компоненты и лицензии (Third-Party Licenses)

Настоящий документ перечисляет прямые зависимости Rust, встроенные шрифты и число транзитивных пакетов, зафиксированных в `Cargo.lock`.

## 1. Прямые зависимости Rust (`Cargo.toml`)

| Пакет | Версия | Лицензия | Назначение |
| --- | --- | --- | --- |
| `tao` | `0.38` | Apache-2.0 | Windowing and native event loop |
| `wry` | `0.58` | Apache-2.0 OR MIT | WebView2 integration |
| `tokio` | `1.45` | MIT | Async runtime and subprocess orchestration |
| `serde / serde_json` | `1.0` | MIT OR Apache-2.0 | Serialization |
| `chrono` | `0.4` | MIT OR Apache-2.0 | Date/time formatting |
| `sha2` | `0.10` | MIT OR Apache-2.0 | SHA-256 cryptographic hashing |
| `base64` | `0.22` | MIT OR Apache-2.0 | Base64 encoding/decoding |
| `image` | `0.25` | MIT OR Apache-2.0 | PNG/JPEG/BMP/ICO decoding and visual annotator |
| `rfd` | `0.15` | MIT | Native Windows file/folder dialogs |
| `open` | `5.3` | MIT | Shell path/URL opener |
| `regex` | `1` | MIT OR Apache-2.0 | Regular expressions |
| `zip` | `2` | MIT | ZIP archive reading and writing |
| `encoding_rs` | `0.8.35` | Apache-2.0 OR MIT (portions MPL-2.0) | Legacy/international text codecs |
| `flate2` | `1.1` | MIT OR Apache-2.0 | Zlib/Deflate compression |
| `crc32fast` | `1.5` | MIT OR Apache-2.0 | Hardware-accelerated CRC32 |
| `windows-sys` | `0.61` | MIT OR Apache-2.0 | Win32 API bindings (DPAPI, WinHTTP, WinTrust, Shell, DWM) |
| `winres` | `0.1` | MIT | Windows resource/icon/manifest embedding |

Всего пакетов в графе `Cargo.lock`: **395** (см. `Cargo.lock` для точных версий и контрольных сумм).

## 2. Встроенные оффлайн-шрифты (`assets/fonts/`, SIL Open Font License 1.1)

Все встроенные гарнитуры WOFF2/TTF распространяются по лицензии **SIL Open Font License 1.1 (SIL OFL 1.1)**:

- **Inter Variable** - SIL OFL 1.1
- **Plus Jakarta Sans** - SIL OFL 1.1
- **Geist Sans** - SIL OFL 1.1
- **Manrope** - SIL OFL 1.1
- **Outfit** - SIL OFL 1.1
- **Montserrat** - SIL OFL 1.1
- **Rubik** - SIL OFL 1.1
- **Rajdhani** - SIL OFL 1.1
- **JetBrains Mono** - SIL OFL 1.1
- **Cascadia Code** - SIL OFL 1.1

Краткие условия SIL OFL 1.1: свободное использование, встраивание и распространение в составе ПО при условии сохранения уведомления об авторских правах и запрета продажи шрифтов как отдельного продукта.

## 3. Установщик StormInstaller (.NET Windows Forms)

- **Microsoft .NET Desktop Runtime / Windows Forms** - MIT License (Microsoft Corporation).
- **Microsoft Edge WebView2 Runtime** - системный компонент Windows (Microsoft Corporation).

## 4. Краткие тексты лицензий и уведомления о правах

### MIT License (Rust crates, .NET Windows Forms)
Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files, to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, subject to the inclusion of the original copyright and permission notice. THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND.

### Apache License 2.0 (`tao`, `wry`, dual-licensed crates)
Licensed under the Apache License, Version 2.0 (https://www.apache.org/licenses/LICENSE-2.0). Unless required by applicable law or agreed to in writing, software distributed under the License is distributed on an "AS IS" BASIS, WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND.

### Mozilla Public License 2.0 (`encoding_rs` portions, transitive crates)
Covered under the Mozilla Public License, v. 2.0 (https://mozilla.org/MPL/2.0/). Source code of unmodified MPL-2.0 crates is available at https://crates.io/ in the exact versions pinned by `Cargo.lock`.

### SIL Open Font License 1.1 (Bundled WOFF2/TTF Fonts)
Copyright holders: Rasmus Andersson (Inter), Tokotype (Plus Jakarta Sans), Vercel (Geist), Mikhail Sharanda (Manrope), Rodrigo Fuenzalida (Outfit), Julieta Ulanovsky (Montserrat), Hubert & Fischer (Rubik), Indian Type Foundry (Rajdhani), JetBrains s.r.o. (JetBrains Mono), Microsoft Corporation (Cascadia Code). Licensed under SIL OFL 1.1 (https://openfontlicense.org/): free to embed and redistribute with software; fonts may not be sold by themselves.
