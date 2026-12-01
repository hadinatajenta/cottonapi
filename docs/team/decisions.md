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

## D-003: `format_version` ada di `Collection`

- Konteks: plan menyebut `format_version` pada `cotton.json` dan perubahan `core`.
- Opsi: (a) menaruhnya di `Collection` dengan default 1, (b) struct manifest terpisah di crate `team`.
- Pilihan: `Collection.format_version: u32` default 1, selalu diserialisasi; manifest `cotton.json` tetap memuat `id`, `name`, dan `format_version` yang sama.
- Alasan: satu sumber kebenaran, file lama tanpa field tetap terbaca, dan exporter JSON biasa ikut menandai versi format.
