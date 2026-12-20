# rattlegram

A rewrite of [aiogram 3](https://github.com/aiogram/aiogram) (async Telegram Bot API framework, Python) in
[Rattle](https://github.com/anthropics/rattle), Anthropic's Rust-like, verified systems language.

> Status: research experiment. Rattle itself is a research preview, not security audited, and supports
> x86-64 Linux only. Do not use rattlegram for anything that matters yet.

## What Rattle gives us today (checked against the Rattle repo, Dec 2026)

| Need | In Rattle std? | Plan |
|---|---|---|
| TCP sockets, DNS | Yes (`std::net`: `TcpStream`, `TcpListener`, `dns`) | Use directly |
| `async` / `.await` | Yes (async fn, async blocks, pinning) | Executor of our own, built on std threads + sockets |
| HTTP/1.1 client | No | Write a small client in Rattle (request writer + response parser) |
| TLS | No | See "Reaching the Bot API" below |
| JSON | No | Write a parser/serializer; derive-like codegen for Bot API types |
| Package registry | No (Bazel monorepo setup) | Depend on Rattle via a Bazel module, see `rattle/tests/outside` |

## Reaching the Bot API

`api.telegram.org` is HTTPS only, and Rattle has no TLS. Two options:

1. **Local Bot API server (recommended first).** Run Telegram's open-source
   [`telegram-bot-api`](https://github.com/tdlib/telegram-bot-api) server next to the bot. It speaks plain HTTP on
   localhost and does TLS to Telegram itself, so rattlegram only needs HTTP/1.1 over `TcpStream`. It also lifts the
   20 MB / 50 MB file limits.
2. **TLS via FFI** to a C library. Works, but per Rattle's guide a foreign call's contract is an axiom and the program
   must be built with `proved = False`, so we lose the end-to-end theorem.

## Proposed layout (mirrors aiogram 3)

```
rattlegram/
  client/      Bot, session (HTTP over TCP), API methods
  types/       Bot API types (generated from the Bot API schema)
  methods/     one struct per Bot API method
  json/        JSON parse/serialize
  dispatcher/  Dispatcher, Router, event observers, middlewares
  filters/     Command, text and magic-style filters
  fsm/         finite state machine + memory storage
  polling/     long polling (getUpdates); webhook later
  examples/    echo bot
```

## Building

Rattle needs x86-64 Linux with AVX2. Rattle ships no prebuilt compiler, so get one of these two ways:

```sh
git submodule update --init
tools/install_rattle.sh path/to/rattle-x86_64-linux.gz       # a binary bootstrapped from the pinned commit
(cd third_party/rattle/rattle && ./bootstrap.sh)              # or build it: about 5 hours on 4 cores
```

Then:

```sh
bazel run //examples/hello              # proves and runs hello-world
bazel test //examples/hello:hello_test
bazel test //json:json_test //http:http_test //client:client_test
```

Put local Bazel settings (a registry mirror, another Rattle checkout via `--override_module=rattle=...`) in an
untracked `user.bazelrc`.

## Running a local Bot API server

rattlegram talks plain HTTP to Telegram's [`telegram-bot-api`](https://github.com/tdlib/telegram-bot-api) server,
which listens on port 8081 by default. It needs an `api_id` and `api_hash` from <https://my.telegram.org>. Build
it from that repository, or use the community Docker image:

```sh
docker run -d -p 8081:8081 -e TELEGRAM_API_ID=<api_id> -e TELEGRAM_API_HASH=<api_hash> aiogram/telegram-bot-api
```

Then check the token with `getMe`:

```sh
BOT_TOKEN=<token from @BotFather> bazel run //examples/get_me
# BOT_API_HOST and BOT_API_PORT pick another server.
```

To receive updates through a local server (milestone 3), log the bot out of Telegram's cloud server once first, with
`https://api.telegram.org/bot<token>/logOut`. `getMe` works without that.

## Milestones

1. Bazel module that builds a hello-world against Rattle.
2. HTTP/1.1 client + JSON; call `getMe` through a local Bot API server.
3. Core types (`Update`, `Message`, `User`, `Chat`) and `sendMessage`; long polling echo bot.
4. Dispatcher + Router + Command filter (aiogram 3's `@router.message(Command("start"))` shape).
5. Middlewares, FSM, more types/methods generated from the Bot API spec.
6. Proofs: start with `#[total]` JSON parser and HTTP response parser (no panics, terminates on any input).
