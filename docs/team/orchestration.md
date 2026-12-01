# Orchestration: Team Collections

Dokumen ini mengatur cara mengerjakan [implementation_plan.md](implementation_plan.md) dengan dua agent. Isi teknis fase tetap ada di plan. Dokumen ini hanya mengatur siapa mengerjakan apa, kapan fase dianggap selesai, dan apa yang terjadi bila gagal.

## 1. Peran

| Peran | Model | Tugas | Boleh | Tidak boleh |
|---|---|---|---|---|
| **Team Lead (TL)** | DeepSeek v4.1 Flash, effort max | Memecah fase jadi tugas kecil, menulis brief untuk Dev, memverifikasi hasil, memutuskan lanjut atau ulang, menulis laporan | Membaca semua file, menjalankan test/clippy/git diff, menulis ke `docs/team/` dan commit | Menulis kode fitur |
| **Dev** | DeepSeek v4.1 Flash, effort low | Mengerjakan **satu tugas** dari brief TL | Mengubah kode di scope yang disebut brief, menjalankan test | Mengubah scope, memperbaiki di luar brief, commit, mengubah `docs/team/` |

Alasan pembagian: effort max dipakai untuk keputusan dan verifikasi (sedikit token, bernilai tinggi). Effort low dipakai untuk menulis kode berdasarkan brief yang sudah sangat spesifik. Kunci kualitasnya ada di brief TL, bukan di kecerdasan Dev.

## 2. Alur

```
untuk setiap fase P dalam [0, 1, 2, 3, 4, U]:
    TL: baca plan fase P, pecah jadi tugas T1..Tn (kecil, 1 sesi Dev, ≤ ~300 baris perubahan)
    untuk setiap tugas Ti:
        TL  → tulis brief ke docs/team/tasks/P-Ti.md
        Dev → kerjakan, tulis laporan ke docs/team/reports/P-Ti.md
        TL  → verifikasi (gate tugas, bagian 4)
              lulus   → TL commit, lanjut Ti+1
              gagal   → TL tulis umpan balik ke brief, Dev ulang (maks 3 kali)
              gagal 3 kali → TL ubah pendekatan, pecah ulang, atau descope (DEFERRED), catat di status.md dan decisions.md, lanjut (tanpa menunggu manusia)
    TL: gate fase P (bagian 5)
        lulus  → tag git `team-phase-P`, update status.md, lanjut fase berikutnya
        gagal  → tulis daftar perbaikan sebagai tugas baru, ulang
setelah fase U (atau 4 jika U ditunda): TL tulis docs/team/FINAL_REPORT.md
```

Urutan fase tetap: **0 → 1 → 2 → 3 → 4 → U**. Fase berikutnya tidak boleh dimulai sebelum gate fase sebelumnya lulus.

## 3. Berkas koordinasi

| Berkas | Penulis | Isi |
|---|---|---|
| `docs/team/status.md` | TL | Fase aktif, tugas aktif, daftar tugas selesai, keputusan, blocker. **Sumber kebenaran** saat sesi diulang |
| `docs/team/tasks/<fase>-<n>.md` | TL | Brief untuk Dev |
| `docs/team/reports/<fase>-<n>.md` | Dev | Laporan hasil |
| `docs/team/gates/phase-<n>.md` | TL | Hasil verifikasi gate fase |
| `docs/team/decisions.md` | TL | Log semua keputusan otonom: konteks, opsi, pilihan, alasan |
| `docs/team/FINAL_REPORT.md` | TL | Laporan akhir |

Karena sesi agent bisa terputus atau konteksnya penuh, **semua keadaan ada di berkas**, bukan di ingatan agent. TL selalu memulai dengan membaca `status.md`.

### Format brief (TL → Dev)

```markdown
# Tugas <fase>-<n>: <judul>

## Tujuan
Satu paragraf.

## Scope
- File yang boleh diubah/dibuat: ...
- File yang TIDAK boleh disentuh: ...

## Spesifikasi
- Tanda tangan fungsi/struct yang harus ada (tulis lengkap)
- Perilaku, termasuk kasus tepi
- Referensi bagian plan: ...

## Test yang wajib ada
- daftar nama test dan apa yang diuji

## Perintah verifikasi
cargo test -p <crate>
cargo clippy -p <crate> --all-targets -- -D warnings

## Selesai bila
- kriteria yang bisa dicek mesin

## Larangan
- Tanpa komentar kode. Tanpa dependensi baru selain yang disebut. Tanpa `unwrap()` di kode non-test.
```

### Format laporan (Dev → TL)

```markdown
# Laporan <fase>-<n>
- File diubah/dibuat: ...
- Fungsi/struct yang ditambah: ...
- Output `cargo test` dan `cargo clippy` (ringkas, tempel baris akhir)
- Hal yang tidak selesai atau meragukan: ...
- Keputusan yang saya ambil di luar brief (harus kosong, kalau ada jelaskan): ...
```

## 4. Gate tugas (TL, setelah setiap tugas)

TL **tidak percaya laporan Dev**. TL menjalankan sendiri:

1. `git status` dan `git diff --stat`: hanya file di scope yang berubah.
2. `cargo test --workspace` lulus.
3. `cargo clippy --all-targets -- -D warnings` bersih.
4. Baca diff: tidak ada komentar kode, tidak ada `unwrap()` non-test, tidak ada dependensi tak terduga, tidak ada nilai secret di fixture.
5. Test yang diminta brief benar-benar ada dan menguji hal yang dimaksud (bukan test kosong atau selalu lulus).
6. Perilaku sesuai spesifikasi pada kasus tepi yang disebut brief.

Lulus: TL commit dengan pesan `team(P-n): <judul>`. Gagal: umpan balik spesifik per baris ditulis ke brief, bukan "perbaiki".

## 5. Gate fase

Gate fase memakai kriteria "Selesai bila" dari plan, ditambah pemeriksaan di bawah. TL menulis hasilnya ke `docs/team/gates/phase-<n>.md` dengan tabel lulus/gagal per butir.

| Fase | Pemeriksaan wajib |
|---|---|
| **0** | Round-trip collection → folder → collection identik untuk semua fixture importer. Output deterministik (tulis dua kali, bandingkan byte). File lama tanpa `id` tetap terbaca. Nama file dengan `../` dan karakter ilegal ditolak atau disanitasi. Test path traversal ada |
| **1** | Tidak ada nilai secret di file yang ditulis (test memindai output). Resolusi variabel mengikuti urutan: local override → secret → env aktif → collection → folder → request. Request berjalan setelah secret diisi. Scanner token mendeteksi JWT dan `Bearer` |
| **2** | Test integrasi dengan remote bare di tmp: fast-forward, push ditolak lalu rebase otomatis, offline, Undo update. Semua pemanggilan `git` memakai array argumen tanpa shell dan memakai `--`. Tidak ada `reset --hard` tanpa jalur konfirmasi. Auto-pull tidak jalan saat working copy kotor |
| **3** | Skenario A–E dari diskusi punya test: bagian berbeda, nilai sama, field sama nilai berbeda, modify/delete, rename. Plus add/add. Property test: merge deterministik dan idempoten. Merge terputus bisa dilanjutkan |
| **4** | `qa` tidak bisa mengedit `auth/**` (test `can()`). Folder terlindungi read-only di UI. Validasi pra-commit menolak pelanggaran. Template CODEOWNERS dihasilkan benar |
| **U** | Test `variable_suggestions` untuk kursor di tengah, `}}` setelah kursor, multi `{{`, disabled/secret, multibyte. Tab, Enter, dan klik menghasilkan teks sama |

Selain itu, setiap gate fase menjalankan **review keamanan singkat oleh TL**: path traversal, injeksi argumen `git`, kebocoran secret ke log atau commit, dan penanganan URL remote.

Setelah gate lulus: `git tag team-phase-<n>`.

## 6. Aturan eskalasi dan keselamatan

- Dev menemukan brief ambigu atau bertentangan dengan kode: **berhenti dan tulis di laporan**, jangan menebak.
- **Mode otonom penuh: Team Lead tidak pernah berhenti untuk menunggu manusia.** Semua keputusan desain, ambiguitas, dan trade-off diputuskan TL sendiri, dengan pilihan yang paling aman, paling sederhana, dan paling sesuai dengan plan. Setiap keputusan dicatat di `docs/team/decisions.md` (konteks, opsi, pilihan, alasan) agar bisa ditinjau setelah selesai.
- Dev menemukan brief ambigu atau bertentangan dengan kode: Dev menulis di laporan dan tetap memilih interpretasi paling konservatif. TL memutuskan di verifikasi dan memperbaiki brief bila perlu.
- 3 kali gagal pada tugas yang sama: TL **mengubah pendekatan, memecah tugas lebih kecil, atau menyederhanakan spesifikasi** (descope) lalu lanjut. Bila sebuah butir tetap tidak bisa diselesaikan setelah 2 putaran pemecahan ulang, TL menandainya `DEFERRED` di `status.md` dengan alasan, memastikan fase tetap kompilasi dan lulus test, lalu **melanjutkan ke tugas atau fase berikutnya**. Butir `DEFERRED` masuk ke `FINAL_REPORT.md`.
- Gate fase yang gagal: TL membuat tugas perbaikan dan mengulang maksimal 3 putaran. Bila masih ada butir yang gagal, TL men-descope butir itu, mencatatnya di gate dan keputusan, lalu lanjut. Gate tidak boleh meloloskan kode yang tidak kompilasi atau test merah.
- Satu-satunya alasan berhenti: seluruh fase sudah selesai dan `FINAL_REPORT.md` ditulis, atau lingkungan rusak total (misalnya `cargo` tidak bisa berjalan sama sekali, atau disk penuh) sehingga tidak ada kemajuan yang mungkin. Dalam kasus kedua TL menulis penyebabnya di `status.md`.
- Saat memutuskan, TL memprioritaskan: (1) keamanan data dan secret, (2) kompatibilitas mundur, (3) kesederhanaan, (4) kesesuaian dengan plan.
- Tidak ada `git push`, `git reset --hard`, `git clean`, penghapusan di luar scope, atau perubahan `Cargo.lock` besar tanpa sebab. Hanya commit lokal.
- Perubahan `core` yang memengaruhi format file harus kompatibel mundur (`#[serde(default)]`).
- Tidak ada nilai rahasia atau data nyata di fixture.
- Semua logika baru ditempatkan di crate `team` atau view baru, bukan menambah `app.rs` dan `state.rs` yang sudah besar.

## 7. Daftar tugas awal yang disarankan (TL boleh mengubah)

**Fase 0**
- 0-1: `core` tambah `id`, `format_version` dengan `serde(default)` + test kompatibilitas
- 0-2: skeleton crate `team`, daftarkan di workspace
- 0-3: `layout.rs` tulis (Collection → folder), slug, sanitasi path
- 0-4: `layout.rs` baca (folder → Collection)
- 0-5: test round-trip, determinisme, path traversal
- 0-6: aksi Convert to Team Collection (logika di `team`, hook UI minimal)

**Fase 1**: secrets (pisah nilai), integrasi Keychain, scanner token, resolusi variabel di `engine/resolve.rs`, form secret.
**Fase 2**: runner `git`, status, fetch berkala, pull + undo, share, watcher, offline, UI badge dan footer.
**Fase 3**: merge 3 arah, resolver UI, merge terputus.
**Fase 4**: `perms`, UI read-only, Propose changes, template CODEOWNERS.
**Fase U**: bagian 10 di plan.

Detail tiap tugas disusun TL saat fase dimulai, bukan sekarang, supaya mengikuti kondisi kode terbaru.

## 8. Laporan akhir (`FINAL_REPORT.md`)

TL menulis:
- Ringkasan per fase: status gate, tag, jumlah tugas, jumlah percobaan ulang.
- Hasil akhir `cargo test --workspace` dan `cargo clippy`.
- Fitur yang berjalan (dicek lewat test, bukan klaim).
- Hal yang belum selesai atau sengaja ditunda (misalnya Fase 5).
- Risiko tersisa dan hal yang perlu diuji manual dengan dua instance app dan remote GitHub sungguhan.
- Daftar keputusan (ringkasan dari `decisions.md`) dan butir `DEFERRED` beserta alasannya.

## 9. Konfigurasi OpenCode

> [!NOTE]
> Sintaks di bawah berdasarkan dokumentasi umum OpenCode dan belum saya uji di mesin Anda. Nama model ID, cara mengatur *effort* (variant), dan format permission berbeda antar versi. Cek `opencode models` dan dokumentasi versi Anda, lalu sesuaikan.

Pendekatan: TL sebagai agent **primary** yang memanggil Dev sebagai **subagent**.

`.opencode/agents/dev.md`
```markdown
---
description: Mengerjakan satu tugas koding dari brief Team Lead. Dipanggil hanya oleh Team Lead.
mode: subagent
model: <provider>/<deepseek-v4.1-flash>
---
Anda adalah Dev. Baca brief di docs/team/tasks/<id>.md dan kerjakan persis sesuai scope.
Aturan: tanpa komentar kode, tanpa unwrap() di kode non-test, tanpa dependensi baru kecuali disebut brief,
jangan ubah file di luar scope, jangan commit, jangan sentuh docs/team selain menulis laporan di
docs/team/reports/<id>.md. Jalankan perintah verifikasi di brief. Jika brief ambigu, berhenti dan tulis di laporan.
```

`.opencode/agents/team-lead.md`
```markdown
---
description: Orkestrator. Memecah fase, menulis brief, memverifikasi, commit, dan menulis laporan.
mode: primary
model: <provider>/<deepseek-v4.1-flash>
---
Anda adalah Team Lead. Ikuti docs/team/orchestration.md dan docs/team/implementation_plan.md.
Mulai selalu dengan membaca docs/team/status.md. Anda tidak menulis kode fitur: tulis brief, panggil @dev,
verifikasi sendiri dengan menjalankan test dan membaca diff, lalu commit atau kembalikan dengan umpan balik spesifik.
Jangan percaya laporan Dev tanpa verifikasi. Jangan push.
```

Untuk effort: set variant `max` pada sesi TL dan `low` pada Dev sesuai cara versi OpenCode Anda mengaturnya (misalnya variant di konfigurasi model atau pemilih variant di TUI). Jika subagent mewarisi variant parent, pin model dan variant Dev secara eksplisit di konfigurasi agar tetap `low`.

## 10. Prompt pemicu (untuk Anda, sekali di awal)

Pilih agent `team-lead`, lalu kirim:

> Mulai orkestrasi sesuai docs/team/orchestration.md. Baca docs/team/status.md (buat bila belum ada, mulai dari Fase 0). Jalankan loop fase 0 → 1 → 2 → 3 → 4 → U secara berurutan. Ambil semua keputusan sendiri, jangan menunggu manusia. Berhenti hanya saat FINAL_REPORT.md selesai.

Jika sesi terputus, kirim prompt yang sama. TL akan melanjutkan dari `status.md`.

## 11. Catatan risiko orkestrasi

| Risiko | Mitigasi |
|---|---|
| Dev effort low membuat kode dangkal atau melenceng | Brief sangat spesifik, tugas kecil, TL memverifikasi sendiri |
| Dev menulis test yang selalu lulus | TL memeriksa isi test dan boleh meminta mutasi sederhana (ubah satu baris logika, test harus gagal) |
| Konteks TL penuh di fase panjang | Semua keadaan di `status.md`, sesi baru bisa melanjutkan |
| Loop berjalan lama dan memakan kuota | Batas 3 percobaan per tugas, tugas kecil, berhenti di blocker |
| Fase 2 dan 3 paling rumit | TL boleh memecah lebih halus, dan untuk fase ini TL sebaiknya menulis tanda tangan fungsi lengkap di brief |
| Tidak ada yang menguji UI sungguhan | Gate hanya memeriksa logika. Uji manual dengan dua instance app tetap dilakukan manusia di akhir |
