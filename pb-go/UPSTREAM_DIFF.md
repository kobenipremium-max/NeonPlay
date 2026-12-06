# Upstream Sync & Audit (`point-blank-webport` vs `PBLabs`)

Checked on 2026-11-28 against:
- Upstream: `E:\Private Server\PB\upstream-webport` (`LeandroDettmer/point-blank-webport`, HEAD `10b898c`)
- Extractor: `E:\Private Server\PB\pb-extract-tools` (`LeandroDettmer/pb-extract-tools-public`, HEAD `main`)
- Local fork: `E:\Private Server\PB\PBLabs` (`fitri-hy/PBLabs`, base `4b26183`, dirty checkout with 37 custom files)

## Key Findings

1. **Match Core & Static Data Parity**:
   - `src/host/matchCore.ts` (`DF2BF08A329D`), `src/host/data/matchData.json` (`8C42229358A8`), `server/runtime/Data/Match/ItemStatistics.xml` (`63AF4ABCEFBB`), `MapStructure.xml` (`871D632B8486`), and `CharaHealth.xml` (`009DBC8D6AFE`) are **100% identical** between upstream `10b898c` and local `PBLabs`.
2. **Upstream Commits Not Yet in `PBLabs`**:
   - `56592c2`: `lobby: showroom plays UI_IdleA when the weapon has no UI_Idle_Stand` in `src/lobby/screensCross/showroom.ts` (note: local `showroom.ts` also adds `createContactShadow`). Worth cherry-picking manually into `PBLabs` later without touching local contact shadow edits.
   - `70f4313`: `titleData` regenerated comment only.
   - `2b1dcad`, `37478d9`, `6e27707`, `0cd7c0b`, `10b898c`: docs, README, CHANGELOG, `CLAUDE.md`, `Match` XMLs.
3. **Extractor Readiness (`pb-extract-tools`)**:
   - Cloned cleanly to `E:\Private Server\PB\pb-extract-tools` (requires Node >= 22.7; local Node is `v24.13.0`).
   - No local original Point Blank client (`PBKaybo` / `PBCross`) folder was found on local drives (`C:\Games`, `D:\Games`, `E:\Games`), while DevServer `10.0.0.10` already hosts the verified 22-part v0.0.3 extracted asset bundle per `SHARED.md`.
