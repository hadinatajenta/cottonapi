# Gate Fase 2 — Git sync

Tanggal: 2026-12-01
Commit terakhir fase: `4671b3b` (2-5; perubahan kode 2-5 ikut di `19818b2`)
Tag: `team-phase-2`

## Hasil pemeriksaan wajib

| Butir | Hasil | Bukti |
|---|---|---|
| Test integrasi remote bare: fast-forward | LULUS | `fetch_then_pull_fast_forward`, `pull_when_up_to_date_reports_no_changes` |
| Push ditolak lalu rebase otomatis | LULUS | `push_rejected_then_rebases_and_pushes` (`retried == true`, remote memuat kedua file) |
| Offline | LULUS | `offline_push_keeps_local_commit`, `offline_commit_pushes_after_remote_recovers`, `empty_paths_push_pending_commits` |
| Undo update | LULUS | `undo_restores_previous_head`; `undo_last_update` hanya menerima `UndoConfirmation::UserConfirmed` |
| Semua pemanggilan `git` memakai array argumen tanpa shell | LULUS | `GitRunner` memakai `Command::new("git").args(...)`; `grep` tidak menemukan `sh -c`; `git` di test setup juga array |
| Pemakaian `--` untuk argumen path/ref | LULUS | `git add --`, `git diff --cached --quiet --`, `git fetch --all --prune --`; `reset --hard <tag>` tidak memakai path sehingga `--` tidak berlaku |
| Tidak ada `reset --hard` tanpa jalur konfirmasi | LULUS | Hanya di `undo_last_update`, parameter wajib `UndoConfirmation`; UI memakai window konfirmasi |
| Auto-pull tidak jalan saat working copy kotor | LULUS | `auto_pull_skips_dirty_worktree`; `auto_pull_if_clean` kembali `None` sebelum operasi Git lain |
| Fetch berkala 2 menit di latar, tanpa mengubah file | LULUS | `views/team_git.rs`: thread 30 detik, fetch due ≥120 detik, hanya `fetch` + `read_status` |
| Badge ahead/behind/offline dan menu Get updates/Share/Undo | LULUS | `badge_reports_*`, `guidance_maps_git_errors`; menu sidebar untuk team collection |
| Deteksi Git tidak terpasang / belum login dengan panduan | LULUS | `GitErrorKind::NotInstalled`/`Auth` dan `guidance` berisi langkah `gh auth login`/instal Git |
| `cargo test --workspace` | LULUS | 329 test lulus, 0 gagal |
| `cargo clippy --workspace --all-targets -- -D warnings` | LULUS | Bersih |
| Tanpa komentar / `unwrap()` non-test | LULUS | `grep` pada source baru hanya menemukan `expect` di test |
| `state.rs` / field baru di App | LULUS | `state.rs` tidak berubah; registry UI ada di modul `team_git`, `app.rs` hanya dua baris render |

## Yang ditunda

| Butir | Status | Alasan |
|---|---|---|
| File watcher + banner "Request diperbarui. Muat ulang?" (item 11) | DEFERRED | Memerlukan dependency `notify`, penanda stale per tab, dan penggabungan ulang path tab; tidak termasuk kriteria gate Fase 2 dan akan ditangani setelah Fase 4 bila waktu memungkinkan. Sebagai gantinya, Get updates memuat ulang collection dari disk dan badge menunjukkan perubahan remote. |
| Presence LAN | Tidak termasuk fase (Fase 5) | Di luar scope |

## Review keamanan

| Area | Temuan | Tindakan |
|---|---|---|
| Injeksi argumen Git | Semua argumen array; pesan commit diuji tidak diinterpretasi shell; path share divalidasi (relatif, tanpa `..`, tanpa awalan `-`) | Selesai |
| Path traversal | Share menolak path absolut dan `..`; reset memakai tag internal `cotton-backup-*` | Selesai |
| Secret saat share | File `.cottonapi/` di-ignore; writer sudah meredaksi nilai secret | Selesai |
| Remote URL | Belum ada input URL remote di UI; remote diatur lewat Git pengguna | Tidak berubah dari Fase 0 |
| Reset destruktif | Hanya lewat konfirmasi UI dan tipe `UndoConfirmation` | Selesai |

## Keputusan gate

**LULUS** dengan satu butir `DEFERRED` (file watcher/banner). Build dan test hijau. Tag `team-phase-2` dibuat.
