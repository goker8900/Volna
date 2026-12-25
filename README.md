# Volna

Музыкальный плеер для Linux на Rust, GTK 4 и libmpv. Воспроизведение использует аккаунт Яндекс Музыки с доступом к полным трекам. Поиск по каталогу Spotify подбирает соответствующие записи в Яндекс Музыке.

- «Моя волна», избранное, плейлисты и несколько аккаунтов
- Предзагрузка, кроссфейд и защита от повторов
- Лайки и дизлайки, таймер сна и фильтр «Под водой»
- Локальное распознавание русских голосовых команд через Vosk
- MPRIS и дополнительный виджет для KDE Plasma 6

## Сборка

Понадобятся Rust и Cargo, GTK 4.12 или новее с поддержкой CSS backdrop-filter для размытия, libmpv, pkg-config, Python 3, curl, secret-tool и рабочий Secret Service. Для голосовых команд нужны pactl и parec. Для поиска Spotify нужны Node.js, npm и Chromium от Playwright.

Из корня проекта выполните

```sh
python3 -m venv .venv
.venv/bin/python -m pip install -r requirements.txt
npm ci
npx playwright-core install chromium
cargo build --locked --release
install -m 755 target/release/volna ./volna
./start.sh
```

Войдите в Яндекс через меню профилей. Токены сохраняются в системном хранилище секретов. Настройки и история хранятся в `~/.config/VolnaLocal/`.

Голосовое управление по умолчанию включено. Для него распакуйте модель [vosk-model-small-ru-0.22](https://alphacephei.com/vosk/models) в одноимённый каталог в корне проекта. Чтобы до первого запуска отключить микрофон, выполните

```sh
mkdir -p ~/.config/VolnaLocal
printf 0 > ~/.config/VolnaLocal/voice.enabled
```

## Медиа-остров

В каталоге `plasma/` расположен виджет для KDE Plasma 6. Установите его командой `kpackagetool6 -t Plasma/Applet -i ./plasma` и добавьте «Медиа-остров +» на панель. Виджет использует внутренний модуль Plasma MPRIS. Для обложек Chrome из Flatpak предусмотрен локальный путь к дополнительному сервису media-capsule, который в проект не входит.

## Проверка

`cargo test --locked` запускает локальные тесты с беззвучным аудиовыходом. Проверка реального аккаунта исключена из стандартного запуска.
