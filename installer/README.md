# VoucherFlow installers

Windows x64 builds for testing. Each version has its own folder. The newest is first.

## 0.5.0 beta 1.6 (30-12-2026)

This is beta 1.5 plus two ways to get party names for GSTR-1 GSTINs:

- **GSTIN from your Tally ledgers.** A party ledger that already carries the GSTIN gives its exact name, so no second ledger is made.
- **Look up and paste (S1).** VoucherFlow opens the Tally Solutions GSTIN search, or the portal's Search Taxpayer page, in your browser. You paste the result back into VoucherFlow.

The install notes, the checks and the test checklist are the same as for beta 1.5 below. Also test the two new options: in S1, see the GSTIN names section.

| File | Size | Use |
|---|---|---|
| [`VoucherFlow-0.5.0-beta.1.6-setup.exe`](0.5.0-beta.1.6/VoucherFlow-0.5.0-beta.1.6-setup.exe) | 18 MB | Per-user installer. It does not need admin rights. |
| [`VoucherFlow-0.5.0-beta.1.6-win64.zip`](0.5.0-beta.1.6/VoucherFlow-0.5.0-beta.1.6-win64.zip) | 20 MB | Portable: unzip, then run `VoucherFlow.exe`. |
| [`SHA256SUMS.txt`](0.5.0-beta.1.6/SHA256SUMS.txt) | — | Checksums |

It was built from branch `voucherflow_01-01-2027`, on top of commit `b550bf2`.

## 0.5.0 beta 1.5 (18-12-2026)

| File | Size | Use |
|---|---|---|
| [`VoucherFlow-0.5.0-beta.1.5-setup.exe`](0.5.0-beta.1.5/VoucherFlow-0.5.0-beta.1.5-setup.exe) | 18 MB | Per-user installer. It does not need admin rights. |
| [`VoucherFlow-0.5.0-beta.1.5-win64.zip`](0.5.0-beta.1.5/VoucherFlow-0.5.0-beta.1.5-win64.zip) | 20 MB | Portable: unzip, then run `VoucherFlow.exe`. The data folder is next to the exe. |
| [`SHA256SUMS.txt`](0.5.0-beta.1.5/SHA256SUMS.txt) | — | Checksums. Use them to confirm that the download is complete. |

Built from branch `claude/stoic-sagan-4bo00z`, commit `4967f48`. The commits made after `4967f48` up to this folder changed only the docs.

### Before you install

- **Windows 10 or 11, x64.** VoucherFlow uses WebView2, which Windows 10 and 11 already have.
- **Unsigned build.** Windows SmartScreen shows a warning the first time you run it. Click **More info**, then **Run anyway**. Code signing needs the firm's certificate.
- **Check the download.** In PowerShell: `Get-FileHash .\VoucherFlow-0.5.0-beta.1.5-setup.exe -Algorithm SHA256`. Compare the result with `SHA256SUMS.txt`.
- **Keep the recovery key.** After the first start, open S5, click **Show recovery key**, and write the key down. Without it, nobody can open the workspaces if Windows is installed again.

### What to test

Use [`docs/14_Beta_1_5_Test_Checklist.xlsx`](../docs/14_Beta_1_5_Test_Checklist.xlsx). It has 69 tests, the expected outcomes, and columns for your feedback. The changes in this beta are described in [`docs/13_Beta_1_5_Orchestrator.md`](../docs/13_Beta_1_5_Orchestrator.md). The user guide is [`docs/VoucherFlow_Guide.html`](../docs/VoucherFlow_Guide.html).

### Not proved yet

- First run on Windows: these files were built and tested on Linux.
- The GSTIN searches (public and signed-in) were tested only against stand-ins.
- Posting to a real TallyPrime company: see [`docs/08_Tally_Proof_Kit.md`](../docs/08_Tally_Proof_Kit.md).

## Build it yourself

See `docs/09_Development_Handoff.md` §4. The commands run from `prototype/`: `cargo build --release --target x86_64-pc-windows-gnu`, then `makensis` in `installer/`.

## Licence

MIT. See [`LICENSE`](../LICENSE). Third-party components are listed in `prototype/THIRD_PARTY_NOTICES.md`, and every component version is in the bill of materials (`sbom.cdx.json`) inside the zip.
