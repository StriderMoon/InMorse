# Binary Morse (Rust)

Menampilkan input keyboard, mouse, dan joystick sebagai 8-bit biner:
lampu menyala untuk bit `1`, dan nada morse dimainkan (1 = dah panjang, 0 = dit pendek).

Tersedia tiga mode:
- **Input langsung**: input keyboard, mouse, atau joystick diproses segera.
  Indikator Keyboard / Mouse / Joystick menyorot sumber input terakhir setiap kali
  ada input masuk. Klik mouse di area pemilih mode atau panel riwayat tidak dianggap input.
- **Hold and release**: tulis teks di kolom input, lalu tahan tombol Release dan
  lepaskan. Morse untuk teks tersebut baru dijalankan setelah tombol dilepaskan;
  selama ditahan tidak ada yang dijalankan. Aktifkan opsi **Loop** agar input
  diulang terus-menerus (dengan jeda sebentar antar pengulangan) sampai tombol
  **Berhenti** ditekan.
- **Mode morse**: masukkan titik/garis dengan menekan Space bar atau klik-tahan mouse
  (pendek = titik, panjang = garis). Setiap input mengeluarkan suara: nada berbunyi
  selama tombol ditahan, lalu mengeluarkan bunyi titik/garis saat dilepas. Tersedia
  daftar kode morse sebagai referensi; hasil Morse diterjemahkan menjadi huruf A-Z
  dan angka 0-9.

Riwayat input ditampilkan di panel sebelah kanan jendela, dan dapat disembunyikan
lewat checkbox **Tampilkan riwayat**.

## Menjalankan
    cargo run --release

Linux butuh paket: `sudo apt install libasound2-dev libudev-dev`

## Pemetaan nilai
- Keyboard: kode ASCII karakter (mis. 'A' = 01000001); Enter=13, Backspace=8, Tab=9, Esc=27, panah=0x80–0x83
- Mouse: kiri=1, kanan=2, tengah=3
- Joystick: kode tombol/axis dari driver (axis dipicu sekali saat melewati ambang 0.6)

Catatan: keyboard & mouse hanya terbaca saat jendela aktif.
