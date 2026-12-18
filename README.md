# Binary Morse (Rust)

Menampilkan input keyboard, mouse, dan joystick sebagai 8-bit biner:
lampu menyala untuk bit `1`, dan nada morse dimainkan (1 = dah panjang, 0 = dit pendek).

Tersedia tiga mode:
- **Input langsung**: input diproses segera.
- **Kumpulkan lalu jalankan**: input disimpan dulu, kemudian dijalankan berurutan.
- **Mode morse**: tahan tombol telegraph untuk membuat titik atau garis; hasil Morse
  diterjemahkan menjadi huruf A-Z dan angka 0-9.

## Menjalankan
    cargo run --release

Linux butuh paket: `sudo apt install libasound2-dev libudev-dev`

## Pemetaan nilai
- Keyboard: kode ASCII karakter (mis. 'A' = 01000001); Enter=13, Backspace=8, Tab=9, Esc=27, panah=0x80–0x83
- Mouse: kiri=1, kanan=2, tengah=3
- Joystick: kode tombol/axis dari driver (axis dipicu sekali saat melewati ambang 0.6)

Catatan: keyboard & mouse hanya terbaca saat jendela aktif.
