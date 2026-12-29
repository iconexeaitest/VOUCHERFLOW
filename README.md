# VoucherFlow

An auditor's posting and reconciliation desk for TallyPrime and Zoho Books. Rust, one Windows .exe, data on the PC.

| Where | What |
|---|---|
| `prototype/` | Source, tests, installer script. See `prototype/README.md` to run and build. |
| `installer/` | Windows x64 builds for testing, one folder per version, with checksums. Start at `installer/README.md`. |
| `docs/VoucherFlow_Guide.html` | Visual guide: workflow, mechanisms, help topics, build status. |
| `docs/07_Build_Status.md` | Status at version 0.5.0 beta 1.5 against the v1.0 plan. |
| `docs/09_Development_Handoff.md` | Handoff note: versions, layout, commands, open items, standing rules. |
| `docs/10_Components_Rust_and_Python.md` | What each Rust module and each Python file does; what ships. |
| `docs/study/` | Codebase study library: Rust, HTML/JS and Python, every code part verbatim with flow and line-by-line explanation. Start at `00_Index_and_study_plan.md`. |
| `docs/12_Plan_Beta_1_5.md` | Plan for Beta 1.5: automatic worker chains C1–C9. |
| `docs/13_Beta_1_5_Orchestrator.md` | Beta 1.5: orchestrator and agents, self-learning, GSTIN names, DPDP erasure. |
| `docs/11_Positioning.md` | How VoucherFlow differs from other Tally automation tools. |
| `docs/08_Tally_Proof_Kit.md` | Steps to prove the voucher XML in a real TallyPrime company. |

**Scope.** VoucherFlow is accounting middleware: it prepares, checks and posts entries, and a person decides before anything reaches the books. It does not post by itself, settle bills against invoices, post reverse-charge vouchers, or file returns. Help topic H1 "What VoucherFlow does, and does not do" lists the details.

MIT licence: see `LICENSE`.
