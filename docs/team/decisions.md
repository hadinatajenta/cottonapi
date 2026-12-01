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

## D-013: File watcher dan banner tab ditunda

- Konteks: item 11 Fase 2 membutuhkan dependency `notify`, penanda stale di tab, dan penyesuaian path tab setelah pull; kriteria gate Fase 2 tidak menyebutnya.
- Opsi: (a) implementasi penuh sekarang, (b) menunda setelah Fase 4, (c) menggantinya dengan reload manual.
- Pilihan: DEFERRED; Get updates memuat ulang collection dari disk dan badge menunjukkan selisih remote.
- Alasan: fokus gate pada integritas Git dan secret; menghindari perubahan besar di `state.rs`/tab yang berisiko sebelum alur inti stabil. Dicatat di `status.md` dan `FINAL_REPORT.md`.

## D-014: Antrian push offline = commit lokal yang belum ter-push

- Konteks: push offline gagal setelah commit lokal; Share berikutnya tidak punya perubahan staged.
- Opsi: (a) file antrian terpisah, (b) memakai commit lokal + ahead sebagai antrian, (c) membatalkan commit saat offline.
- Pilihan: commit lokal menjadi antrian; `share_changes` dengan paths kosong akan push commit yang ahead, dengan retry rebase bila ditolak.
- Alasan: Git sudah menyimpan antrian secara durable, tidak ada format baru, dan UI menampilkan jumlah `↑` serta badge offline.

## D-015: Registry status Git di modul view, bukan state global

- Konteks: status Git perlu dibaca UI dan thread fetch, sedangkan aturan melarang menambah `state.rs`.
- Opsi: (a) field di `WorkspaceState`, (b) field di `CottonApiApp`, (c) registry statis di modul `views/team_git.rs`.
- Pilihan: `OnceLock<Mutex<BTreeMap<PathBuf, CachedGit>>>` di modul view, key path repo; entry didaftarkan setiap render sidebar dan dibersihkan bila collection hilang.
- Alasan: isolasi logika baru, tidak mengubah format workspace, dan thread latar bisa mengakses cache tanpa menyentuh UI state.

## D-016: Model izin dua lapis dengan default aman

- Konteks: plan memakai GitHub sebagai penegakan nyata dan `cotton.team.json` untuk UX.
- Opsi: (a) hanya mengandalkan GitHub, (b) config lokal permisif tanpa default, (c) default `qa` dengan `auth/**` terlindungi.
- Pilihan: role `admin`/`developer`/`qa`/`viewer`, protected path default `auth/**`, config hilang/rusak diperlakukan sebagai default aman.
- Alasan: mencegah perubahan tidak sah saat config belum dibuat; GitHub tetap menjadi penegakan akhir saat push/PR.

## D-017: Propose changes memakai branch dan URL compare

- Konteks: role tanpa izin push harus tetap bisa mengusulkan perubahan tanpa OAuth/server.
- Opsi: (a) menambah GitHub App/OAuth, (b) memakai `gh` CLI bila ada dan URL compare sebagai fallback.
- Pilihan: branch `<role>/<user>/<tanggal>`, commit, push branch, lalu `gh pr create` atau URL compare GitHub.
- Alasan: tanpa dependensi jaringan baru, memakai autentikasi Git pengguna, dan tetap berfungsi tanpa `gh`.

## D-018: Autocomplete berbasis kursor dengan satu jalur penerapan

- Konteks: fungsi lama memakai `rfind("{{")` seluruh teks dan mengganti sampai akhir teks.
- Opsi: (a) menambah offset pada fungsi lama, (b) mendesain ulang dengan `VariableEdit { start, end }`.
- Pilihan: `variable_suggestions(text, cursor, vars)` + `apply_variable_suggestion`; Tab, Enter, dan klik memakai jalur yang sama; kursor dipulihkan lewat `TextEditState`.
- Alasan: teks setelah token tidak hilang, mendukung multibyte, dan perilaku semua cara penerimaan konsisten.

## D-019: Butir UX yang ditunda

- Konteks: beberapa detail plan tidak termasuk kriteria gate dan membutuhkan perubahan pada file yang dibatasi.
- Opsi: (a) memaksa implementasi sekarang, (b) menunda dengan catatan.
- Pilihan: menunda (1) file watcher/banner tab, (2) label sumber variabel, (3) pewarnaan variabel tidak terdefinisi, (4) popup mengikuti kursor eksak, (5) pembuatan state merge otomatis dari konflik Git.
- Alasan: tidak mengubah kriteria gate; risiko dan alasannya dicatat di gate fase terkait dan `FINAL_REPORT.md`.

## D-010: Urutan efektif resolusi variabel

- Konteks: plan menulis urutan `local override → secret → env aktif → collection → folder → request`. Engine yang ada sudah menetapkan `request > folder > collection > environment`; membalik urutan itu akan merusak kompatibilitas dan membuat variabel request kalah dari variabel collection.
- Opsi: (a) mengikuti urutan plan secara literal dengan request paling lemah, (b) mempertahankan urutan engine dan menempatkan `local override` lalu `secret` di atasnya.
- Pilihan: efektif `local override > secret > request > folder > collection > environment`.
- Alasan: kompatibilitas mundur (prioritas 2) dan perilaku yang diharapkan pengguna; secret tetap menang atas nilai file apa pun dan local override menang atas secret, sesuai maksud plan. Diuji oleh `resolve_secret_wins_over_file_values_with_same_name`, `resolve_local_override_wins_over_secret_and_adds_missing_name`, dan `request_variables_override_context_variables`.

## D-011: Nilai secret tidak pernah masuk workspace

- Konteks: `workspace.json` menyimpan snapshot collection; setelah konversi, nilai secret ada di memori dan bisa ikut terserialisasi.
- Opsi: (a) mengandalkan disiplin memori, (b) meredaksi saat `save_workspace`, (c) menambah flag serialisasi di `CollectionEntry`.
- Pilihan: konversi menyimpan nilai ke store lalu mengosongkan memori; `save_workspace` juga meredaksi semua entry `source_kind == "team"` pada clone sebelum serialisasi.
- Alasan: dua lapis pertahanan, tidak mengubah format workspace, dan state di memori tetap utuh untuk sesi berjalan.

## D-012: Request tab team memakai variabel hasil resolusi

- Konteks: `resolve_request` menerapkan variabel request setelah context, sehingga secret request-scoped yang kosong di file akan menimpa nilai dari context bila request tab dipakai apa adanya.
- Opsi: (a) mengubah engine agar menerapkan secret setelah variabel request, (b) mengganti seluruh `variables` request tab dengan hasil resolusi.
- Pilihan: gabungkan request tab dengan request hasil resolusi: `variables` dan `post_response_variables` dari hasil resolusi, field lain (URL, method, headers, body, auth) dari tab.
- Alasan: secret dan local override berlaku, edit tab yang belum disimpan tetap terkirim, dan engine tidak perlu diubah.

## D-008: Binding Fase 0 memakai `source_path` dan `source_kind`

- Konteks: plan menyebut `CollectionEntry.team: Option<TeamBinding>`, tetapi Fase 0 belum membutuhkan remote/branch dan aturan melarang menambah `state.rs`.
- Opsi: (a) menambah `TeamBinding` sekarang, (b) memakai `source_path` + `source_kind = "team"`, (c) menyimpan binding di file terpisah.
- Pilihan: `source_path` menunjuk folder repo, `source_kind = "team"`.
- Alasan: tidak mengubah format workspace, kompatibel mundur, dan Phase 2 dapat menambahkan `TeamBinding` dengan `#[serde(default)]` saat remote/branch benar-benar dipakai.

## D-009: Kegagalan `git init` tidak membatalkan konversi

- Konteks: layout sudah tertulis sebelum `git init`; bila Git tidak terpasang, mengembalikan error akan membuat folder target non-kosong dan tidak bisa dikonversi ulang.
- Opsi: (a) rollback layout dan gagal, (b) anggap konversi gagal tetapi biarkan file, (c) sukses dengan status Git gagal.
- Pilihan: sukses dengan `GitInit::Failed(message)`.
- Alasan: data collection tidak hilang, binding tetap berguna, dan UI Fase 2 dapat menampilkan panduan setup Git.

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
