# Gate Fase 4 — Permission

Tanggal: 2026-12-01
Commit terakhir fase: `bfc44bb`
Tag: `team-phase-4`

## Hasil pemeriksaan wajib

| Butir | Hasil | Bukti |
|---|---|---|
| `qa` tidak bisa mengedit `auth/**` (test `can()`) | LULUS | `qa_cannot_edit_protected_auth_path`; `validate_share_paths_rejects_protected_path` |
| Folder terlindungi read-only di UI | LULUS dengan catatan | Sidebar menampilkan gembok `LOCK_SIMPLE`, menyembunyikan New/New Folder/Rename/Delete, dan Share/Propose diblokir. Field di editor request belum dinonaktifkan; perubahan tetap tidak bisa dibagikan karena validasi pra-commit. Dicatat sebagai risiko UX |
| Validasi pra-commit menolak pelanggaran | LULUS | `team_git::submit_share` memanggil `validate_share_paths`/`validate_paths_for` sebelum `share_changes`/`propose_changes`; error mempertahankan form terbuka |
| Template CODEOWNERS dihasilkan benar | LULUS | `codeowners_template_uses_rule_owners_and_fallback`, `generate_codeowners_writes_template`, sanitasi owner newline |
| Role tanpa izin push menjadi Propose | LULUS | `share_mode_direct_for_developer`, `share_mode_propose_for_qa_unprotected_path`, `share_mode_propose_for_qa_protected` |
| Propose branch + PR/compare URL | LULUS | `propose_creates_remote_branch_and_restores_original`, `compare_url_from_https_and_ssh_remotes`, `create_pull_request` memakai `gh` atau fallback URL |
| Scanner token memblokir share | LULUS | `scan_share_paths_detects_bearer_token`; `submit_share` menolak findings |
| `cargo test --workspace` | LULUS | 416 test lulus, 0 gagal |
| `cargo clippy --workspace --all-targets -- -D warnings` | LULUS | Bersih |
| Tanpa komentar / `unwrap()` non-test | LULUS | `grep` hanya menemukan `expect` di modul test |
| `state.rs` / `app.rs` tidak berubah untuk fitur 4 | LULUS | `state.rs` tidak ada diff; `app.rs` tidak berubah sejak Fase 3 |

## Review keamanan

| Area | Temuan | Tindakan |
|---|---|---|
| Symlink CODEOWNERS | `.github` atau `CODEOWNERS` symlink bisa menulis ke luar repo; ditolak dan diuji | Selesai (4-5) |
| Injeksi baris CODEOWNERS | Owner dengan newline bisa menyuntik pattern; owner disanitasi whitelist karakter | Selesai (4-5) |
| Fail-closed config | Config hilang/rusak → default `qa` + `auth/**` terlindungi | Selesai |
| Injeksi argumen Git/gh | Branch/owner/path divalidasi; `gh` dipanggil dengan array argumen tanpa shell | Selesai |
| Token bocor saat share | Scanner memindai isi file yang akan di-commit; findings memblokir share | Selesai |
| Branch proposal | Date divalidasi, komponen disanitasi, nama bentrok diberi sufiks, branch asal dipulihkan | Selesai |

## Catatan

- Field editor request untuk folder read-only masih bisa diketik (belum disabled); gate menerima karena tidak ada jalur untuk membagikannya. Perbaikan UX dicatat di `FINAL_REPORT.md`.
- `viewer` preset memiliki `Propose`, sehingga viewer dapat mengusulkan perubahan tetapi tidak push langsung.
- `create_pull_request` tidak diuji otomatis karena memanggil `gh`; fallback URL compare diuji murni.

## Keputusan gate

**LULUS** dengan catatan UX editor read-only. Build dan test hijau. Tag `team-phase-4` dibuat.
