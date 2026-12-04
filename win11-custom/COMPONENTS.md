# Що можна видалити й що додати

Довідник до збірки. Для кожного пункту вказано, **де він вмикається** в `payload/config.json`.

Позначки:
- 🟢 — можна сміливо прибрати, більшості людей не потрібне;
- 🟡 — залежить від того, чим ви користуєтесь;
- 🔴 — не чіпати: зламаються оновлення, Store, ігри, безпека або сама система.

✅ означає, що пункт **уже увімкнений** у config.json за замовчуванням.

---

# ЧАСТИНА 1. ЩО ВИДАЛИТИ

## 1.1 Вбудовані програми → `removeApps`

Пишіть точну назву з першої колонки. Подивитися, що встановлено на вашому ПК:
`Get-AppxProvisionedPackage -Online | Select DisplayName`

### Реклама, «сервіси» Microsoft, непотрібне

| Назва пакета | Що це | | |
|---|---|---|---|
| `Clipchamp.Clipchamp` | Відеоредактор Clipchamp | 🟢 | ✅ |
| `Microsoft.BingNews` | Новини | 🟢 | ✅ |
| `Microsoft.BingWeather` | Погода | 🟢 | ✅ |
| `Microsoft.BingSearch` | Пошук Bing | 🟢 | ✅ |
| `Microsoft.Copilot` | Copilot | 🟢 | ✅ |
| `Microsoft.GetHelp` | «Отримати допомогу» | 🟢 | ✅ |
| `Microsoft.Getstarted` | «Поради» | 🟢 | ✅ |
| `Microsoft.MicrosoftOfficeHub` | Реклама Microsoft 365 | 🟢 | ✅ |
| `Microsoft.MicrosoftSolitaireCollection` | Пасьянси з рекламою | 🟢 | ✅ |
| `Microsoft.OutlookForWindows` | Новий Outlook | 🟢 | ✅ |
| `Microsoft.People` | Контакти | 🟢 | ✅ |
| `Microsoft.PowerAutomateDesktop` | Автоматизація Power Automate | 🟢 | ✅ |
| `Microsoft.Todos` | Microsoft To Do | 🟢 | ✅ |
| `Microsoft.WindowsFeedbackHub` | Центр відгуків | 🟢 | ✅ |
| `Microsoft.WindowsMaps` | Карти | 🟢 | ✅ |
| `Microsoft.Windows.DevHome` | Dev Home | 🟢 | ✅ |
| `MicrosoftCorporationII.MicrosoftFamily` | Сімейна безпека | 🟢 | ✅ |
| `MSTeams` / `MicrosoftTeams` | Teams (особистий) | 🟢 | ✅ |
| `Microsoft.549981C3F5F10` | Cortana (старі збірки) | 🟢 | |
| `Microsoft.MixedReality.Portal` | Змішана реальність (старі збірки) | 🟢 | |
| `Microsoft.Microsoft3DViewer` | 3D-переглядач (старі збірки) | 🟢 | |
| `Microsoft.SkypeApp` | Skype (старі збірки) | 🟢 | |
| `MicrosoftWindows.Client.WebExperience` | **Віджети** (панель новин) | 🟢 | |

### Корисні програми, за бажанням

| Назва пакета | Що це | | |
|---|---|---|---|
| `Microsoft.MicrosoftStickyNotes` | Записки | 🟡 | ✅ |
| `Microsoft.WindowsSoundRecorder` | Диктофон | 🟡 | ✅ |
| `Microsoft.YourPhone` | Зв'язок з телефоном | 🟡 якщо є Android/iPhone | ✅ |
| `Microsoft.ZuneVideo` | «Кіно й ТБ» | 🟢 | ✅ |
| `MicrosoftCorporationII.QuickAssist` | Швидка допомога (віддалена допомога) | 🟡 | ✅ |
| `Microsoft.ZuneMusic` | Медіапрогравач | 🟡 якщо ставите VLC | ✅ |
| `Microsoft.WindowsAlarms` | Годинник / будильник | 🟡 | ✅ |
| `Microsoft.WindowsCamera` | Камера | 🟡 потрібна для вебкамери | ✅ |
| `Microsoft.Windows.Photos` | Фотографії | 🟡 є альтернатива | ✅ |
| `Microsoft.Paint` | Paint | 🟡 | ✅ |
| `Microsoft.ScreenSketch` | Ножиці (Win+Shift+S) | 🟡 краще залишити | |
| `Microsoft.WindowsCalculator` | Калькулятор | 🟡 краще залишити | |
| `Microsoft.WindowsNotepad` | Блокнот | 🟡 краще залишити | |
| `Microsoft.WindowsTerminal` | Термінал | 🟡 потрібен для пунктів меню «Термінал тут» | |
| `MicrosoftWindows.CrossDevice` | Зв'язок з телефоном (новий) | 🟡 | ✅ |
| `Microsoft.MicrosoftJournal` | Journal (для пера) | 🟢 | |

### Xbox: для ігор → `gaming.keepXbox`

| Назва пакета | Що це | |
|---|---|---|
| `Microsoft.GamingApp` | Програма Xbox (**Game Pass**, ігри з PC Game Pass) | 🟡 |
| `Microsoft.XboxGamingOverlay` | Game Bar (Win+G, лічильник FPS, запис) | 🟡 |
| `Microsoft.XboxIdentityProvider` | Вхід у Xbox Live (**потрібен багатьом іграм**: Forza, Halo, Minecraft) | 🟡 |
| `Microsoft.XboxSpeechToTextOverlay`, `Microsoft.Xbox.TCUI` | Компоненти Xbox Live | 🟡 |

`keepXbox: false` видаляє все Xbox одразу. Робіть це, тільки якщо не граєте в ігри з Microsoft Store / Game Pass.

### 🔴 Не видаляти

| Назва пакета | Чому |
|---|---|
| `Microsoft.WindowsStore`, `Microsoft.StorePurchaseApp` | Store: без нього не повернути жодну програму, не працює Game Pass |
| `Microsoft.DesktopAppInstaller` | **winget**: через нього збірка ставить програми |
| `Microsoft.SecHealthUI` | Вікно «Безпека Windows» (Defender) |
| `Microsoft.VCLibs.*`, `Microsoft.UI.Xaml.*`, `Microsoft.NET.Native.*`, `Microsoft.WindowsAppRuntime.*` | Бібліотеки, на яких працюють інші програми |
| `Microsoft.HEIFImageExtension`, `HEVCVideoExtension`, `VP9VideoExtensions`, `WebpImageExtension`, `WebMediaExtensions`, `RawImageExtension`, `AV1VideoExtension` | Кодеки: без них не відкриються фото з телефона й частина відео |
| `Microsoft.ApplicationCompatibilityEnhancements` | Сумісність програм |
| `Microsoft.WidgetsPlatformRuntime` | Від нього залежать інші компоненти |

---

## 1.2 Системні компоненти (Capabilities) → `removeCapabilities`

Пишіть початок назви, версію додавати не треба. Список на вашому ПК:
`Get-WindowsCapability -Online | ? State -eq Installed | Select Name`

| Назва | Що це | | |
|---|---|---|---|
| `Browser.InternetExplorer` | Режим Internet Explorer | 🟢 | ✅ |
| `MathRecognizer` | Розпізнавання рукописних формул | 🟢 | ✅ |
| `App.StepsRecorder` | Записувач дій | 🟢 | ✅ |
| `Microsoft.Windows.PowerShell.ISE` | Старий редактор PowerShell ISE | 🟢 | ✅ |
| `Microsoft.Wallpapers.Extended` | Додаткові шпалери (~ десятки МБ) | 🟢 | ✅ |
| `Media.WindowsMediaPlayer` | Старий Windows Media Player | 🟡 деякі старі ігри відтворюють через нього відео | ✅ |
| `Hello.Face` | Windows Hello за обличчям | 🟡 якщо немає ІЧ-камери | ✅ |
| `Print.Fax.Scan` | Факси й сканування | 🟡 якщо немає сканера | ✅ |
| `Print.Management.Console` | Керування друком | 🟢 | |
| `OneCoreUAP.OneSync` | Синхронізація пошти й календаря | 🟢 | |
| `Language.Handwriting`, `Language.Speech` | Рукописний ввід і розпізнавання мови (голосовий ввід) | 🟢 | ✅ |
| `Language.OCR`, `Language.TextToSpeech` | Розпізнавання тексту з картинок (Ножиці, PowerToys) і озвучення тексту (Екранний диктор) | 🟡 краще залишити | |
| `Language.Basic` | **Базова мова: набір тексту, перевірка правопису** | 🔴 | |
| `Microsoft.Windows.WordPad` | WordPad (у 24H2 вже прибраний) | 🟢 | |
| `VBSCRIPT` | VBScript (застарілий, часто використовується шкідливим ПЗ) | 🟡 старі інсталятори можуть потребувати | ✅ |
| `WMIC` | Стара утиліта wmic | 🟡 деякі старі скрипти й лаунчери її викликають | ✅ |
| `OpenSSH.Client` | Команда `ssh` | 🔴 корисна, місця майже не займає | |
| `Microsoft.Windows.Notepad.System`, `Microsoft.Windows.MSPaint` | Класичні Блокнот / Paint | 🟡 | |

## 1.3 Компоненти Windows (Optional Features) → `disableFeatures`

Список: `Get-WindowsOptionalFeature -Online | ? State -eq Enabled | Select FeatureName`

| Назва | Що це | | |
|---|---|---|---|
| `MicrosoftWindowsPowerShellV2Root`, `MicrosoftWindowsPowerShellV2` | PowerShell 2.0: стара версія, дірка в безпеці | 🟢 | ✅ |
| `WorkFolders-Client` | Робочі папки (корпоративне) | 🟢 | ✅ |
| `Recall` | Recall (є тільки на Copilot+ ПК) | 🟢 | ✅ |
| `Printing-XPSServices-Features` | Друк у XPS | 🟢 | ✅ |
| `Printing-Foundation-InternetPrinting-Client` | Друк через інтернет | 🟢 | |
| `MSRDC-Infrastructure` | Інфраструктура віддаленого стиснення | 🟡 | |
| `SMB1Protocol` | Старий протокол мережевих папок (за замовчуванням уже вимкнений) | 🟢 не вмикайте | |
| `Printing-PrintToPDFServices-Features` | «Друк у PDF» | 🔴 корисне | |
| `SearchEngine-Client-Package` | Пошук Windows | 🔴 зламається пошук | |

## 1.4 Служби → `services`

Значення: `"Disabled"` (вимкнена), `"Manual"` (запускається, коли потрібна), `"Automatic"`.
**Краще `Manual`, ніж `Disabled`**: служба не працює у фоні, але запуститься, якщо щось її попросить.

| Служба | Що робить | Рекомендація | |
|---|---|---|---|
| `DiagTrack` | Телеметрія | 🟢 Disabled | ✅ |
| `dmwappushservice` | Передача телеметрії (WAP Push) | 🟢 Disabled | ✅ |
| `RetailDemo` | Демо-режим для магазинів | 🟢 Disabled | ✅ |
| `MapsBroker` | Завантаження офлайн-карт | 🟢 Manual | ✅ |
| `Fax` | Факс | 🟢 Disabled | ✅ |
| `WpcMonSvc` | Батьківський контроль | 🟢 Manual | ✅ |
| `lfsvc` | Геолокація | 🟡 Manual; без неї не працює автоматичний часовий пояс і «Знайти пристрій» | ✅ |
| `WerSvc` | Звіти про помилки | 🟡 Manual | |
| `wisvc` | Програма Windows Insider | 🟢 Disabled, якщо не тестуєте бета-версії | ✅ |
| `PhoneSvc` | Телефонія | 🟢 Manual | |
| `XblAuthManager`, `XblGameSave`, `XboxNetApiSvc`, `XboxGipSvc` | Xbox Live, збереження в хмарі, геймпади Xbox | 🟡 Manual (вже за замовчуванням); **не вимикайте**, якщо є Game Pass або геймпад Xbox | |
| `Spooler` | Друк | 🟡 Disabled, якщо немає принтера (і «Друк у PDF» теж перестане працювати) | |
| `bthserv` | Bluetooth | 🟡 тільки якщо Bluetooth немає взагалі | |
| `WbioSrvc` | Біометрія (відбиток, обличчя) | 🟡 якщо Windows Hello не використовується | |
| `SCardSvr`, `ScDeviceEnum` | Смарт-картки | 🟢 Manual | |
| `SysMain` | Попереднє завантаження програм у пам'ять | 🟡 на **HDD** корисна, на SSD можна Manual. Чудес не дає | ✅ |
| `WSearch` | Індексація для пошуку | 🟡 Manual зменшує навантаження на диск, але пошук у «Пуск» і провіднику стане повільнішим | ✅ |
| `TabletInputService` | Сенсорна клавіатура, **панель емодзі Win+.**, рукописний ввід | 🔴 не чіпати, бо ламається ввід у деяких програмах | |
| `wuauserv`, `BITS`, `UsoSvc`, `WaaSMedicSvc` | Windows Update | 🔴 | |
| `WinDefend`, `SecurityHealthService`, `mpssvc` | Defender, брандмауер | 🔴 | |
| `AppXSvc`, `StateRepository`, `ClipSVC` | Програми зі Store, ліцензії ігор | 🔴 | |
| `Audiosrv`, `AudioEndpointBuilder`, `Themes`, `Dnscache`, `Dhcp`, `RpcSs`, `DcomLaunch`, `EventLog`, `CryptSvc`, `Winmgmt` | Звук, теми, мережа, ядро системи | 🔴 | |

## 1.5 Інше, що вже вимикається

| Що | Де | |
|---|---|---|
| Телеметрія, звіти про помилки, програма покращення якості (CEIP) | `privacy.disableTelemetry` | ✅ |
| Рекламний ID | `privacy.disableAdvertisingId` | ✅ |
| Автовстановлення «рекомендованих» програм (Candy Crush тощо) | `privacy.disableConsumerFeatures` | ✅ |
| Bing у пошуку «Пуск» | `privacy.disableBingInStart` | ✅ |
| Поради, «рекомендоване» в «Пуск», реклама в провіднику, нагадування «Завершимо налаштування» | `privacy.disableTipsAndSuggestions` | ✅ |
| Copilot / Recall | `ai` | ✅ |
| OneDrive (не встановлюється новим користувачам) | `removeOneDrive` | ✅ |
| Віджети | `disableWidgets` | ✅ |
| Edge: фонова робота, Startup Boost, бічна панель, Copilot, «покупки», Rewards | `edge` | ✅ |
| Запис ігор у фоні (Game DVR) | `gaming.disableGameDvrRecording` | ✅ |

### Edge — видаляти чи ні?
🟡 **Краще не видаляти, а «приглушити»** (це вже робиться через розділ `edge`).
Edge видаляється тільки сторонніми скриптами. Після оновлень він часто повертається, а частина
посилань у Windows (довідка, віджети, деякі налаштування) відкривається саме ним.
🔴 **WebView2 Runtime не видаляйте ніколи.** На ньому працюють Discord-оверлеї, лаунчери ігор,
Teams, частина налаштувань Windows і багато програм.

---

# ЧАСТИНА 2. ЩО ДОДАТИ

## 2.1 Компоненти для ігор → `enableFeatures`

| Що | Навіщо | |
|---|---|---|
| `NetFx3` | **.NET Framework 3.5**: старі ігри й програми (до ~2015 року). Якщо додати, ставиться з самого ISO без інтернету. В офіційній Windows вимкнений: Windows сама запропонує завантажити, коли програмі знадобиться | |
| `LegacyComponents` + `DirectPlay` | Мережевий режим у старих іграх (GTA San Andreas, Age of Empires 2, ігри 2000-х). В офіційній Windows вимкнений; Windows сама запропонує увімкнути, коли грі знадобиться | |
| `Microsoft-Hyper-V-All` | Віртуальні машини Hyper-V (лише Pro). ⚠ трохи знижує FPS і може конфліктувати з деякими античитами | |
| `Microsoft-Windows-Subsystem-Linux` + `VirtualMachinePlatform` | WSL: Linux у Windows | |
| `Containers-DisposableClientVM` | Windows Sandbox (лише Pro): запуск підозрілих програм в ізоляції | |

## 2.2 Бібліотеки для ігор → `winget`

**Без них частина ігор не запуститься** з помилками на кшталт `MSVCP140.dll`, `d3dx9_43.dll`, `xinput1_3.dll`.

| winget ID | Що це |
|---|---|
| `Microsoft.VCRedist.2015+.x64`, `Microsoft.VCRedist.2015+.x86` | Visual C++ 2015–2022: **потрібні майже всім іграм** |
| `Microsoft.VCRedist.2013.x64`, `.x86`, `Microsoft.VCRedist.2012.*`, `2010.*`, `2008.*`, `2005.*` | Старіші Visual C++ для старих ігор |
| `Microsoft.DirectX` | DirectX End-User Runtime (DirectX 9–11 для старих ігор) |
| `Microsoft.DotNet.DesktopRuntime.8`, `Microsoft.DotNet.DesktopRuntime.9` | .NET для нових програм і лаунчерів |
| `Microsoft.XNARedist` | XNA: інді-ігри (Terraria, Stardew Valley старої версії) |
| `EclipseAdoptium.Temurin.21.JRE` | Java: Minecraft-сервери, моди, TLauncher |

## 2.3 Лаунчери

| winget ID | |
|---|---|
| `Valve.Steam` | Steam |
| `EpicGames.EpicGamesLauncher` | Epic Games |
| `ElectronicArts.EADesktop` | EA App |
| `Ubisoft.Connect` | Ubisoft Connect |
| `GOG.Galaxy` | GOG Galaxy |
| `Blizzard.BattleNet` | Battle.net (може попросити вибрати папку) |
| `PrismLauncher.PrismLauncher` | Minecraft (моди, кілька версій) |

Riot (Valorant, LoL) краще ставити з офіційного сайту, бо разом з ним ставиться античит Vanguard.

## 2.4 Програми для ігор

| winget ID | Що це |
|---|---|
| `Discord.Discord` | Discord |
| `Guru3D.Afterburner` + `Guru3D.RTSS` | MSI Afterburner + RivaTuner: FPS-оверлей, розгін, вентилятори |
| `OBSProject.OBSStudio` | Стріми й запис |
| `REALiX.HWiNFO` | Температури й датчики |
| `CPUID.CPU-Z`, `TechPowerUp.GPU-Z` | Інформація про процесор і відеокарту |
| `BitSum.ProcessLasso` | Пріоритети й прив'язка процесів до ядер |
| `Nvidia.GeForceExperience` / NVIDIA App | Драйвери NVIDIA. Перевірте ID командою `winget search nvidia` |
| — | Драйвери AMD Adrenalin: тільки з amd.com |

## 2.5 Корисні програми

| winget ID | Що це |
|---|---|
| `7zip.7zip` | Архіватор ✅ |
| `voidtools.Everything` | Миттєвий пошук файлів (замість пошуку Windows) |
| `Microsoft.PowerToys` | FancyZones (розкладка вікон), Run (запуск програм), піпетка кольору, перейменування файлів |
| `Notepad++.Notepad++` | Редактор тексту |
| `VideoLAN.VLC` | Відеоплеєр |
| `ShareX.ShareX` | Скріншоти й запис екрана |
| `qBittorrent.qBittorrent` | Торенти без реклами |
| `Mozilla.Firefox`, `Brave.Brave`, `Google.Chrome` | Браузери |
| `Telegram.TelegramDesktop` | Telegram |
| `Bitwarden.Bitwarden` | Менеджер паролів |
| `CrystalDewWorld.CrystalDiskInfo` | Стан дисків |
| `WinDirStat.WinDirStat` | Що займає місце на диску |
| `Rufus.Rufus` | Запис флешок |
| `Microsoft.VisualStudioCode`, `Git.Git`, `Python.Python.3.12` | Для розробки |

## 2.6 Вигляд системи

| winget ID | Що змінює |
|---|---|
| `Nilesoft.Shell` | **Контекстне меню**: вигляд і пункти ✅ |
| `RamenSoftware.Windhawk` | Моди: панель завдань, «Пуск», заголовки вікон, провідник |
| `StartIsBack.StartAllBack` | «Пуск» і панель завдань як у Windows 7/10, стрічка провідника (платна) |
| `valinet.ExplorerPatcher` | Те саме, безкоштовно |
| `Open-Shell.Open-Shell-Menu` | Класичне меню «Пуск» |
| `CharlesMilette.TranslucentTB` | Прозора панель завдань |
| `Rainmeter.Rainmeter` | Віджети на робочому столі (годинник, CPU/GPU, погода) |
| `rocksdanister.LivelyWallpaper` | Живі шпалери |
| `Flow-Launcher.Flow-Launcher` | Швидкий запуск програм і пошук (як Spotlight) |
| `Files-Community.Files` | Альтернативний провідник з вкладками й новим дизайном |
| Seelen UI | Повна заміна робочого столу (свої панелі, тайлінг вікон), найближче до вигляду FlowOS. ID: `winget search seelen` |

⚠ Не ставте одночасно StartAllBack, ExplorerPatcher і Open-Shell: вони конфліктують. Виберіть щось одне.

## 2.7 Свої файли в збірці

| Папка | Що туди класти | Що відбувається |
|---|---|---|
| `mypanel/` | Зібрану MyPanel | Копіюється в `C:\MyPanel`, автозапуск, ярлик у «Пуск» |
| `payload/drivers/` | Драйвери (`.inf` разом з `.sys`/`.cat`). Обов'язково **мережа / Wi-Fi**, щоб інтернет працював одразу | Ставляться під час встановлення (`pnputil`) |
| `payload/fonts/` | Шрифти `.ttf` / `.otf` | Встановлюються для всіх користувачів |
| `payload/theme/` | `wallpaper.jpg` | Шпалери |
| `payload/apps/` | Свої інсталятори `.msi` / `.exe` | Ставляться за списком `localInstallers` |
| `payload/nilesoft/shell.nss` | Стиль і пункти контекстного меню | Застосовується після встановлення Nilesoft Shell |

Драйвери з поточної системи можна вивантажити так: `Export-WindowsDriver -Online -Destination D:\drivers`.
Залиште тільки потрібні (мережа, чипсет, звук), бо відеодрайвер краще ставити свіжий з сайту.

## 2.8 Що можна додати в майбутньому

- **Асоціації файлів за замовчуванням** (який браузер, плеєр, архіватор відкриває файли). Налаштуйте на одному ПК,
  потім виконайте `Dism /Online /Export-DefaultAppAssociations:assoc.xml`, і цей файл можна вбудувати в збірку.
- **Профіль Windows Terminal**, налаштування Windhawk, теми Rainmeter.
- **Свій набір курсорів і звуків** (файл `.theme`).
- **Логотип і дані «виробника»** у «Про систему» (`OEMInformation`), наприклад «MyPanel Edition».

---

# Готові набори

**Максимальна чистка для ігор — зараз увімкнена в config.json.** До безпечного набору додано:
- програми: Медіаплеєр, Камера, Фото, Paint, Годинник, Зв'язок з телефоном, Віджети, Journal (і старі Cortana, Skype, 3D, Mixed Reality, якщо є);
- компоненти: старий Media Player, Hello Face, факси, рукописний і голосовий ввід, VBScript, WMIC, синхронізація пошти, друк у XPS і через інтернет, консоль керування друком;
- служби: Insider вимкнено; геолокація, SysMain, індексація пошуку, телефонія — «вручну»;
- winget: Visual C++ 2015–2022 (x64 і x86), DirectX Runtime, Everything. Лаунчери й ігрові програми (Steam, Discord, Afterburner…) не ставляться: додайте їхні ID у `winget`, якщо треба.

**Мінімальний (безпечний).** Приберіть з config.json усе, що перелічено вище.

**Без Xbox** (немає Game Pass і геймпада Xbox): `gaming.keepXbox: false`.

**Чесно про FPS.** Чистка дає менше фонових процесів, менше записів на диск і чистішу систему.
Приріст FPS зазвичай кілька відсотків, помітніший на слабких ПК. Найбільше дають драйвери відеокарти,
XMP/EXPO у BIOS, схема живлення й вимкнений запис Game DVR. Останні два збірка вже робить.
