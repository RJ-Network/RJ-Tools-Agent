# RJ Tools Agent

[![Lisensi: MIT](https://img.shields.io/badge/lisensi-MIT-blue.svg)](LICENSE)
![Platform: Windows 11](https://img.shields.io/badge/platform-Windows%2011-0078D4.svg)
![Status: eksperimental](https://img.shields.io/badge/status-eksperimental-orange.svg)

Banyak akun situs web berdampingan dalam satu jendela Windows, tiap akun dengan profil browser sendiri, dan bisa dikendalikan oleh agent AI lewat [MCP](https://modelcontextprotocol.io).

> **Status: eksperimental.** Belum ada rilis. Format data dan perintah agent masih bisa berubah tanpa pemberitahuan. Baca [Peringatan keamanan](#peringatan-keamanan) sebelum memakai akun sungguhan.

## Daftar isi

- [Tentang proyek](#tentang-proyek)
- [Fitur](#fitur)
- [Peringatan keamanan](#peringatan-keamanan)
- [Persyaratan](#persyaratan)
- [Instalasi dan mulai cepat](#instalasi-dan-mulai-cepat)
- [Penggunaan](#penggunaan)
  - [Menyambungkan agent AI](#menyambungkan-agent-ai)
  - [Agent bawaan](#agent-bawaan)
- [Versi Android](#versi-android)
- [Arsitektur](#arsitektur)
- [Struktur proyek](#struktur-proyek)
- [Modul situs](#modul-situs)
- [Pengujian](#pengujian)
- [Berkontribusi](#berkontribusi)
- [Keamanan](#keamanan)
- [Peta jalan](#peta-jalan)
- [Lisensi](#lisensi)

## Tentang proyek

RJ Tools Agent adalah aplikasi desktop untuk orang yang mengelola banyak akun di banyak situs. Setiap akun dibuka di panelnya sendiri dengan profil browser terpisah, jadi login tidak saling tercampur, dan beberapa panel bisa tampil berdampingan dalam satu jendela.

Di atas itu, akun bisa dikerjakan oleh agent AI dengan dua cara:

- **Agent dari luar** (misalnya Claude Desktop atau klien MCP lain) tersambung lewat `rj-mcp.exe`.
- **Agent bawaan** di dalam aplikasi, memakai API key penyedia model milik Anda.

Semua perintah agent melewati satu gerbang di dalam aplikasi, yang mencatatnya di Log agent dan bisa dihentikan kapan saja dengan **Stop semua agent**.

| | |
| --- | --- |
| Teknologi | Rust, [Tauri 2](https://tauri.app), WebView2, React, Vite |
| Platform | Windows 11 (utama) dan Android (tahap awal) |
| Bahasa antarmuka | Indonesia |
| Lisensi | [MIT](LICENSE) |

## Fitur

Alat dipilih dari dock di kiri (Ctrl+1 sampai Ctrl+8). Bilah status di bawah menunjukkan keadaan agent, tugas yang berjalan, **Perlu Anda**, palet perintah (Ctrl+K), dan Stop semua agent.

| Alat | Isi |
| --- | --- |
| **Akun** | Daftar akun dengan kategori dan pencarian. Grid panel 1, 2, 2×2, atau 3 kolom, dan Tata letak yang bisa disimpan. Akun bisa ditidurkan dan dibangunkan. Kelola akun: tabel nama, username, password, platform, dan kategori, dengan Buat banyak akun, Impor akun, dan Ekspor akun. |
| **Platform** | Per situs: alamat awal, daftar domain, domain login, alamat Terms dan tanggal dicek, folder unggah, dan batas agent (none, read, act). Isian setelah domain hanya catatan. |
| **Skrip** | Skrip rekaman (Rekam aksi, putar di panel terpilih, langkah ketik bisa memakai Bahan) dan skrip tempel milik Anda sendiri, dijalankan hanya saat Anda menekannya. |
| **Tugas** | Antrean, Jadwal, dan Riwayat. Tugas untuk agent, atau tugas yang langsung menjalankan skrip rekaman atau mengambil tabel Data. Jadwal tiap hari, tiap minggu, atau tiap beberapa jam, dan bisa dijeda. |
| **Bahan** | Teks, file, dan kumpulan (satu baris per akun), dengan kolom Dipakai oleh dan Diubah. Impor file sekaligus. |
| **Data** | Tabel dari halaman panel yang disimpan dengan nama: lihat isinya, Ambil ulang, dan Ekspor ke CSV. |
| **Unduhan** | Daftar unduhan semua akun, dengan status berjalan, selesai, atau gagal. File tidak dibuka otomatis. |
| **Agent** | Log agent yang bisa dicari, perintah untuk menyambungkan agent, dan Lanjutkan semua. |

Juga ada: **Kendali bersama** (satu panel Pemimpin, aksinya diikuti panel lain yang Sinkron), Mode gelap dan Mode terang, serta Pengaturan untuk folder unduhan dan folder data.

## Peringatan keamanan

Baca ini sebelum memakai RJ Tools dengan akun sungguhan.

- **Agent punya akses penuh.** Tidak ada pendaftaran agent dan tidak ada izin per akun. Agent yang tersambung bisa membaca dan mengendalikan semua akun di semua situs: mengirim, memposting, membayar, menghapus, mengisi password, kode, dan kartu, serta menambah akun dan tab. Hanya logout dan hapus akun yang tertutup bagi agent: keduanya dilakukan Anda sendiri dari antarmuka.
- **Program lokal apa pun di akun Windows Anda bisa tersambung.** Sambungan agent adalah named pipe lokal yang hanya menerima user Windows Anda dan menolak klien jarak jauh, tetapi tidak membedakan program. Nama agent di log hanya label dan tidak membuktikan apa pun.
- **PC Anda ikut terbuka.** Agent bisa mengunggah file apa pun yang bisa Anda baca dan menyimpan unduhan ke folder di drive lokal (folder Startup Windows ditolak). Halaman web yang menipu agent bisa memanfaatkan ini.
- Isi dan gambar halaman dikirim ke aplikasi agent dan bisa diteruskan ke penyedia model AI-nya.
- Pengaman yang ada: tombol **Stop semua agent**, log perintah agent (disimpan 30 hari, tanpa isi ketikan), dan penolakan perintah halaman selama CAPTCHA yang dikenali tampil. Pengenalan CAPTCHA hanya mencakup beberapa penyedia.
- **Jangan pakai akun penting.**
- **Memakai alat ini di suatu situs bisa melanggar ketentuan situs itu**, misalnya larangan otomasi atau larangan banyak akun, dan akun Anda bisa dibatasi atau dinonaktifkan. Adanya modul untuk suatu situs bukan izin dari pemiliknya. Proyek ini tidak berafiliasi dengan situs mana pun.
- Tidak ada jaminan apa pun, dan kode ini belum diaudit pihak independen.

Menemukan celah keamanan? Lihat [Keamanan](#keamanan).

## Persyaratan

| | |
| --- | --- |
| Sistem | Windows 11. Bagian Windows dipakai langsung (named pipe, WebView2), jadi tidak berjalan di macOS atau Linux. |
| WebView2 Runtime | Sudah terpasang di Windows 11. |
| Rust | Toolchain MSVC (`x86_64-pc-windows-msvc`) lewat [rustup](https://rustup.rs). |
| Node.js | `^20.19` atau `>=22.12`, untuk build antarmuka (syarat Vite 7) dan untuk menjalankan uji. |

## Instalasi dan mulai cepat

```powershell
git clone https://github.com/RJ-Network/RJ-Tools-Agent.git
cd RJ-Tools-Agent

# 1. Build antarmuka. Hasilnya masuk ke app/ui, folder yang dibenamkan Tauri ke dalam exe.
cd app/web
npm ci
npm run build
cd ../..

# 2. Build aplikasi dan adapter MCP.
cargo build --release -p rj-tools -p rj-mcp --locked

# 3. Jalankan.
.\target\release\rj-tools.exe
```

Langkah 1 wajib di clone baru. Tanpa itu jendela aplikasi hanya menampilkan `asset not found: index.html`. Ulangi langkah 1 setiap kali isi `app/web/src` berubah.

Setelah langkah 1 selesai sekali, `RJ Tools.cmd` menjalankan langkah 2 dan 3 dengan satu klik.

Data aplikasi (akun, profil browser, log agent) disimpan di `%LOCALAPPDATA%\RJTools`. Folder data dan folder unduhan bisa dipindah dari Pengaturan.

### Halaman uji lokal

Modul **Uji lokal** membuka halaman uji di `http://127.0.0.1:8791/app.html`. Jalankan servernya dengan `Halaman uji.cmd`, atau:

```powershell
node tests\server.js 8791
```

Halaman ini cocok untuk mencoba agent tanpa menyentuh situs sungguhan.

## Penggunaan

Jalankan RJ Tools, tambah akun dari alat **Akun**, lalu pilih salah satu cara di bawah untuk memakai agent. Tanpa agent pun aplikasi bisa dipakai sebagai pengelola banyak akun.

### Menyambungkan agent AI

`rj-mcp.exe` adalah server MCP lewat stdio. Ia hanya menerjemahkan MCP ke pipe milik aplikasi dan tidak membuka port. Semua keputusan (Stop, CAPTCHA, antrean, log) dibuat di dalam aplikasi.

1. Jalankan RJ Tools.
2. Buka **Agent** di dock kiri. Di sana tertulis perintah lengkap dengan path `rj-mcp.exe` di komputer Anda.
3. Daftarkan perintah itu di klien MCP Anda. Contoh untuk klien yang memakai format `mcpServers`:

```json
{
  "mcpServers": {
    "rj-tools": {
      "command": "C:\\path\\ke\\RJ-Tools-Agent\\target\\release\\rj-mcp.exe",
      "args": ["--agent", "claude"]
    }
  }
}
```

`--agent` adalah label di Log agent. `rj-mcp` mengecilkan hurufnya dan menambah nomor proses, misalnya `claude-4312`, supaya setiap sesi klien punya nama sendiri walau konfigurasinya sama. Nama `bawaan` milik agent bawaan aplikasi dan ditolak bila dipakai agent dari luar.

**Beberapa agent sekaligus.** Satu panel menjalankan satu perintah dalam satu waktu. Sesudah perintahnya selesai, panel itu tetap dipegang agent yang sama selama 30 detik, supaya agent lain tidak menyela di antara `snapshot`, `click`, dan `type`. Agent lain yang mencoba panel itu langsung mendapat `sibuk`. Kolom `agent` di `list_panels` menunjukkan siapa yang memegang setiap panel, jadi agent lain bisa memilih panel yang bebas. Stop dari user langsung melepas pegangan itu. Tugas di antrean tetap dibagi satu per satu lewat `take_task`.

#### Perintah yang tersedia

| Kelompok | Perintah |
| --- | --- |
| Membaca | `list_panels`, `snapshot`, `screenshot`, `wait_for`, `media_info` |
| Berinteraksi | `click`, `type`, `press`, `navigate`, `upload_file`, `download` |
| Panel | `set_view`, `sleep_panel`, `wake_panel`, `close_panel`, `panel_action` |
| Akun | `add_account`, `open_tab` (platform lain di sesi akun yang sama), `close_tab`. Logout dan hapus akun tidak tersedia bagi agent: permintaan itu dijawab `hanya_user`. |
| Kategori | `add_category`, `rename_category`, `delete_category`, `set_category` |
| Bahan | `list_materials` (nama dan jenis), `get_material` (isi teks, atau path file untuk `upload_file`) |
| Tugas | `take_task` (ambil tugas tertua di antrean), `finish_task` (lapor selesai atau gagal). Hanya agent yang mengambil tugas yang bisa melaporkannya. |
| Banyak panel | `batch`: satu aksi di banyak panel. Tiap panel tetap lewat aturan yang sama dengan perintah tunggal. |

Daftar ini dipegang `TOOLS` di [`core/src/gate.rs`](core/src/gate.rs). Tidak ada perintah untuk cookie, storage, atau menjalankan skrip bebas. `press` hanya menerima tombol tanpa modifier (lihat `KEYS` di file yang sama).

Kode hasil di Log agent (`ok`, `mulai`, `perlu_user`, `dihentikan`, `tidur`, dan lainnya) didefinisikan di `Reason` di file yang sama.

### Agent bawaan

Tanpa klien MCP pun, RJ Tools punya agent sendiri. Tekan **Obrolan agent** di kanan atas alat mana pun, lalu tulis perintah, misalnya "Daftar panel yang hidup". Agent bawaan juga mengambil tugas dari **Tugas → Antrean** sendiri, satu per satu, selama API key-nya diatur.

1. Buka **Pengaturan agent** (dari menu ⋯ panel obrolan, atau palet perintah `Ctrl K`).
2. Pilih penyedia:
   - **Anthropic**: alamat dasar boleh kosong. Model bawaan `claude-sonnet-5-5`.
   - **Kompatibel OpenAI**: isi alamat dasar sampai `/v1`, misalnya `https://api.penyedia.com/v1`. Alamat harus `https://`; `http://` hanya untuk `127.0.0.1` atau `localhost` (model lokal).
3. Isi **API key** dan **Batas langkah** (1–200, bawaan 40), lalu Simpan.

Hal yang perlu diketahui:

- **Biaya.** Setiap perintah dan setiap tugas memakai kuota API berbayar dari akun penyedia Anda. Satu perintah bisa berisi banyak langkah; batas langkah menjaga biayanya.
- **API key terenkripsi.** Key disimpan di `settings.json` hanya dalam bentuk terenkripsi Windows DPAPI (terikat ke akun Windows Anda), tidak pernah ditampilkan lagi, tidak masuk Log agent, dan dihapus dari pesan galat penyedia.
- **Aturan yang sama.** Agent bawaan memakai gerbang yang sama dengan agent MCP: tercatat sebagai `bawaan` di Log agent, tidak bisa logout atau menghapus akun, dan berhenti pada CAPTCHA (`perlu_user`). Batas tiap platform belum ditegakkan untuk agent mana pun (lihat [Modul situs](#modul-situs)).
- **Stop.** **Stop semua agent** juga menghentikan agent bawaan sebelum langkah berikutnya. Tombol **Stop** di panel obrolan menghentikan jalan obrolan saja.
- Isi halaman yang dibaca agent dikirim ke penyedia dan ditandai sebagai data tak tepercaya, bukan perintah.

## Versi Android

Versi Android masih tahap awal. Yang sudah jalan: antarmuka, Platform, Bahan, Tugas, Jadwal (mengikuti jam HP), dan **panel akun**:

- Tiap akun membuka halamannya di WebView sendiri dengan profil terpisah, jadi cookie tidak tercampur. Butuh Android System WebView yang mendukung profil; tanpa itu hanya satu panel yang bisa dibuka.
- **Tampilkan** di baris akun membuka layar panel penuh. Geser di kepala atau di baris titik untuk pindah panel; tombol ⋯ berisi Muat ulang, Beranda, Popup, Tidurkan, Tutup, dan Keluar akun. Tombol Back HP menutup layar panel.
- Paling banyak 4 panel hidup; yang paling lama tidak dilihat ditidurkan.
- Tautan ke aplikasi lain, ke file, dan ke halaman aplikasi sendiri ditolak dengan pemberitahuan. Popup tidak dibuka sendiri; alamatnya menjadi tawaran di panel.
- Unduhan masuk ke folder `Download/RJ Tools` di HP dan tidak pernah dibuka otomatis. Unduhan `blob:` dan `data:` belum bisa disimpan.
- **Impor** di Bahan membuka pemilih berkas sistem dan menyalin berkas ke penyimpanan aplikasi. **Data** membaca tabel dari halaman panel.

Panel yang tidak tampil di layar disembunyikan, tidak diparkir di luar layar seperti di Windows, karena belum ada agent yang bekerja di sana. Sandi, Kendali bersama, impor cookie, DevTools, dan agent AI belum ada; aplikasi menolaknya dengan pesan "Belum tersedia di Android." Data disimpan di penyimpanan aplikasi di HP dan tetap ada saat APK diperbarui.

Yang dibutuhkan: Android SDK (platform 36 dan 37, build-tools 36), NDK r28c, JDK, Tauri CLI 2.13 (`cargo install tauri-cli --version 2.13.0 --locked`), dan target Rust `aarch64-linux-android`. Sesuaikan path di bawah dengan letak SDK Anda.

```powershell
$env:ANDROID_HOME = 'E:\Android\sdk'
$env:NDK_HOME = 'E:\Android\sdk\ndk\28.2.13676358'
$env:GRADLE_USER_HOME = 'E:\Android\gradle'

# 1. Build antarmuka (sama dengan versi PC).
cd app/web
npm run build
cd ..

# 2. Buat proyek Android di app/gen/android (sekali saja; folder ini tidak masuk git).
cargo tauri android init --ci

# 3. Build APK debug untuk HP 64-bit.
cargo tauri android build --debug --target aarch64 --apk --ci

# 4. Pasang ke HP yang tersambung lewat USB (USB debugging menyala).
adb install -r gen\android\app\build\outputs\apk\universal\debug\app-universal-debug.apk
```

Uji panel di HP: buka RJ Tools di HP yang tersambung (tepat satu HP di `adb devices`), lalu jalankan dari akar repositori lewat Git Bash. Skrip ini menyalakan server halaman uji, memakai akun "Panel uji" di platform `uji-lokal`, dan mencetak `ok <nama>` atau `GAGAL <nama>: <sebab>` untuk tiap cek. Cek unduhan menulis file `uji-*.txt` di `Download/RJ Tools`.

```bash
bash tests/hp/panel.sh
```

## Arsitektur

```text
klien MCP ──stdio──▶ rj-mcp.exe ──named pipe──▶ rj-tools.exe
                     (adapters/mcp)              ├─ gerbang (core/src/gate.rs): satu-satunya tempat keputusan
                                                 ├─ panel WebView2, satu profil per akun (app/src/panels.rs)
                                                 └─ antarmuka React (app/web) di jendela utama
```

Panel web adalah jendela WebView2 asli yang tampil di atas HTML. Karena itu antarmuka tidak bisa menaruh menu atau dialog di atas panel; selama dialog terbuka, panel diganti gambar diam.

Letak tiap bagian ada di [Struktur proyek](#struktur-proyek).

## Struktur proyek

```text
RJ-Tools-Agent/
├─ core/                 Library rj-core: logika tanpa Tauri, dan hampir semua uji unit
│  └─ src/
│     ├─ gate.rs         Gerbang agent: satu-satunya tempat keputusan
│     ├─ policy.rs       Aturan alamat, path, dan nama file
│     ├─ store.rs        Penyimpanan state (akun, tab, tugas, bahan, jadwal)
│     ├─ agent_llm/      Loop agent bawaan (Anthropic dan kompatibel OpenAI)
│     ├─ mcp/            Definisi alat MCP dan perintah batch
│     └─ workflow/       Workflow: validasi, rencana, dan jalannya
├─ app/                  Aplikasi rj-tools (Tauri 2)
│  ├─ src/               Kode Rust: panel, pipe agent, perintah antarmuka, pengaturan
│  ├─ web/               Sumber antarmuka React (Vite)
│  ├─ ui/                Hasil build antarmuka yang dibenamkan ke exe
│  └─ capabilities/      Izin perintah Tauri untuk jendela utama
├─ adapters/mcp/         rj-mcp: server MCP stdio yang meneruskan ke aplikasi
├─ plugins/rj-panels/    Plugin Android (Kotlin) untuk panel WebView
├─ modules/              Modul situs (sites/*/manifest.json) dan daftarnya (registry.rs)
├─ tests/                Uji antarmuka (ui/), ujung-ke-ujung (e2e/), HP (hp/), halaman uji (pages/)
├─ docs/                 Dokumen rancangan
├─ .github/              CI, audit dependensi, dan Dependabot
├─ RJ Tools.cmd          Build lalu jalankan aplikasi dengan satu klik
└─ Halaman uji.cmd       Jalankan server halaman uji lokal
```

| Folder | Isi |
| --- | --- |
| [`core/`](core) | Library `rj-core` tanpa Tauri. Gerbang agent, penyimpanan akun, aturan alamat dan file, log agent, unduhan, pemuat modul situs, loop agent bawaan. Semua uji unit inti ada di sini. |
| [`adapters/mcp/`](adapters/mcp) | `rj-mcp`: server MCP stdio yang ditulis tangan, tanpa SDK. |
| [`app/src/`](app/src) | `rj-tools`: aplikasi Tauri. Panel, pipe agent, perintah antarmuka, Kendali bersama (`sync*.js`), impor cookie, penyimpanan password terenkripsi (`secret.rs`), pengaturan (`settings.rs`). |
| [`app/web/`](app/web) | Antarmuka React. `vite build` menulis ke `app/ui/`. |
| [`app/ui/`](app/ui) | Folder yang dibenamkan ke exe. Hanya `grid.js` dan `accounts.js` yang ada di git; sisanya hasil build. |
| [`plugins/rj-panels/`](plugins/rj-panels) | Plugin Tauri untuk panel akun di Android. |
| [`modules/`](modules) | Modul situs (`sites/*/manifest.json`) dan daftarnya (`registry.rs`). |
| [`tests/`](tests) | Uji antarmuka (Node), uji ujung-ke-ujung, uji HP, server dan halaman uji. |

Data aplikasi tidak disimpan di repositori. Akun, profil browser, dan log agent ada di `%LOCALAPPDATA%\RJTools` (atau folder data yang Anda pilih), dan `settings.json` selalu di `%LOCALAPPDATA%\RJTools`.

## Modul situs

Satu modul adalah satu folder di `modules/sites/` berisi `manifest.json`:

```json
{
  "id": "muse-ai",
  "name": "muse.ai",
  "startUrl": "https://muse.ai/",
  "allowedDomains": ["muse.ai"],
  "loginDomains": [],
  "terms": { "url": "https://muse.ai/terms", "checkedOn": "2026-11-30", "manual": "risk-accepted", "agent": "risk-accepted" },
  "agentMax": "act",
  "uploadFolders": []
}
```

| Isian | Arti |
| --- | --- |
| `startUrl` | Alamat yang dibuka panel. `null` untuk situs tanpa alamat tetap. |
| `allowedDomains` | Domain yang boleh dibuka akun dari platform ini. |
| `loginDomains` | Domain tambahan untuk halaman login. |
| `terms` | Alamat ketentuan situs, tanggal dicek, dan keputusan untuk penggunaan manual dan agent: `unchecked`, `allowed`, atau `risk-accepted`. |
| `agentMax` | Batas agent: `none`, `read`, atau `act`. Selain `none` harus ada `terms.agent` yang bertanggal. |
| `uploadFolders` | Folder yang ditawarkan saat mengunggah. |

`agentMax`, `terms`, dan `loginDomains` saat ini hanya catatan; gerbang belum menegakkannya. Validasinya ada di [`core/src/sites.rs`](core/src/sites.rs).

Menambah modul:

1. Buat `modules/sites/<id>/manifest.json`.
2. Tambah satu baris `include_str!` di [`modules/registry.rs`](modules/registry.rs).
3. Tambah baris `!/modules/sites/<id>/manifest.json` di `.gitignore` (lihat [Berkontribusi](#berkontribusi)).
4. Jalankan `cargo test -p rj-core --locked`.

Platform juga bisa ditambah dari Platform di aplikasi tanpa menyentuh kode.

## Pengujian

```powershell
# Uji unit inti
cargo test -p rj-core --locked

# Uji logika antarmuka (grid dan perekam Kendali bersama)
node --test (Get-ChildItem tests/ui/*.test.mjs)
```

Uji inti yang memeriksa path dan drive Windows hanya jalan di Windows; di sistem lain `cargo test -p rj-core` melewatinya. Setiap pull request diuji otomatis di Windows oleh [`.github/workflows/ci.yml`](.github/workflows/ci.yml), dan dependensi diperiksa tiap minggu oleh `audit.yml` dan Dependabot.

Uji ujung-ke-ujung menjalankan aplikasi sungguhan dengan folder data sementara, jadi aplikasi yang sedang Anda pakai tidak tersentuh. Aplikasinya harus di-build dengan fitur `e2e`:

```powershell
cargo build -p rj-tools -p rj-mcp --features rj-tools/e2e --locked
node tests/e2e/concurrent.mjs target\debug\rj-tools.exe target\debug\rj-mcp.exe
node tests/e2e/recording.mjs target\debug\rj-tools.exe target\debug\rj-mcp.exe
node tests/e2e/tasks.mjs target\debug\rj-tools.exe target\debug\rj-mcp.exe
node tests/e2e/data.mjs target\debug\rj-tools.exe target\debug\rj-mcp.exe
# Agent B tetap bekerja di panel lain saat Agent A memaksimalkan panel atau mengubah grid
node tests/e2e/independent.mjs target\debug\rj-tools.exe target\debug\rj-mcp.exe
# Agent bawaan melawan penyedia tiruan di 127.0.0.1 (tests/e2e/fake-llm.mjs): tidak ada panggilan API sungguhan
node tests/e2e/agent.mjs target\debug\rj-tools.exe
```

Cara pakai tiap skrip ada di baris komentar paling atas filenya di [`tests/e2e/`](tests/e2e).

## Berkontribusi

Issue dan pull request diterima. Untuk perubahan besar, buka issue dulu agar arahnya disepakati sebelum kode ditulis.

**`.gitignore` adalah daftar izin.** Semua file diabaikan kecuali yang disebut satu per satu. File baru tidak akan ikut ter-commit sampai Anda menambah barisnya. Ini disengaja: setiap file baru harus dicek dulu bebas data pribadi dan boleh dilisensikan MIT.

Kebiasaan di repositori ini:

- **Commit** memakai [Conventional Commits](https://www.conventionalcommits.org), misalnya `feat(ui): ...`, `fix(sync): ...`, `perf(mcp): ...`.
- **Teks antarmuka** berbahasa Indonesia. Pakai nama yang sudah ada (Akun, Platform, Skrip, Tugas, Bahan, Data, Unduhan, Agent, Tambah ..., Ubah ..., Hapus ...) dan jangan membuat nama kedua untuk hal yang sama.
- **Animasi** memakai GSAP lewat fungsi di [`app/web/src/demo/motion.ts`](app/web/src/demo/motion.ts). Setiap durasi lewat `motionDur()` agar pengaturan gerak dikurangi di Windows dihormati. Panel web adalah jendela asli dan tidak bisa dianimasikan; gerakkan gambar diamnya (`freeze()` di `controller.js`).
- **Komentar kode** berbahasa Inggris dan menjelaskan alasan, bukan mengulang isi kode.
- **Keputusan agent hanya di gerbang.** Aturan baru untuk agent masuk ke `core/src/gate.rs` beserta ujinya, bukan ke adapter atau antarmuka.
- **Dependensi** baru perlu alasan di pull request. Beberapa versi sengaja dikunci (`=x.y.z` di `app/Cargo.toml`).
- Sebelum mengirim pull request, jalankan semua perintah di [Pengujian](#pengujian) yang menyentuh bagian yang Anda ubah.

## Keamanan

Jangan laporkan celah keamanan lewat issue publik. Pakai **Report a vulnerability** di tab Security repositori GitHub ini.

Risiko yang sudah diketahui dijelaskan di [Peringatan keamanan](#peringatan-keamanan).

## Peta jalan

RJ Tools menjadi aplikasi dengan banyak alat, dan panel akun menjadi salah satunya. Sudah ada: ruang alat (Platform, Skrip, Tugas, Bahan, Data, Unduhan, Agent), Log agent yang bisa dicari dengan daftar **Perlu Anda**, Skrip rekaman, kolom Status di Kelola akun, **Tugas** (antrean, jadwal, dan riwayat; bisa menjalankan skrip rekaman dan Data), palet perintah (Ctrl+K), **Bahan** (termasuk kumpulan), **Data** (tabel tersimpan ke CSV), dan semua isian modul situs di Platform.

Belum:

1. Isian `loginDomains`, `terms`, `agentMax`, dan `uploadFolders` di Platform dipakai gate. Sekarang semuanya hanya catatan.

Versi Android (APK): panel akun sudah ada (lihat [Versi Android](#versi-android)). Berikutnya agent bawaan di HP.

## Lisensi

Kode proyek ini berlisensi [MIT](LICENSE), © 2026 RJ_Network.

- Font Inter (`app/web/src/inter-latin.woff2`, The Inter Project Authors) berlisensi SIL Open Font License 1.1.
- Dependensi dari crates.io dan npm tunduk pada lisensinya masing-masing, termasuk loader WebView2 milik Microsoft yang dibawa `webview2-com-sys`.
- Nama dan merek situs yang disebut di modul adalah milik pemiliknya.
