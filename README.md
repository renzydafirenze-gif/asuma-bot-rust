<div align="center">

<img src="https://capsule-render.vercel.app/api?type=waving&color=gradient&customColorList=6,11,20&height=220&section=header&text=AsumaMD%20Rust&fontSize=70&fontColor=fff&animation=fadeIn&fontAlignY=38&desc=Asuma%20Multi%20Device%20WhatsApp%20Bot%20%E2%80%94%20Rust%20Edition&descAlignY=58&descSize=20" width="100%"/>

[![Rust](https://img.shields.io/badge/Rust-Edition%202021-orange?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![whatsapp-rust](https://img.shields.io/badge/whatsapp--rust-v0.9-25D366?style=for-the-badge&logo=whatsapp&logoColor=white)](https://crates.io/crates/whatsapp-rust)
[![Docker](https://img.shields.io/badge/Docker-Ready-2496ED?style=for-the-badge&logo=docker&logoColor=white)](Dockerfile)
[![RAM](https://img.shields.io/badge/RAM-%C2%B13%20MB-blueviolet?style=for-the-badge)]()
[![License](https://img.shields.io/badge/License-MIT-green?style=for-the-badge)](LICENSE)

**Asuma Multi Device** versi **Rust** 🦀 — bot WhatsApp ringan & cepat hasil porting script [Asuma](https://github.com/asuma-labs/asuma), tanpa Node.js, tanpa `node_modules`, satu binary ±34 MB.

[Fitur](#-fitur) • [Kenapa Rust](#-kenapa-rust) • [Requirements](#-requirements) • [Cara Menjalankan](#-cara-menjalankan) • [Konfigurasi](#-konfigurasi) • [Credit](#-credit)

</div>

---


## ✨ Kenapa Rust?

| | JavaScript (asli) | Rust (repo ini) |
|---|---|---|
| ⚡ Kecepatan | Interpreted, butuh runtime Node/Bun | Binary native, jalan langsung |
| 🪶 RAM | Ratusan MB (runtime + `node_modules`) | **±3 MB** saat idle |
| 📦 Ukuran | `node_modules` bisa ratusan MB | Satu binary **±34 MB**, tanpa dependency runtime |
| 🛡️ Stabilitas | Error baru ketahuan saat runtime | Error ketahuan saat compile (type-safe) |
| 🔁 Restart | Pairing ulang kalau sesi rusak | Sesi SQLite awet, restart tanpa pairing ulang |

Hasilnya: bot bisa jalan di VPS/panel paling kecil sekalipun, respons perintah lebih ngebut, dan nggak ada drama `npm install` gagal. 🔥

---

## 🎮 Fitur

Menu dashboard bergambar dengan tombol interaktif **≈ MENU** + **⚡ PING**, dan perintah-perintah berikut:

- 🎮 **General** — `.menu` `.ping` `.info` `.status`
- 🖼️ **Media & Stiker** — `.sticker` `.toimg` `.tomp4` `.brat` `.iqc <teks>` (stiker quote) `.toaudio` (video→audio) `.readvo` (buka view once)
- ⬇️ **Downloader** — `.tt` (video TikTok) `.ttmp3` (audio TikTok) `.play <judul>` `.ytmp3` `.ytmp4` (YouTube via yt-dlp) `.igdl <link>` (Instagram)
- 🛠️ **Tools** — `.get <url>` `.cuaca <kota>` `.sholat <kota>` `.wiki <topik>` `.translate <kode> <teks>` `.afk` `.remind <menit> <teks>` `.family100`
- 👥 **Group** — `.hidetag` `.antilink on/off` `.welcome on/off` `.antidelete on/off` `.kick` `.promote` `.demote` `.add` (admin)
- 👑 **Owner** — `.public` `.self` `.restart` `.setpref` `.bc` `.backup` `.ban @user [alasan]` `.unban @user` `.listban` (pengguna terbanned diabaikan diam-diam, data di `database/banned.json`) `$ <perintah>` (shell)
- 🧩 **Owner: Plugin & Case** — `.plugin list` `.listplugin` `.getp` `.delp` `.addp` `.listcase` `.getcase` `.addcase` `.delcase`
- 🤖 **Owner: Jadibot** — `.jadibot <nomor>` `.stopjadibot` `.listjadibot`
- 🎲 **Fun & Primbon** — `.akankah` `.apakah` `.bisakah` `.kapan` (12 tanya-jawab), 43 perintah `.cek*` (`.cekbaik` `.cekganteng` `.cekjodoh` dll.), `.suit` `.tebakangka` `.mimpi` `.soulmatch`, primbon `.artinama` `.zodiak` `.tafsirmimpi` `.nomerhoki` `.ramalanjodoh` dll.
- 🕌 **Religi & Info** — `.asmaulhusna` `.doa` `.quran <surah> <ayat>` `.niatsholat` `.gempa` (BMKG) `.berita` `.harilibur` `.kurs` `.npm` `.lirik` `.pin` `.kalkulator` `.base64` `.styleteks` `.passgen`
- 👤 **User** — `.daftar` `.profile` `.daily` `.leaderboard` `.transfer` (koin/exp/level, data di `database/users.json`)
- ⚔️ **RPG** — `.adventure` `.mining` `.mancing` `.berburu` `.dungeon` `.heal`, toko `.toko` `.buy` `.sell` `.inventory`, bank `.bank` `.deposit` `.withdraw` (bunga 1%/hari), `.energi` `.buyenergi` — energi/HP regen, cooldown, level-up berhadiah, data menyatu di `database/users.json`
- 👀 Auto-read status/story (redsw) seperti script aslinya

Prefix yang didukung: `!` `.` `,` `🐤` `🗿` dan tanpa prefix.

> Catatan: eval JavaScript owner (`>` / `=>`) tidak diporting karena tidak ada padanannya di Rust — gunakan `$` untuk shell. Carousel foto TikTok dikirim sebagai foto berurutan.

---

## 📋 Requirements

- 🦀 **Rust** (stable, edition 2021) — hanya untuk build dari source
- 🐳 **Docker** — cara paling gampang, nggak perlu install Rust
- 🎞️ **ffmpeg** + **zip** + **yt-dlp** + **fonts-dejavu-core** — konversi media, backup, downloader YouTube, render stiker quote (sudah termasuk di image Docker)
- 📱 Nomor WhatsApp cadangan untuk pairing (**jangan nomor utama** — otomasi tidak resmi berisiko kena ban ⚠️)

---

## 🚀 Cara Menjalankan

### 🐳 Opsi 1: Docker (disarankan)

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

Kode pairing akan muncul di log. Masukkan di WhatsApp → **Perangkat Tertaut → Tautkan dengan nomor telepon**. Atau kosongkan `PAIRING_NUMBER` untuk pairing QR.

### 🦀 Opsi 2: Build dari source

```bash
git clone https://github.com/renzydafirenze-gif/asuma-bot-rust.git
cd asuma-bot-rust
cp config.example.toml config.toml   # isi nomor owner di dalamnya
cargo build --release
./target/release/asuma-bot-rust --phone 628xxxxxxxxxx
```

### ☁️ Di panel Pterodactyl

Beda dengan script Node.js: bot ini **satu binary**, jadi pakai egg generic/Docker custom dengan image dari `Dockerfile` repo ini, startup command `asuma-bot-rust`, dan config lewat environment variable. Nggak ada `npm install`, nggak ada `node_modules`. 🪶

---

## ⚙️ Konfigurasi

Lewat `config.toml` (salin dari `config.example.toml`) atau environment variable:

| Env | Keterangan |
|---|---|
| `OWNER_NUMBERS` | Nomor owner, pisahkan koma bila lebih dari satu |
| `PAIRING_NUMBER` | Nomor bot untuk kode pairing (kosong = QR) |
| `MENU_IMAGE` | Path gambar header menu (default `menu.jpg`) |

Bot ini **tanpa API key**: semua fitur memakai scrape halaman web (yt-dlp, wttr.in, Wikipedia, equran.id, dll), render lokal (brat, iqc), atau hitung lokal (jadwal sholat, primbon, RPG). Nggak ada REST API pihak ketiga.

Sesi pairing tersimpan di `session/` (SQLite) dan data bot di `database/` — dua folder ini **jangan** di-commit. 🔒

---

### 🦖 Pterodactyl

Import file [`egg-wa-rustbot.json`](egg-wa-rustbot.json) lewat **Admin → Nests → Import Egg**, lalu buat server dari egg **Wa-RustBot**. Image-nya dibangun dari `Dockerfile` repo ini:

```bash
docker build -t ghcr.io/renzydafirenze-gif/wa-rustbot:latest .
docker push ghcr.io/renzydafirenze-gif/wa-rustbot:latest
```

Isi variabel `OWNER_NUMBERS` dan `PAIRING_NUMBER` saat membuat server, lalu Start — kode pairing muncul di console. Sesi tersimpan di folder `session/` server.

---

## 🙏 Credit

- 👑 **Renzy** ([@renzydafirenze-gif](https://github.com/renzydafirenze-gif)) — Porting
- 🌟 **ditss** / [asuma-labs](https://github.com/asuma-labs) — pemilik & pembuat script Asuma asli
- 📦 [whatsapp-rust](https://crates.io/crates/whatsapp-rust) — library protokol WhatsApp untuk Rust

## 📄 Lisensi

[MIT](LICENSE) — sama seperti script aslinya.
