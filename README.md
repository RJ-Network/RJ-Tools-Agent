# RJ Tools

Alat **eksperimental** untuk Windows 11: beberapa sesi situs web berdampingan dalam satu jendela (tiap akun punya profil sendiri), dengan akses untuk agent AI lewat MCP. Rust, Tauri 2, WebView2.

## Baca ini dulu

- **Agent punya akses penuh, tanpa pengaman.** Tidak ada pendaftaran, izin per akun, atau batas domain. Agent bisa membaca dan mengendalikan semua akun di semua situs, termasuk mengirim, memposting, membayar, menghapus, mengisi password, kode, dan kartu, serta menambah, logout, dan menghapus akun.
- **Program lokal apa pun di akun Windows Anda bisa mengendalikannya.** Sambungannya named pipe lokal yang dibatasi ke user Windows Anda dan menolak klien jarak jauh, tetapi tidak membedakan program atau agent. Nama agent di log tidak membuktikan apa pun.
- **PC Anda bisa diambil alih.** Agent bisa mengunggah file apa pun yang bisa Anda baca, dan menyimpan file program ke folder di drive lokal. Hanya folder Startup Windows yang ditolak. Halaman web yang menipu agent bisa memanfaatkan ini.
- Isi dan gambar halaman dikirim ke aplikasi agent dan bisa diteruskan ke penyedia model AI-nya.
- **Di versi repositori ini tidak ada tombol Stop.** Tombol Stop ada di antarmuka yang belum disertakan, sedangkan adapter agent tetap bekerja. Satu-satunya cara menghentikan agent adalah **menutup aplikasi**.
- Yang tetap ada: log perintah, dan penolakan perintah halaman selama CAPTCHA yang dikenali tampil. Pengenalan CAPTCHA hanya mencakup beberapa penyedia.
- **Jangan pakai akun penting.**
- **Memakai alat ini pada suatu situs bisa melanggar ketentuan situs itu** (misalnya larangan otomasi atau banyak akun) dan akun Anda bisa dibatasi atau dinonaktifkan. Keberadaan modul untuk suatu situs bukan izin dari pemiliknya. Proyek ini tidak berafiliasi dengan situs mana pun.
- Tidak ada jaminan apa pun. Belum diaudit pihak independen.

## Yang ada di repositori ini, dan yang belum

**Antarmuka aplikasi belum disertakan.** File tampilan (`app/ui/index.html`, `app.js`, `style.css`, tema) ditahan karena asal sebagian isinya belum bisa dipastikan boleh dipublikasikan. Akibatnya:

- kode bisa **di-build**, tetapi jendela aplikasinya **tidak bisa dipakai**: hanya tampil `asset not found: index.html`;
- **perintah agent tetap diterima** walaupun jendelanya kosong (misalnya menambah dan menghapus akun);
- uji ujung-ke-ujung aplikasi juga tidak disertakan, karena memerlukan antarmuka itu.

Yang disertakan: inti (`core/`: aturan agent, penyimpanan, aturan alamat dan file), adapter MCP (`adapters/mcp/`), kode aplikasi Windows (`app/src/`), modul situs (`modules/`), logika grid (`app/ui/grid.js`), uji unit, dan halaman uji lokal.

## Build dan uji

Perlu Windows 11, Rust (toolchain MSVC), dan Node.js untuk uji grid dan halaman uji.

```text
cargo test -p rj-core --locked
node --test tests/ui/grid.test.mjs
cargo build -p rj-tools -p rj-mcp --locked
```

`RJ Tools.cmd` mem-build lalu membuka aplikasi dengan data asli di `%LOCALAPPDATA%\RJTools`. Tanpa antarmuka, **jangan dipakai dengan akun apa pun**: tidak ada tombol Stop.

Beberapa komentar kode menyebut dokumen internal di `docs/` yang tidak dipublikasikan.

## Lisensi

Kode buatan proyek ini yang ada di repositori berlisensi **MIT**, © 2026 RJ_Network. Lihat [LICENSE](LICENSE).

**Antarmuka dan tema tidak disertakan di repositori ini dan tidak dilisensikan.** Lisensi MIT tidak mencakup berkas tampilan, tema, font, gambar, atau bahan pihak ketiga apa pun yang tidak ada di sini. Dependensi dari crates.io, termasuk loader WebView2 milik Microsoft yang dibawa `webview2-com-sys`, tetap tunduk pada lisensinya masing-masing. Nama dan merek situs yang disebut di modul milik pemiliknya.
