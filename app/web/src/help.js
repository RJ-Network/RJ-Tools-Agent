// The Bantuan dialog's text: Tentang RJ Tools and Cara penggunaan, one section per menu. Data only, so
// tests/ui/help.test.mjs can check every button named here against the real labels.

export const ABOUT = {
  version: '0.1.0',
  intro: 'RJ Tools Agent membuka banyak akun platform sekaligus, masing-masing di panelnya sendiri dengan sesi login terpisah, dan membiarkan agent AI bekerja di panel itu lewat satu gerbang yang Anda kendalikan.',
  points: [
    'Semua data (akun, sesi login, bahan, tabel, log) tersimpan di PC ini, di folder data yang bisa Anda pindah lewat Pengaturan.',
    'API key agent bawaan disimpan terenkripsi oleh Windows dan tidak pernah ditampilkan lagi.',
    'Agent hanya bisa memakai akun yang tidak dihentikan, dan tidak pernah melebihi Batas agent tiap platform.',
    'Stop semua agent menghentikan setiap agent seketika, baik agent bawaan maupun agent luar lewat MCP.',
  ],
  keys: [
    ['Ctrl+1 … Ctrl+9', 'Buka alat di dock, urut dari atas'],
    ['Ctrl+K', 'Palet perintah'],
    ['Ctrl+A', 'Pilih semua panel'],
    ['Ctrl+M', 'Minimalkan panel terpilih'],
    ['Ctrl+Shift+M', 'Pulihkan semua panel'],
    ['Ctrl+W', 'Tutup panel terpilih'],
    ['F2 · F5 · F11', 'Ganti nama, muat ulang, perbesar panel yang difokus'],
    ['Ctrl+T', 'Buka platform di panel yang difokus'],
    ['Esc', 'Batal pilih, tutup menu atau dialog'],
  ],
};

export const HELP = [
  {
    id: 'accounts', title: 'Akun',
    intro: 'Tempat kerja utama: setiap akun tampil sebagai panel browser di grid, dengan sesi login sendiri.',
    steps: [
      'Tekan + Tambah di kepala daftar akun, isi nama atau email, pilih platformnya (centang Buka juga untuk platform lain di sesi yang sama), lalu login di panel yang muncul. Sesi login tersimpan untuk lain kali.',
      'Daftar akun menampilkan satu baris per akun: titik status (arahkan kursor untuk namanya), nama dengan kategorinya di bawah, dan ikon platform (paling banyak tiga; lebih dari tiga, yang ketiga jadi +N). Klik baris untuk menampilkan akun. Klik tumpukan ikon (atau tekan panah kanan) untuk membuka daftar platform akun tepat di bawah barisnya: klik satu platform untuk menampilkan tab itu, atau Buka platform lain. Hanya satu daftar terbuka; Esc atau panah kiri menutupnya. Klik kanan baris atau Shift+F10 membuka tindakan akun.',
      'Chip kategori (Semua, lalu satu per kategori) menyaring daftar; + di ujungnya membuat Kategori baru. Tombol saring di kotak cari memilih platform; platform yang dipilih tampil sebagai chip dengan ✕. Hapus filter di baris jumlah akun mengembalikan semuanya.',
      'Atur jumlah panel per layar dengan 1, 2, 3, atau 2×2. Atur membuka jumlah kolom kustom dan Tata letak tersimpan (Simpan, lalu Muat kapan saja).',
      'Kepala panel: nama akun, titik status (Siap, Dipakai agent, Tidur, Perlu Anda), Perbesar, dan ⋯ untuk semua tindakan, dikelompokkan Panel ini, Platform, dan Akun. Seret kepala panel untuk mengurutkan.',
      'Pilih panel (atau Ctrl+A) memilih semua panel di grid; centang di kepala panel memilih satu per satu. Lalu tekan Kendali bersama: ketikan dan klik di satu panel ikut di panel lain.',
      'Tidurkan panel yang jarang dipakai untuk menghemat memori, lalu Bangunkan saat perlu.',
      'Kelola akun (menu ⋯ di kepala daftar akun) membuka daftar semua akun: ubah nama dan kategori, Buat banyak akun, Impor, atau Ekspor. Di menu yang sama, Lipat daftar akun menyisakan avatar saja.',
      'Satu akun = satu sesi login. Tombol + di ujung tab (Ctrl+T) membuka daftar platform: Buka menambah tab di sesi yang sama, jadi cukup login sekali; Terbuka berarti sudah ada, klik untuk pindah ke tab itu. Centang "Buka di sel baru, bukan sebagai tab" untuk membukanya di sel sendiri; bawaannya diatur di Pengaturan. Logout dan Hapus berlaku untuk semua tab akun itu.',
      'Klik tab di kepala panel (atau panah kiri/kanan) untuk berpindah. Tab yang ditinggal tidak dimuat ulang: misalnya buka tab Gmail untuk membaca kode OTP, lalu kembali ke tab muse.ai dan halamannya masih utuh.',
      '× pada tab aktif menutup tab itu (tab terakhir tidak bisa ditutup). Pisahkan jadi sel sendiri di menu ⋯ menampilkan tab di sel tersendiri; klik kanan tab untuk Keluarkan jadi panel dan Gabungkan kembali. Dua akun Facebook berarti dua akun: satu sesi hanya menyimpan satu login per situs.',
    ],
    buttons: ['Tambah akun', 'Tata letak', 'Kelola akun', 'Pilih panel', 'Kendali bersama', 'Tidurkan', 'Bangunkan', 'Impor cookie', 'Minimalkan', 'Pulihkan', 'Tutup panel', 'Ganti nama', 'Pindah kategori', 'Buka platform lain', 'Hapus filter', 'Kategori baru', 'Keluarkan jadi panel', 'Gabungkan kembali', 'Pisahkan jadi sel sendiri', 'Tutup tab', 'Logout', 'Hapus', 'Stop agent', 'Lanjutkan agent', 'Buat banyak akun'],
  },
  {
    id: 'sites', title: 'Platform',
    intro: 'Pengaturan › Platform: alamat awal dan domain yang boleh dibuka panel.',
    steps: [
      'Buka Pengaturan, lalu Platform. Tekan Platform baru, isi nama, alamat awal, dan domain login.',
      'Akun baru tinggal memilih platform; alamat dan domain diambil dari sini. Daftar domain dan Terms ada di Lanjutan.',
      'Ubah lalu Simpan, atau Batal untuk mengembalikan isian. Akun yang sudah ada tidak berubah. Hapus platform hanya untuk platform yang tidak dipakai lagi.',
    ],
    buttons: ['Platform baru', 'Simpan', 'Batal', 'Hapus platform', 'Izin agent'],
  },
  {
    id: 'scripts', title: 'Skrip',
    intro: 'Langkah yang direkam atau skrip tempel, dijalankan di panel yang Anda pilih.',
    steps: [
      'Tekan Rekam aksi, kerjakan langkahnya di satu panel, lalu akhiri rekaman dan beri nama.',
      'Pilih panel di Akun, lalu tekan Putar di panel terpilih.',
      'Tambah skrip untuk menempel skrip sendiri. Jadikan tugas memasukkan rekaman ke antrean Tugas.',
    ],
    buttons: ['Rekam aksi', 'Tambah skrip', 'Putar di panel terpilih', 'Jadikan tugas'],
  },
  {
    id: 'tasks', title: 'Tugas',
    intro: 'Pekerjaan untuk agent, skrip rekaman, tabel Data, dan workflow, beserta jadwalnya.',
    steps: [
      'Tekan + Tugas baru, lalu pilih Tugas untuk agent, Jalankan skrip rekaman, Ambil tabel Data, atau salah satu Jadwalkan untuk mengulangnya menurut jam PC ini.',
      'Semua menunjukkan tugas dan jadwal; Berjalan yang antre dan dikerjakan; Selesai hasilnya.',
      'Setiap baris punya status (Antre, Dikerjakan, Selesai, Terjadwal) dan ⋯ untuk Ulangi, Jeda, atau Hapus.',
      'Tugas berstatus Perlu Anda menunggu tindakan Anda, misalnya login ulang.',
    ],
    buttons: ['Tugas untuk agent', 'Jalankan skrip rekaman', 'Ambil tabel Data', 'Jadwalkan tugas agent', 'Jadwalkan skrip rekaman', 'Jadwalkan tabel Data', 'Semua', 'Berjalan', 'Selesai', 'Ulangi'],
  },
  {
    id: 'materials', title: 'Bahan',
    intro: 'Teks, file, dan kumpulan baris yang siap dipakai skrip rekaman dan agent.',
    steps: [
      'Tekan Tambah bahan untuk teks atau kumpulan baris, atau Impor untuk file.',
      'Saring dengan Semua, Teks, File, atau Kumpulan.',
      'Salin menyalin isi teks, atau path file untuk bahan berupa file.',
    ],
    buttons: ['Tambah bahan', 'Impor', 'Semua', 'Teks', 'File', 'Kumpulan', 'Salin'],
  },
  {
    id: 'data', title: 'Data',
    intro: 'Tabel yang diambil dari halaman panel, disimpan dengan nama.',
    steps: [
      'Tekan Tambah tabel, pilih panel dan tabel di halamannya, lalu beri nama.',
      'Ambil ulang memperbarui isi tabel dari halaman yang sama.',
      'Ekspor menyimpan tabel sebagai file CSV.',
    ],
    buttons: ['Tambah tabel', 'Ambil ulang', 'Ekspor'],
  },
  {
    id: 'downloads', title: 'Unduhan',
    intro: 'File yang diunduh panel akun. File tidak pernah dibuka otomatis.',
    steps: [
      'Unduhan berjalan tampil dengan statusnya.',
      'Tampilkan di folder membuka folder file yang sudah selesai.',
      'Folder unduhan bisa diubah di Pengaturan.',
    ],
    buttons: ['Tampilkan di folder'],
  },
  {
    id: 'agents', title: 'Agent',
    intro: 'Agent AI yang bekerja di panel, dan log setiap perintahnya, bawaan maupun luar lewat MCP. Isi ketikan tidak dicatat; log disimpan 30 hari.',
    steps: [
      'Hubungkan agent luar dengan perintah MCP di Pengaturan › Agent.',
      'Tiap kartu agent menunjukkan apakah ia Bekerja atau Menunggu, panel yang dipegangnya, dan izin platformnya. Jeda menghentikannya di panel itu; Lihat log menyaring Aktivitas terbaru ke agent itu.',
      'Hentikan semua agent menghentikan semuanya seketika; Lanjutkan semua mengizinkan lagi. Selama agent bekerja, Stop semua agent juga ada di bilah bawah.',
    ],
    buttons: ['Hentikan semua agent', 'Lanjutkan semua', 'Muat ulang log', 'Jeda', 'Lihat log', 'Stop semua agent'],
  },
  {
    id: 'workflow', title: 'Workflow',
    intro: 'Rangkaian node yang menjalankan aksi di panel akun: bahan masuk, teks diolah, file diunggah, hasil ditunggu dan diunduh.',
    steps: [
      'Tekan Workflow baru, atau Dari templat untuk mulai dari contoh. Isi Bahan dan rekaman di tiap node.',
      'Klik atau seret node dari kiri ke canvas. Tarik dari titik kanan satu node ke titik kiri node lain: hanya jenis yang sama yang bisa disambung.',
      'Klik node untuk mengubah isiannya di kanan. Tekan Simpan: node yang belum lengkap ditandai dengan pesannya.',
      'Jalankan, lalu centang akunnya. Node yang sedang dikerjakan disorot; Stop menghentikannya.',
      'Jika gagal, Lanjutkan meneruskan dari node yang gagal tanpa mengulang yang sudah selesai.',
      'Workflow juga bisa dijalankan dan dijadwalkan dari Tugas.',
    ],
    buttons: ['Workflow baru', 'Dari templat', 'Buka', 'Duplikat', 'Simpan', 'Jalankan', 'Stop', 'Lanjutkan', 'Hapus node', 'Jalankan workflow', 'Jadwalkan workflow'],
  },
  {
    id: 'chat', title: 'Obrolan agent',
    intro: 'Agent bawaan yang Anda perintah dengan bahasa biasa, di panel kanan setiap alat.',
    steps: [
      'Tekan ikon Obrolan agent di bilah bawah (atau di halaman Agent). Pertama kali, isi Pengaturan › Agent.',
      'Tulis perintah, lalu Enter untuk mengirim (Shift+Enter untuk baris baru).',
      'Agent juga mengambil Tugas untuk agent dari antrean secara otomatis.',
      'Kosongkan obrolan dari menu obrolan untuk memulai percakapan baru.',
    ],
    buttons: ['Obrolan agent', 'Kirim', 'Pengaturan agent', 'Kosongkan obrolan', 'Tutup obrolan'],
  },
  {
    id: 'agent-settings', title: 'Pengaturan agent',
    intro: 'Penyedia AI untuk agent bawaan. Setiap perintah memakai kuota API berbayar dari akun penyedia Anda.',
    steps: [
      'Pilih Penyedia: Anthropic, atau Kompatibel OpenAI untuk layanan lain.',
      'Isi Model dan API key. Alamat dasar boleh kosong untuk alamat bawaan penyedia.',
      'Batas langkah membatasi berapa tindakan agent per perintah.',
      'Mengganti penyedia atau alamat butuh API key baru, atau centang Hapus API key.',
    ],
    buttons: ['Penyedia', 'Model', 'Batas langkah', 'API key', 'Hapus API key'],
  },
  {
    id: 'settings', title: 'Pengaturan',
    intro: 'Halaman dengan bagian Umum, Platform, Agent, Penyimpanan, dan Pintasan. Umum tersimpan begitu dipilih; bagian lain dengan Simpan.',
    steps: [
      'Tema: Sistem mengikuti Windows, atau Terang dan Gelap.',
      'Animasi: Penuh memutar semua gerak; Hemat (bawaan) hanya gerak kecil dan singkat, tanpa gerak saat pindah tab, menggulir, atau menata panel; Mati tanpa gerak sama sekali. Tanpa pilihan, setelan "kurangi gerak" Windows berarti Mati.',
      'Tidurkan tab tersembunyi (bawaan: setelah 5 menit): tab platform yang tidak terlihat dan tidak dipakai agent selama waktu itu berhenti memakai CPU dan memori. Tab yang sedang mengunduh atau memutar suara tetap aktif. Tab bangun saat diklik atau dipakai agent.',
      'Saat membuka platform: Sebagai tab di kartu (bawaan) atau Di sel baru, di samping kartu.',
      'Folder unduhan berlaku langsung untuk unduhan berikutnya.',
      'Folder data pindah setelah RJ Tools ditutup dan dibuka lagi. Folder tujuan harus kosong; setelah semua tersalin, data lama dihapus.',
      'Jangan hapus folder %LOCALAPPDATA%\\RJTools: penunjuk ke folder data ada di sana.',
      'Akun hilang setelah folder itu terhapus? Isi "Pakai folder data yang sudah ada" dengan folder data lama, lalu buka ulang RJ Tools.',
    ],
    buttons: ['Umum', 'Platform', 'Agent', 'Penyimpanan', 'Pintasan', 'Folder unduhan'],
  },
  {
    id: 'palette', title: 'Palet perintah',
    intro: 'Satu kotak pencarian untuk skrip, bahan, alat, perintah, dan akun.',
    steps: [
      'Tekan Ctrl+K atau ikon cari di bilah bawah.',
      'Ketik sebagian nama, pilih dengan panah atas atau bawah, lalu Enter.',
    ],
    buttons: ['Palet perintah', 'Cara penggunaan', 'Tentang RJ Tools'],
  },
];

/** The section Bantuan opens on: the open tool's, else Akun. */
export function helpSection(id) {
  return HELP.some(s => s.id === id) ? id : 'accounts';
}
