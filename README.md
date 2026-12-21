<div align="center">

<img src="https://capsule-render.vercel.app/api?type=waving&color=gradient&customColorList=6,11,20&height=220&section=header&text=AsumaMD%20Rust&fontSize=70&fontColor=fff&animation=fadeIn&fontAlignY=38&desc=Asuma%20Multi%20Device%20WhatsApp%20Bot%20%E2%80%94%20Rust%20Edition&descAlignY=58&descSize=20" width="100%"/>

[![Rust](https://img.shields.io/badge/Rust-Edition%202021-orange?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![whatsapp-rust](https://img.shields.io/badge/whatsapp--rust-v0.9-25D366?style=for-the-badge&logo=whatsapp&logoColor=white)](https://crates.io/crates/whatsapp-rust)
[![Docker](https://img.shields.io/badge/Docker-Ready-2496ED?style=for-the-badge&logo=docker&logoColor=white)](Dockerfile)
[![RAM](https://img.shields.io/badge/RAM-%C2%B13%20MB-blueviolet?style=for-the-badge)]()
[![License](https://img.shields.io/badge/License-MIT-green?style=for-the-badge)](LICENSE)

**Asuma Multi Device**, **Rust** edition 🦀 — a lightweight, fast WhatsApp bot ported from the original [Asuma](https://github.com/asuma-labs/asuma) script. No Node.js, no `node_modules`, just a single ±34 MB binary that idles at around **3 MB of RAM**.

[Features](#-features) • [Why Rust](#-why-rust) • [Requirements](#-requirements) • [Getting Started](#-getting-started) • [Configuration](#-configuration) • [Credits](#-credits)

</div>

---

## ✨ Why Rust?

| | JavaScript (original) | Rust (this repo) |
|---|---|---|
| ⚡ Speed | Interpreted, needs a Node/Bun runtime | Native binary, runs directly |
| 🪶 RAM | Hundreds of MB (runtime + `node_modules`) | **±3 MB** at idle |
| 📦 Size | `node_modules` can reach hundreds of MB | One **±34 MB** binary, no runtime dependencies |
| 🛡️ Stability | Errors surface at runtime | Errors caught at compile time (type-safe) |
| 🔁 Restarts | Re-pair if the session breaks | Durable SQLite session, restart without re-pairing |

The result: the bot runs happily on even the smallest VPS or panel, commands respond faster, and there's no `npm install` drama. 🔥

---

## 🎮 Features

An image dashboard menu with interactive **≈ MENU**, **👑 OWNER**, and **⚡ PING** buttons. `.menu` sends the plain-text command list first (readable everywhere, including WhatsApp Web, which can't render native-flow buttons) and then the button dashboard for phones. `.menu text` sends only the text list.

- 🎮 **General** — `.menu` `.ping` `.info` `.status`
- 🖼️ **Media & Stickers** — `.sticker` `.toimg` `.tomp4` `.brat` (rendered locally) `.iqc <text>` (fake WhatsApp iOS dark-mode long-press chat: reaction bar, bubble, and glass context menu) `.toaudio` (video→audio) `.readvo` (open view-once)
- ⬇️ **Downloader** — `.tt` (TikTok video, no watermark via tikwm) `.ttmp3` (TikTok audio) `.play <title>` `.ytmp3` `.ytmp4` (YouTube via yt-dlp, Savetube fallback) `.igdl <link>` (Instagram)
- 🛠️ **Tools** — `.get <url>` `.ssweb <url>` (website screenshot) `.scrape <url>` (page metadata) `.headers <url>` `.cuaca <city>` (weather) `.sholat <city>` (prayer times, computed locally) `.wiki <topic>` `.translate <code> <text>` `.qr <text>` (QR code, generated locally) `.tts [lang] <text>` (text-to-speech voice note) `.kbbi <word>` (Indonesian dictionary) `.ocr` (read text from a replied image, local tesseract) `.hitungumur <birthdate>` (age/zodiac/shio/weton) `.afk` `.remind <minutes> <text>` `.family100`
- 👥 **Group** — `.hidetag` `.antilink on/off` `.welcome on/off` `.welcomeimg on/off` (welcome/goodbye with the group profile picture, caption = welcome text, default on) `.setwelcome <text>`/`.setgoodbye <text>` (custom text, `{user}` `{group}` placeholders) `.antidelete on/off` `.adminonly on/off` (only group admins + owner can use the bot in that group; non-admin commands silently ignored; alias `.onlyadmin` `.adminsaja`) `.kick` `.del` (reply a message to delete it for everyone; admin, alias `.delete` `.hapuspesan`) `.promote` `.demote` `.add` `.kudeta` (demotes every admin except the bot) `.antikudeta on/off/log` (watcher: whoever demotes an admin gets demoted, the victim is re-promoted, logged) (admin) `.cekgroup [invite link|group JID]` (group info: creator + still in group or already out, created date WIB, members/admins, bot admin status, announce/restrict/ephemeral settings; alias `.infogrup` `.groupinfo`) `.outgroup` (bot leaves the group after a 60s confirmation; admin/owner; alias `.leftgroup` `.leavegroup` `.keluargrup`)
- 👑 **Owner** — `.public` `.self` `.restart` `.setpref` `.bc` `.backup` `.ban @user [reason]` `.unban @user` `.listban` (banned users are silently ignored; data in `database/banned.json`) `.listgrup` (all joined groups: members, bot-admin status, group ID) `$ <command>` (shell)
- 🧩 **Owner: Plugins & Cases** — `.plugin list` `.listplugin` `.getp` `.delp` `.addp` `.listcase` `.getcase` `.addcase` `.delcase`
- 🤖 **Jadibot** — `.jadibot <number>` `.stopjadibot` `.listjadibot` (public; clones are isolated and never gain owner powers)
- 🎲 **Fun & Primbon** — `.akankah` `.apakah` `.bisakah` `.kapan` (12 yes/no-style fortune commands), 43 `.cek*` commands (`.cekbaik`, `.cekganteng`, `.cekjodoh`, etc.), `.suit` `.tebakangka` `.mimpi` `.soulmatch`, primbon `.artinama` `.zodiak` `.tafsirmimpi` `.nomerhoki` `.ramalanjodoh` `.shio <year>` `.weton <date>`, local datasets `.quote` `.fakta` `.pantun` `.joke` `.truth` `.dare`, `.ship @a @b`, and more
- 🕌 **Religion & Info** — `.asmaulhusna` `.doa` `.quran <surah> <ayah>` `.niatsholat` `.gempa` (earthquake info) `.berita` (news) `.harilibur` (public holidays) `.kurs` (exchange rates) `.npm` `.lirik` (lyrics) `.pin <keyword> [count]` (Pinterest album, up to 10; `.pin2` for one random image) `.wallpaper <keyword>` (Wallhaven) `.kalkulator` `.base64` `.styleteks` `.passgen`
- 👤 **User** — `.daftar` (register) `.profile` `.daily` `.leaderboard` `.transfer` (coins/exp/level, stored in `database/users.json`)
- ⚔️ **RPG** — `.adventure` `.mining` `.mancing` (fishing) `.berburu` (hunting) `.dungeon` `.heal`, shop `.toko` `.buy` `.sell` `.inventory`, bank `.bank` `.deposit` `.withdraw` (1%/day interest), `.energi` `.buyenergi` — energy/HP regeneration, cooldowns, level-up rewards, all stored in `database/users.json`
- 🧩 **788-plugin conversion** — the remaining plugins from a 788-file JS plugin pack, converted to Rust with **no API keys** (local computation or public web scraping only): 21 quiz games (`.tebakgambar`, `.asahotak`, `.caklontong`, …), `.tictactoe`/`.ulartangga` vs bot, full group suite (anti-link/toxic/spam/sticker/…, welcome/goodbye/rules, absen, warn, mute, poll, giveaway), RPG jobs (`.work`, `.ngojek`, `.crime`, …), casino (`.slot`, `.dice`, `.coinflip`), pet/guild/marry, universal downloaders via yt-dlp (`.aio`, `.facebookdl`, …), search scrapers (`.yts`, `.gsmarena`, `.chords`, `.resep`, …), sticker tools (`.attp`, `.emojimix`, `.smeme`), AI chat/personas + text-to-image via keyless Pollinations (`.aiv2`, `.text2img`, `.toanime`, …), and a large owner suite (economy admin, premium/sewa management, broadcast, backup). Spam/phishing plugins were deliberately **not** ported.
- 🕵️ **OSINT (public sources only)** — `.menuosint` `.username <name>` (check a username across 40+ public platforms) `.cekip <ip>` `.whois <domain>` (RDAP) `.dns <domain>` (DNS-over-HTTPS) `.cekemail <email>` (format/MX/disposable) `.subdomain <domain>` + `.cekssl <domain>` (certificate transparency logs) `.wayback <url>` `.cekshort <url>` (expand redirects) `.cekweb <url>` `.lookup <domain/ip>` `.dork <keyword>`, public profile lookups `.githubuser` `.igstalk` `.ttstalk` `.ytstalk` `.robloxstalk` `.ffstalk <id>` `.genshinstalk <uid>` — all keyless scraping/public endpoints, no doxing/breach/phone-owner lookups
- 📦 **Package tracking & phone finder** — `.cekresi [courier] <resi> [last 4/5 phone digits]` (JNE, J&T, SiCepat, AnterAja, ID Express, Ninja, Lion Parcel via official public endpoints, auto-detect courier, recipient address masked to city) and `.hp <phone name>` (specs + price + photo from Telset.id, GSMArena price fallback; pick other results with `.hp <name> <n>`)
- 🔍 **EXIF/metadata checker** — reply any media with `.cekexif` (alias `.exif`/`.metadata`): photo EXIF (camera, date, GPS + Maps link, exposure, f-number, ISO, focal length — send photos as documents, WhatsApp strips EXIF from regular photos), video/audio via ffprobe (codec, resolution, fps, duration, creation time, location tag), sticker pack name/publisher, file type/size/SHA-256 — all parsed locally
- 🔎 **WA profile / menfess / anime / crypto / hotnews** — `.wastalk <nomor>` one-shot public WhatsApp profile (registered, photo, about, business info; no online tracking), `.menfess <pesan>` anonymous group message (3/hour, no links/numbers, owner-only `.menfesslog`), `.anime <judul>` AniList info + trending/jadwal, `.crypto <simbol>` CoinGecko price USD/IDR + top 10, `.hotnews` Indonesian headlines from Antara/CNN/CNBC/Sindo RSS
- 📄 **Document checker** — reply a document with `.cekdoc` (alias `.cekdokumen`/`.docinfo`): filename, extension vs real type from magic bytes with a warning when they mismatch (e.g. an EXE renamed `.pdf`), size, SHA-256; PDF version/pages/title/author/creator/producer/dates/encrypted, DOCX/XLSX/PPTX core+app properties (title, author, created/modified, application, pages/words/slides), ZIP/RAR/7z entry list (top 20) with suspicious entries (exe/apk/sh/bat, path traversal) and zip-bomb ratio flagged, APK package guess + DEX/ABI/signature info, text lines/chars/encoding guess, image dimensions — all parsed locally, no API
- ⚔️ **SoC comparison** — `.vs <soc1> vs <soc2>` (alias `.vssoc`): AnTuTu v10 + Geekbench 6 single/multi + process node per-category winner with % gap and a final tally conclusion (e.g. 4-0); local database of 31 popular SoCs (Snapdragon/Dimensity/Helio/Exynos/Tensor/Apple/Unisoc, public average scores), nanoreview.net scrape fallback for unknown chips
- ⛏️ **Minecraft server status** — `.mcs [bedrock] <host>[:port]` (alias `.mcserver`/`.cekserver`): online/offline, MOTD (formatting codes stripped), version/protocol/software, players online/max + sample names, server icon as image, IP and port shown separately; Java first with Bedrock fallback via the public mcsrvstat.us API, no key
- 👀 Auto-read status/stories (redsw), just like the original script

Supported prefixes: `!` `.` `,` `🐤` `🗿`, or no prefix at all.

> Note: the owner's JavaScript eval (`>` / `=>`) wasn't ported, since Rust has no equivalent — use `$` for shell access. TikTok photo carousels are sent as sequential photos.

---

## 📋 Requirements

- 🦀 **Rust** (stable, edition 2021) — only for building from source
- 🐳 **Docker** — the easiest route, no Rust install needed
- 🎞️ **ffmpeg** + **zip** + **yt-dlp** + **fonts-dejavu-core** — media conversion, backups, the YouTube downloader, and sticker rendering (already included in the Docker image)
- 📱 A spare WhatsApp number for pairing (**not your main number** — unofficial automation carries a ban risk ⚠️)

---

## 🚀 Getting Started

### 🐳 Option 1: Docker (recommended)

```bash
git clone https://github.com/renzydafirenze-gif/asuma-bot-rust.git
cd asuma-bot-rust
docker build -t asuma-bot-rust .
docker run -d --name asuma-bot --restart unless-stopped \
  -e OWNER_NUMBERS=628xxxxxxxxxx \
  -e PAIRING_NUMBER=628xxxxxxxxxx \
  -v ./session:/app/session \
  -v ./database:/app/database \
  asuma-bot-rust
docker logs -f asuma-bot
```

The pairing code appears in the logs. Enter it in WhatsApp → **Linked Devices → Link with phone number**. Or leave `PAIRING_NUMBER` empty to pair by QR code.

### 🦀 Option 2: Build from source

```bash
git clone https://github.com/renzydafirenze-gif/asuma-bot-rust.git
cd asuma-bot-rust
cp config.example.toml config.toml   # fill in your owner number
cargo build --release
./target/release/asuma-bot-rust --phone 628xxxxxxxxxx
```

### ☁️ On a Pterodactyl panel

Unlike a Node.js script, this bot is **a single binary**: use the included Docker egg (below) with the image built from this repo's `Dockerfile`, startup command `asuma-bot-rust`, and configuration via environment variables. No `npm install`, no `node_modules`. 🪶

---

## ⚙️ Configuration

Via `config.toml` (copy it from `config.example.toml`) or environment variables:

| Env | Description |
|---|---|
| `OWNER_NUMBERS` | Owner number(s), comma-separated if more than one |
| `PAIRING_NUMBER` | Bot number for the pairing code (empty = QR) |
| `MENU_IMAGE` | Path to the menu header image (default `menu.jpg`) |

This bot needs **no API keys**: every feature runs on web scraping (yt-dlp, wttr.in, Wikipedia, equran.id, and friends), local rendering (brat, iqc), or local computation (prayer times, primbon, RPG). No third-party REST APIs.

The pairing session lives in `session/` (SQLite) and bot data in `database/` — **never commit** either folder. 🔒

---

### 🦖 Pterodactyl

Import [`egg-wa-rustbot.json`](egg-wa-rustbot.json) via **Admin → Nests → Import Egg**, then create a server from the **Wa-RustBot** egg. The egg pulls a Docker image built from this repo's `Dockerfile`, so build and push that image first:

```bash
docker build -t ghcr.io/renzydafirenze-gif/wa-rustbot:latest .
docker push ghcr.io/renzydafirenze-gif/wa-rustbot:latest
```

Fill in `OWNER_NUMBERS` and `PAIRING_NUMBER` when creating the server, then hit Start — the pairing code shows up in the console. The session is stored in the server's `session/` folder.

---

## 🗂️ Folder Structure

```
asuma-bot-rust/
├── Cargo.toml              # Rust dependencies
├── Dockerfile              # Docker build (binary + yt-dlp/ffmpeg/fonts)
├── config.example.toml     # Example configuration
├── egg-wa-rustbot.json     # Pterodactyl egg
├── session/                # WhatsApp session (SQLite, created at runtime)
├── database/               # Bot data: users, RPG, banned list (runtime)
└── src/
    ├── main.rs             # Entry point
    ├── auth/               # Session storage (SQLite)
    ├── clone/              # Jadibot clone manager & worker
    ├── core/               # Message types, serializer, media helpers, logger
    ├── lib/                # Message handler, setup, case manager, sticker EXIF
    └── plugins/            # All commands, grouped by category
        ├── main/           # .menu dashboard + menu image
        ├── general/        # .ping .info .status
        ├── media/          # sticker, toimg, iqc, toaudio, readvo
        ├── sticker/        # .brat (local render)
        ├── downloader/     # YouTube, TikTok, Instagram (yt-dlp/scrape)
        ├── group/          # antilink, welcome, antidelete, kick/promote/add
        ├── tools/          # .get, fun tools, info tools
        ├── extra/          # fun/cek/primbon, religi/info, user, RPG + shop/bank
        └── owner/          # ban, jadibot, backup, plugin/case manager, shell
```

---

## 🙏 Credits

- 👑 **Renzy** ([@renzydafirenze-gif](https://github.com/renzydafirenze-gif)) — Porting
- 🌟 **ditss** / [asuma-labs](https://github.com/asuma-labs) — owner and author of the original Asuma script
- 📦 [whatsapp-rust](https://crates.io/crates/whatsapp-rust) — WhatsApp protocol library for Rust
- 🚚 [OpenResi](https://github.com/amayonaise/OpenResi) (MIT) — courier endpoint reference for `.cekresi`, reimplemented in Rust
- 🕷️ [@asuma-labs/scrape](https://github.com/asuma-labs/scrape) (MIT) — scraper logic ported to Rust in `src/lib/scrape.rs`: TikTok via tikwm, YouTube via Savetube, Microlink screenshots, page metadata, SSRF-safe URL validation

## 📄 License

[MIT](LICENSE) — same as the original script.
