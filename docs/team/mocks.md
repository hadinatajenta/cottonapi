# Mockups: Team Collections

Wireframe ASCII. Gaya visual mengikuti CottonData yang sudah ada. Istilah Git disembunyikan: **Get updates**, **Share changes**.

## 1. Sidebar: Team collection dengan status

```
┌───────────────────────────────┐
│ Collections        [+] [⤓]    │
│ 🔍 Search                     │
├───────────────────────────────┤
│ ▾ 👥 my-api        ↓3  ↑1     │  ← ↓3 = 3 pembaruan, ↑1 = 1 belum dibagikan
│    main · Developer           │
│   ▾ auth 🔒                   │  ← 🔒 folder terlindungi
│      POST  login        ●     │  ● = diubah lokal
│      POST  refresh            │
│   ▾ orders                    │
│      POST  create-order ●     │
│      GET   list-orders  ⟳     │  ⟳ = diperbarui di remote
│      GET   get-order    +     │  + = baru lokal
│ ▸ 📁 scratch (lokal)          │
├───────────────────────────────┤
│ ⟳ Synced 10:32  [Get updates] │
└───────────────────────────────┘
```

Legenda: `●` modified, `+` baru, `−` dihapus, `⟳` ada update remote, `⚠` konflik, `🔒` read-only untuk role Anda.

## 2. Header collection dan panel Changes

```
┌──────────────────────────────────────────────────────────────┐
│ 👥 my-api    github.com/acme/my-api   branch: main ▾         │
│ [↓ Get updates (3)]  [↑ Share changes (2)]   ⋯               │
├──────────────────────────────────────────────────────────────┤
│ Changes (2)                                                  │
│  ● orders/create-order     Modified   [Diff] [Discard]       │
│  + orders/get-order        New        [Diff] [Discard]       │
│                                                              │
│ Updates from team (3)                                        │
│  ⟳ orders/list-orders   Budi · 2 menit lalu                  │
│  ⟳ auth/refresh         Sari · 1 jam lalu                    │
│  + qa/smoke-login       Sari · 1 jam lalu                    │
└──────────────────────────────────────────────────────────────┘
```

## 3. Banner di tab request saat berubah di remote

```
┌──────────────────────────────────────────────────────────────┐
│ ⓘ Budi mengubah request ini 2 menit lalu.                    │
│   [Muat ulang]  [Bandingkan]  [Abaikan]                      │
├──────────────────────────────────────────────────────────────┤
│ POST  {{base_url}}/orders                          [ Send ]  │
```

Bila tab punya draft belum disimpan: tombolnya **Bandingkan** dan **Pertahankan milik saya** (tidak pernah menimpa otomatis).

## 4. Modal: Share changes

```
┌──────────────── Share changes ───────────────┐
│ Pesan singkat                                │
│ ┌──────────────────────────────────────────┐ │
│ │ Update create-order: tambah header trace │ │
│ └──────────────────────────────────────────┘ │
│                                              │
│ File yang dibagikan (2)                      │
│  ☑ orders/create-order     Modified          │
│  ☑ orders/get-order        New               │
│                                              │
│ ⚠ Terdeteksi kemungkinan token di            │
│   orders/create-order, header Authorization  │
│   [Lihat]  [Jadikan secret]                  │
│                                              │
│ Tujuan:  (•) Langsung ke main                │
│          ( ) Ajukan sebagai Pull Request     │
│                                              │
│              [Batal]   [Share changes]       │
└──────────────────────────────────────────────┘
```

Untuk role tanpa izin push langsung, opsi pertama dinonaktifkan dan tombol berubah menjadi **Propose changes**.

## 5. Conflict Resolver

```
┌──────────────────── Selesaikan konflik ─────────────────────────┐
│ POST create-order        1 dari 2 konflik       [Batalkan merge]│
├──────────────┬─────────────────────┬───────────────────────────┤
│ Field        │ Milik Anda (Sari)   │ Milik Budi                │
├──────────────┼─────────────────────┼───────────────────────────┤
│ URL          │ {{base}}/orders/new │ {{base}}/v2/orders        │
│              │ (•) Saya            │ ( ) Budi     ( ) Edit     │
├──────────────┼─────────────────────┼───────────────────────────┤
│ Assertions   │ + status eq 201     │ + status eq 200           │
│              │ ( ) Saya  ( ) Budi  │ (•) Keduanya              │
├──────────────┼─────────────────────┴───────────────────────────┤
│ Headers      │ Digabung otomatis: +X-Trace (Budi), +X-Env (Anda)│
│ Body         │ Digabung otomatis: ambil versi Budi              │
├──────────────┴──────────────────────────────────────────────────┤
│ Hasil akhir:  POST {{base}}/orders/new   [Lihat hasil]          │
│                                  [Sebelumnya]  [Selesai & lanjut]│
└─────────────────────────────────────────────────────────────────┘
```

Kasus modify/delete:

```
┌──────────────────────────────────────────────┐
│ Budi menghapus "orders/get-order",           │
│ tetapi Anda mengubahnya.                     │
│ ( ) Hapus request                            │
│ (•) Pertahankan versi saya                   │
│                          [Terapkan]          │
└──────────────────────────────────────────────┘
```

## 6. Form secret untuk anggota baru

```
┌──────────── Isi secret yang dibutuhkan (3) ───────────┐
│ Disimpan di Keychain Anda, tidak dibagikan ke tim.    │
│                                                       │
│ development                                           │
│   api_token       [••••••••••••••        ] 👁          │
│   db_password     [                      ]            │
│ local                                                 │
│   api_token       [                      ]            │
│                                                       │
│                      [Nanti]   [Simpan]               │
└───────────────────────────────────────────────────────┘
```

## 7. Mode read-only (role QA, folder `auth/`)

```
┌──────────────────────────────────────────────────────────────┐
│ 🔒 Folder ini hanya bisa diubah Developer.                   │
│    Ajukan perubahan lewat Pull Request.  [Ajukan perubahan]  │
├──────────────────────────────────────────────────────────────┤
│ POST  {{base_url}}/auth/login   (read-only)       [ Send ]   │
│ Body, Headers, dan Auth tidak dapat diubah.                  │
```

## 8. Panduan setup (Git belum siap)

```
┌────────────── Siapkan kolaborasi tim ──────────────┐
│ ✓ Git terpasang           (2.45)                   │
│ ✗ Belum login ke GitHub                            │
│     Jalankan:  gh auth login   [Salin]  [Cek lagi] │
│ ✗ Nama dan email Git belum diisi                   │
│     Nama [Sari           ]  Email [sari@corp.com  ]│
│ ○ gh CLI (opsional, untuk membuat PR otomatis)     │
│                                                    │
│                              [Selesai]             │
└────────────────────────────────────────────────────┘
```

## 9. Indikator status sinkron (footer)

| Keadaan | Tampilan |
|---|---|
| Terbaru | `⟳ Synced 10:32` |
| Ada update | `↓ 3 pembaruan  [Get updates]` |
| Ada perubahan lokal | `↑ 2 belum dibagikan  [Share changes]` |
| Offline | `⊘ Offline · 2 perubahan belum dikirim` |
| Konflik | `⚠ 2 konflik  [Selesaikan]` |
| Setelah pull | Toast `3 request diperbarui  [Undo]` |

## 10. Alur Connect/Clone

```
┌─────────────── Tambah Team Collection ──────────────┐
│ ( ) Clone dari URL      git@github.com:acme/my-api  │
│                         Lokasi: ~/CottonAPI/teams/  │
│ (•) Ubah collection yang ada menjadi team           │
│       Collection: [ my-api ▾ ]                      │
│       Remote:     [ https://github.com/acme/my-api ]│
│                                                     │
│                          [Batal]   [Lanjut]         │
└─────────────────────────────────────────────────────┘
```
