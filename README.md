<p align="center">
  <img src="assets/icon.png" alt="STORM TRANSLATE GAMES AGENT" width="128" height="128"/>
</p>

<h1 align="center">STORM TRANSLATE GAMES AGENT</h1>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-Native-8b5cf6?style=for-the-badge&logo=rust&logoColor=white" alt="Rust Native"/>
  <img src="https://img.shields.io/badge/WebView2-Edge-06b6d4?style=for-the-badge" alt="WebView2 Edge"/>
  <img src="https://img.shields.io/badge/Tokio-Async-3b82f6?style=for-the-badge" alt="Tokio Async"/>
  <img src="https://img.shields.io/badge/STORM-Q18_Pinnacle-10b981?style=for-the-badge" alt="STORM Q18 Pinnacle"/>
  <img src="https://img.shields.io/badge/Windows-DPAPI-f59e0b?style=for-the-badge" alt="Windows DPAPI"/>
  <img src="https://img.shields.io/badge/CAT-TMX_%2F_TBX_%2F_XLIFF-6366f1?style=for-the-badge" alt="CAT TMX / TBX / XLIFF"/>
  <img src="https://img.shields.io/badge/Languages-16-ec4899?style=for-the-badge" alt="Languages 16"/>
</p>

## Описание

**STORM TRANSLATE GAMES AGENT** - универсальное настольное приложение на Rust для Windows в единой дизайн-системе **STORM HYPER VELVET 2.0.0** (STORM TEAM). Программа объединяет два рабочих пространства: **Аудит QA** (полная проверка локализаций по стандарту **STORM Q18 Pinnacle**: 3 560 правил, 160 блоков, 56 гейтов, 50 измерений качества и 234 проверки линтера плюс анализ за пределами правил) и **Разбор игры** (извлечение и редактирование текста, текстур, субтитров, CAT-центр, инструменты реверс-инжиниринга, снятие региональных ограничений, патчи багов оригинала `1G` и безопасная сборка пропатченных копий).

<details>
<summary><strong>Скриншоты интерфейса</strong></summary>

<p align="center">
  <img src="assets/screenshots/01_qa_overview.png" alt="Главная панель аудита QA STORM TRANSLATE GAMES AGENT" width="900"/>
</p>
<p align="center">
  <img src="assets/screenshots/02_studio.png" alt="Рабочий режим Разбор игры и CAT-центр" width="900"/>
</p>
<p align="center">
  <img src="assets/screenshots/03_settings_about.png" alt="Настройки и вкладка О программе STORM TRANSLATE GAMES AGENT" width="900"/>
</p>

</details>

## Происхождение и форки

STORM TRANSLATE GAMES AGENT является полностью оригинальной разработкой STORM TEAM, созданной с нуля на Rust с нативной оболочкой Windows (tao + wry WebView2). Архитектура интерфейса, темы, акценты, встроенные офлайн-шрифты, системный трей, автообновление и единый установщик полностью соответствуют стандартам экосистемы STORM.

## Описание технологического стека

- **Нативное ядро на Rust**: многопоточный рантайм `tokio`, безопасный встроенный парсер `Ren'Py .rpa` на чистом Rust (без `pickle.loads`), строгая санитизация имен файлов из архивов, криптография `sha2`, сжатие `flate2`, `crc32fast`, обработка изображений `image`, работа с архивами `zip`, регулярные выражения `regex` и декодирование `encoding_rs`.
- **Отказоустойчивое хранилище и безопасность**: шифрование API-ключа переводчика через **Windows DPAPI** (`CryptProtectData` / `CryptUnprotectData`), маскирование ключа на границе IPC, атомарная запись через `sync_all` + `MoveFileExW` с уникальными временными файлами, резервная копия `settings.json.bak`, карантин поврежденных файлов, валидация IPC `open_path` и прямой запуск внешних утилит без командной оболочки.
- **Оболочка Windows**: `tao` и `wry` (WebView2 с изоляцией данных в `%LOCALAPPDATA%\STORM TRANSLATE GAMES AGENT` или `data/` рядом с маркером `.portable`), безрамочный заголовок с кнопкой сворачивания сайдбара, 28-пиксельная нижняя строка состояния и синхронизация профиля экосистемы STORM, чистые заголовки панели задач, кастомный системный трей на 16 языках без белых рамок и нативный Win32 `TaskbarController`.
- **Интерфейс**: 100% офлайн HTML/CSS/JS с 34 встроенными WOFF2-шрифтами (без внешних CDN), 9 канонических тем оформления, 13 акцентов, 11 шрифтов (`Century Gothic` по умолчанию), изменяемое по размеру 4-вкладочное окно настроек (`Оформление`, `Система`, `Резервная копия`, `О программе`), живой предпросмотр, интерактивная инструкция (`F1`), полная поддержка RTL (`ar`/`ur`) и 16 языков в алфавитном порядке на родном языке.
- **Автообновление и установщик**: тихая проверка обновлений при запуске через два зеркала (**STORM GAMES WORLD** и **GitHub**), проверка HTTPS-хостов, SHA-256 и цифровой подписи Authenticode (`WinVerifyTrust`), плюс единый установщик **STORM INSTALLER** на .NET Windows Forms (стандартный и портативный режимы, тихая установка `/S` и чистое удаление).

## Ключевые возможности

- **Полный аудит качества Q18 Pinnacle**: автоматическая проверка перетаскиваемой игры (папка проекта, ROM/ISO/CHD/EXE/архив, пачка игр или скриншоты) по 3 560 правилам, 160 блокам, 56 гейтам (`G-RULES` - `G-PINNACLE`), 50-мерной шкале качества (`Q0` - `Q18 Pinnacle`) и 234 проверкам линтера.
- **Анализ за пределами правил**: нативный CV-движок поиска заплат, дыр, утечек хромакея `#FF00FF`, обрезки текста, низкого контраста, мусора VRAM и сравнения `1G` против локализации, а также глубокий текстовый и бинарный линтер.
- **Профессиональный CAT-центр и симулятор VWF**: память переводов (`TM`) с fuzzy-поиском и `TMX`, глоссарий (`TBX`/`CSV`/`JSON`), экспорт и импорт `JSON`, `CSV`, `Gettext .PO`, `XLIFF`, `TMX`, `Atlas .TXT`, псевдолокализация и симулятор диалогового окна VWF для популярных платформ.
- **Разбор игры, текстуры и гибридный переводчик**: безопасный парсинг `Ren'Py .rpa`, `Blue Byte XLD`, `Westwood PAK/MIX`, `SSI DAX/GFFI`, `Infocom Z-Machine`, `AGOS GAMEPC`, `Bethesda BSA`, `Konami VRC7`, `PS1 TIM/ISO`, `MSBT`, `BMG`, `Godot`, `Unreal Locres`, `GameMaker`, `Unity`, пиксельный редактор текстур (`1x`-`12x`, `Undo`/`Redo`, слой `1G`) и переводчик (TM -> глоссарий -> Gemini, Claude, OpenAI, DeepSeek, OpenRouter, DeepL, Ollama/LM Studio, Google NMT).
- **Обратная разработка и патчи**: карты банков и энтропии, таблицы указателей, относительный поиск, аудит `.TBL`, HEX-просмотрщик, дизассемблеры (`6502`, `65816`, `Z80`, `M68K`, `x86-16`, `MIPS`, `ARM`, `PPC`, `SH-2`, `V810`, `WASM`), экспорт/применение `.IPS`/`.BPS`/`.UPS` и `Hex/Archive Diff`.
- **Тихий фоновый режим**: все проверки, сборка, распаковка архивов, OCR и тестовый запуск эмуляторов выполняются скрыто с пониженным приоритетом ЦП и без звука (`CREATE_NO_WINDOW`, `BELOW_NORMAL_PRIORITY_CLASS`, `STORM_QA_HIDDEN=1`, `SDL_AUDIODRIVER=dummy`).

## Поддерживаемые платформы и форматы

- **Операционная система**: Windows 10 / Windows 11 (64-bit, Microsoft Edge WebView2 Runtime).
- **Форматы поставки**: подписанный установщик `Setup.exe` и портативный архив `Portable.zip`.
- **Платформы игр**: аркады, консоли, портативные системы, ПК, MS-DOS / eXoDOS (`.zip`, `.dosz`, `.7z`), мобильные, веб-игры и другие категории.
- **Локализация интерфейса, трея, установщика и документации**: 16 языков в алфавитном порядке на родном языке с автоопределением языка ОС и поддержкой RTL (`ar`/`ur`).

## Установка и запуск

- **Стандартная установка**: скачайте файл `Setup.exe` со страницы релизов GitHub или STORM GAMES WORLD и запустите мастер установки. Путь по умолчанию: `C:\Program Files\STORM TRANSLATE GAMES AGENT`. Тихая установка поддерживается флагом `/S`.
- **Портативный режим**: скачайте архив `Portable.zip`, распакуйте в любую папку и запустите `STORM TRANSLATE GAMES AGENT.exe`. Все данные и кэш WebView2 хранятся локально в папке `data/` рядом с маркером `.portable`, без записей в реестр.
- **Сборка из исходного кода**: при наличии Rust toolchain и Microsoft Edge WebView2 Runtime выполните `cargo build --release` в корне проекта и запустите собранный исполняемый файл.
- **Сворачивание в трей**: включено по умолчанию и настраивается в `Настройки -> Система`.

## Благодарности

- **Программы и утилиты**: STORM INSTALLER (.NET Windows Forms), встроенный мастер настройки, фоновые эмуляторы и инструменты OCR.
- **Технологии и библиотеки**: Rust, Tokio, tao, wry (Microsoft Edge WebView2), serde, serde_json, chrono, sha2, base64, image, rfd, open, regex, zip, encoding_rs, flate2, crc32fast, windows-sys и Windows DPAPI.
- **Форматы и сервисы**: Ren'Py .rpa, Blue Byte XLD, Westwood PAK/MIX, SSI DAX/GFFI, Infocom Z-Machine, AGOS GAMEPC, Bethesda BSA, Konami VRC7, PS1 TIM/ISO, MSBT, BMG, Godot, Unreal Locres, GameMaker, Unity, TMX, TBX, XLIFF, Gettext PO, IPS/BPS/UPS и провайдеры перевода (Gemini, Claude, OpenAI, DeepSeek, OpenRouter, DeepL, Ollama, LM Studio, Google NMT).
- **Дизайн-система и экосистема**: STORM HYPER VELVET 2.0.0, стандарты STORM TEAM, стандарт локализации STORM Q18 Pinnacle и инфраструктура обновлений STORM GAMES WORLD и GitHub.

## Локализация и описание на 16 языках

<details>
<summary><strong>Deutsch</strong></summary>

<div>

**Universelles Rust-Studio für Q18-Pinnacle-Lokalisierungs-QA, Spiel-Zerlegung, CAT-Übersetzung und Reverse Engineering**

- Vollständiges QA-Audit nach STORM Q18 Pinnacle (3 560 Regeln, 160 Blöcke, 56 Gates, 50D-Bewertung, 234 Prüfungen) plus natives CV-Scanning
- Sichere reine Rust-Implementierung für Ren'Py .rpa ohne pickle.loads, Windows-DPAPI-Schlüsselschutz und strenge Dateinamensbereinigung
- CAT-Zentrum (TMX/TBX/PO/XLIFF), VWF-Dialogsimulator, Pixel-Textureditor (1x-12x), Disassembler, IPS/BPS/UPS-Patches und Hex/Archive Diff
- 9 Themen, 13 Akzente, 11 Offline-Schriftarten (Century Gothic Standard), 16 Sprachen (inkl. RTL), System-Tray und stille Auto-Updates

Starten Sie Setup.exe für die Installation in C:\Program Files\STORM TRANSLATE GAMES AGENT oder entpacken Sie Portable.zip.

</div>

</details>

<details>
<summary><strong>English</strong></summary>

<div>

**All-in-one Rust desktop suite for Q18 Pinnacle localization QA, game deconstruction, CAT translation, and reverse engineering**

- Full STORM Q18 Pinnacle auditing (3,560 rules, 160 blocks, 56 gates, 50D scorecard, 234 linter checks) plus native CV and text scanning
- Memory-safe pure-Rust Ren'Py .rpa parser (zero pickle.loads), strict archive sanitization, Windows DPAPI API key encryption, and shell-free subprocess launches
- CAT workbench (TMX/TBX/PO/XLIFF), VWF dialogue simulator, 1x-12x pixel texture editor, disassemblers, IPS/BPS/UPS patches, and Hex/Archive Diff
- 9 themes, 13 accents, 11 offline embedded fonts (Century Gothic default), 16 alphabetical languages (with RTL), themed tray, and dual-mirror silent auto-updates

Run Setup.exe to install into C:\Program Files\STORM TRANSLATE GAMES AGENT or extract Portable.zip and launch STORM TRANSLATE GAMES AGENT.exe.

</div>

</details>

<details>
<summary><strong>Español</strong></summary>

<div>

**Suite universal en Rust para QA de localización Q18 Pinnacle, análisis de juegos, traducción CAT e ingeniería inversa**

- Auditoría completa STORM Q18 Pinnacle (3 560 reglas, 160 bloques, 56 puertas, escala 50D, 234 comprobaciones) con escaneo CV nativo
- Analizador seguro de .rpa en Rust puro (sin pickle.loads), cifrado Windows DPAPI y sanitización estricta de nombres de archivo
- Centro CAT (TMX/TBX/PO/XLIFF), simulador VWF, editor de texturas (1x-12x), desensambladores, parches IPS/BPS/UPS y Hex/Archive Diff
- 9 temas, 13 acentos, 11 fuentes offline, 16 idiomas (con RTL), bandeja del sistema y actualizaciones automáticas silenciosas

Ejecute Setup.exe o extraiga Portable.zip para iniciar STORM TRANSLATE GAMES AGENT.exe.

</div>

</details>

<details>
<summary><strong>Français</strong></summary>

<div>

**Suite Rust tout-en-un pour l'audit QA Q18 Pinnacle, l'extraction de jeux, la traduction CAT et la rétro-ingénierie**

- Audit complet STORM Q18 Pinnacle (3 560 règles, 160 blocs, 56 portes, score 50D, 234 vérifications) avec analyse CV native
- Analyseur .rpa sûr en Rust pur (sans pickle.loads), chiffrement Windows DPAPI et assainissement strict des archives
- Centre CAT (TMX/TBX/PO/XLIFF), simulateur VWF, éditeur de textures (1x-12x), désassembleurs, patchs IPS/BPS/UPS et Hex/Archive Diff
- 9 thèmes, 13 accents, 11 polices hors ligne, 16 langues (dont RTL), zone de notification et mises à jour silencieuses

Lancez Setup.exe ou extrayez Portable.zip pour exécuter STORM TRANSLATE GAMES AGENT.exe.

</div>

</details>

<details>
<summary><strong>Italiano</strong></summary>

<div>

**Suite Rust completa per audit QA Q18 Pinnacle, estrazione giochi, traduzione CAT e reverse engineering**

- Audit completo STORM Q18 Pinnacle (3 560 regole, 160 blocchi, 56 gate, punteggio 50D, 234 controlli) con scansione CV nativa
- Parser .rpa sicuro in Rust puro (senza pickle.loads), crittografia Windows DPAPI e sanitizzazione rigorosa degli archivi
- Centro CAT (TMX/TBX/PO/XLIFF), simulatore VWF, editor texture (1x-12x), disassembler, patch IPS/BPS/UPS e Hex/Archive Diff
- 9 temi, 13 accenti, 11 font offline, 16 lingue (con RTL), system tray e aggiornamenti automatici silenziosi

Avvia Setup.exe o estrai Portable.zip per eseguire STORM TRANSLATE GAMES AGENT.exe.

</div>

</details>

<details>
<summary><strong>Português (Brasil)</strong></summary>

<div>

**Suíte Rust completa para auditoria QA Q18 Pinnacle, extração de jogos, tradução CAT e engenharia reversa**

- Auditoria completa STORM Q18 Pinnacle (3 560 regras, 160 blocos, 56 portas, nota 50D, 234 verificações) com varredura CV nativa
- Parser .rpa seguro em Rust puro (sem pickle.loads), criptografia Windows DPAPI e sanitização rigorosa de arquivos
- Centro CAT (TMX/TBX/PO/XLIFF), simulador VWF, editor de texturas (1x-12x), desmontadores, patches IPS/BPS/UPS e Hex/Archive Diff
- 9 temas, 13 acentos, 11 fontes offline, 16 idiomas (com RTL), bandeja do sistema e atualizações automáticas silenciosas

Execute Setup.exe ou extraia Portable.zip para iniciar STORM TRANSLATE GAMES AGENT.exe.

</div>

</details>

<details>
<summary><strong>Tiếng Việt</strong></summary>

<div>

**Bộ công cụ Rust toàn diện kiểm tra QA Q18 Pinnacle, phân tích game, dịch CAT và dịch ngược**

- Kiểm tra đầy đủ chuẩn STORM Q18 Pinnacle (3 560 quy tắc, 160 khối, 56 cổng, điểm 50D, 234 phép kiểm) cùng quét CV bản địa
- Trình đọc .rpa bằng Rust thuần an toàn (không dùng pickle.loads), mã hóa khóa Windows DPAPI và lọc tên tệp nghiêm ngặt
- Trung tâm CAT (TMX/TBX/PO/XLIFF), mô phỏng VWF, trình sửa texture (1x-12x), disassembler, vá IPS/BPS/UPS và Hex/Archive Diff
- 9 giao diện, 13 màu nhấn, 11 phông offline, 16 ngôn ngữ (có RTL), khay hệ thống và cập nhật nền im lặng

Chạy Setup.exe hoặc giải nén Portable.zip rồi mở STORM TRANSLATE GAMES AGENT.exe.

</div>

</details>

<details>
<summary><strong>Беларуская</strong></summary>

<div>

**Універсальны камбайн на Rust для аўдыту лакалізацый Q18 Pinnacle, разбору гульняў, CAT-перакладу і рэверс-інжынірынгу**

- Поўны аўдыт па стандарце STORM Q18 Pinnacle (3 560 правіл, 160 блокаў, 56 гейтаў, ацэнка 50D, 234 праверкі) плюс натыўны CV-аналіз
- Бяспечны парсер .rpa на чыстым Rust (без pickle.loads), шыфраванне ключоў Windows DPAPI і строгая санітызацыя імёнаў файлаў у архівах
- CAT-цэнтр (TMX/TBX/PO/XLIFF), сімулятар VWF, піксельны рэдактар тэкстур (1x-12x), дызасэмблеры, патчы IPS/BPS/UPS і Hex/Archive Diff
- 9 тэм, 13 акцэнтаў, 11 афлайн-шрыфтоў (Century Gothic па змаўчанні), 16 моў (з RTL), сістэмны трэй і ціхія аўтаабнаўленні

Запусціце Setup.exe для ўстаноўкі або распакуйце Portable.zip і запусціце STORM TRANSLATE GAMES AGENT.exe.

</div>

</details>

<details>
<summary><strong>Русский</strong></summary>

<div>

**Универсальный комбайн на Rust для аудита локализаций Q18 Pinnacle, разбора игр, CAT-перевода и обратной разработки**

- Полный аудит по стандарту STORM Q18 Pinnacle (3 560 правил, 160 блоков, 56 гейтов, оценка 50D, 234 проверки) плюс нативный CV-анализ
- Безопасный парсер .rpa на чистом Rust (без pickle.loads), шифрование ключей Windows DPAPI и строгая санитизация имен файлов в архивах
- CAT-центр (TMX/TBX/PO/XLIFF), симулятор VWF, пиксельный редактор текстур (1x-12x), дизассемблеры, патчи IPS/BPS/UPS и Hex/Archive Diff
- 9 тем, 13 акцентов, 11 офлайн-шрифтов (Century Gothic по умолчанию), 16 языков (с RTL), системный трей и тихие автообновления

Запустите Setup.exe для установки в C:\Program Files\STORM TRANSLATE GAMES AGENT или распакуйте Portable.zip и откройте STORM TRANSLATE GAMES AGENT.exe.

</div>

</details>

<details>
<summary><strong>Українська</strong></summary>

<div>

**Універсальний комбайн на Rust для аудиту локалізацій Q18 Pinnacle, розбору ігор, CAT-перекладу та реверс-інжинірингу**

- Повний аудит за стандартом STORM Q18 Pinnacle (3 560 правил, 160 блоків, 56 гейтів, оцінка 50D, 234 перевірки) плюс нативний CV-аналіз
- Безпечний парсер .rpa на чистому Rust (без pickle.loads), шифрування ключів Windows DPAPI та сувора санітизація імен файлів в архівах
- CAT-центр (TMX/TBX/PO/XLIFF), симулятор VWF, піксельний редактор текстур (1x-12x), дизасемблери, патчі IPS/BPS/UPS і Hex/Archive Diff
- 9 тем, 13 акцентів, 11 офлайн-шрифтів (Century Gothic за замовчуванням), 16 мов (із RTL), системний трей і тихі автооновлення

Запустіть Setup.exe для встановлення або розпакуйте Portable.zip і запустіть STORM TRANSLATE GAMES AGENT.exe.

</div>

</details>

<details>
<summary><strong>اردو</strong></summary>

<div dir="rtl">

**Q18 Pinnacle گیم لوکلائزیشن QA، گیم ڈیکنسٹرکشن، CAT ترجمہ اور ریورس انجینئرنگ کے لیے مکمل Rust ڈیسک ٹاپ سوٹ**

- STORM Q18 Pinnacle معیار پر مکمل QA آڈٹ (3,560 قواعد، 160 بلاکس، 56 گیٹس، 50D اسکور کارڈ، 234 لنٹر چیکس) اور نیٹو CV اسکیننگ
- pickle.loads کے بغیر محفوظ خالص Rust پر مبنی Ren'Py .rpa پارسر، Windows DPAPI کلیدی خفیہ کاری اور سخت آرکائیو صفائی
- CAT ورک بینچ (TMX/TBX/PO/XLIFF)، VWF مکالمہ سمیلیٹر، 1x-12x پکسل ٹیکسچر ایڈیٹر، ڈس اسمبلرز، IPS/BPS/UPS پیچز اور Hex/Archive Diff
- 9 تھیمز، 13 ایکسینٹس، 11 آف لائن فونٹس، RTL سپورٹ کے ساتھ 16 زبانیں، سسٹم ٹرے اور خاموش خودکار اپ ڈیٹس

انسٹال کرنے کے لیے Setup.exe چلائیں یا Portable.zip نکال کر STORM TRANSLATE GAMES AGENT.exe شروع کریں۔

</div>

</details>

<details>
<summary><strong>العربية</strong></summary>

<div dir="rtl">

**حزمة Rust مكتبية شاملة لتدقيق توطين الألعاب Q18 Pinnacle وتفكيكها وترجمة CAT والهندسة العكسية**

- تدقيق جودة كامل وفق معيار STORM Q18 Pinnacle (3560 قاعدة و160 كتلة و56 بوابة وتقييم 50D و234 فحصا) مع فحص CV والنصوص
- محلل Ren'Py .rpa آمن بلغة Rust الخالصة دون pickle.loads مع تشفير مفاتيح API عبر Windows DPAPI وتعقيم صارم لأسماء الملفات
- مركز CAT متكامل (TMX/TBX/PO/XLIFF) ومحاكاة حوار VWF ومحرر خامات بكسلية (1x-12x) ومفككات شفرة ورقع IPS/BPS/UPS ومقارنة Hex/Archive Diff
- 9 سمات و13 لونا مميزا و11 خطا مدمجا دون اتصال و16 لغة مع دعم RTL كامل وأيقونة شريط مهام وتحديثات تلقائية صامتة

قم بتشغيل Setup.exe للتثبيت في Windows أو فك ضغط Portable.zip وتشغيل STORM TRANSLATE GAMES AGENT.exe.

</div>

</details>

<details>
<summary><strong>हिन्दी</strong></summary>

<div>

**Q18 Pinnacle गेम लोकलाइजेशन QA, गेम डीकंस्ट्रक्शन, CAT अनुवाद और रिवर्स इंजीनियरिंग के लिए संपूर्ण Rust डेस्कटॉप सूट**

- STORM Q18 Pinnacle मानक पर पूर्ण QA ऑडिट (3,560 नियम, 160 ब्लॉक, 56 गेट, 50D स्कोरकार्ड, 234 लिंटर जांच) और नेटिव CV स्कैनिंग
- बिना pickle.loads के सुरक्षित शुद्ध-Rust Ren'Py .rpa पार्सर, Windows DPAPI कुंजी एन्क्रिप्शन और सख्त आर्काइव सैनिटाइजेशन
- CAT वर्कबेंच (TMX/TBX/PO/XLIFF), VWF संवाद सिम्युलेटर, 1x-12x पिक्सेल टेक्सचर एडिटर, डिसअसेंबलर, IPS/BPS/UPS पैच और Hex/Archive Diff
- 9 थीम, 13 एक्सेंट, 11 ऑफलाइन एम्बेडेड फॉन्ट, RTL सहित 16 भाषाएं, सिस्टम ट्रे और शांत ऑटो-अपडेट

इंस्टॉल करने के लिए Setup.exe चलाएं या Portable.zip अनजिप करके STORM TRANSLATE GAMES AGENT.exe खोलें।

</div>

</details>

<details>
<summary><strong>বাংলা</strong></summary>

<div>

**Q18 Pinnacle গেম লোকালাইজেশন QA, গেম ডিকনস্ট্রাকশন, CAT অনুবাদ ও রিভার্স ইঞ্জিনিয়ারিংয়ের জন্য সম্পূর্ণ Rust ডেস্কটপ সুইট**

- STORM Q18 Pinnacle মানদণ্ডে সম্পূর্ণ QA অডিট (৩,৫৬০টি নিয়ম, ১৬০টি ব্লক, ৫৬টি গেট, ৫০ডি স্কোরকার্ড, ২৩৪টি লিন্টার চেক) এবং নেটিভ CV স্ক্যানিং
- pickle.loads ছাড়া নিরাপদ খাঁটি-Rust Ren'Py .rpa পার্সার, Windows DPAPI কী এনক্রিপশন এবং কঠোর আর্কাইভ স্যানিটাইজেশন
- CAT ওয়ার্কবেঞ্চ (TMX/TBX/PO/XLIFF), VWF ডায়ালগ সিমুলেটর, 1x-12x পিক্সেল টেক্সচার এডিটর, ডিসঅ্যাসেম্বলার, IPS/BPS/UPS প্যাচ ও Hex/Archive Diff
- ৯টি থিম, ১৩টি অ্যাকসেন্ট, ১১টি অফলাইন এম্বেডেড ফন্ট, RTL সমর্থনসহ ১৬টি ভাষা, সিস্টেম ট্রে এবং নীরব স্বয়ংক্রিয় আপডেট

ইনস্টল করতে Setup.exe চালান অথবা Portable.zip আনজিপ করে STORM TRANSLATE GAMES AGENT.exe চালু করুন।

</div>

</details>

<details>
<summary><strong>日本語</strong></summary>

<div>

**Q18 Pinnacle ローカライズQA、ゲーム解析、CAT翻訳、リバースエンジニアリングを統合したRust製デスクトップスイート**

- STORM Q18 Pinnacle 基準による完全なQA監査（3,560ルール、160ブロック、56ゲート、50Dスコア、234リント検査）およびネイティブCVスキャン
- pickle.loads 不使用の安全な純Rust製 Ren'Py .rpa パーサー、Windows DPAPI キー暗号化、厳格なアーカイブファイル名サニタイズ
- CATワークベンチ（TMX/TBX/PO/XLIFF）、VWF会話シミュレーター、1x-12x ピクセルテクスチャ編集、逆アセンブラ、IPS/BPS/UPSパッチ、Hex/Archive Diff
- 9テーマ、13アクセント、11種類のオフライン内蔵フォント、RTL対応を含む16言語、システムトレイ、サイレント自動更新

Setup.exe を実行してインストールするか、Portable.zip を展開して STORM TRANSLATE GAMES AGENT.exe を起動してください。

</div>

</details>

<details>
<summary><strong>简体中文</strong></summary>

<div>

**集 Q18 Pinnacle 本地化 QA 审计、游戏解包、CAT 翻译与逆向工程于一体的 Rust 桌面套件**

- 遵循 STORM Q18 Pinnacle 标准的完整 QA 审计（3,560 条规则、160 个区块、56 道门禁、50D 评分卡、234 项检查）及原生 CV 扫描
- 无 pickle.loads 的纯 Rust 安全 Ren'Py .rpa 解析器、Windows DPAPI 密钥加密与严格的压缩包文件名净化
- CAT 工作台（TMX/TBX/PO/XLIFF）、VWF 对话模拟器、1x-12x 像素纹理编辑器、反汇编器、IPS/BPS/UPS 补丁与 Hex/Archive Diff
- 9 套主题、13 种强调色、11 款离线内置字体、含 RTL 支持的 16 种语言、系统托盘与双镜像静默自动更新

运行 Setup.exe 安装，或解压 Portable.zip 后启动 STORM TRANSLATE GAMES AGENT.exe。

</div>

</details>
