# Akun = satu sesi, panel bertab platform

Tanggal: 2026-12-11. Status: **draf, menunggu persetujuan user**. Belum ada kode yang diubah.
Rencana implementasi: `docs/superpowers/plans/2026-12-11-akun-tab-platform.md`.

## 1. Masalah

Sekarang satu `Account` (core/src/store.rs) mengikat tiga hal sekaligus: satu profil WebView2 (`profile`), satu
platform (`site`, `start_url`, `domains`) dan satu panel di grid. Akibatnya:

- Satu email Google dipakai di Google Flow, muse.ai dan Gmail berarti tiga akun, tiga profil, tiga kali login.
- muse.ai mengirim OTP ke email. Untuk mengambil kode, user membuka akun Gmail lain (profil lain) atau berpindah
  alamat di panel yang sama, sehingga halaman input OTP hilang (di-reload).
- Solusi sementara PR #7 ("Pakai sesi akun lain", "Pisahkan sesi", "Gabungkan sesi per email") membuat beberapa
  akun berbagi `profile`. Konsepnya membingungkan: akun tampak terpisah padahal sesinya satu, logout satu akun
  ikut mengeluarkan akun lain.

## 2. Model baru

```
Akun (satu profil WebView2 = satu sesi login)
 ├─ nama / email, username, password (DPAPI), kategori
 └─ tab: [ muse.ai ] [ Gmail ] [ Google Flow ] [ + ]
          │  setiap tab = satu webview sendiri, profil yang sama
          └─ platform tab = satu entri daftar Platform (Module)
```

Aturan inti:

1. **Akun = satu sesi.** Satu akun punya tepat satu `profile`. Akun tidak lagi punya `site`.
2. **Tab = satu webview** di profil akun itu, untuk satu platform. Satu akun boleh punya beberapa tab, termasuk dua
   tab platform yang sama (login sama, dua halaman).
3. **Tab yang tidak dilihat disembunyikan, tidak di-reload.** Halaman OTP tetap utuh selama user pindah ke tab Gmail.
4. **Satu sesi menyimpan satu login per situs.** Dua akun Facebook berarti dua akun RJ Tools. Ini batas bawaan
   cookie, bukan aturan yang perlu ditegakkan aplikasi; UI cukup menjelaskannya.
5. **Platform yang bisa dibuka = daftar Platform.** Tidak ada lagi alamat bebas (entri bawaan `generic`).

## 3. Data (`core/src/store.rs`)

### 3.1 Bentuk baru

```rust
pub struct Account {
    pub id: String,
    pub profile: String,          // tetap: berganti saat logout
    pub label: String,            // nama atau email
    pub category: Option<String>,
    pub username: Option<String>,
    pub secret: Option<String>,   // DPAPI, aturannya tidak berubah
    pub tabs: Vec<Tab>,           // urutan strip tab
}

pub struct Tab {
    pub id: String,               // "panel" bagi agent, grid, tugas, jadwal
    pub site: String,             // id Module
}
```

- Dihapus dari `Account`: `site`, `start_url`, `domains`.
- `Tab` tidak menyalin alamat dan domain. Alamat awal, domain, `login_domains`, `agent_max`, `upload_folders` dan
  syarat layanan dibaca dari `Module` saat dipakai. Mengedit platform langsung berlaku untuk semua tabnya.
- Menghapus platform yang masih dipakai tab ditolak ("Platform dipakai N tab. Tutup tabnya dulu.").
- Helper baru: `State::tab(id) -> Result<(&Account, &Tab), String>`, `add_tab(account, site)`, `close_tab(tab)`.
  Pesan galat tetap bahasa Indonesia.
- Dihapus: `sharers`, `share_profile`, `unshare_profile`, `username_matches`, `change_platform`,
  `add_account_from_module` (diganti `add_account(label)` + `add_tab`). `reset_profile` tetap, kini per akun saja.
- `add_accounts` (buat massal) menerima daftar platform opsional: setiap akun baru langsung mendapat satu tab per
  platform yang dipilih.

### 3.2 ID tab menggantikan ID akun sebagai "panel"

Semua yang sekarang menunjuk "akun tempat sesuatu terjadi" menunjuk **tab**:

| Data | Field | Arti baru |
|---|---|---|
| `View.panels`, `View.maximized`, `slots` | id | id tab (sel grid) |
| `Task.account` | id | id tab |
| `Run.accounts`, `Schedule.accounts` | ids | id tab |
| `DataTable.account` | id | id tab |
| `Download.account` | id | id tab |
| `workflow::run::Progress.accounts` | kunci | id tab |
| `stopped` | ids | **id akun** (Stop berlaku untuk semua tab akun) |

Kuncinya ada di migrasi: **tab hasil migrasi memakai id akun lama**. Jadi semua referensi lama di atas (kecuali
`stopped`, lihat 3.3) tetap sah tanpa diubah satu per satu, dan label webview tab hasil migrasi sama dengan sekarang.

### 3.3 Migrasi otomatis `state.json` (v1 ke v2)

`VERSION` naik ke 2. `Store::open` membaca file sebagai `serde_json::Value` dulu:

- `version == 2`: dibaca seperti sekarang.
- `version == 1`: salin file ke `state.json.bak-v1-YYYYMMDD` (tidak menimpa salinan yang sudah ada; gagal
  menyalin = berhenti dengan galat, file asli tidak ditulis), lalu `migrate_v1(value)`, lalu deserialisasi v2.
- Versi lain atau JSON rusak: jalur "set aside" yang sudah ada.

`migrate_v1`:

1. **Kelompokkan akun lama per `profile`** (hasil fitur sesi bersama PR #7). Urutan mengikuti urutan daftar.
2. Satu kelompok menjadi satu akun:
   - `id`, `profile`, `label` dari akun pertama kelompok.
   - `username`, `secret`, `category`: nilai pertama yang tidak kosong dalam kelompok.
   - `tabs`: satu tab per akun lama, `Tab { id: <id akun lama>, site: <site akun lama> }`.
   - Label akun lain dalam kelompok dan username yang berbeda dicatat ke pemberitahuan migrasi, tidak hilang diam-diam.
3. **Akun dengan `site` yang bukan Module** (`generic` dengan alamat ketikan, atau platform yang sudah dihapus):
   dibuatkan Module baru dari `start_url` dan `domains` akun itu, nama `"<host>"` (diberi akhiran angka bila bentrok).
   Akun yang alamat dan domainnya sama berbagi satu Module baru.
4. `stopped`: id akun lama dipetakan ke id akun baru (kelompoknya); akun berhenti bila salah satu anggota berhenti.
5. Akun lama berbeda profil tetapi username sama **tidak** digabung: cookie mereka ada di profil berbeda, menggabung
   berarti membuang satu login. Pemberitahuan migrasi menyebut kelompok ini dan cara merapikannya (tambah tab di
   satu akun, login sekali, hapus akun lainnya).
6. Pemberitahuan migrasi masuk `Live.notices` sekali (lewat nilai `warning` yang sudah dikembalikan `Store::open`).

Uji unit migrasi wajib mencakup: akun tunggal, kelompok sesi bersama 3 akun, akun `generic`, platform terhapus,
`stopped`, referensi tugas/jadwal/tabel/view tetap sah, salinan backup dibuat sekali, file v2 tidak disentuh.

**Risiko turun versi:** aplikasi lama membaca file v2 sebagai "tidak terbaca" dan menyisihkannya. Backup v1 tetap
ada; catatan rilis harus menyebut bahwa kembali ke versi lama perlu memulihkan `state.json.bak-v1-*`.

## 4. Mesin panel (`app/src/panels.rs`, Android)

### 4.1 Desktop

- `Live.panels` dikunci **id tab**. `Panel` mendapat field `account: String`.
- Label webview: `panel-{tab}-{profile8}`. Bentuk sama; untuk tab hasil migrasi labelnya identik dengan sekarang.
- `ensure_live(tab)`: baca `(account, tab)`, alamat awal dari Module tab, profil dari akun. Beberapa webview
  `add_child` dengan `profile_identifier` yang sama didukung WebView2 (satu profil, banyak view); PR #7 sudah
  memakainya untuk akun berbagi profil.
- **Tab tersembunyi tidak di-reload.** Berpindah tab hanya `hide`/`show`. Hanya `sleep` (TrySuspend) yang
  membekukan halaman, dan itu pun tidak me-reload.
- **Tab akun yang ada di grid tetapi tidak sedang dilihat diparkir** (ditampilkan jauh di luar jendela, seperti
  `park` sekarang), supaya agent dan Sync tetap bisa bekerja di tab itu. Tab akun yang tidak di grid cukup `hide`.
- `sleep`/`wake`: per tab. Tombol akun "Tidurkan semua tab" memanggilnya untuk setiap tab hidup.
- `close(tab)`: menutup webview tab; profil tetap.
- `logout(account)`: tutup semua tab akun, `reset_profile`, `empty_trash`. Konfirmasi UI menyebut semua tab ikut logout.
- `delete(account)`: tutup semua tab, hapus akun, profil masuk `trash`. `delete_many` sama, per akun.
- `empty_trash`: tidak berubah (bekerja per profil).
- Dihapus: `sharers`, `share`, `unshare`, `share_by_email`.

### 4.2 Navigasi

Sekarang `policy::panel_may_navigate` mengizinkan semua http(s) kecuali host aplikasi; `domains` akun hanya dipakai
impor cookie. Model baru:

```rust
pub fn tab_may_navigate(url: &Url, allowed: &[String]) -> bool
```

- `allowed` = gabungan `domains` + `login_domains` **semua** Module (domain dicocokkan beserta subdomain, aturan
  yang sama dengan `cookie_import::allowed_domain`).
- `about:blank`, `about:srcdoc` dan `blob:` dari origin yang diizinkan tetap boleh; host aplikasi tetap ditolak.
- Alamat lain diblokir dengan pemberitahuan "alamat X diblokir: belum ada di daftar Platform". Popup ikut aturan ini.
- Callback engine (`may_navigate`) membaca daftar Module dari `store` sebentar, sesuai aturan penguncian di kepala
  `panels.rs`.

**Risiko terbesar perubahan ini:** login OAuth dan halaman verifikasi sering lewat domain lain
(`accounts.google.com`, `gstatic.com`, domain CDN). Bila domain itu belum ada di `login_domains`, login gagal.
Mitigasi: pemberitahuan blokir punya tombol "Tambahkan ke platform tab ini" (menambah ke `login_domains`, hanya dari
klik user). Perlu diverifikasi apakah `on_navigation` Tauri juga menyaring navigasi iframe; jika ya, iframe pihak
ketiga (captcha, pembayaran) perlu dicek di uji e2e.

### 4.3 Aturan per platform

Aturan dibaca dari Module **tab**: alamat "Beranda", domain impor cookie, `login_domains`, `upload_folders`,
`agent_max`, syarat layanan. Hari ini gerbang tidak membaca `agent_max` dan `upload_folders` (keduanya catatan).
Spesifikasi ini **tidak** mengubah itu: menegakkan `agent_max` akan memblokir agent di platform yang nilainya masih
kosong ("none"). Lihat keputusan terbuka K2.

### 4.4 Android (`engine_android.rs`, `plugins/rj-panels`)

- Plugin sudah memetakan label ke profil (`profiles[label]`), jadi beberapa tab satu profil tidak perlu perubahan
  bentuk. `removeProfile` dipanggil hanya setelah semua tab akun ditutup (logout/hapus sudah menjamin itu).
- HP tanpa `MULTI_PROFILE`: `shared_profile` tetap pemilik profil. Semua tab dari akun pemilik boleh dibuka; ini
  perbaikan dibanding sekarang (Gmail dan muse.ai bisa berdampingan di HP seperti itu).
- `PHONE_LIVE_MAX` menghitung tab hidup, bukan akun. `oldest_to_sleep` tidak berubah.
- `PanelScreen`/`PanelSheet` mendapat strip tab yang sama (bisa digeser). "Keluarkan jadi panel" tidak ada di HP.

## 5. Agent

### 5.1 Gerbang (`core/src/gate.rs`)

- Argumen `panel` = **id tab**. `call_as` mencari `State::tab(panel)` dan memakai akunnya untuk Stop, log dan nama.
- Reservasi (`busy`, `leased`, `queue`, `needs_user`) tetap per **tab**: dua agent boleh bekerja di Gmail dan
  muse.ai satu akun bersamaan. Profil yang sama tidak masalah bagi engine.
- Stop (`stop`, `resume`, `is_stopped`) per **akun**. `decide` menolak bila akun tab dihentikan.
- Log: kolom akun menjadi `"<label akun> · <nama platform>"`.
- `Manage::AddAccount { label, site: Option<String> }`: membuat akun dan, bila `site` ada, tab pertama.
  `address`/`domains` dihapus (tidak ada lagi alamat bebas).
- Baru: `Manage::OpenTab { account, site }` (tanpa panel), `Manage::CloseTab` (dengan panel).
- `DeleteAccount`/`LogoutAccount` tetap menerima `panel` dan berlaku untuk **akun** tab itu (semua tabnya).
  Deskripsi alat menyebut ini dengan jelas.

### 5.2 Alat MCP (`core/src/mcp/mod.rs`, `tools.snapshot.json`)

- `list_panels`: setiap entri adalah satu tab:
  `{ panel, account, label, site, platform, status, category }`. Tambahan `accounts: [{ account, label, category,
  panels: [...] }]` agar agent tahu tab mana yang satu sesi.
- `add_account { label, site? }` mengembalikan `{ account, panel? }`.
- `open_tab { account, site }` mengembalikan `{ panel }`: membuka platform di akun itu (webview baru, login akun
  ikut). Contoh alur OTP: agent membuka tab Gmail di akun yang sama, membaca kode, lalu mengetik di tab muse.ai.
- `close_tab { panel }`: menutup tab dan menghapusnya dari strip.
- Mengganti tab yang dilihat user bukan urusan agent; `set_view` tetap untuk menata grid (kini berisi id tab).
- Uji snapshot alat diperbarui; deskripsi alat tetap bahasa Inggris seperti sekarang.

### 5.3 Agent bawaan, workflow, Tugas

- `app/src/builtin.rs`: prompt tugas menyebut panel sebagai "akun · platform". Tidak ada logika baru.
- `workflow::run::agent_may` membandingkan `panel` dengan id tab yang dijalankan (bentuk sama, isinya id tab).

## 6. Fitur lain yang menunjuk akun/site

| Fitur | Berkas | Perubahan |
|---|---|---|
| Tugas | store `Task.account` | id tab; tampilan "akun · platform" |
| Jadwal | store `Schedule.accounts` | id tab; pemilih menampilkan tab |
| Skrip/rekaman | `Recording`, `play_recording` | rekaman dimainkan di tab terpilih |
| Workflow | `core/src/workflow/`, `app/src/workflow.rs` | log per tab |
| Data | `DataTable.account` | id tab |
| Unduhan | `Download.account` | id tab; tampil "akun · platform" |
| Sync | `app/src/sync.rs` | `accounts`, `hooks`, `leader`, `mirrored` dikunci id tab; `account_removed` dipanggil untuk setiap tab akun |
| Impor cookie | `commands::import_cookie_text`, `cookie_import.rs` | domain dari Module tab |
| Ekspor/impor akun | `app/src/accounts_io.rs` | format versi 2, lihat bawah |

**Ekspor/impor akun.** Versi 2: `accounts: [{ label, category, username, password?, platforms: [nama] }]`.
`parse` menerima versi 1 (satu baris = satu akun dengan satu tab) dan versi 2. Impor versi 1 tidak menggabung baris
dengan username sama: alasannya sama dengan migrasi butir 5, dan aturan "dua akun Facebook = dua akun RJ Tools".

## 7. UI (`app/web/src`)

- **Kepala panel grid:** avatar, nama akun, lalu strip tab `role="tablist"` (panah kiri/kanan berpindah,
  `aria-selected`). Tombol `+` membuka menu daftar Platform. Menu konteks tab: Tidurkan tab, Keluarkan jadi panel,
  Tutup tab. Transisi tab memakai helper GSAP di `demo/motion.ts` dan menghormati reduced motion.
- **Sel grid = satu tab.** Strip di sebuah sel menampilkan tab akun yang tidak sedang punya sel sendiri. Klik tab
  mengganti id tab di sel itu (`set_view`). "Keluarkan jadi panel" menambah sel baru berisi tab itu di sebelahnya;
  "Gabungkan kembali" menghapus selnya dan tab kembali ke strip asal. Tab yang punya sel sendiri ditandai di strip;
  kliknya memfokuskan sel itu.
- **Tambah akun:** Nama atau email (wajib), username, password, kategori, dan "Buka platform" (opsional, pilih
  satu atau lebih). Isian alamat dan domain hilang. Catatan kecil: "Satu akun = satu sesi login. Untuk dua akun
  Facebook, buat dua akun."
- **Daftar akun dan Kelola akun (`Manager.jsx`):** baris = akun, kolom Platform berisi chip tab. Filter platform =
  akun yang punya tab platform itu. "Pindah platform" (`move_accounts_platform`) dihapus.
- **Dihapus (PR #7):** menu "Pakai sesi akun lain", "Pisahkan sesi", palet "Gabungkan sesi per email", teks
  bantuan terkait di `help.js`, `sharedWith` di `get_state`, perintah `share_session`, `unshare_session`,
  `share_by_email` dari `COMMANDS` (`app/build.rs`), `allow-…` di `app/capabilities/shell.json`, handler di
  `app/src/lib.rs`, dan barisnya di `tests/ui/capabilities.test.mjs`.
- **Perintah baru:** `open_tab`, `close_tab` (didaftarkan di `COMMANDS` dan `allow-open-tab`, `allow-close-tab`).
- **Bantuan (`help.js`):** bagian baru "Akun dan tab": satu akun satu sesi, contoh OTP muse.ai lewat tab Gmail,
  kenapa dua akun Facebook perlu dua akun, dan cara merapikan akun ganda hasil migrasi.

## 8. Keputusan terbuka

- **K1. Navigasi ketat (4.2).** **Diputuskan user (2026-12-11): tetap bebas seperti sekarang.** `panel_may_navigate`
  tidak berubah: panel boleh ke http(s) mana pun kecuali host aplikasi. Alasan: login Google/OAuth dan iframe pihak
  ketiga tidak boleh terganggu. Domain platform tab hanya dipakai untuk impor cookie (sudah sejak Tahap 1). Rancangan
  4.2 disimpan sebagai pilihan bila kelak diminta, termasuk varian "ketat hanya untuk alat navigate agent".
- **K2. Menegakkan `agent_max` per platform.** Rekomendasi: tidak di perombakan ini; tetap catatan seperti sekarang.
  Jika ingin ditegakkan, perlu langkah terpisah dengan nilai awal yang tidak memblokir agent yang sedang dipakai.
- **K3. Tab platform sama dua kali dalam satu akun.** Rekomendasi: boleh (login sama, dua halaman).
- **K4. Dokumen di repo.** `.gitignore` menulis `/docs/` di blok "Never". Dokumen ini didaftarkan dengan
  pengecualian sempit di akhir `.gitignore`; bila user ingin `docs/` tetap lokal, pengecualian itu dicabut.

## 9. Di luar cakupan

- Menggabung otomatis akun beda profil dengan email sama.
- Memindahkan cookie antar profil.
- Penegakan `upload_folders` dan syarat layanan oleh gerbang.
