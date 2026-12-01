# Gate Fase 1 — Lokal + env + secret

Tanggal: 2026-12-01
Commit terakhir fase: `1-6` (commit gate menyusul)
Tag: `team-phase-1`

## Hasil pemeriksaan wajib

| Butir | Hasil | Bukti |
|---|---|---|
| Tidak ada nilai secret di file yang ditulis | LULUS | `write_collection_never_writes_secret_values` memindai seluruh file hasil tulis; `save_workspace_redacts_team_collection_secrets` memastikan `workspace.json` bersih |
| Resolusi variabel mengikuti urutan | LULUS | `resolve_secret_wins_over_file_values_with_same_name` (secret > request), `resolve_local_override_wins_over_secret_and_adds_missing_name` (local > secret), `request_variables_override_context_variables` (request > context). Urutan efektif: local > secret > request > folder > collection > environment (D-010) |
| Request berjalan setelah secret diisi | LULUS | `store_then_clear_then_resolve_restores_values` (simpan → kosongkan → resolve mengembalikan nilai); wiring `request_and_context_for_tab` dipakai `send_active_request` dan `collection_for_run` dipakai collection runner |
| Clone di mesin kedua tidak membawa nilai secret | LULUS | File repo hanya berisi nama variabel + nilai kosong (`write_collection_round_trip_with_secret_names`); nilai hanya di store lokal/Keychain |
| Scanner token mendeteksi JWT dan `Bearer` | LULUS | `detects_jwt_token`, `detects_bearer_token`, `detects_long_key`, `scan_collection_skips_secret_values` |
| Local override menang dan bisa menambah variabel | LULUS | `resolve_local_override_wins_over_secret_and_adds_missing_name` |
| Secret request-scoped tetap terpakai saat kirim dari tab | LULUS | `merged_request_keeps_tab_edits_and_uses_resolved_variables`; `request_and_context_for_tab` menggabungkan variabel hasil resolusi dengan field tab |
| `cargo test --workspace` | LULUS | 289 test lulus, 0 gagal |
| `cargo clippy --workspace --all-targets -- -D warnings` | LULUS | Bersih |
| Tanpa komentar kode / `unwrap()` non-test | LULUS | `grep` pada `crates/team/src`, `team_secrets.rs`, `team_convert.rs` hanya menemukan `expect` di modul test |
| `state.rs` tidak berubah | LULUS | Tidak ada diff pada `crates/desktop/src/state.rs` |

## Review keamanan

| Area | Temuan | Tindakan |
|---|---|---|
| Kebocoran secret ke repo | Nilai secret diredaksi saat tulis; test memindai byte seluruh file | Selesai |
| Kebocoran secret ke workspace | `save_workspace` meredaksi entry team pada clone; konversi mengosongkan memori setelah store sukses | Selesai |
| Kebocoran secret ke log/toast/UI | Tidak ada toast yang memuat nilai; form memakai field password; scanner hanya menampilkan preview 4…4 | Selesai |
| Penyimpanan lokal | File fallback dan local overrides memakai izin 0600 di Unix dan penulisan atomik `tmp` + `rename` | Selesai |
| Keychain tidak tersedia | `LayeredStore` jatuh ke file fallback; kegagalan keychain tidak menggagalkan konversi | Selesai |
| Path traversal | Ditangani Fase 0, tidak berubah | Selesai |
| Injeksi argumen `git` | `git init` tetap tanpa shell, argumen tetap | Selesai |
| URL remote | Belum ada di Fase 1 | Fase 2 |

## Catatan

- Urutan literal di plan dibalik untuk `request` vs `collection/folder`; keputusan D-010 menjelaskan alasan kompatibilitas.
- `collect_secret_entries` hanya mengembalikan secret bernilai; `collect_secret_requirements` mengembalikan semua secret enabled untuk form dan resolver.
- Scanner belum dipanggil otomatis karena commit/push baru ada di Fase 2; API sudah siap dipakai share flow.

## Keputusan gate

**LULUS**. Build dan test hijau. Tag `team-phase-1` dibuat.
