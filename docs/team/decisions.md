# Decisions Log

Format: konteks, opsi, pilihan, alasan. Prioritas: keamanan data dan secret, kompatibilitas mundur, kesederhanaan, kesesuaian dengan plan.

## D-001: Inisialisasi repositori Git lokal

- Konteks: direktori kerja bukan repo Git, sedangkan orkestrasi mewajibkan commit per tugas dan tag per fase.
- Opsi: (a) melewati commit, (b) init repo lokal, (c) memakai repo lain di luar direktori.
- Pilihan: init repo lokal branch `main`, commit baseline `67e4945`, tanpa remote.
- Alasan: commit dan tag adalah bagian gate orkestrasi; tanpa repo, jejak verifikasi hilang. Tidak ada push sehingga aman.

## D-002: ID memakai crate `ulid` 1.2

- Konteks: plan membutuhkan ID stabil untuk `Request` dan `Folder`; sumber `ulid` 1.2.1 sudah ada di cache Cargo lokal.
- Opsi: (a) implementasi ULID sendiri, (b) menambah crate `ulid`, (c) memakai `uuid`.
- Pilihan: crate `ulid` 1.2 dengan feature default.
- Alasan: format ULID sesuai plan, sumber tersedia offline, tidak menulis kriptografi sendiri.

## D-007: Nama file environment memakai prefiks urutan

- Konteks: urutan `Collection.environments` harus bertahan setelah round-trip, sedangkan membaca ulang direktori bergantung urutan nama file.
- Opsi: (a) mengurutkan environment berdasarkan nama (mengubah urutan), (b) file indeks terpisah, (c) prefiks urutan pada nama file.
- Pilihan: file `environments/0001-<slug>.env.json`, `0002-...` sesuai urutan Vec.
- Alasan: urutan Vec dipertahankan tanpa file indeks tambahan, deterministik, dan tetap mudah dibaca manusia.

## D-004: Metadata root folder disimpan di `folder.json`

- Konteks: struktur repo di plan hanya menampilkan `cotton.json` di root, padahal `Folder` root bisa punya headers, auth, variables, dan scripts.
- Opsi: (a) memperluas `cotton.json`, (b) menulis `folder.json` di root, (c) membuang metadata root.
- Pilihan: `folder.json` di root untuk metadata folder root; `cotton.json` tetap `{format_version, id, name, version?}`.
- Alasan: tidak ada data yang hilang saat convert, format folder seragam di semua level, dan membaca akar tidak butuh cabang khusus selain manifest.

## D-005: `layout` dipecah menjadi submodul

- Konteks: `layout.rs` dengan tulis, baca, slug, dan test berpotensi melewati batas 300 baris per file.
- Opsi: (a) satu `layout.rs`, (b) direktori `layout/` berisi `mod.rs`, `slug.rs`, `write.rs`, `read.rs`.
- Pilihan: direktori `layout/` dengan submodul.
- Alasan: batas ukuran file dan tanggung jawab tunggal; API publik tetap `cottonapi_team::layout::*`.

## D-006: Writer menomori ulang `seq` berdasarkan urutan Vec

- Konteks: round-trip harus identik, sedangkan urutan baca dari filesystem tidak deterministik dan `seq` lama bisa tidak konsisten dengan urutan Vec.
- Opsi: (a) mempertahankan `seq` lama lalu mengurutkan Vec saat tulis, (b) menomori ulang semua item 10, 20, 30 sesuai urutan Vec, (c) mengabaikan `seq` saat baca dan memakai nama file.
- Pilihan: menomori ulang seluruh item berdasarkan posisi di Vec; root mendapat `seq = 0`.
- Alasan: urutan Vec adalah sumber kebenaran di memori, hasil deterministik, dan jarak 10 sesuai plan.

## D-003: `format_version` ada di `Collection`

- Konteks: plan menyebut `format_version` pada `cotton.json` dan perubahan `core`.
- Opsi: (a) menaruhnya di `Collection` dengan default 1, (b) struct manifest terpisah di crate `team`.
- Pilihan: `Collection.format_version: u32` default 1, selalu diserialisasi; manifest `cotton.json` tetap memuat `id`, `name`, dan `format_version` yang sama.
- Alasan: satu sumber kebenaran, file lama tanpa field tetap terbaca, dan exporter JSON biasa ikut menandai versi format.
