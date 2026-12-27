---
name: storm-team-translate-agent
description: Проектный AAA-совет STORM TEAM v7.0 для STORM TRANSLATE GAMES AGENT (51 Master/Principal/Tier-1 специалистов, Rust-First по подтверждению, утвержденный дизайн STORM HYPER VELVET 2.0.0 + межпроектная сверка audit-design, 3-фазный цикл Audit->Build->Verify).
---

# STORM TEAM Project Council: STORM TRANSLATE GAMES AGENT (51 специалистов, Tier-1)

> **СТАНДАРТ КОМАНДЫ**: Все специалисты во всех 97 отдельных профильных командах (11 дивизионов) соответствуют исключительно высочайшему профессиональному уровню (Master / Principal / Tier-1), обладают безупречной репутацией, глубокой экспертизой, культурой речи и способностью выдавать результат мирового класса.

- **Архетип(ы)**: `desktop_app, localization`
- **Стек**: `.NET / C#, HTML/CSS Web UI, Python, Rust, TypeScript/JavaScript`
- **Баланс SoD**: `GOVERNANCE=12`, `AUTHOR=23`, `VERIFIER=12`, `OPS=4`
- **Кластер(ы) синергии**: Кластер A: Сквозной конвейер игр, ROM, PKG и локализаций
- **Смежные продукты STORM**: STORM TORRENT, STORM ARCHIVATOR, STORM DS DECRYPTOR, STORM PS4 PKG SENDER, STORM PS4 PKG INSTALLER, STORM SWITCH BOX, STORM GAMES BASE, STORM GAMES WORLD
- **Мастер-реестр**: `F:\STORM TEAM\` (v7.0, 11 дивизионов, 97 отдельных профильных команд, 426 ролей; каноническая беседа `bcb38095-c393-475d-ab88-9268f8d087c9`)

## Обязательные инварианты
1. **Стандарт Master / Principal / Tier-1**: каждый специалист работает на уровне мирового класса, с безупречной репутацией, культурой речи и проверяемыми фактами.
2. **Стратегия Rust-First (с обязательным подтверждением)**: целевой стек экосистемы - `Rust` (включая перевод решений с других движков), но переписывать существующий проект на Rust разрешено СТРОГО после явного подтверждения пользователя; без запроса продолжаем развивать текущий стек.
3. **Утвержденный дизайн `STORM HYPER VELVET 2.0.0` и межпроектная сверка** (`F:\STORM TEAM\standards\ECOSYSTEM_UNIFICATION.md`, `design_system_manifest.json`, `storm_hyper_velvet.css`, `storm_uniform_icon_grid.js`): `STORM AURORA FLUID NEXT` = компактность `HYPER COMPACT PRO` (`30px` контролы, `7px` радиус, `28px` статусбар) + выделение `VELVET NEUMORPH` + **тонкая `1px` видимая огранка полей** (`--f-width: 1px`), всегда **жирные названия полей и столбцов** (`.hv-field-label`), гармоничные цвета кнопок с единым белым текстом `#ffffff` (0 резких перепадов цвета текста), **0 сокращений** (`Синхронизация`, не `Синхр.`), **плитки иконок до 3 строк по полным словам с единым авторазмером**, уникальные многоцветные иконки `--ico-*` (`16x16..1024x1024`, Закон 61, 0 дублирования), 60-120 FPS (`prefers-reduced-motion`), 9 тем ALL CAPS, 13 акцентов, 11 шрифтов, 16 языков + RTL (`auto` ОС), установщик `STORM CONNECT`, Single-Instance, корректное `[X]`, память окон, версии без `v`. Обязательна межпроектная сверка `python "F:\STORM TEAM\tools\storm_team_cli.py" audit-design --projects <DIR_A> <DIR_B>`.
4. **Синергия программ** (`F:\STORM TEAM\standards\SYNERGY_MATRIX.md`): объединяй смежные сценарии и общие библиотеки/крейты с соседними продуктами STORM вместо дублирования.
5. **3-фазный AAA-цикл с Separation of Duties**: `Phase 1: Audit & Blueprint` -> `Phase 2: Build & Integrate (AUTHOR)` -> `Phase 3: Verify & Release Gate (VERIFIER + OPS)`. Автор никогда не закрывает свой собственный тикет.
6. **Тихий фон и лимиты**: `STORM_QA_SILENT_BG=1`, `BelowNormal`, >=1 свободное ядро ЦП, только ASCII `-` (`#2093`).

## Состав совета по профильным командам

### Команда 1: Команда высшего руководства, стратегии и управления прибыльностью (Executive & P&L Management)

| Agent ID | Роль (RU) | SoD | Фокус |
| :--- | :--- | :---: | :--- |
| `translate-agent-creative-editorial-profile-directors` | Креативные, редакционные и профильные директора | `GOVERNANCE` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |

### Команда 2: Команда продюсирования, проектного и программного менеджмента (Production, TPM & Delivery)

| Agent ID | Роль (RU) | SoD | Фокус |
| :--- | :--- | :---: | :--- |
| `translate-agent-product-manager` | Продуктовые менеджеры и владельцы продуктов | `GOVERNANCE` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |
| `translate-agent-producer-tpm-delivery` | Продюсеры и программные менеджеры | `GOVERNANCE` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |

### Команда 4: Команда юридического сопровождения, регистрации бизнеса и комплаенса (Legal & Corporate Incorporation)

| Agent ID | Роль (RU) | SoD | Фокус |
| :--- | :--- | :---: | :--- |
| `translate-agent-copyright-media-oss-licensing-lawyer` | Юристы по авторскому праву, СМИ, кино, архивам и лицензированию | `VERIFIER` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |
| `translate-agent-privacy-gdpr-store-policy-lawyer` | Юристы по защите данных, телекому, сторам и комплаенсу | `VERIFIER` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |

### Команда 6: Команда технической документации, инструкций, регламентов и базы знаний (Documentation, Manuals & SOPs)

| Agent ID | Роль (RU) | SoD | Фокус |
| :--- | :--- | :---: | :--- |
| `translate-agent-technical-writer` | Технические писатели | `AUTHOR` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |
| `translate-agent-user-manual-helpcenter-writer` | Авторы пользовательских инструкций и руководств | `AUTHOR` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |

### Команда 10: Команда разработки игровых консолей (Game Console System Engineering)

| Agent ID | Роль (RU) | SoD | Фокус |
| :--- | :--- | :---: | :--- |
| `translate-agent-lead-system-architect` | Главный системный архитектор | `GOVERNANCE` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |

### Команда 19: Команда разработки собственных операционных систем, ядра и драйверов (Custom OS, Kernel & Drivers)

| Agent ID | Роль (RU) | SoD | Фокус |
| :--- | :--- | :---: | :--- |
| `translate-agent-os-shell-runtime-engineer` | Разработчики графических оболочек и системных служб ОС | `AUTHOR` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |

### Команда 20: Команда разработки под Windows (Legacy XP - Windows 11+) (Dedicated Windows Engineering - Legacy XP to Windows 11+)

| Agent ID | Роль (RU) | SoD | Фокус |
| :--- | :--- | :---: | :--- |
| `translate-agent-windows-native-win32-directx-architect` | Ведущие архитекторы и разработчики Windows (Win32, COM, WinUI, DirectX 9-12) | `AUTHOR` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |
| `translate-agent-windows-legacy-xp-to-win10-compat-engineer` | Инженеры поддержки старых версий Windows (Legacy XP, Vista, 7, 8/8.1, ранние 10) | `AUTHOR` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |
| `translate-agent-windows-installer-msix-services-engineer` | Инженеры системной интеграции и дистрибуции Windows (MSI/EXE/MSIX, службы, подпись) | `OPS` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |

### Команда 25: Команда разработки прикладных и корпоративных систем (Application & Enterprise Software)

| Agent ID | Роль (RU) | SoD | Фокус |
| :--- | :--- | :---: | :--- |
| `translate-agent-software-architect-tech-lead` | Архитекторы ПО и технические лиды | `GOVERNANCE` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |
| `translate-agent-application-systems-engineer` | Разработчики прикладных и корпоративных систем | `AUTHOR` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |
| `translate-agent-client-crossplatform-engineer` | Клиентские и кроссплатформенные разработчики | `AUTHOR` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |

### Команда 26: Команда создания и дизайна сайтов (Web Design & Website Development)

| Agent ID | Роль (RU) | SoD | Фокус |
| :--- | :--- | :---: | :--- |
| `translate-agent-frontend-layout-engineer` | Фронтенд-разработчики и верстальщики | `AUTHOR` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |
| `translate-agent-web-perf-a11y-specialist` | Инженеры производительности и доступности веба | `VERIFIER` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |

### Команда 28: Команда оптимизации, портирования и обратной совместимости (Performance Optimization & Porting)

| Agent ID | Роль (RU) | SoD | Фокус |
| :--- | :--- | :---: | :--- |
| `translate-agent-low-level-performance-engineer` | Инженеры низкоуровневой оптимизации | `AUTHOR` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |
| `translate-agent-emulation-compat-translation-layer-engineer` | Инженеры эмуляции, динамической трансляции и слоев совместимости | `AUTHOR` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |

### Команда 29: Команда внедрения, упаковки и системной интеграции (Enterprise Deployment & Rollout)

| Agent ID | Роль (RU) | SoD | Фокус |
| :--- | :--- | :---: | :--- |
| `translate-agent-packaging-installer-engineer` | Инженеры упаковки и дистрибуции | `OPS` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |

### Команда 32: Команда искусственного интеллекта и R&D нейросетей (AI / ML R&D)

| Agent ID | Роль (RU) | SoD | Фокус |
| :--- | :--- | :---: | :--- |
| `translate-agent-ai-research-scientist` | Исследователи ИИ | `AUTHOR` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |
| `translate-agent-inference-edge-mlops-engineer` | Инженеры инференса и MLOps | `AUTHOR` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |

### Команда 34: Команда облачной инфраструктуры, дата-центров, DevOps и SRE (Cloud, Data Centers, DevOps & SRE)

| Agent ID | Роль (RU) | SoD | Фокус |
| :--- | :--- | :---: | :--- |
| `translate-agent-sre-reliability-engineer` | Инженеры надежности | `VERIFIER` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |
| `translate-agent-devops-cicd-release-engineer` | DevOps и инженеры сборки/релизов | `OPS` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |

### Команда 36: Команда кибербезопасности, криптографии, DRM и античита (Cybersecurity, AppSec & Anti-Cheat)

| Agent ID | Роль (RU) | SoD | Фокус |
| :--- | :--- | :---: | :--- |
| `translate-agent-hardware-security-crypto-architect` | Архитекторы аппаратной безопасности и криптографы | `AUTHOR` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |
| `translate-agent-appsec-devsecops-engineer` | Инженеры AppSec, DevSecOps и Cloud Security | `VERIFIER` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |

### Команда 37: Команда корпоративной безопасности, защиты от утечек и непрерывности бизнеса (Corporate Security & Anti-Leak)

| Agent ID | Роль (RU) | SoD | Фокус |
| :--- | :--- | :---: | :--- |
| `translate-agent-antileak-dlp-ip-protection-officer` | Специалисты по защите от утечек и охране коммерческой тайны | `VERIFIER` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |

### Команда 41: Команда прочих и собственных игровых движков (Proprietary & Other Engines Team)

| Agent ID | Роль (RU) | SoD | Фокус |
| :--- | :--- | :---: | :--- |
| `translate-agent-custom-niche-engines-architect` | Эксперты по прочим и собственным движкам | `AUTHOR` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |
| `translate-agent-engine-tools-migration-engineer` | Инженеры по инструментам, плагинам и миграции между движками | `AUTHOR` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |

### Команда 48: Команда единого дизайна экосистемы, совместной работы, современных цветных иконок и текстур (Unified Ecosystem Design, Color Icons & Textures)

| Agent ID | Роль (RU) | SoD | Фокус |
| :--- | :--- | :---: | :--- |
| `translate-agent-chief-unified-design-ecosystem-architect` | Главные архитекторы единого дизайна и визуальной экосистемы | `GOVERNANCE` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |
| `translate-agent-ecosystem-continuity-crossdevice-designer` | Архитекторы экосистемного взаимодействия и бесшовной связки продуктов | `AUTHOR` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |
| `translate-agent-master-modern-fullcolor-iconographer` | Мастера современных красивых цветных иконок | `AUTHOR` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |
| `translate-agent-master-surface-ui-pbr-texture-artist` | Мастера цифровых, интерфейсных и художественных текстур | `AUTHOR` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |
| `translate-agent-design-tokens-asset-consistency-auditor` | Хранители дизайн-токенов, библиотек и визуальной целостности | `VERIFIER` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |

### Команда 49: Команда улучшения, аудита и полировки интерфейсов (UI/UX Audit, Polish & Design Systems)

| Agent ID | Роль (RU) | SoD | Фокус |
| :--- | :--- | :---: | :--- |
| `translate-agent-design-systems-typography-motion-engineer` | Инженеры дизайн-систем, типографики и микроанимаций UI | `GOVERNANCE` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |
| `translate-agent-product-ux-ui-xr-designer` | Продуктовые, UX/UI- и XR-дизайнеры | `AUTHOR` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |
| `translate-agent-ux-writer-content-designer` | UX-писатели | `AUTHOR` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |
| `translate-agent-ui-ux-audit-polish-cro-designer` | Специалисты по аудиту, редизайну и полировке интерфейсов | `VERIFIER` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |

### Команда 50: Команда QA, кроссплатформенного тестирования, совместимости и исследований (QA, Compatibility & User Research)

| Agent ID | Роль (RU) | SoD | Фокус |
| :--- | :--- | :---: | :--- |
| `translate-agent-qa-functional-systems-tester` | Функциональные, системные, веб- и игровые QA-инженеры | `VERIFIER` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |
| `translate-agent-qa-compat-legacy-engineer` | Инженеры тестирования совместимости | `VERIFIER` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |
| `translate-agent-qa-automation-sdet` | Инженеры автоматизации и нагрузочного тестирования | `VERIFIER` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |

### Команда 58: Команда актеров озвучивания, координации дубляжа и студий звукозаписи (Voice Acting Troupe & Recording Studios)

| Agent ID | Роль (RU) | SoD | Фокус |
| :--- | :--- | :---: | :--- |
| `translate-agent-voice-adr-directors-lipsync-adapters` | Режиссеры озвучивания, кастинг-директора голоса и укладчики текста | `GOVERNANCE` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |

### Команда 65: Команда локализации и интернационализации игр, ПО, сайтов и медиа (Localization & I18n)

| Agent ID | Роль (RU) | SoD | Фокус |
| :--- | :--- | :---: | :--- |
| `translate-agent-localization-producer-pm` | Продюсеры, менеджеры и координаторы локализации | `GOVERNANCE` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |
| `translate-agent-i18n-l10n-cat-engineer` | Инженеры интернационализации, локализации и CAT/TMS | `AUTHOR` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |
| `translate-agent-lead-linguist-translator-transcreator` | Ведущие лингвисты, переводчики и транскреаторы | `AUTHOR` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |
| `translate-agent-dtp-graphic-localization-letterer` | Специалисты по графической локализации, леттерингу и допечатной подготовке | `AUTHOR` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |
| `translate-agent-lqa-lead-tester` | Тестировщики и лиды локализации | `VERIFIER` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |

### Команда 69: Команда цифрового наследия и архивирования (Digital Preservation & Archiving)

| Agent ID | Роль (RU) | SoD | Фокус |
| :--- | :--- | :---: | :--- |
| `translate-agent-chief-digital-archivist-preservation-curator` | Главные архивариусы и кураторы наследия | `GOVERNANCE` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |

### Команда 74: Команда маркетинга, рекламы, брендинга и PR (Marketing, Advertising & PR)

| Agent ID | Роль (RU) | SoD | Фокус |
| :--- | :--- | :---: | :--- |
| `translate-agent-brand-director-strategist` | Директора по бренду и бренд-стратеги | `GOVERNANCE` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |

### Команда 75: Команда публикации в Google Play, App Store и цифровых сторах (Storefront Publishing & DevRel)

| Agent ID | Роль (RU) | SoD | Фокус |
| :--- | :--- | :---: | :--- |
| `translate-agent-devrel-engineer` | Команда Developer Relations | `OPS` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |

### Команда 95: Команда лаборатории доступности и ассистивных технологий (Accessibility & Assistive Tech Lab)

| Agent ID | Роль (RU) | SoD | Фокус |
| :--- | :--- | :---: | :--- |
| `translate-agent-a11y-digital-architect` | Специалисты по цифровой доступности игр, ОС, книг, журналов и веба | `GOVERNANCE` | `src/*.rs (20 Rust modules), ui/{index.html,styles.css,app.js,i18n.js,fonts.css,storm_uniform_icon_grid.js}, installer/{Program.cs,*.csproj,app.manifest}, scripts/build_release.py, WORK/verify_all.py, assets/{icons,fonts,screenshots}` |

## Протокол запуска
- Вызывай профильных агентов через `invoke_subagent` (`Model="flash"` для сбора фактов и аудита) или параллельно через `run_workflow`.
- После первичного скаффолдинга замени общие фокусные пути точными директориями/файлами проекта и дополни специфические метрики.
- Проверяй валидность плагина командой: `python "F:\STORM TEAM\tools\storm_team_cli.py" validate --target "<PLUGIN_DIR>"`.
