# Implementation Plan: Team Collections (Git-native, tanpa server)

> **Eksekusi:** pengerjaan fase mengikuti [orchestration.md](orchestration.md) (Team Lead + Dev). Dokumen ini berisi spesifikasi teknis tiap fase.

## 1. Temuan dari codebase

| Temuan | Dampak ke desain |
|---|---|
| Collection saat ini **tertanam di `workspace.json`** (`CollectionEntry.collection`), dengan `source_path` opsional ([state.rs](file:///Users/erendt/Code/cottonapi/crates/desktop/src/state.rs#L108-L113)) | Team collection harus punya **sumber kebenaran di disk (folder repo)**. `workspace.json` hanya menyimpan pointer ke folder itu |
| Parser `.bru` ada, **writer `.bru` tidak ada** ([bru/src/lib.rs](file:///Users/erendt/Code/cottonapi/crates/bru/src/lib.rs)) | Memakai `.bru` berarti menulis serializer + round-trip test. Model `core` sudah `Serialize/Deserialize`, jadi **JSON native jauh lebih murah** |
| `Variable.secret: bool` sudah ada ([variable.rs](file:///Users/erendt/Code/cottonapi/crates/core/src/variable.rs)) | Penanda secret sudah tersedia, tinggal dipakai untuk memisahkan nilai ke penyimpanan lokal |
| `Request.seq`, `Folder.seq` sudah ada | Bisa dipakai untuk urutan stabil |
| Request tidak punya ID stabil, hanya `name` | Perlu `id` agar rename tidak terbaca sebagai hapus + tambah, dan agar merge per request akurat |
| `collection_merge.rs` sudah ada di desktop | Cek apakah bisa dipakai ulang sebagai dasar merge 3 arah |

## 2. Keputusan (default yang saya pilih, bisa diubah)

| Topik | Keputusan | Alasan |
|---|---|---|
| Format penyimpanan | **JSON native**, satu request = satu file `*.req.json`. Importer `.bru` tetap ada | Tidak perlu writer `.bru`. Diff bersih dengan key terurut |
| Git | **Memanggil binary `git`** lewat `std::process::Command` | Otomatis memakai SSH key dan credential helper user. Tidak menambah dependensi besar |
| PR | **`gh` CLI opsional.** Tanpa `gh`, tombol membuka URL compare GitHub di browser | Tanpa OAuth, tanpa server |
| Sync | **Fetch otomatis, pull dan share manual.** Auto-pull hanya kalau working copy bersih | Sesuai alur yang disetujui |
| Permission | Dua lapis: GitHub (penegakan nyata) + `cotton.team.json` (UX) | Sesuai diskusi |
| Merge | Fase 1: **resolver per field di app**. Merge driver Git: fase 5 | Hemat risiko di awal |

## 3. Struktur repo team

```
my-api/                         ← repo Git
  cotton.json                   ← {format_version, id, name}
  cotton.team.json              ← role, anggota, protected paths
  .gitignore                    ← otomatis: .cottonapi/
  .gitattributes
  environments/
    local.env.json              ← nilai non-secret; secret hanya nama variabel
    development.env.json
  auth/
    folder.json                 ← header/auth/variabel folder + seq
    login.req.json
  orders/
    folder.json
    create-order.req.json
.cottonapi/                     ← lokal, tidak di-commit
  secrets.local.json            ← cadangan jika Keychain tidak tersedia
  local-overrides.json
  drafts/                       ← autosave draft
```

Aturan serialisasi (kunci agar konflik jarang):
- Key JSON berurutan tetap, pretty-print, newline di akhir file.
- `Request.id` (ULID) disimpan di file. Nama file = slug nama, rename file tidak mengubah `id`.
- `seq` berjarak 10 (10, 20, 30...).
- List (headers, query, assertions) satu item per baris.

## 4. Crate baru: `cottonapi-team`

```
crates/team/src/
  lib.rs
  layout.rs        ← Collection <-> folder (read/write), slug, seq
  secrets.rs       ← pisah nilai secret, Keychain (crate keyring), scanner token
  perms.rs         ← cotton.team.json, can(user, action, path), globset
  git/
    runner.rs      ← wrapper `git`, parsing porcelain v2, error terjemahan
    status.rs      ← per-file status, ahead/behind
    sync.rs        ← fetch, pull --rebase, stash/undo, commit, push
    pr.rs          ← gh CLI atau URL compare
  merge.rs         ← merge 3 arah per field (base/ours/theirs)
  watch.rs         ← notify, debounce
```

Dependensi baru: `notify`, `keyring`, `globset`, `ulid` (atau `uuid`). Tidak ada dependensi jaringan baru.

## 5. Perubahan di crate yang ada

| Crate | Perubahan |
|---|---|
| `core` | Tambah `id` ke `Request` dan `Folder` (`#[serde(default)]`, kompatibel mundur). Tambah `format_version` |
| `desktop/state.rs` | `CollectionEntry` mendapat `team: Option<TeamBinding>` (path repo, remote, branch). State per request: `GitStatus` (Clean/Modified/New/Deleted/Conflict). State sync: ahead, behind, fetching, offline |
| `desktop/storage.rs` | Team collection **tidak** disimpan di `workspace.json`, hanya `TeamBinding` |
| `desktop/sidebar.rs` | Badge status per request, header collection dengan ahead/behind, gembok |
| `desktop/modals.rs` | Modal: Connect/Clone, Share changes, Conflict Resolver, Setup Git |
| `cli` | Perintah `cottonapi team status|pull|share` untuk CI dan terminal |

## 6. Fase dan milestone

### Fase 0: Fondasi (tidak terlihat user)
1. `core`: tambah `id`, `format_version`. Test kompatibilitas file lama.
2. `team/layout.rs`: tulis dan baca Collection ↔ folder. **Test round-trip**: collection → folder → collection harus identik, dan output deterministik.
3. Tombol **Convert to Team Collection**: ekspor ke folder, `git init`, binding.
- Selesai bila: round-trip lulus untuk semua fixture di tests importer.

### Fase 1: Lokal + env + secret
4. `secrets.rs`: variabel `secret: true` ditulis tanpa nilai ke file. Nilai ke Keychain. Form "Isi secret yang dibutuhkan".
5. Scanner pra-commit (JWT, `Bearer`, key panjang).
6. Resolusi variabel: local override → secret → env aktif → collection → folder → request. Sambungkan ke `engine/resolve.rs`.
- Selesai bila: clone di mesin kedua tidak membawa nilai secret, dan request tetap berjalan setelah form diisi.

### Fase 2: Git sync
7. `git/runner.rs` + `status.rs`: status per file, ahead/behind. Deteksi Git tidak terpasang atau belum login dengan pesan panduan.
8. Fetch berkala (default 2 menit) di thread latar. Badge pembaruan. Tidak mengubah file lokal.
9. **Get updates**: `git pull --rebase --autostash` dengan tag cadangan, plus **Undo last update**.
10. **Share changes**: commit + push. Kalau push ditolak, fetch + rebase otomatis lalu push ulang.
11. File watcher: refresh tab, banner "Request diperbarui. Muat ulang?". Tab dengan draft tidak ditimpa.
12. Mode offline: antrian push, indikator.
- Selesai bila: dua clone lokal (uji lewat remote bare di tmp) bisa saling tukar perubahan, termasuk skenario konflik.

### Fase 3: Konflik
13. `merge.rs`: merge 3 arah per field, list per item (id/nama), dengan output `Merged | Conflicts(Vec<FieldConflict>)`.
14. Conflict Resolver UI: pilih saya/mereka/keduanya/edit. Kasus modify/delete dan add/add.
15. Lanjutkan merge yang terputus saat app dibuka ulang.
- Selesai bila: semua skenario A–E dari diskusi punya test, ditambah property test determinisme.

### Fase 4: Permission
16. `perms.rs`: parse `cotton.team.json`, cek aksi per path.
17. UI: gembok, read-only, tombol Share → **Propose changes** (branch `<role>/<user>/<tanggal>` + PR).
18. Validasi sebelum commit, plus peringatan "ubah `cotton.team.json` hanya lewat admin".
19. Template `CODEOWNERS` dan panduan branch protection yang bisa dibuat dari app.
- Selesai bila: role `qa` tidak bisa mengedit `auth/**` dari UI, dan push langsung tetap ditolak GitHub (diuji manual).

### Fase 5 (opsional, belakangan)
- Merge driver Git untuk `*.req.json`.
- Presence LAN (mDNS) dan peringatan "sedang diedit".
- Kolaborasi P2P berbasis CRDT.

## 7. Strategi pengujian

| Lapisan | Cara |
|---|---|
| Layout | Round-trip, urutan deterministik, fixture lama |
| Git | Integrasi dengan repo bare di direktori tmp (tanpa jaringan). Skenario: fast-forward, konflik, offline, rejected push |
| Merge | Tabel kasus A–E, add/add, modify/delete, property test |
| Secret | Pastikan nilai secret tidak pernah muncul di file yang di-commit (test scan pada hasil tulis) |
| UI | Test logika state (tanpa render). Verifikasi manual dengan dua instance app |
| Keamanan | Test: path traversal pada nama file (`../`), nama request berbahaya, `git` argument injection (selalu pakai `--` dan tidak lewat shell) |

## 8. Risiko

| Risiko | Mitigasi |
|---|---|
| `git` argumen/URL berbahaya | Tanpa shell, argumen sebagai array, validasi URL remote |
| Slug nama bentrok atau karakter ilegal | Slug + sufiks `id` pendek saat bentrok |
| Data lama tanpa `id` | Generate saat convert, `serde(default)` |
| Pull merusak pekerjaan lokal | Autostash, tag cadangan, Undo, tidak ada `reset --hard` tanpa konfirmasi |
| Secret bocor | Keychain, scanner, `.gitignore` otomatis, test |
| `app.rs` dan `state.rs` sudah besar (1800 dan 2200 baris) | Semua logika baru masuk crate `team` dan view baru, bukan menambah file besar |

## 9. Hal yang masih perlu persetujuan

1. **JSON native** menggantikan `.bru` untuk team collection (rekomendasi saya). Setuju?
2. Interval fetch default 2 menit, bisa diatur?
3. Branch `main` dilindungi diasumsikan dilakukan admin di GitHub. App hanya memberi panduan dan template, tidak mengubah setelan repo.

## 10. Modul independen: Variable autocomplete (UX-1)

Tidak bergantung pada fitur Team, bisa dikerjakan kapan saja. Dasar: [autocomplete.rs](../../crates/desktop/src/autocomplete.rs).

### Kondisi sekarang
- Mengetik `{{` memunculkan popup. Tab, klik, panah, dan Esc sudah berfungsi.
- Dipakai di URL, Params, Headers, Auth, dan editor collection.

### Celah
| # | Masalah | Dampak |
|---|---|---|
| 1 | `variable_suggestions` memakai `text.rfind("{{")` pada seluruh teks, tanpa posisi kursor, dan pilihan menimpa `replace_range(start..)` | Edit di tengah teks tidak memunculkan popup, dan teks setelah kursor ikut hilang |
| 2 | Enter tidak menerima pilihan | Hanya Tab |
| 3 | Editor body, script, dan variables (`TextEdit::multiline` di `request_pane.rs`) tidak memakai autocomplete | Body JSON adalah tempat paling sering memakai `{{var}}` |
| 4 | `{{nama}}` yang sudah ada tidak bisa diganti lewat popup | |
| 5 | Variabel tidak terdefinisi tidak diberi tanda | Salah ketik baru ketahuan saat Send |

### Pekerjaan
1. **Berbasis kursor.** Cari `{{` terdekat sebelum kursor tanpa `}}` di antaranya. Ganti hanya rentang dari `{{` sampai kursor, ditambah sisa `}}` bila ada. Teks setelahnya utuh. Kursor diletakkan setelah `}}`.
2. **Penerimaan:** Tab dan Enter menerima, klik menerima, Esc menutup. Bila popup tertutup, Tab dan Enter berperilaku normal.
3. **Filter fuzzy:** `micro` cocok dengan `micro_interface`. Urutan: awalan, lalu substring.
4. **Isi item:** nama, nilai (secret disamarkan), dan sumber (Request, Folder, Collection, Env, Built-in).
5. **Ganti variabel yang ada:** kursor di dalam `{{nama}}` lalu `Ctrl+Space` membuka popup.
6. **Pasang di semua editor:** body JSON, form body, script, variables. Popup mengikuti posisi kursor pada editor multiline.
7. **Validasi visual:** `{{var}}` tidak ditemukan diberi warna peringatan dengan tooltip "Variabel tidak terdefinisi".
8. **Auto-close:** `{{` otomatis menambah `}}`. Backspace pada `{{}}` kosong menghapus ketiganya.

### Pengujian (fungsi murni `variable_suggestions`)
- Kursor di tengah teks, dan ada `}}` setelah kursor.
- Beberapa `{{` dalam satu string.
- Variabel disabled dan secret.
- Karakter multibyte (batas char).

### Selesai bila
- Mengetik `{{mic` lalu Tab atau Enter menghasilkan `{{micro_interface}}`, dan teks sesudahnya tidak berubah.
- Klik pada item memberi hasil yang sama di URL, Headers, Params, dan body.
