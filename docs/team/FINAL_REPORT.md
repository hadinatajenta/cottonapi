# Final Report — Team Collections

Tanggal: 2026-12-01
Repositori: `/Users/erendt/Code/cottonapi`
Branch: `main`
Tag fase: `team-phase-0`, `team-phase-1`, `team-phase-2`, `team-phase-3`, `team-phase-4`, `team-phase-U`

## 1. Ringkasan per fase

| Fase | Status gate | Tag | Tugas | Percobaan ulang | Catatan |
|---|---|---|---|---|---|
| 0 — Fondasi | LULUS | `team-phase-0` | 6 (0-1 … 0-6) | 1 (0-4 symlink) | Risiko secret ditutup Fase 1 |
| 1 — Secret | LULUS | `team-phase-1` | 6 (1-1 … 1-6) | 0 | Keychain + fallback file, scanner, resolver |
| 2 — Git sync | LULUS | `team-phase-2` | 5 (2-1 … 2-5) | 1 tugas tambahan (2-5 antrian offline) | File watcher/banner DEFERRED |
| 3 — Konflik | LULUS | `team-phase-3` | 5 (3-1 … 3-5) | 1 (3-5 keamanan overwrite) | Merge 3 arah + resolver + resume state |
| 4 — Permission | LULUS | `team-phase-4` | 5 (4-1 … 4-5) | 2 (4-2 slug path, 4-4 mode Share) | Editor read-only belum disabled (catatan) |
| U — Autocomplete | LULUS | `team-phase-U` | 2 (U-1, U-2) | 0 | 3 butir UX DEFERRED |

Total 29 tugas, 6 tag fase. Setiap gate menjalankan sendiri `cargo test --workspace` dan `cargo clippy --workspace --all-targets -- -D warnings` oleh Team Lead, bukan hanya laporan Dev.

## 2. Hasil akhir

```
cargo test --workspace   → 428 passed, 0 failed
cargo clippy --workspace --all-targets -- -D warnings → bersih
```

Test integrasi utama:

- `crates/team/tests/layout_roundtrip.rs`: round-trip Bruno, Postman, HAR, curl, determinisme byte, path traversal, layout lama tanpa ID.
- `crates/team/src/layout/tests.rs`: tulis/baca, secret redaction, overwrite aman.
- `crates/team/src/git/sync.rs`: bare remote, fast-forward, push rejected → rebase → push, offline, pending push, undo.
- `crates/team/src/merge/tests.rs`: skenario A–E, add/add, property test 50 seed, resolusi konflik, state resume.
- `crates/team/src/perms.rs`: `can()`, glob, CODEOWNERS.
- `crates/desktop/src/autocomplete.rs`: kursor tengah, `}}` setelah kursor, multi `{{`, secret/disabled, multibyte, auto-close.

## 3. Fitur yang berjalan (dibuktikan test)

- **Layout JSON native**: collection ↔ folder, ID ULID, `format_version`, `seq` 10/20/30, environment berurutan, deterministik.
- **Secret**: nilai secret tidak ditulis ke repo, disimpan di Keychain/fallback 0600, local override, form pengisian, scanner JWT/Bearer/long key, resolusi sebelum request.
- **Git sync**: fetch latar 2 menit, status ahead/behind, Get updates dengan backup tag, Undo berkonfirmasi, Share dengan auto-rebase saat ditolak, antrian push offline, UI badge/menu.
- **Konflik**: merge 3 arah per field/list, pilihan ours/theirs/both/custom, modify/delete, add/add, tulis balik layout tanpa menghapus file repo lain, resume dari `.cottonapi/merge-state.json`.
- **Permission**: config peran, protected path glob, gembok sidebar, blokir Share/Propose, Propose branch + PR/compare URL, CODEOWNERS aman dari symlink/newline injection.
- **Autocomplete**: berbasis kursor, Tab/Enter/klik, Ctrl/Cmd+Space ganti variabel lama, auto-close `{{}}`, body/GraphQL/script/variables.

## 4. Butir DEFERRED

| Butir | Alasan | Dampak |
|---|---|---|
| File watcher + banner “Request diperbarui. Muat ulang?” | Butuh dependency `notify`, penanda stale per tab, dan penyesuaian path tab; tidak termasuk gate Fase 2 | Perubahan remote terlihat lewat badge/Get updates, bukan banner otomatis |
| Label sumber variabel (Request/Folder/Collection/Env/Built-in) | `active_vars` berupa daftar datar; metadata sumber butuh perubahan `state.rs` yang dilarang | Nama dan nilai tampil; sumber tidak |
| Pewarnaan variabel tidak terdefinisi | Fungsi `undefined_variables` sudah ada/teruji, layouter belum memakainya | Salah ketik baru terlihat saat Send |
| Popup mengikuti posisi kursor eksak di multiline | Popup memakai rect widget | Popup muncul di bawah editor, bukan di kursor |
| Pembuatan state merge otomatis dari konflik `git pull` | Perlu membaca index Git stage 1/2/3 dan merekonstruksi collection | Resolver hanya membuka `merge-state.json` yang sudah ada |
| Editor request read-only penuh untuk folder terlindungi | Field masih bisa diketik; Share/Propose diblokir validasi | Tidak ada data yang bisa dibagikan tanpa izin |

## 5. Keputusan penting (ringkasan decisions.md)

- D-001: inisialisasi repo Git lokal karena direktori awal bukan repo.
- D-002/D-003: ULID crate dan `format_version` di `Collection`.
- D-004/D-007: root metadata di `folder.json`; environment berprefiks urutan.
- D-005/D-006: layout modular; `seq` dinomori ulang dari urutan Vec.
- D-008/D-009: binding Fase 0 lewat `source_path`/`source_kind`; kegagalan `git init` tidak membatalkan konversi.
- D-010: urutan efektif `local override > secret > request > folder > collection > environment` untuk kompatibilitas engine.
- D-011/D-012: secret tidak masuk workspace; request tab memakai variabel hasil resolusi.
- D-013/D-019: daftar butir UX yang ditunda.
- D-014: antrian push offline memakai commit lokal + ahead.
- D-015: registry status Git di modul view.
- D-016/D-017: model izin default aman; propose lewat branch + PR/compare URL.
- D-018: autocomplete berbasis kursor dengan satu jalur penerapan.

## 6. Risiko tersisa dan uji manual yang disarankan

1. **Dua instance app + remote GitHub sungguhan**
   - Instance A dan B clone repo yang sama; A Share, B Get updates; pastikan badge, auto-rebase, dan Undo berjalan.
   - Uji push ditolak saat A dan B mengubah file berbeda.
2. **Keychain macOS**
   - Konversi collection dengan secret; pastikan prompt Keychain muncul, nilai tidak ada di repo/workspace, dan form dapat mengisi ulang di mesin kedua.
   - Uji fallback saat Keychain ditolak.
3. **GitHub protection nyata**
   - Role `qa` mencoba Share `auth/**`: UI harus menawarkan Propose; push langsung ke `main` harus ditolak branch protection.
   - Uji `gh` terpasang dan tidak terpasang (fallback URL compare).
4. **Konflik nyata**
   - Modify/delete dan rename dari dua clone; selesaikan lewat resolver; pastikan file tersimpan dan Share berikutnya bersih.
5. **File watcher/banner** belum ada; jangan berharap tab refresh otomatis.
6. **Read-only editor** belum penuh; uji bahwa perubahan yang diketik pada folder terlindungi tetap tidak bisa dibagikan.

## 7. Catatan lingkungan

- Direktori awal bukan repo Git. TL menginisialisasi repo lokal `main` dan commit baseline `67e4945`; tidak ada remote dan tidak ada `git push`.
- Seluruh commit dan tag bersifat lokal. Tidak ada `git reset --hard` atau `git clean` yang dijalankan.
- `Cargo.lock` berubah karena dependensi yang diminta plan: `ulid`, `keyring`, `globset` (dan dev-deps importer). Tidak ada dependensi jaringan baru selain `keyring` (akses OS) dan `globset` (murni).
