# Vantly

Нативный менеджер серверов для macOS: живые метрики, Docker и терминал по SSH.

## Сборка

Нужны Rust (версия из `rust-toolchain.toml`) и Xcode Command Line Tools
(`xcode-select --install`): мост к Secure Enclave написан на Swift и собирается
`swiftc` при сборке.

```sh
cargo run
```

## Где лежат данные

Папка `~/Library/Application Support/vantly` (права `0700`, файлы `0600`):

- `settings.json` — настройки (тема, язык, цвет, экран блокировки); открытый файл.
- `servers.json` — список серверов; зашифрован ключом сессии.
- `keys.json` — список SSH-ключей (имена, отпечатки); зашифрован ключом сессии.
- `forwards.json` — правила проброса портов; зашифрован ключом сессии.

Закрытые SSH-ключи и ключ сессии лежат в связке ключей macOS (сервис `vantly.v1`),
ключ сессии открывается через Touch ID или пароль macOS.

Правила разработки — в `AGENTS.md`.
