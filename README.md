# Haven — нативный клиент и локальный Minecraft Host

**Build 72 · версия приложения 0.3.42**  
Целевая платформа: Windows 10/11 x64 (Windows 10 build 19041 или новее).

Haven состоит из одного нативного WinUI 3 Client и одного отдельного Rust Host. Host управляет локальной папкой Minecraft, процессом Java, консолью, файлами, TPS/Spark и резервным копированием. Клиент подключается к Host по `127.0.0.1:4174`. Веб-интерфейса и WebView2 нет; WebView/Wry не возвращать.

## Состояние Build 72

- Discord OAuth2 Authorization Code + PKCE: scopes `identify` и `guilds.members.read`.
- Host получает Discord-профиль и проверяет членство и точный ID требуемой роли через Discord API. Только после успешной проверки `authorized=true`, после чего открыт полный доступ к локальным управляющим API. Парольный второй фактор не предусмотрен.
- OAuth callback: `http://127.0.0.1:4174/oauth/callback`. Его необходимо зарегистрировать в Discord Developer Portal. Client ID, Guild ID и Role ID пока находятся в `host/src/discord.rs`; мастер настройки и хранение параметров Host будут отдельной задачей этапа 3. Секреты в репозитории и логах не хранить.
- Refresh token, если Discord его возвращает, хранится в Windows DPAPI с областью текущего Windows-пользователя. Host повторно проверяет членство и роль не реже одного раза в час; при ошибке проверки доступ закрывается. Если refresh token отсутствует или истёк, пользователь входит повторно. Для обновления токена без client secret Discord-приложение должно быть настроено как Public Client в Developer Portal; сам client secret Haven не хранит. Если Discord не возвращает refresh token, текущий вход действует до завершения Host, а после перезапуска потребуется повторная авторизация.
- API Host слушает только `127.0.0.1`; порт 4174 и RCON не открывать в Интернет.
- Все управляющие `/api/*` закрыты проверкой Discord authorization. Исключения только для handshake/installer probe, Discord login/status/logout и OAuth callback. `/api/app/settings`, `/api/app/pick-folder`, `/api/app/quit`, `/api/start`, `/api/stop`, файлы и backup требуют авторизации.
- Серверные операции используют отдельный operation mutex. Общий Host state mutex удерживается только на коротких изменениях/снимках состояния. `/api/status` не отправляет полный лог; клиент получает инкрементальные данные через `/api/logs?after=...`.
- Обычная остановка отправляет Minecraft-команду `stop` и ждёт завершения до 10 минут. Haven не завершает процесс автоматически по таймауту. Отдельная аварийная кнопка завершает только собственный Java process и требует подтверждения в диалоге.
- Бэкап работающего сервера выполняет подтверждённые `save-off` → `save-all flush` → копирование выбранных миров/метаданных → `save-on`. При неподтверждённой команде копирование отменяется; ошибки копирования или повторного включения автосохранения возвращаются пользователю.
- TPS/Spark понимает 5s, 10s, 1m, 5m и 15m в следующей строке после заголовка; оставлена совместимость с форматами на 3 и 4 окна.
- Paper считается содержащим встроенный Spark начиная с Minecraft 1.21, включая номера версии 26.x. Purpur не классифицируется как Paper только на основании номера версии.
- Host log — ограниченный кольцевой хвост; статус не отправляет весь накопленный лог. Информация из `logs/latest.log` читается хвостом максимум 1 MiB, а память Host — максимум 128 KiB для расчёта статуса.
- Installer проверяет порт 4174 и путь процесса, не присоединяется к Host из другой папки и не вызывает неавторизованный `/api/stop`. Установка прерывается, если запущенный Minecraft/Host нельзя безопасно идентифицировать.

## Структура репозитория

- `client/` — WinUI 3 Client и XAML-страницы.
- `host/` — Rust Host, Cargo manifest/lockfile и исходники в `host/src/`.
- `assets/` — иконки и графические ресурсы.
- `installer/` — сценарий Inno Setup.
- `docs/` — инструкции, статус и дорожная карта.
- `archive/` — исходный ZIP Build 72 для исторической сверки.

## Сборка и запуск на Windows

1. Клонируй репозиторий целиком или распакуй исходный архив в новую папку.
2. Запусти `sobrat-ustanovshchik.bat`.
3. После завершения сборки используй `output\Haven-Portable\ZAPUSTIT-HAVEN.bat` или `Haven Control.lnk`; установщик — `output\Haven-Setup.exe`.
4. Для установки запускай Setup обычным двойным щелчком и подтверждай системный UAC-запрос. Не запускай Setup через «Запуск от имени другого пользователя» или из чужой административной учётной записи: post-install запуск с `runasoriginaluser` должен вернуться к тому же Windows-пользователю, чьи `%LOCALAPPDATA%`, настройки и DPAPI-сессия используются Haven.
5. Не запускай одновременно портативный и установленный Haven: оба используют loopback-порт 4174. Клиент сверяет полный путь Host с путём рядом с собой и не подключается к чужому экземпляру.

## Диагностика

Все основные журналы находятся в `%LOCALAPPDATA%\Haven\logs` (резервный путь для launcher — `%TEMP%\Haven\logs`):

- `haven-client.log` — запуск WinUI Client и Host handshake.
- `haven-host.log` — запуск Rust Host и ошибки bind/инициализации.
- `haven-launcher.log` — PowerShell launcher.
- `haven-installer.log` — проверки Inno Setup перед обновлением.

Для диагностики различий Portable/Setup нужны записи с одной и той же машины и одного пользователя, в особенности `haven-installer.log`, `haven-host.log`, `haven-client.log` и `haven-launcher.log`. Build 72 содержит проверки старого Host и коллизии порта, но без реальных журналов установленного запуска точную исходную причину различия нельзя объявить доказанной.

## Проверка и ограничения выпуска

Статически проверяются исходники, версии, XML/XAML, конфигурации и целостность ZIP. Тесты Rust для OAuth role predicate, authorization allowlist, TPS-парсера, graceful stop/backup-related helpers и хвоста логов добавлены в исходники, но в этой рабочей среде Cargo/Rust toolchain отсутствует, поэтому они не запускались. Не выполнялись WinUI compile/publish, Inno Setup compile, PowerShell execution и Windows runtime. Не считать функции прошедшими Windows-проверку до ручного теста на Windows 10/11 x64.

## Отдельная оценка зависимостей и платформы (22 декабря 2026)

- Текущий Client: `net8.0-windows10.0.19041.0`, pinned SDK `8.0.428`, Windows App SDK `1.8.260921001`.
- Поддержка .NET 8 завершилась 10 ноября 2026. .NET 10 — поддерживаемый LTS, текущий patch на 8 декабря 2026 — 10.0.16, окончание поддержки — 14 ноября 2028. Переход на `net10.0-windows...` обязателен как отдельная работа, но не смешан с исправлениями Stage 1. [Официальная политика поддержки .NET](https://dotnet.microsoft.com/en-us/platform/support/policy).
- Windows App SDK 1.8 завершил обслуживание 24 сентября 2026. Текущий Stable — Windows App SDK 2.7.2 (8 декабря 2026). Переход с 1.8 на 2.x требует отдельной XAML/packaging проверки и не включён в этот bugfix. [Windows App SDK release lifecycle](https://learn.microsoft.com/windows/apps/windows-app-sdk/stable-channel).
- В Cargo.lock зафиксированы `reqwest 0.11.27`, `url 2.5.4`, `idna 1.0.3`, `windows-sys 0.61.2`, `rfd 0.15.4`. На 22 декабря 2026 доступны `reqwest 0.13.5` (MSRV 1.85), `url 2.5.9` (MSRV 1.63), `windows-sys 0.101.0` (MSRV 1.85) и `rfd 0.18.0` (MSRV 1.92). Новые поколения HTTP/TLS и raw Windows API требуют проверки совместимости, а `rfd 0.18` поднимает MSRV. Не обновлять зависимости вслепую: сначала выбрать и закрепить Rust toolchain, обновить lockfile через Cargo и проверить Windows DPAPI/file picker. [reqwest 0.13.5](https://docs.rs/crate/reqwest/0.13.5), [url 2.5.9](https://crates.io/crates/url/2.5.9), [windows-sys 0.101.0](https://crates.io/crates/windows-sys/0.101.0), [rfd 0.18.0](https://crates.io/crates/rfd/0.18.0).

## Дальнейшие этапы

1. Завершить Windows-проверку и установочную диагностику Stage 1.
2. Затем обновить UI: Mica, сетки/карточки, анимации, hover/focus и DPI/window behavior.
3. Затем remote pairing, Discord setup wizard, client-side OAuth callback, encrypted direct transport и relay fallback. До этого Host остаётся только loopback.
4. После удалённого доступа: audit log, игроки, scheduled backups/restore, crash restart и Discord webhook.


## Автоматическая сборка

Pull request в `main` запускает workflow **Windows build** на Windows x64. После успешного завершения установщик и Portable-папка публикуются как артефакт `Haven-Windows-x64`. Успешный запуск workflow сам по себе не заменяет проверку запуска на реальной Windows 10/11 машине.
