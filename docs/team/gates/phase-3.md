# Gate Fase 3 — Konflik

Tanggal: 2026-12-01
Commit terakhir fase: `42ee725`
Tag: `team-phase-3`

## Hasil pemeriksaan wajib

| Butir | Hasil | Bukti |
|---|---|---|
| Skenario A: bagian berbeda | LULUS | `merges_different_fields` (url ours + headers theirs) |
| Skenario B: nilai sama | LULUS | `merges_same_value_without_conflict` |
| Skenario C: field sama nilai berbeda | LULUS | `reports_conflict_for_same_field_different_value` |
| Skenario D: modify/delete | LULUS | `modify_delete_keeps_ours_and_reports_conflict`, `theirs_deletes_request_on_modify_delete` |
| Skenario E: rename | LULUS | `rename_and_field_change_merge_cleanly` |
| Add/add | LULUS | `add_add_identical_is_clean`, `add_add_different_reports_conflict` |
| Property test determinisme | LULUS | `merge_is_deterministic_for_random_inputs` (50 seed LCG) |
| Property test idempoten | LULUS | `merge_is_idempotent_for_random_inputs`; `merge_does_not_mutate_inputs` |
| Merge terputus bisa dilanjutkan | LULUS | `merge_state_round_trips`, `merge_state_resumes_after_interruption`, UI `team_merge` memuat `merge-state.json` saat dibuka ulang |
| Resolusi ours/theirs/both/custom | LULUS | 11 test `resolve_*` di `merge/tests.rs` |
| Tulis balik layout tanpa menghapus file repo lain | LULUS | `overwrite_keeps_unrelated_req_json_files`, `overwrite_keeps_unrelated_empty_directories`, `overwrite_still_removes_stale_layout_folders` |
| `cargo test --workspace` | LULUS | 376 test lulus, 0 gagal |
| `cargo clippy --workspace --all-targets -- -D warnings` | LULUS | Bersih |
| Tanpa komentar / `unwrap()` non-test | LULUS | `grep` pada `merge/`, `layout/write.rs`, `team_merge.rs` hanya menemukan `expect` di test |
| `state.rs` tidak berubah | LULUS | Tidak ada diff |

## Review keamanan

| Area | Temuan | Tindakan |
|---|---|---|
| Penghapusan file saat overwrite | Versi awal memindai seluruh repo; diperbaiki agar hanya direktori layout (`folder.json`, `environments`) yang dipindai/dihapus | Selesai (3-5) |
| Symlink saat overwrite | Setiap komponen path tujuan diperiksa; symlink ditolak; temp dir divalidasi di luar target | Selesai |
| State merge lokal | `.cottonapi/merge-state.json` ditulis 0600, atomik | Selesai |
| Data secret di state merge | State berada di `.cottonapi` yang di-ignore dan 0600; nilai secret writer tetap diredaksi saat tulis balik | Risiko lokal diterima |
| Path traversal | Identitas menggunakan ID/path internal; write_collection_over memakai path relatif dari layout temp sendiri | Selesai |

## Catatan

- Resolver UI memuat state merge yang tersimpan; pembuatan state merge dari konflik `git pull` otomatis belum dilakukan (lihat status DEFERRED Fase 2 untuk watcher). Gate Fase 3 menilai logika merge/resolusi dan resume, bukan pembuatan state dari output Git.
- `write_collection_over` memakai direktori temp di sistem dan menyalin file layout; commit/push tetap manual lewat Share changes.

## Keputusan gate

**LULUS**. Build dan test hijau. Tag `team-phase-3` dibuat.
