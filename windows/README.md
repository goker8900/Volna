# Однофайловая сборка

Загрузчик распаковывает встроенный ZIP в каталог текущего пользователя при первом запуске. Имя каталога содержит первые 16 символов SHA-256 архива. Временная папка переименовывается после успешной распаковки.

Для перепаковки из каталога windows поместите подготовленное окружение в app. В него входят Volna.exe с DLL UCRT64, share с темами, шрифтами, лицензиями и схемами GTK, etc/fonts, загрузчики изображений и loaders.cache с относительными путями, Python Embedded в .venv/Scripts с модулями и путями в python312._pth, скрипты, модель Vosk, Node и playwright-core. Скрипт pack.py упаковывает уже подготовленные файлы.

```bash
python pack.py
export VOLNA_BUILD=app-$(sha256sum payload.zip | cut -c1-16)
cargo build --target x86_64-pc-windows-gnu --release --locked
cat target/x86_64-pc-windows-gnu/release/volna-portable.exe payload.zip > Volna.exe
```
