# 13 · Beta 1.5: orchestrator, agents, GSTIN names, erasure

Status date: 18-12-2026. Branch `claude/stoic-sagan-4bo00z`. This note covers what Beta 1.5 added on top of 0.5.0 beta 1. The plan is in [doc 12](12_Plan_Beta_1_5.md).

## 1. Answer first

| Item | What it does | Where |
|---|---|---|
| Orchestrator and agents | Runs chain C1 (bank classification). Nine agents run in a fixed order, cheapest first, and the chain ends at a person gate. | `src/chain.rs`, screen L6, **Run chain** in B1 |
| Self-learning | Each agent has a trust score, learned from what people keep or change. Decisions made for every client feed a firm-wide pattern store that stays on this PC. | `chain.rs::trust`, `firm.rs` (`gseen`) |
| Audit agent | Stops a ledger or party from being created twice. It matches other spellings of a name, and GSTINs, to ledgers already in the books. | `chain.rs::audit_names`, `ledger_alias` table |
| Lookup agent | Finds party names for GSTR-1 GSTINs, cheapest source first. The portal step is either the public search (you type the captcha) or a search inside the signed-in portal session. | `src/gstin.rs`, S1 |
| Batch confirmation | **Confirm suggestions** in B1 now covers AI, Similar and Firm rows, either the rows you select or all open ones. | B1 |
| Status dots | Green: done. Orange: pending or in progress. Red: failed, or cannot go (Suspense). | Every list with a status column, plus L6 and S1 |
| DPDP erasure | Erases a client from this PC, after you confirm retention and type the client's name. It ends with an erasure certificate. | `src/erase.rs`, C1 |
| Scope statement | Help topic "What VoucherFlow does, and does not do". | H1 |

## 2. Orchestrator

The orchestrator is plain Rust code, not an AI model. Three reasons:

- The same data gives the same result.
- Steps cost nothing.
- Every step is recorded: one `chain_run` row per run and one `chain.run` entry in the audit trail (R9).

Agents never call one another. Each agent writes votes to `chain_vote` (row, agent, ledger, confidence, basis), and the Evaluator reads them. This is a blackboard design: the shared table is both the coordination channel and the evidence trail.

| # | Agent | Job | Writes |
|---|---|---|---|
| 1 | Memory | Client rules, then memory, global rules and the library (existing `classify::resolve`). Leaves alone rows the AI agent already answered, so they are not paid for twice. | `bank` |
| 2 | Audit | Matches row names to ledgers already in the books (never to a name two books ledgers share). Names GSTINs from the firm table. Counts repeat rows, repeat documents and inactive GSTINs. Clears the previous run's disagreement notes. | `bank`, `doc`, `ledger_alias` |
| 3 | Similarity | Finds the nearest row a person or a rule classified, with 60% or more of words shared. | vote |
| 4 | Firm | Uses what other clients' people decided for this counterparty key and side. Needs 2 or more other clients agreeing, at 75% or more. | vote |
| 5 | Library | Matches chart library keywords; payment-channel words such as NEFT or UPI never count. The weakest voter: it can add weight to an answer but cannot start a disagreement. | vote (0.5) |
| 6 | Evaluator | Scores each answer: score = 1 − Π(1 − trust × confidence). Two agents that agree score higher than either one alone. A row is set only at 0.55 or more, and only when no agent disagrees. When agents disagree, it writes "Agents disagree: …" to the row's flags for a person. | `bank` |
| 7 | AI | Takes only rows still in Suspense after the Evaluator, leaving out disagreements (a person decides those). Text is masked, and the batch and daily caps apply. When a cap is reached, the chain stops and says so; the Gate still runs and counts what waits. It joins on its own once AI is set up in S4. | `bank`, `ai_log` |
| 8 | Learner | Mines proposals for L2. Shares this client's person-made decisions with the firm store. Patterns that 3 or more clients agree on become global rules, switched off (L5). | `proposal`, firm store |
| 9 | Gate | Counts what waits for a person. Posts nothing. | — |

**Person gate.** A row set by the chain (basis `Similar …`, `Firm …` or `AI …`) cannot be posted until a person confirms it (`chain::needs_confirm`). A disagreement is never applied by default.

**Switch.** Each client has its own switch per chain (`chain_c1`), off by default. When it is on, a bank import runs C1. **Run now** in L6 and **Run chain** in B1 work either way.

## 3. Self-learning, kept inside the tool

- **Agent trust:** the share of an agent's answers that people kept, starting from an 80% prior worth four decisions. It is read from the `correction` table, which already records the basis a person overrode or confirmed.
- **Cross-client patterns** (`gseen` in `firm.vfdb`):
  - Each client contributes counterparty key → ledger pairs where a person chose the same ledger at least twice, with 80% agreement.
  - Party ledgers (names in the client's documents) are left out, so no client's customer or vendor list is shared.
  - A client is held as a hash tag, never by name.
  - The store is encrypted and stays on the PC.
  - Learning across clients can be switched off per client (L6).
- **Eval gate:** a pattern acts on another client only as a vote that a person confirms. A global rule made from patterns starts switched off.

## 4. GSTIN names (Lookup agent)

GSTR-1 JSON gives the buyer's GSTIN but not the name. The Lookup agent tries these sources in order:

1. **Offline check:** check digit, state code, and the PAN with its holder type.
2. **Firm name table** (`gname`): each GSTIN is fetched once and reused for every client. GSTR-1 imports read it directly.
3. **The client's own records:** another document with the same GSTIN and a name.
4. **The portal:**
   - **Public Search Taxpayer, no login.** It has its own office switch in S1, OFF by default, and needs no written-permission reference. VoucherFlow fetches the captcha image and shows it; you type it; VoucherFlow sends it once. VoucherFlow never reads or solves a captcha. The URLs can be changed in `gstin_search.json` in the data folder.
   - **Inside the automated portal session.** When the client's route is the automated session, tick "Also search the names". After sign-in, the page's own fetch searches each GSTIN with no captcha. Results go to `gstin_names_*.json` in the portal inbox, and **Read names from the session** (or **Import downloaded files**) stores them.

Names go into the books as the legal name, or as the trade name if you chose that in S1. A GSTIN that is cancelled or suspended shows a red dot, because input tax credit on it is at risk.

**Not yet proved live:** the public search and the signed-in search URLs and their answer fields. They were tested only against stand-ins. If the portal differs, edit `gstin_search.json`.

### 4a. Added 30-12-2026: GSTIN from the books, and the paste helper

- **Ledgers in the books come first.** The Tally ledger list (S2 fetch, or a masters XML imported in C3) now carries each ledger's GSTIN. VoucherFlow reads it from `PARTYGSTIN`, `GSTREGISTRATIONNUMBER` or `LEDGSTREGDETAILS.LIST/GSTIN`, and keeps only GSTINs with a good check digit. When a GSTR-1 GSTIN matches a ledger, the document takes that ledger's exact name, so no second ledger is created. The Audit agent uses the same match. A GSTIN held by two ledgers is left out, because VoucherFlow cannot tell which one is meant.
- **Look up and paste (manual).** Each GSTIN still without a name has a **Look up and paste…** button in S1:
  1. VoucherFlow copies the GSTIN.
  2. It opens a search page in the PC's own browser: the Tally Solutions GSTIN search, or the portal's public Search Taxpayer page.
  3. The operator searches there, copies the result, and pastes it back.
  4. VoucherFlow reads the legal name, trade name, status, constitution and dates. If the paste shows a different GSTIN, it is refused.
  5. The name goes into the firm name table with its source, for example "pasted from Tally Solutions GSTIN search".
- **What VoucherFlow does not do.** It never visits or automates the third-party page. The page's own terms apply to the person who uses it. Automated lookups on such a page would need its owner's permission. They would sit behind a switch with a permission reference, the same as the portal session.
- **Settings.** The page addresses are set in `gstin_search.json` (`tally_lookup_url`, `public_page_url`). `/api/open_url` opens only those addresses.

## 5. DPDP erasure

**Legal basis:** DPDP Act, 2023 s.8(7) and s.12(3). Erasure is subject to retention under other law, for example books of account under the Companies Act, 2013 s.128(5).

**Preview** shows:
- the workspace and its `-wal`/`-shm` files;
- the client's outbox, inbox, portal inbox and backups;
- the client's firm-store patterns;
- any signed-off periods and posted vouchers.

**Erasure** needs the typed client name and a retention confirmation. It then:
- deletes the items above;
- removes the client from `client_folders.json`;
- replaces the client's name in the firm log with "[erased client]";
- writes one firm-log line with the client tag, counts, who and when;
- returns a certificate.

GSTIN names stay: they are public registration data shared by all clients.

## 6. Parked for later (decided 18-12-2026)

| Idea | Decision |
|---|---|
| Bill-wise settlement against open invoices (Agst Ref) | Later, after commercial launch. Bank lines rarely name invoices. Stated as not supported in H1. |
| Live Day Book view | Not needed: R10 Receipts and Payments and R15 serve the purpose. |
| In-app AI bot | Not now. If built, it would be the orchestrator with a chat front, limited to reading and adding to queues. |
| Voice control | No. |

## 7. Tests

- Unit tests: `gstin::tests` (offline check, answer shape, base64), `chain::tests` (name normalisation, needs-confirm, gate is last).
- API checks: `run_v6` in `tests/api_test.py`. These cover the chain run and gate, the posting block until confirmation, the switch on import, the AI budget with a call-counting stand-in, agent trust, cross-client votes, alias dedupe, GSTIN check / public search / firm-table reuse / session file, and erasure.
