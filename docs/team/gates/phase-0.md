# Gate Fase 0 — Fondasi

Tanggal: 2026-12-01
Commit terakhir fase: `906ac21`
Tag: `team-phase-0`

## Hasil pemeriksaan wajib

| Butir | Hasil | Bukti |
|---|---|---|
| Round-trip collection → folder → collection identik untuk semua fixture importer | LULUS | `crates/team/tests/layout_roundtrip.rs`: `bruno_collection_round_trips`, `bruno_single_request_round_trips`, `postman_collection_round_trips`, `postman_environment_round_trips`, `har_collection_round_trips`, `curl_request_round_trips`; semuanya `assert_eq!(read, collection)` |
| Output deterministik (tulis dua kali, bandingkan byte) | LULUS | `write_is_deterministic`, `write_read_write_is_byte_identical`; perbandingan seluruh path relatif + isi file |
| File lama tanpa `id` tetap terbaca | LULUS | `legacy_request_without_id_deserializes`, `legacy_collection_without_format_version_defaults_to_one`, `legacy_layout_without_ids_reads` |
| Nama file dengan `../` dan karakter ilegal ditolak/disanitasi | LULUS | `slugify_sanitizes_path_traversal`, `slugify_handles_empty_and_symbols`, `slugify_collapses_and_truncates`, `is_safe_slug_rejects_unsafe_values`; `write_keeps_names_inside_target`; `hostile_names_stay_inside_target` |
| Test path traversal ada | LULUS | Test di atas memeriksa komponen `..` dan canonical path tetap di dalam target |
| `cargo test --workspace` | LULUS | 244 test lulus, 0 gagal |
| `cargo clippy --workspace --all-targets -- -D warnings` | LULUS | Bersih |
| Tanpa komentar kode / `unwrap()` non-test di kode baru | LULUS | `grep` pada `crates/team/src` dan `views/team_convert.rs` hanya menemukan `expect` di dalam `#[cfg(test)]` |
| `app.rs`/`state.rs` tidak membesar untuk logika fitur | LULUS | `state.rs` tidak berubah; `app.rs` +19 baris wiring (match arm dan satu cabang refresh) |

## Review keamanan

| Area | Temuan | Tindakan |
|---|---|---|
| Path traversal | Semua komponen path berasal dari `slugify`; slug hanya `[a-z0-9-]`, tanpa separator; target menolak symlink dan direktori non-kosong; pembaca menolak symlink pada manifest, `folder.json`, request, dan environment | Tidak ada temuan terbuka |
| Injeksi argumen `git` | `git init -b main` dijalankan lewat `Command` tanpa shell, argumen tetap, dan `current_dir(target)`; tidak ada input user yang menjadi argumen | Tidak ada temuan terbuka |
| Kebocoran secret | Layout Fase 0 masih menulis nilai variabel `secret: true` ke file repo. Fase 1 mengganti ini dengan pemisahan nilai ke Keychain dan hanya nama variabel di repo | Risiko diterima untuk milestone internal; tidak boleh dirilis sebelum Fase 1. Dicatat di `FINAL_REPORT.md` |
| URL remote | Fase 0 tidak menerima URL remote; validasi URL masuk Fase 2 | Tidak berlaku |
| Data nyata di fixture | Semua token/password di test memakai string dummy | Tidak ada temuan |

## Catatan

- Fase 0 tidak menambahkan `.cottonapi/` ke folder hasil konversi; direktori itu baru dipakai Fase 1 (secret dan draft) dan sudah dilindungi `.gitignore`.
- Konversi memakai `source_path` + `source_kind = "team"` sebagai binding; `TeamBinding` remote/branch ditunda ke Fase 2 (D-008).
- Kegagalan `git init` tidak membatalkan konversi dan dilaporkan ke UI (D-009).

## Keputusan gate

**LULUS** dengan satu risiko terjadwal: nilai secret baru dipisahkan pada Fase 1. Build dan test hijau. Tag `team-phase-0` dibuat.
