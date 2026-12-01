# Gate Fase U — Variable autocomplete

Tanggal: 2026-12-01
Commit terakhir fase: `1befabc`
Tag: `team-phase-U`

## Hasil pemeriksaan wajib

| Butir | Hasil | Bukti |
|---|---|---|
| Kursor di tengah teks | LULUS | `suggests_at_cursor_inside_open_braces`, `replaces_only_token_and_keeps_suffix` |
| `}}` setelah kursor | LULUS | `replaces_only_token_and_keeps_suffix` mengganti seluruh token dan mempertahankan `/path` |
| Multi `{{` | LULUS | `uses_nearest_open_braces` memakai `{{` terdekat sebelum kursor |
| Disabled/secret | LULUS | `filters_disabled_and_masks_secret`; secret detail `••••••` |
| Multibyte | LULUS | `handles_multibyte_text` (`é{{mic}}`, byte boundary benar) |
| Tab, Enter, klik menghasilkan teks sama | LULUS | Semua memakai `apply_variable_suggestion`; `apply_is_identical_for_all_accept_paths`; popup menerima Tab dan Enter, klik memakai jalur replace yang sama |
| Ganti variabel yang sudah tertutup (Ctrl/Cmd+Space) | LULUS | `manual_replaces_existing_variable` |
| Auto-close `{{` | LULUS | `auto_close_inserts_closing_braces`, `auto_close_ignores_existing_closing` |
| Autocomplete di body, GraphQL, script, variables | LULUS | `request_pane.rs`: Body::Raw, GraphQL query/variables, script; tabel variables memakai `ui_kit` Plain |
| `undefined_variables` | LULUS (logika) | `undefined_variables_reports_missing_names`; pewarnaan visual belum dipasang (DEFERRED) |
| `cargo test --workspace` | LULUS | 428 test lulus, 0 gagal |
| `cargo clippy --workspace --all-targets -- -D warnings` | LULUS | Bersih |
| Tanpa komentar / `unwrap()` non-test | LULUS | `grep` hanya menemukan `expect` di test |

## Yang ditunda

| Butir | Status | Alasan |
|---|---|---|
| Label sumber variabel (Request/Folder/Collection/Env/Built-in) | DEFERRED | `active_vars` saat ini berupa daftar datar tanpa metadata sumber; menambahkannya memerlukan perubahan `state.rs` yang dilarang aturan. Nilai dan nama sudah tampil; built-in berlabel di detail. |
| Pewarnaan visual variabel tidak terdefinisi | DEFERRED | Fungsi `undefined_variables` sudah ada dan teruji; layouter highlight belum memakai hasilnya. |
| Popup mengikuti posisi kursor eksak di multiline | DEFERRED | Popup masih memakai rect widget; tidak termasuk kriteria gate. |

## Review keamanan

| Area | Temuan | Tindakan |
|---|---|---|
| Path/secret | Detail secret tetap disamarkan; tidak ada nilai secret yang ditampilkan | Tidak ada temuan |
| Input user | Penggantian teks memakai indeks byte yang divalidasi boundary; query di-lowercase | Tidak ada temuan |
| Dependency | Tidak ada dependensi baru | Tidak ada temuan |

## Keputusan gate

**LULUS** dengan tiga butir UX `DEFERRED` yang tidak termasuk kriteria gate. Tag `team-phase-U` dibuat.
