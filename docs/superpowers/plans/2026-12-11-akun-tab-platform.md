# Rencana: akun = satu sesi, panel bertab platform

Spesifikasi: `docs/superpowers/specs/2026-12-11-akun-tab-platform-design.md`. Status: **disetujui**; Tahap 1 (PR #9) dan Tahap 2 (PR #10) selesai, Tahap 3 dibatalkan (K1).
Tidak ada kode yang diubah sebelum user menyetujui spesifikasi dan rencana ini.

Aturan setiap tahap:

- Satu tahap = satu branch dan satu PR kecil dari `main` (tidak pernah push ke `main`).
- Setiap PR harus lulus: `cargo build -p rj-tools -p rj-mcp --locked`, `cargo test -p rj-core --locked`,
  `node --test tests/ui`, dan `npm run build` di `app/web` bila UI berubah.
- Perintah Tauri baru masuk `COMMANDS` (`app/build.rs`) **dan** `allow-…` (`app/capabilities/shell.json`);
  perintah yang dihapus keluar dari keduanya dan dari `tests/ui/capabilities.test.mjs`.
- File baru didaftarkan di `.gitignore` (daftar izin).
- Setiap PR memperbarui `help.js` bila perilaku yang dilihat user berubah.

## Tahap 1 — Fondasi data dan migrasi (`refactor/akun-tab-data`)

Tujuan: model `Account { tabs }` + `Tab`, migrasi v1 ke v2, dan aplikasi tetap jalan dengan **satu sel grid per tab**
(tampilan hampir sama seperti sekarang: tiap tab tampil sebagai panel sendiri berlabel "akun · platform").

1. `core/src/store.rs`
   - Tambah `Tab`, ubah `Account`, `VERSION = 2`.
   - `migrate_v1(Value) -> (Value, Vec<String>)` sesuai spesifikasi 3.3; `Store::open` memanggilnya dan menulis
     `state.json.bak-v1-YYYYMMDD` lebih dulu.
   - Helper `tab`, `add_tab`, `close_tab`; `add_account(label)`; `add_accounts(..., sites)`.
   - `clean_view` memvalidasi id tab, bukan id akun.
   - `save_module`/`delete_module`: hapus ditolak bila dipakai tab.
   - Hapus `sharers`, `share_profile`, `unshare_profile`, `username_matches`, `change_platform` beserta ujinya.
2. `core/src/gate.rs`, `core/src/workflow/`: ganti pencarian akun dengan `State::tab` (perilaku alat belum berubah;
   `panel` sama dengan id lama untuk data hasil migrasi).
3. `app/src/panels.rs`: `Live.panels` dikunci id tab, `Panel.account`, label `panel-{tab}-{profile8}`,
   `logout`/`delete`/`delete_many` menutup semua tab akun. Hapus `share`, `unshare`, `share_by_email`, `sharers`.
4. `app/src/commands.rs`, `lib.rs`, `build.rs`, `capabilities/shell.json`: `get_state` mengirim `accounts[].tabs`
   dan `panels` (daftar tab siap tampil); hapus `share_session`, `unshare_session`, `share_by_email`,
   `move_accounts_platform`; tambah `open_tab`, `close_tab`.
5. `app/src/engine_android.rs`: hanya penyesuaian kunci tab.
6. UI minimal agar build jalan: grid memakai `state.panels`; hapus menu sesi bersama dan palet
   "Gabungkan sesi per email"; `help.js` membuang teks sesi bersama.

Uji:
- Unit `rj-core`: semua kasus migrasi di spesifikasi 3.3, `clean_view` dengan id tab, hapus platform yang dipakai
  ditolak, `add_tab`/`close_tab`, logout satu akun mengosongkan profilnya saja.
- UI: `tests/ui/capabilities.test.mjs` (perintah dihapus/baru), `help.test.mjs`.
- Manual: salin `state.json` asli user (dengan sesi bersama) ke folder data uji, buka aplikasi, pastikan akun
  tergabung, login tetap ada di tiap tab, backup v1 dibuat.

## Tahap 2 — Agent dan MCP (`feat/agent-tab`)

1. `core/src/gate.rs`: Stop per akun (kunci `stopped` = id akun), reservasi per tab, log "akun · platform",
   `Manage::AddAccount { label, site? }`, `Manage::OpenTab`, `Manage::CloseTab`; `list_panels` per tab + `accounts`.
2. `core/src/mcp/mod.rs`: deskripsi alat, `open_tab`, `close_tab`, argumen `add_account` baru;
   perbarui `tools.snapshot.json`.
3. `app/src/agent.rs`: jalankan `OpenTab`/`CloseTab` lewat `panels`; `app/src/builtin.rs`: teks prompt.
4. `adapters/mcp/src/main.rs`: hanya bila daftar alat di-hardcode di sana.

Uji:
- Unit `rj-core` (`gate_tests.rs`): Stop akun menghentikan semua tabnya; dua tab satu akun bisa dipakai dua agent
  bersamaan; `open_tab` platform tak dikenal ditolak; `delete_account` lewat tab menghapus akun.
- E2E `tests/e2e/agent.mjs`, `concurrent.mjs`: perbarui pemanggilan `add_account` (tanpa `address`/`domains`,
  buat platform uji dulu); skenario baru "buka tab kedua, baca, ketik di tab pertama, halaman tab pertama tidak
  reload" (cek dengan penanda di `tests/pages/app.html`).

## Tahap 3 — Navigasi per daftar Platform (`feat/navigasi-platform`)

**Status: dibatalkan oleh keputusan K1 (2026-12-11, "Tetap bebas seperti sekarang").** Tidak ada perubahan kode:
navigasi panel tetap bebas, dan impor cookie sudah memakai domain platform tab sejak Tahap 1 (butir 3). Butir di bawah
hanya berlaku bila K1 kelak diubah.

1. `core/src/policy.rs`: `tab_may_navigate(url, allowed)` + uji unit (subdomain, host aplikasi, blob, about,
   domain asing, loopback uji).
2. `app/src/panels.rs`: `may_navigate`/`popup_asked` memakai gabungan domain Module; pemberitahuan blokir dengan aksi
   "Tambahkan ke platform tab ini" (perintah baru `allow_tab_domain`, terdaftar di `COMMANDS` dan `shell.json`).
3. `commands::import_cookie_text`: domain dari Module tab.

Uji:
- Unit `rj-core` untuk `tab_may_navigate`.
- E2E: navigasi ke domain di luar daftar diblokir dan memberi pemberitahuan; setelah ditambahkan, berhasil.
- Manual: login Google di platform Google Flow dan Gmail; catat domain yang perlu masuk `login_domains`.
- Verifikasi apakah `on_navigation` menyaring iframe; catat hasilnya di PR.

## Tahap 4 — UI tab di kepala panel (`feat/panel-tab`)

1. `app/web/src/App.jsx`: strip tab (`role="tablist"`, keyboard), menu `+` berisi Platform, menu konteks tab
   (Tidurkan, Keluarkan jadi panel, Tutup), "Gabungkan kembali" pada sel hasil keluar. Animasi lewat
   `demo/motion.ts`, hormati reduced motion.
2. `app/web/src/controller.js` dan `app/ui/grid.js`: sel grid berisi id tab; ganti tab = ganti id sel;
   keluarkan = sisipkan sel di sebelahnya; gabungkan = hapus sel.
3. `app/src/commands.rs::place_panels` dan `panels::park`: tab akun di grid yang tidak dilihat diparkir, bukan
   disembunyikan, agar agent tetap bisa bekerja.
4. Tambah akun disederhanakan; daftar akun dan `Manager.jsx` menampilkan chip platform; filter platform.
5. `help.js`: bagian "Akun dan tab".
6. Lanjutan (`feat/mcp-open-tab-beside`, disetujui user): alat MCP `open_tab {account, site}` menata grid seperti
   tombol `+` (`G.openBeside`). Bila akun tampil di grid, tab baru mendapat sel tepat di samping tab akun itu; bila
   grid penuh (`MAX_IN_GRID`), tab baru mengisi sel asal (tab asal tetap hidup, diparkir). Bila akun tidak tampil,
   grid tidak berubah. Hasil: `{ panel, placed: "beside" | "replaced" | "none", next_to? }`. Padanan Rust:
   `State::open_beside` di `core/src/store.rs` dengan uji unit; handler `Manage::OpenTab` di `app/src/agent.rs`;
   deskripsi alat dan `tools.snapshot.json` diperbarui.

Uji:
- `tests/ui/grid.test.mjs`: ganti tab, keluarkan, gabungkan, id unik per sel.
- `tests/ui/help.test.mjs`.
- E2E `grid-scroll.mjs`, `grid-win.ps1`: tab tersembunyi tidak reload (penanda halaman tetap), tab diparkir bisa
  diklik agent.
- Manual: alur OTP muse.ai lewat tab Gmail di akun yang sama.

## Tahap 5 — Fitur yang menunjuk akun (`refactor/referensi-tab`)

1. Tugas, Jadwal, rekaman, Workflow, Data, Unduhan: pemilih dan label menampilkan "akun · platform".
2. `app/src/sync.rs`: kunci id tab; `account_removed` per tab akun.
3. `app/src/accounts_io.rs`: ekspor versi 2, impor versi 1 dan 2; uji unit Rust di file itu.

Uji:
- Unit untuk `accounts_io` (v1 → satu tab, v2 → beberapa tab, platform tak dikenal ditandai `invalid`).
- E2E `tasks.mjs`, `recording.mjs`, `workflow.mjs`, `data.mjs` dengan id tab.
- `tests/ui/sync-capture.test.mjs`, `workflow.test.mjs`.

## Tahap 6 — Android (`feat/android-tab`)

1. `PanelScreen`/`PanelSheet`: strip tab yang bisa digeser; tanpa "Keluarkan".
2. `PHONE_LIVE_MAX` menghitung tab; `shared_store_refusal` per profil akun.
3. Plugin `rj-panels`: pastikan `removeProfile` hanya dipanggil setelah semua label profil itu tertutup.

Uji:
- Unit `rj-core` untuk `oldest_to_sleep` dan `shared_store_refusal` dengan beberapa tab satu profil.
- Manual di HP (`tests/hp/panel.sh`): dua tab satu akun, pindah tab tanpa reload.

## Urutan dan ketergantungan

```
Tahap 1 (data + migrasi) ──┬─> Tahap 2 (agent)
                           ├─> Tahap 3 (navigasi)
                           ├─> Tahap 4 (UI tab) ──> Tahap 6 (Android)
                           └─> Tahap 5 (referensi)
```

Tahap 2, 3 dan 5 bisa dikerjakan paralel setelah Tahap 1 di-merge, karena sebagian besar menyentuh berkas berbeda
(`commands.rs` dipakai bersama: gabungkan berurutan bila bentrok).

## Risiko

| Risiko | Dampak | Mitigasi |
|---|---|---|
| Migrasi salah menggabung atau kehilangan akun | Login hilang | Backup v1 sebelum tulis, uji unit per kasus, uji manual dengan salinan data asli |
| Turun versi ke aplikasi lama | File v2 disisihkan | Catatan rilis: pulihkan `state.json.bak-v1-*` |
| Navigasi ketat memutus login OAuth | Tidak bisa login | Tombol "Tambahkan ke platform", uji manual Google |
| Tab diparkir menambah beban render | Aplikasi berat | Hanya tab akun di grid diparkir; lainnya disembunyikan; Tidurkan tab |
| PR Tahap 1 besar | Review sulit | UI hanya penyesuaian minimal; logika tab baru di Tahap 4 |
| Agent lama memakai `address`/`domains` di `add_account` | Panggilan ditolak | Pesan galat menyebut "buat platform dulu" |
