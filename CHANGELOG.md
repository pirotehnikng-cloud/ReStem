# История изменений / Changelog — ReStem

## [v1.9.0] — 2026-12-27
### 🇷🇺 Что нового
* **Визуальный поиск похожих фото (`dHash`), пакетный Конвертер и EXIF-автоповорот:**
  * В окно **«🧬 Дубликаты»** добавлена вторая вкладка **«🖼 Похожие фото (dHash)»** с настраиваемым порогом схожести (70–99%), группировкой и безопасным удалением копий в Корзину.
  * Новый инструмент **«🖼 Конвертер фото и ресайз»**: пакетная конвертация `JPG`/`PNG`/`WebP`/`BMP`, ограничение максимального размера (1280 / 1920 / 4K), ползунок качества JPEG, автоповорот пикселей по EXIF Orientation и сохранение в подпапку.
* **Quick View (`Ctrl+Q`), Подсветка синтаксиса в Lister (`F3`), Сравнение по `SHA-256` и колонка `.ext`:**
  * **Quick View (`Ctrl+Q`):** противоположная панель в двухпанельном режиме показывает крупный живой предпросмотр фото (с EXIF/GPS), видео, аудио-обложек, архивов и кода по мере перемещения курсора.
  * **Подсветка синтаксиса в Lister (`F3`) и Quick View** для `.json`, `.rs`, `.py`, `.js`, `.ts`, `.xml`, `.html`, `.md`, `.ini`, `.toml`, `.yml`, `.bat`, `.sh`, `.ps1`.
  * Режим сравнения папок по содержимому (**`SHA-256`**) и опциональная отдельная колонка расширения **`.ext`** в таблице.
* **Архивы `.tar.gz`, Разбиение/склейка `.001`, Из имени → MP3 ID3, Внешний редактор и Watch-режим:**
  * Упаковка в **`.tar.gz` / `.tgz`** (в дополнение к `.zip`) прямо в окне `Alt+F5`.
  * **«✂ Разбить / Склеить файлы»:** разрезание больших файлов на тома `.001`/`.002` + файл манифеста `.crc` и обратная склейка с проверкой `CRC32`.
  * Парсер **«📥 Из имени файла → ID3v2.3»** внутри окна `🕒 Даты/ID3` (шаблон вроде `{track}. {artist} - {title}`).
  * **«✏ Внешний редактор имён»** (редактирование отмеченных строк во внешнем `.txt` с обратной загрузкой) и **«👁 Мониторинг папки (Watch Mode)»** для автоматического переименования новых файлов по таймеру.
  * Выбор при перетаскивании отдельных файлов (открыть всю папку или загрузить только перетащенные файлы), сгруппированное компактное меню панели (`☑ Выделение ▾`, `🛠 Инструменты ▾`, `⚙ Ещё ▾`) и окно настройки **«⌨ Горячие клавиши»**.
* **Новые правила переименования:**
  * **Условие правила (`If`)** (по расширению, подстроке, Regex, размеру, только файлы/папки), стили нумерации (**`001`**, **`A, B, C`**, **`a, b, c`**, **Римские `I, II, III`**), нормализация **`Ё → Е` и типографики**, парсер/сдвиг **дат в имени (`±дней` и `YYYY-MM-DD`)** и выпадающая **история последних 10 значений (`🕘`)** для Find/Replace/Prefix/Suffix.

### 🇬🇧 What's New
* **Similar Photo Finder (`dHash`), Batch Image Converter & EXIF Auto-Orientation:**
  * Added **🖼 Similar Photos (dHash)** tab inside Duplicates modal with similarity threshold slider (70–99%), perceptual grouping, and Trash cleanup.
  * Added **🖼 Batch Image Converter & Resize** (`JPG`/`PNG`/`WebP`/`BMP`, max dimension, JPEG quality slider, EXIF pixel auto-orientation, output subfolder).
* **Quick View (`Ctrl+Q`), Syntax Highlighting in Lister (`F3`), `SHA-256` Folder Compare & `.ext` Column:**
  * **Quick View (`Ctrl+Q`)** renders a large live preview of the selected file in the opposite pane.
  * Lightweight **syntax highlighting** in Lister (`F3`) and Quick View for `.json`, `.rs`, `.py`, `.js`, `.ts`, `.xml`, `.html`, `.md`, `.ini`, `.toml`, `.yml`, `.bat`, `.sh`, `.ps1`.
  * Content-based folder comparison (`SHA-256` toggle) and toggleable separate **`.ext`** column.
* **`.tar.gz` Packing, File Split/Combine (`.001` + `.crc`), Filename → MP3 ID3, External Editor & Watch Folder:**
  * Pack directly to **`.tar.gz` / `.tgz`** in `Alt+F5` Pack dialog.
  * **✂ Split / Combine Large Files** into `.001`/`.002` volumes with `.crc` manifest and CRC32 verification.
  * **📥 Filename → MP3 ID3v2.3** tag parser inside `🕒 Dates/ID3`.
  * **✏ External Name Editor** (edit names in `.txt` and reload overrides) + **👁 Watch Folder Mode** periodic auto-renamer + Drag-and-Drop file list vs folder choice + **⌨ Customizable Hotkeys** + compact grouped toolbar menus.
* **Advanced Rename Rules:**
  * **Conditional Rules (`If`)**, **Alpha/Roman Numbering Styles** (`A..Z`, `a..z`, `I..IV`), **`Ё→Е` & Typography Normalization**, **Date-in-Name Parser/Shifter (`±days` & `YYYY-MM-DD`)**, and **Input History (`🕘`)** for Find/Replace/Prefix/Suffix.

---

## [v1.8.1] — 2026-12-26
### 🇷🇺 Исправления
* **Отображение папок и файлов, начинающихся с точки (`.`):** исправлен фильтр `is_entry_hidden`, из-за которого скрывались все папки с точкой в начале имени (`.github`, `.gemini`, `.config`, `.vscode` и др.). Теперь по умолчанию скрываются только служебные каталоги (`.git`, `.svn`, `.hg`, `node_modules`, `$RECYCLE.BIN`, `System Volume Information`) и системные/скрытые объекты Windows, а состояние переключателя **«Скрыть .git/сист.»** сохраняется между запусками.

### 🇬🇧 Fixes
* **Dot-Prefixed Folders & Files Visibility:** fixed `is_entry_hidden` so normal dot-folders (`.github`, `.gemini`, `.config`, `.vscode`, etc.) are no longer hidden by default; only `.git`, `.svn`, `.hg`, `node_modules`, system folders, and Windows hidden/system attributes are filtered when **Hide .git/sys** is enabled (and the toggle is now persisted across sessions).

---

## [v1.8.0] — 2026-12-25
### 🇷🇺 Что нового
* **Прокачка Умных тегов, EXIF GPS и очистки медиаимён:**
  * **Fallback-цепочки и модификаторы тегов:** поддержка `{exif_date|media_date|date}`, форматов дат `{date:%Y-%m}`, дополнения нулями `{season:02}`, регистра `:upper` / `:lower` / `:title` / `:san`.
  * **EXIF GPS и офлайн-геолокация:** чтение координат из EXIF (`JPEG`/`HEIC`/`RAW`/`TIFF`/`PNG`/`WebP`) с тегами `{gps}`, `{lat}`, `{lon}`, `{city}`, `{country}` (встроенная офлайн-база ~170+ крупных городов мира и СНГ).
  * **Очистка релизов, скобок, обмен частей и теги сериалов:** опции **«🧹 Очистить торрент/релиз-теги»**, **«✂ Удалить скобки (...) / [...]»**, **«⇄ Обмен по разделителю»**, теги `{season}`, `{episode}`, `{s_ep}` (`S01E05`), а также кнопки **«📄 CSV» / «📄 TXT»** для экспорта таблицы предпросмотра.
* **Просмотрщик Lister (`F3`) и Side-by-Side Diff (`Shift+F3`):**
  * Отдельное окно просмотра больших файлов до 2 МБ с номерами строк, поиском по тексту, переключением кодировки (`UTF-8` / `Windows-1251`) и `HEX`-дампом.
  * Построчное сравнение двух выбранных файлов (**Side-by-Side Diff**) с цветовой подсветкой добавлений, удалений и изменений.
* **Размеры папок, Предпросмотр синхронизации + Зеркало и Системный буфер обмена:**
  * Кнопка **«📊 Размеры» (`Alt+Shift+Enter`)** считает реальный объём папок в фоне и рисует индикатор заполнения прямо в столбце размера.
  * Диалог **«⚡ Синхр.»**: выбор направления (`◀ Левая → Правая`, `▶ Правая → Левая`, `↔ Двусторонняя`), режим **«🪞 Зеркало»** (удаление лишнего в Корзину) и предпросмотр списка действий перед стартом.
  * Системный буфер обмена файлов (`Ctrl+C` / `Ctrl+X` / `Ctrl+V` через `CF_HDROP` с Проводником Windows), выделение диапазона `Shift+Click`, выбор по расширению **`.ext` (`Alt+=`)** и кнопка запуска терминала **`>_`**.
* **Утилиты и автоматизация (`🔐 Хеши`, Выборочный ZIP/TAR, Атрибуты + ID3, Палитра команд, Автопресеты):**
  * **Менеджер контрольных сумм (`🔐 Хеши`):** пакетный расчёт `CRC32` и `SHA-256`, сравнение со вставленным хешем, сохранение и проверка `.sha256` / `.sfv`.
  * **Выборочная распаковка архивов + `.tar` / `.tar.gz` / `.tgz`:** возможность отметить отдельные файлы внутри архива перед распаковкой.
  * В окне **«🕒 Даты/ID3»** добавлены вкладки **«🏷 Атрибуты»** (`Только чтение`, `Скрытый`, `Архивный`) и **«🎵 ID3-теги MP3»** (запись UTF-16 `ID3v2.3` с сохранением обложки альбома).
  * **Палитра команд (`Ctrl+P` / `Ctrl+K`)**, **Автопресеты папок** (`📁 Автопресеты`) и окно **«📋 Фоновые задачи и журнал»**.

### 🇬🇧 What's New
* **Smart Tag Chains, Modifiers, EXIF GPS & Media Cleanup:**
  * **Fallback & Modifiers:** `{exif_date|media_date|date}`, date formatting `{date:%Y-%m}`, zero-padding `{season:02}`, and `:upper` / `:lower` / `:title` / `:san`.
  * **EXIF GPS & Offline City Lookup:** parses GPS IFD across `JPEG`/`HEIC`/`RAW`/`TIFF`/`PNG`/`WebP` into `{gps}`, `{lat}`, `{lon}`, `{city}`, `{country}` via a built-in offline city database.
  * **Release Cleanup, Brackets, Delimiter Swap, Series Tags & CSV/TXT Export:** clean torrent/release tags, strip `(...)` / `[...]`, swap parts around delimiter (` - `), extract `{season}` / `{episode}` / `{s_ep}`, and export preview tables to `.csv` / `.txt`.
* **Lister (`F3`) & Side-by-Side Text Diff (`Shift+F3`):**
  * Dedicated viewer for files up to 2 MB with line numbers, text search, `UTF-8` / `Windows-1251` encoding switch, `HEX` dump, and line-by-line **Side-by-Side Diff** for 2 files.
* **Folder Sizes, Sync Preview + Mirror & System File Clipboard:**
  * **📊 Sizes (`Alt+Shift+Enter`)** computes folder sizes asynchronously with a proportional bar in the Size column.
  * **⚡ Sync** modal previews Copy / Update / Mirror-Trash actions for Left→Right, Right→Left, and Bidirectional sync.
  * Windows `CF_HDROP` file clipboard (`Ctrl+C` / `Ctrl+X` / `Ctrl+V` with Explorer), `Shift+Click` range selection, `.ext` same-extension select (`Alt+=`), and **`>_` Open Terminal** button.
* **Checksums, Selective ZIP/TAR, Attributes + MP3 ID3 Editor, Command Palette & Folder Rules:**
  * **🔐 Checksum Manager:** batch `CRC32` / `SHA-256`, hash compare, and `.sha256` / `.sfv` creation & verification.
  * **Selective archive unpack** plus pure-Rust `.tar` / `.tar.gz` / `.tgz` support.
  * Added **🏷 Attributes** (`Read-Only`, `Hidden`, `Archive`) and **🎵 MP3 ID3v2.3 Tag Writer** (preserving album cover art) to the **🕒 Dates/ID3** dialog.
  * **Command Palette (`Ctrl+P`)**, **Folder Preset Rules**, and **Background Tasks & Operation Log** drawer.

---

## [v1.7.0] — 2026-12-02
### 🇷🇺 Что нового
* **Вкладки панелей (`Ctrl+T` / `Ctrl+W`), История навигации и Закладки (`Ctrl+D`):**
  * Многовкладочный интерфейс в обеих панелях (`+` / `×`), кнопки истории переходов `◀` / `▶` (`Alt+←` / `Alt+→`), возврат на уровень вверх по `Backspace` и кнопка избранных папок `★`.
  * **Автосохранение сессии (`restem_session.json`):** запоминание открытых вкладок, активной панели и избранных папок между запусками программы.
* **Клавиатурная навигация TC, выделение по маске и контекстное меню ПКМ:**
  * Навигация по таблице клавишами `↑` / `↓`, отметка файла и переход ниже по `Space` / `Insert`, вход в папку или запуск файла по `Enter`.
  * Окно **«🎯 Маска» (`Ctrl+M`)** для быстрого выделения/снятия файлов по маскам (`*.jpg;*.png`, `*.mp4;*.mkv` и т.д.).
  * Контекстное меню по **ПКМ**: *Копировать имя*, *Копировать путь*, *Показать в Проводнике*, *Переименовать (`Shift+F6`)*, *Распаковать ZIP*, *В корзину*.
* **Синхронизация папок в 1 клик, размер выделения и место на диске:**
  * В режиме `⇄ Сравнить` появилась кнопка **«⚡ Синхр. →»**, копирующая уникальные и более новые файлы (`★` / `▲`) в противоположную панель.
  * Статус-бар отображает суммарный размер отмеченных файлов, а шапка панели — свободное место на диске (`💾`).
* **Встроенная работа с ZIP-архивами (`Alt+F5` / `Alt+F9`):**
  * Асинхронная упаковка отмеченных файлов/папок в `.zip` и распаковка `.zip` в противоположную панель с прогресс-баром, отменой и предпросмотром содержимого `.zip` в боковой панели.
* **Массовое изменение дат файлов («🕒 Даты»):**
  * Установка даты изменения файла (`mtime`) из EXIF/MediaInfo, сдвиг времени на заданное число часов/минут (исправление часового пояса камеры) или задание фиксированной даты и времени.
* **Глубокий поиск файлов (`Alt+F7`) + «📋 На панель»:**
  * Фоновый поиск во вложенных папках по маске/Regex, текстовому содержимому и диапазону размера (КБ) с выводом найденных файлов на панель для пакетного переименования или копирования.
* **Новые теги документов и уникальных ID:**
  * Извлечение заголовка, автора и числа страниц из `.pdf`, `.docx`, `.txt`, `.md`: `{doc_title}`, `{doc_author}`, `{pages}`, а также детерминированные короткие ID `{rand4}` и `{uuid8}`.

### 🇬🇧 What's New
* **Folder Tabs (`Ctrl+T` / `Ctrl+W`), Navigation History & Bookmarks (`Ctrl+D`):**
  * Multi-tab browsing in both panes (`+` / `×`), `◀` / `▶` history navigation (`Alt+Left` / `Alt+Right`), `Backspace` up-level shortcut, and quick `★` bookmarks menu.
  * **Persistent Session (`restem_session.json`):** restores open tabs, active pane, and bookmarks automatically on startup.
* **Total Commander Keyboard Nav, Mask Select (`Ctrl+M`) & Right-Click Context Menu:**
  * Navigate rows with `Up` / `Down`, toggle + advance with `Space` / `Insert`, and open folders/files with `Enter`.
  * **🎯 Mask Select (`Ctrl+M`):** bulk select/deselect by wildcard patterns (e.g. `*.jpg;*.png`).
  * **Right-Click Context Menu:** Copy name, Copy full path, Reveal in Explorer, Inline Rename (`Shift+F6`), Unpack ZIP, and Move to Trash.
* **1-Click Folder Sync, Selected Size & Free Disk Space:**
  * Added **⚡ Sync →** when **⇄ Compare** is active to copy unique/newer (`★` / `▲`) files to the opposite pane.
  * Status bar displays total selected file size, and pane headers show live free disk space (`💾`).
* **Built-In ZIP Pack & Unpack (`Alt+F5` / `Alt+F9`):**
  * Background ZIP creation and Zip-Slip-safe extraction with progress bar, cancel button, and `.zip` content listing in Item Preview.
* **Bulk File Timestamp Editor («🕒 Dates»):**
  * Sync file `mtime` from EXIF / Video recorded date, shift timestamps by ±hours/minutes, or apply a fixed date & time.
* **Async File Search (`Alt+F7`) + Feed to Pane:**
  * Search subdirectories by wildcard/Regex, text content, and KB size range, then feed results directly into the active pane for bulk renaming or transfer.
* **Document & ID Smart Tags:**
  * Added `{doc_title}`, `{doc_author}`, `{pages}` (for `.pdf`, `.docx`, `.txt`, `.md`), plus `{rand4}` and `{uuid8}`.

---

## [v1.6.0] — 2026-12-01
### 🇷🇺 Что нового
* **Двухпанельный режим (Total Commander Mode):**
  * Опциональное переключение кнопкой **«◫ 2 панели»** (`Ctrl+2`) разделяет рабочую область на две независимые панели (**Левую** и **Правую**) с подсветкой активной панели.
  * Кнопки быстрого сворачивания боковых панелей (`👁` и `🛠`) для работы с двумя таблицами во всю ширину экрана.
  * Для каждой панели доступны быстрый выбор дисков (`C:`, `D:`, …), кнопка `⬆ ..`, редактируемая адресная строка, свой фильтр поиска, сортировка и вход в папки по двойному клику.
* **Файловые операции Total Commander (`F3` / `F5` / `F6` / `F7` / `F8`):**
  * Нижняя панель функциональных клавиш и горячие клавиши: `F3` (Просмотр), `F5` (Копировать в противоположную панель), `F6` (Переместить, включая перенос между разными дисками), `Shift+F6` (Быстрое переименование строки), `F7` (Создать папку), `F8` / `Del` (Удалить в Корзину), `Tab` (Сменить панель), `Ctrl+U` (Поменять панели местами), `Ctrl+=` (Открыть ту же папку во второй панели).
  * **Копирование и перенос с переименованием по правилам ReStem:** в окне `F5` / `F6` можно сразу применить текущие теги EXIF / MediaInfo / аудио и раскладку по подпапкам при копировании или перемещении в другую панель, с выбором политики конфликтов (`Автосуффикс _1/_2`, `Пропустить`, `Перезаписать`), прогресс-баром и кнопкой отмены.
* **Сравнение папок (`⇄ Сравнить`):**
  * Наглядная подсветка и пометка файлов в обеих панелях: `★ Уникальный`, `▲ Новее`, `▼ Старее`, `≠ Отличается размер`.

### 🇬🇧 What's New
* **Total Commander-Style Dual-Pane Mode:**
  * Optional **◫ Dual Pane** toggle (`Ctrl+2`) splits the workspace into independent **Left** and **Right** file panes with active-pane highlighting.
  * Added collapsible sidebar buttons (`👁` and `🛠`) so both panes can use the full window width.
  * Each pane features drive buttons (`C:`, `D:`, …), `⬆ ..` parent navigation, editable path bar, independent filter/sort, and double-click folder traversal.
* **Total Commander File Operations (`F3` / `F5` / `F6` / `F7` / `F8`):**
  * Bottom function-key bar and shortcuts: `F3` (View), `F5` (Copy to opposite pane), `F6` (Move, including cross-volume fallback), `Shift+F6` (Inline Rename), `F7` (New Folder), `F8` / `Del` (Move to Recycle Bin), `Tab` (Switch pane), `Ctrl+U` (Swap panes), `Ctrl+=` (Mirror active folder to opposite pane).
  * **Copy/Move with ReStem Rename Rules:** apply EXIF / MediaInfo / Audio tags and subfolder organization directly during `F5` / `F6` transfer with conflict policy (`Auto-suffix _1/_2`, `Skip`, `Overwrite`), live progress bar, and cancel button.
* **Folder Comparison (`⇄ Compare`):**
  * Highlights differences across both panes: `★ Unique`, `▲ Newer`, `▼ Older`, and `≠ Different size`.

---

## [v1.5.0] — 2026-11-24
### 🇷🇺 Что нового
* **Аудио-теги (ID3v2 / ID3v1 / FLAC / OGG / Opus / M4A / WAV) и обложки треков:**
  * Нативные парсеры на чистом Rust без внешних библиотек: добавлены теги `{artist}`, `{album}`, `{title}`, `{track}`, `{audio_year}`, `{genre}`, `{audio_bitrate}`, `{sample_rate}`, а также `{duration}` для аудиофайлов.
  * Встроенный предпросмотр извлекает и отображает обложку альбома (`APIC` / `PICTURE` / `covr`), исполнителя, альбом, трек, год, жанр, длительность и битрейт.
* **Расширенный EXIF для фото (JPEG, HEIC/HEIF, WebP, PNG, TIFF/RAW):**
  * Поддержка чтения EXIF-заголовков из **HEIC**, **WebP** (`EXIF`), **PNG** (`eXIf`) и **RAW** (`CR2`, `NEF`, `ARW`, `DNG`, `ORF`, `RW2`, `TIFF`).
  * Новые теги: `{exif_time}` (`ЧЧ-ММ-СС`), `{lens}` (объектив), `{iso}`, `{aperture}` (`f2.8`), `{shutter}` (`1-500s`).
* **Парные файлы (Sidecars) и предпросмотр кадра видео:**
  * Опция **«📎 Парные файлы»** автоматически синхронизирует переименование и перемещение субтитров (`.srt`, `.ass`, `.ssa`, `.vtt`, `.sub`, `.idx`) и sidecar-файлов (`.xmp`, `.nfo`, `.thm`, `.aae`) вместе с основным видео/фото.
  * При наличии `ffmpeg` в `PATH` в карточке предпросмотра видео асинхронно загружается миниатюра кадра.
* **Контроль конфликтов, ручная правка строк и безопасный обмен имён:**
  * Подсветка дубликатов, недопустимых символов, зарезервированных имён Windows (`CON`, `NUL`, `COM1`…) и длинных путей (`> 260`) прямо в таблице, фильтр **«⚠ Конфликты / Ошибки»** и опция автосуффикса (`_1`, `_2`).
  * Двухфазное безопасное переименование (корректно обрабатывает циклический обмен `A ↔ B` и смену регистра в Windows).
  * Кнопка `✏` прямо в строке таблицы позволяет вручную отредактировать новое имя любого объекта.
* **Раскладка по подпапкам (Organize), дубликаты и теги хешей:**
  * Перенос файлов по шаблону подпапок (например, `{year}/{month}`, `{exif_date}`, `{media_date}/{res}`, `{artist}/{album}`) с полным откатом `Ctrl+Z` (включая удаление созданных пустых папок).
  * Модальное окно **«🧬 Дубликаты»**: быстрый 3-этапный поиск точных копий (размер → частичный SHA-256 → полный SHA-256) с выделением копий и удалением в Корзину.
  * Новые теги контрольных сумм и размера: `{size}`, `{crc32}`, `{sha256_8}` (вычисляются лениво).
* **Производительность, Pipeline правил, пресеты JSON, CLI и проверка обновлений:**
  * Фоновое (асинхронное) сканирование каталогов с индикатором прогресса и кнопкой **«✖ Отмена»**.
  * Несколько цепочек **«Поиск и замена»** (`➕ Шаг`) и настраиваемый порядок этапов переименования (**«⚙ Порядок этапов (Pipeline)»**).
  * Сохранение полных пресетов в `restem_presets.json` с кнопками **«📤 Экспорт .json» / «📥 Импорт .json»** и автомиграцией старых пресетов.
  * Полноценный **CLI-режим** для `.bat`-скриптов (`restem <DIR> --preset <NAME> [--recursive] [--dry-run | --apply]`, `--list-presets`) и ненавязчивая проверка новых релизов GitHub.

### 🇬🇧 What's New
* **Pure-Rust Audio Tags (ID3v2 / ID3v1 / FLAC / OGG / Opus / M4A / WAV) & Cover Art:**
  * Added `{artist}`, `{album}`, `{title}`, `{track}`, `{audio_year}`, `{genre}`, `{audio_bitrate}`, `{sample_rate}`, and `{duration}` support for audio files.
  * Item Preview renders embedded album cover art (`APIC` / `PICTURE` / `covr`) along with full track metadata.
* **Extended Photo EXIF (JPEG, HEIC/HEIF, WebP, PNG, TIFF/RAW):**
  * Added EXIF parsing for **HEIC**, **WebP** (`EXIF`), **PNG** (`eXIf`), and **RAW** (`CR2`, `NEF`, `ARW`, `DNG`, `ORF`, `RW2`, `TIFF`), plus `{exif_time}`, `{lens}`, `{iso}`, `{aperture}`, and `{shutter}` tags.
* **Sidecar Sync & Async Video Frame Thumbnails:**
  * **📎 Sync sidecar files** keeps `.srt`, `.ass`, `.vtt`, `.xmp`, `.nfo`, etc. aligned with their primary video/photo filename and destination folder.
  * Extracts a video frame thumbnail asynchronously in Item Preview when `ffmpeg` is available on `PATH`.
* **Collision Detection, Windows Name Validation, Inline Row Edit & 2-Phase Rename:**
  * Highlights duplicate targets, reserved Windows names, invalid chars, and paths `> 260` characters before applying, with optional `_1`/`_2` auto-suffix resolution and 2-phase safe swaps (`A ↔ B`).
  * Added inline `✏` editing in the preview table to fine-tune individual filenames manually.
* **Subfolder Organize, Duplicate File Finder & Hash Tags:**
  * Move files into dynamic subfolder templates (e.g. `{year}/{month}`, `{media_date}/{res}`, `{artist}/{album}`) with full `Ctrl+Z` undo and cleanup of newly created empty directories.
  * **🧬 Duplicate Finder** runs a fast 3-stage scan (size → partial SHA-256 → full SHA-256) and lets you move selected copies to Recycle Bin.
  * Added lazy `{size}`, `{crc32}`, and `{sha256_8}` tags.
* **Async Scanner, Custom Rule Pipeline, JSON Presets, CLI Mode & Update Check:**
  * Non-blocking directory scanner with live progress indicator and Cancel button.
  * Chained **Find & Replace** steps (`➕ Step`) and reorderable **Rule Pipeline**.
  * Full JSON presets (`restem_presets.json`) with **Export/Import `.json`**, headless **CLI mode** (`--preset`, `--preset-file`, `--dry-run`, `--apply`, `--list-presets`), and non-blocking GitHub release update check.

---

## [v1.4.0] — 2026-11-23
### 🇷🇺 Что нового
* **Поддержка MediaInfo для переименования видео:**
  * Добавлены новые умные теги для переименования видеофайлов: `{res}` (`2160p`, `1080p`, `720p`, `480p` и др.), `{vcodec}` (`H264`, `HEVC`, `AV1`, `VP9`, `ProRes` и др.), `{acodec}` (`AAC`, `AC3`, `EAC3`, `Opus`, `DTS`, `FLAC` и др.), `{ach}` (`1.0`, `2.0`, `5.1`, `7.1`), `{fps}` (`23.98fps`, `24fps`, `60fps`), `{duration}` (`04m35s`, `01h02m05s`), `{bitrate}` (`15Mbps`, `850kbps`), `{hdr}` (`HDR10`, `HLG`, `DV`) и `{media_date}` (дата записи из метаданных контейнера).
  * Существующие теги `{w}x{h}`, `{w}`, `{h}` теперь также автоматически работают для видеофайлов.
* **Встроенный парсер контейнеров + внешний fallback:**
  * Нативное чтение заголовков на чистом Rust (без внешних DLL и зависимостей) для `MP4`, `M4V`, `MOV`, `3GP`, `MKV`, `WebM`, `AVI` и `FLV`.
  * При наличии в `PATH` системных утилит `MediaInfo CLI` или `ffprobe` они автоматически используются как запасной источник для редких форматов (`TS`, `M2TS`, `WMV`, `MPG`, `VOB`, `OGV`) или неполных заголовков.
* **Предпросмотр MediaInfo и быстрые пресеты:**
  * В карточке **«👁 Предпросмотр объекта»** при выборе видео отображаются разрешение, класс качества, HDR, видео-/аудиокодеки, каналы звука, длительность, битрейт, дата записи и источник метаданных.
  * В таблице добавлена визуальная пометка `🎬 Видео` в столбце **«Тип»**, а на панели правил и пресетов — быстрая вставка видео-тегов в один клик и готовые пресеты для переименования фильмов и роликов.

### 🇬🇧 What's New
* **Video MediaInfo Support for Batch Renaming:**
  * Added new Smart Tags for video files: `{res}` (`2160p`, `1080p`, `720p`, `480p`, etc.), `{vcodec}` (`H264`, `HEVC`, `AV1`, `VP9`, `ProRes`, etc.), `{acodec}` (`AAC`, `AC3`, `EAC3`, `Opus`, `DTS`, `FLAC`, etc.), `{ach}` (`1.0`, `2.0`, `5.1`, `7.1`), `{fps}` (`23.98fps`, `24fps`, `60fps`), `{duration}` (`04m35s`, `01h02m05s`), `{bitrate}` (`15Mbps`, `850kbps`), `{hdr}` (`HDR10`, `HLG`, `DV`), and `{media_date}` (recorded date from container metadata).
  * Existing `{w}x{h}`, `{w}`, `{h}` dimension tags now work automatically for video files as well.
* **Built-In Container Parser + Optional External Fallback:**
  * Zero-dependency pure-Rust header parsing for `MP4`, `M4V`, `MOV`, `3GP`, `MKV`, `WebM`, `AVI`, and `FLV`.
  * Automatically falls back to `MediaInfo CLI` or `ffprobe` (if available in `PATH`) for uncommon containers (`TS`, `M2TS`, `WMV`, `MPG`, `VOB`, `OGV`) or incomplete headers.
* **Video MediaInfo Preview & Quick Presets:**
  * Selecting a video file in **👁 Item Preview** displays resolution, quality tier, HDR status, video/audio codecs, channels, duration, bitrate, recorded date, and parser source.
  * Added a distinct `🎬 Video` type badge in the preview table, one-click video tag buttons in Section 3, and dedicated quick presets for batch renaming videos.

---

## [v1.3.0] — 2026-11-14
### 🇷🇺 Что нового
* **Умные теги (Smart Tags) и чтение EXIF:** динамическая подстановка переменных `{date}`, `{year}`, `{month}`, `{day}`, `{exif_date}` (дата съёмки из EXIF), `{camera}` (модель камеры/смартфона из EXIF), `{parent}` (имя родительской папки) и `{w}x{h}` (разрешение изображения в пикселях).
* **Новые правила переименования:** двусторонняя транслитерация (`RU → LAT` и обратная `LAT → RU`), функция санации имён (автоочистка двойных пробелов и недопустимых символов), вставка текста по индексу символа (от начала или с конца) и переименование по списку (`.txt` / `.csv` / буфер обмена).
* **Посимвольная Diff-подсветка и масштабирование UI:** наглядное выделение удаляемых и добавляемых символов прямо внутри имён файлов в таблице, встроенная интерактивная шпаргалка по регулярным выражениям (`[?] Regex`) и кнопки масштабирования интерфейса (`A-` / `100%` / `A+`).
* **Системная интеграция и многошаговый откат:** стек истории откатов на 20 шагов (`Ctrl+Z`), экспорт автономного `.bat`-скрипта отката, открытие файлов двойным кликом, автосохранение настроек и пользовательских пресетов, поддержка аргументов командной строки и добавление пункта «Открыть в ReStem» в контекстное меню папок Проводника Windows.
* **Интеграция с GitHub:** добавлена кнопка быстрого перехода в репозиторий `🌐 GitHub` на верхней панели инструментов, а также прямые ссылки на репозиторий и страницу проверки новых релизов (`Releases`) в окне «ℹ О программе».

### 🇬🇧 What's New
* **Smart Tags & Built-In EXIF Reader:** dynamic tag expansion for `{date}`, `{year}`, `{month}`, `{day}`, `{exif_date}` (JPEG EXIF capture date), `{camera}` (EXIF camera model), `{parent}` (parent folder name), and `{w}x{h}` (image dimensions in pixels).
* **New Renaming Rules:** bidirectional transliteration (`RU → LAT` and reverse `LAT → RU`), filename sanitization (collapsing multiple spaces and stripping invalid characters), character-index text insertion, and batch renaming from custom lists (`.txt` / `.csv` / clipboard).
* **Inline Character Diff & UI Scaling:** real-time character-level diff highlighting in the preview table, interactive Regex Cheat Sheet (`[?] Regex`), and UI zoom controls (`A-` / `100%` / `A+`).
* **System Integration & Multi-Step Undo:** 20-step Undo history stack (`Ctrl+Z`), standalone `.bat` rollback script export, double-click file opening, persistent settings and custom user presets, CLI folder path arguments, and 1-click Windows Explorer folder context menu integration ("Open in ReStem").
* **GitHub Repository Integration:** added a quick `🌐 GitHub` button in the top toolbar and direct links to the official repository and latest `Releases` page inside the `ℹ About` dialog.

---

## [v1.2.0] — 2026-11
### 🇷🇺 Что нового
* **Улучшенная типографика и читаемость:** подключены системные шрифты Windows (`Segoe UI`, `Consolas`, `Segoe UI Emoji`), увеличен размер шрифта и высота строк таблицы, настроен высокий контраст текста для светлой и тёмной темы.
* **Обновлённый дизайн главного окна:** блоки правил, навигации и предпросмотра оформлены в виде скруглённых карточек с цветовыми акцентами заголовков.
* **Окно «ℹ О программе»:** добавлено модальное окно с информацией о текущей версии сборки, списке возможностей, лицензии и кнопкой быстрого копирования версии в буфер обмена.

### 🇬🇧 What's New
* **Enhanced Typography & Readability:** integrated native Windows fonts (`Segoe UI`, `Consolas`, `Segoe UI Emoji`), increased base font size and table row height, and improved text contrast across Light and Dark themes.
* **Refined Main Window UI:** redesigned rule blocks, folder explorer, and item preview into rounded card containers with accented section headers.
* **About Dialog (`ℹ About`):** added an information modal displaying the current build version, feature summary, license details, and a one-click version copy button.

---

## [v1.1.0] — 2026-11
### 🇷🇺 Что нового
* **Предпросмотр объектов (Item Preview):** встроенный просмотр миниатюр и разрешения изображений (`jpg`, `png`, `webp`, `bmp`, `ico`, `gif`), а также чтение первых 4 КБ текстовых файлов и исходного кода.
* **Удаление в Корзину (Recycle Bin):** безопасное пакетное и одиночное удаление файлов и папок в стандартную Корзину Windows с окном подтверждения.
* **Сортировка и фильтрация:** натуральная сортировка (`1, 2, 10`), сортировка по клику на заголовки столбцов, фильтрация по размеру, стоп-словам, статусу и защита системных папок (`.git`, `node_modules`).
* **Транслитерация и расширения:** перевод кириллицы в латиницу (`RU → LAT`) и пакетная смена регистра или типа расширения файлов.

### 🇬🇧 What's New
* **Item Preview:** built-in thumbnail and resolution preview for images (`jpg`, `png`, `webp`, `bmp`, `ico`, `gif`) and first 4 KB text/code preview.
* **Recycle Bin Deletion:** safe batch and single-item deletion to the Windows Recycle Bin with confirmation dialog.
* **Sorting & Filtering:** natural sorting (`1, 2, 10`), clickable column headers, file size and stop-word filters, status filter, and hidden/system folder protection (`.git`, `node_modules`).
* **Transliteration & Extensions:** Cyrillic-to-Latin conversion (`RU → LAT`) and batch file extension transformation.

---

## [v1.0.0] — 2026-11
* Первый публичный релиз **ReStem** (рекурсивное переименование файлов и папок, регулярные выражения Regex, автонумерация, Drag-and-Drop, переключение языков `RU / EN`, светлая и тёмная темы, откат `Undo`).
* Initial public release of **ReStem** (recursive file and folder renaming, Regex support, sequential numbering, Drag-and-Drop, `RU / EN` localization, Light and Dark themes, `Undo` support).
