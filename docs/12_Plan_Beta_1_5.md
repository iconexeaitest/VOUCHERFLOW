# 12 · Plan for Beta 1.5: automatic worker chains

Status date: 17-12-2026; progress 18-12-2026: C1 built (see doc 13). Starts from 0.5.0 beta 1 (branch `claude/stoic-sagan-4bo00z`). Beta 1.5 has two inputs: this plan, and the bugs and results from your live test of beta 1. Fix the live-test bugs first. Then build the chains in the order of §4.

## 1. Answer first

Beta 1 has the workers: rules, memory, similarity, the AI model worker, the learner, statement profiles, masters and read-back. Each runs when a person clicks. Beta 1.5 joins them into **chains** that run on their own when a trigger fires. Every chain stops at a **person gate** before anything reaches the books. No chain posts, files or sends anything by itself.

## 2. Rules every chain keeps

| Rule | Meaning |
|---|---|
| Cheapest first | Rules → memory → similarity → library → AI. A later worker runs only on what is still open. |
| Person gate | A chain ends in a queue (B2, L2, P3, Q1 or the posting dialog). Posting, filing and sending stay manual. |
| Budget | AI calls have a cap per batch and per day, set in S4. When the cap is reached, the chain stops and says so. |
| Evaluator | Each answer gets a confidence and a basis. Workers that agree raise the confidence. When they disagree, both answers are shown. |
| Eval gate | A learner change applies only if precision on the golden set (rows a person set) does not fall. Coverage may not fall by more than 2 points (doc 06). |
| Audit | Each chain run writes one audit entry: trigger, steps, counts, AI calls and time taken. R9 shows it. |
| Switch | Each chain has an on/off switch per client in S4. All chains are off for a new client until switched on. |

## 3. The chains

| # | Chain | Trigger | Steps | Person gate | Acceptance test |
|---|---|---|---|---|---|
| C1 | **Bank classification** (the doc 06 router) | Bank import; **Run chain** in B1 | rules → memory → global → library → similarity (60% or more) → AI on the Suspense residue, within the budget → evaluator votes → confidence bands | B1 confirm (AI and similar rows are blocked from posting until confirmed); disagreements listed in B2 | On the 1,000-row frozen set: coverage rises, precision does not fall, AI calls stay within the cap, and no row posts unconfirmed |
| C2 | **Statement intake** | A file in the inbox (automatic watching, an open item) or import in C2 | detect type → statement profile or bank format → parse → balance check → C1 → auditor flags → contra pairing across banks | Import notes; B3 for breaks | A known profile is recognised, and a break stops the chain before classification |
| C3 | **Suspense to client** | End of C1 when Suspense groups remain | group by counterparty → mine proposals (neighbours, library) → groups still open over a value threshold → draft client queries | L2 approval; the Q1 export to the client is manual | Every open group has either a proposal or a draft query; no query leaves VoucherFlow automatically |
| C4 | **Client reply** | Reply file imported in C2 | read replies → suggestion from the reply → vote with memory and similarity → apply-ready list | Q1 apply (one click for agreeing votes; a disagreement needs a choice) | Replies that agree with memory are ready in one click; a disagreement is never applied by default |
| C5 | **Purchases from GSTR-2B** | GSTR-2B import | reconciliation passes → ONLY_2B with ITC: propose "book as purchase" → P5 rate map → masters plan → ONLY_BOOKS and VALUE_DIFF: draft vendor letters | P3 decisions; letters sent manually | Nothing booked without a decision; reverse-charge invoices never booked |
| C6 | **Sales and returns into books** | Sales register or GSTR-1 import | duplicate check → P5 map → masters plan → pre-post checks → R11 tie-out | Posting dialog | Every document either maps or is listed as unmapped with its rate and supply |
| C7 | **Post and verify** | **Post** in P1, P2 or B1 (manual start) | backup → masters first → post → read-back → resolve unknown results → refresh BRS (R15) | Starts manually; R7 lists the unknowns | An unknown is resolved by read-back or left for a person; it is never posted twice |
| C8 | **Learner maintenance** | On open, at most once a day | rule ageing → mine proposals → learner eval (L4) → gate → proposals in L2 | L2 | A rule that would lower precision is suspended, not applied |
| C9 | **Period close** | **Close period** in S5 | completeness (R8) → auditor flags (R14) → 3B tie (R12) → open queries → sign-off pack (.vfwp) | S5 sign-off by a reviewer other than the preparer | The pack is blocked while any blocker remains, and lists them |

Doc 06 also lists F2 (features beyond words) and F5 (learning from P1, P2 and P3). C1 and C5 are where they plug in.

## 4. Build order and size

| Order | Item | Why this order | Size |
|---|---|---|---|
| 0 | Fixes from your live test of beta 1 | Real books first | depends on findings |
| 1 | C1 bank chain: router, evaluator, votes, budget, switches (L6), R9 entry. **Built** (doc 13). Also built at the user's request: Audit agent (no duplicate ledgers), GSTIN names, status dots, DPDP erasure | The core of the agent framework; every other chain reuses it | Large |
| 2 | C7 post and verify | Most risk to the books; the parts exist | Medium |
| 3 | C2 intake with automatic inbox watching | Feeds C1; closes an open item | Medium |
| 4 | C3 and C4 Suspense ↔ client | Biggest manual saving after C1 | Medium |
| 5 | C5 and C6 GST into books | Builds on P3, P5 and masters | Medium |
| 6 | C8 learner maintenance, C9 period close | Housekeeping and sign-off | Small to medium |

## 5. Engineering notes

- One Rust module, `chain.rs`. Each chain is a list of steps, and each step is a function that takes the workspace and returns counts and messages. A runner executes the steps, records time and counts, and stops at the first step that fails or hits its budget. Steps reuse the existing functions (`classify::resolve`, `bankx::suggest_similar`, `mine_proposals`, `ai::suggest`, `masters::plan`, `readback`).
- Store each run in a new `chain_run` table (chain, trigger, start, end, steps as JSON, AI calls, outcome). Add a screen **L6 Chains**: switches, last runs and a **Run now** button.
- Evaluator: one function scoring the answers for a row. Each worker gives a ledger and a confidence. Two or more agreeing workers raise the confidence. A disagreement marks the row "needs a person" and shows both answers.
- Tests: one API check per chain, against the stand-ins; the frozen 1,000-row set as the C1 eval; a budget test with a stand-in AI service that counts calls.
- No new runtime dependency is needed. Python stays a tester and stand-in only.

## 6. What Beta 1.5 does not do

No automatic posting, filing, e-mail or portal upload. No AI step without masking and a budget. No learning that skips L2.
