# Status Team Collections

## Fase aktif

Fase U — Variable autocomplete (mulai 2026-12-01). Fase 0–4 LULUS.

## Tugas Fase 3

| Tugas | Judul | Status |
|---|---|---|
| 3-1 | `merge.rs` 3 arah per field + kasus modify/delete, add/add | DONE |
| 3-2 | Property test determinisme/idempotensi + resume merge | DONE |
| 3-3 | API resolusi konflik (ours/theirs/both/custom) | DONE |
| 3-4 | Conflict Resolver UI + tulis balik layout + resume | DONE |
| 3-5 | Amankan overwrite dari penghapusan file non-layout | DONE |

## Tugas Fase 4

| Tugas | Judul | Status |
|---|---|---|
| 4-1 | `perms.rs`: config, can(), protected paths, CODEOWNERS template | DONE |
| 4-2 | Validasi pra-commit di Share + UI read-only | DONE |
| 4-3 | Propose changes (branch + PR/compare URL) | DONE |
| 4-4 | UI Propose + Generate CODEOWNERS | DONE |
| 4-5 | Amankan penulisan CODEOWNERS | DONE |

## Tugas Fase 1

| Tugas | Judul | Status |
|---|---|---|
| 1-1 | `secrets`: tulis nilai secret ke store lokal, repo hanya nama | DONE |
| 1-2 | Keychain (crate `keyring`) + fallback file lokal | DONE |
| 1-3 | scanner token (JWT, Bearer, key panjang) | DONE |
| 1-4 | resolusi variabel di engine | DONE |
| 1-5 | form "Isi secret yang dibutuhkan" + hook UI | DONE |
| 1-6 | persist secret konversi, redaksi workspace, request-scoped secret | DONE |

## Selesai

- Fase 0: 6 tugas (0-1 … 0-6), gate lulus, commit `906ac21`, tag `team-phase-0`.
- Fase 1: 6 tugas (1-1 … 1-6), gate lulus, tag `team-phase-1`.
- Fase 2: 5 tugas (2-1 … 2-5), gate lulus dengan DEFERRED file watcher, tag `team-phase-2`.
- Fase 3: 5 tugas (3-1 … 3-5), gate lulus, tag `team-phase-3`.
- Fase 4: 5 tugas (4-1 … 4-5), gate lulus dengan catatan UX read-only, tag `team-phase-4`.

## Riwayat gate

| Fase | Status | Tag | Gate |
|---|---|---|---|
| 0 | LULUS (risiko secret dijadwalkan Fase 1) | `team-phase-0` | `docs/team/gates/phase-0.md` |
| 1 | LULUS | `team-phase-1` | `docs/team/gates/phase-1.md` |
| 2 | LULUS (DEFERRED: file watcher/banner) | `team-phase-2` | `docs/team/gates/phase-2.md` |
| 3 | LULUS | `team-phase-3` | `docs/team/gates/phase-3.md` |
| 4 | LULUS (catatan: editor read-only belum disabled) | `team-phase-4` | `docs/team/gates/phase-4.md` |

## Tugas Fase U

| Tugas | Judul | Status |
|---|---|---|
| U-1 | `variable_suggestions` berbasis kursor + kasus tepi | TODO |
| U-2 | Terima dengan Enter/Tab/klik, ganti variabel lama, pasang di editor lain | TODO |

## DEFERRED

- Fase 2 item 11: file watcher + banner "Request diperbarui. Muat ulang?". Alasan: dependency `notify`, penanda stale per tab, dan penggabungan path tab; tidak termasuk kriteria gate. Lihat D-013.

## Blocker

Tidak ada.

## Catatan lingkungan

- Repositori ini belum berupa repo Git saat orkestrasi dimulai. TL menginisialisasi repo lokal dengan branch `main` dan commit baseline `67e4945` agar commit dan tag per tugas bisa dilakukan. Tidak ada remote dan tidak ada push.
