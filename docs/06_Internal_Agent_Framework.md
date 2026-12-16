# 06 · Self-learning review and the internal agent framework

Aim: VoucherFlow must learn each client's patterns on the PC, measure how well it learns, and call an external AI only for the residue that local methods cannot settle. Every AI call stays optional and masked.

## 1. Review of the current learner (0.1.x)

### How it works

| Stage | Mechanism | Where |
|---|---|---|
| Classify | Rule, then memory, then library (opt-in), then Suspense. The first hit wins. | `classify::resolve` |
| Remember | Each manual ledger change is a correction, keyed on up to 3 distinct non-noise words of the narration and the direction. | `bank/set`, `classify::memory_key` |
| Propose | A key with at least 3 corrections, where 80% or more give the same ledger, becomes a proposal. | `learn` |
| Approve | A person approves the proposal as memory, turns it into a rule, or rejects it. | L2 |
| Measure | **New in this release:** coverage by basis, a replay test on rows that a person classified, precision per rule, and counterparties with conflicting corrections. | `learner_eval`, screen L4 |

### Assessment

| Strength | Why it matters |
|---|---|
| Deterministic and explainable | Each row shows its basis (Rule 4, Memory 3×, User). An auditor can follow every decision. |
| A person approves each new pattern | Nothing changes a ledger silently. This meets the human-oversight principle in the EU AI Act and ISACA's AI audit guidance. |
| No data leaves the PC | Learning is local and per client. It needs no DPDP transfer analysis. |

| Gap | Effect | Fix (section 4) |
|---|---|---|
| The memory key is an exact match on 3 words | "K MURUGAN RENT" and "MURUGAN K RENT" are two keys. Small spelling changes start again from zero. | F1 |
| Only the narration is used | Amount bands, day of month and counter-account are ignored, so salary on the 1st and a vendor on the 1st look the same. | F2 |
| Until this release there was no measurement | Nobody could see a rule going bad. | **Built:** L4 |
| Rules do not age | A rule from last year keeps winning after the client changes vendors. | F3 |
| A conflict stalls the key | Corrections split 60/40 never make a proposal, and nobody is told. | **Built:** L4 lists conflicts. F4 adds a split rule. |
| Only bank rows learn | P1 and P2 ledger changes and P3 decisions teach nothing. | F5 |
| The library is static | 12 common rules, the same for every client. | F6 |

## 2. Design principles taken from Google and Anthropic

| Source | Principle | How VoucherFlow applies it |
|---|---|---|
| Anthropic, *Building effective agents* | Use the simplest pattern that works. Prefer fixed workflows to free agents when the steps are known. | Import, check, post and reconcile stay fixed pipelines. Only classification and matching residue go to an agent. |
| Anthropic | Workflow patterns: prompt chaining, routing, parallelisation, orchestrator–workers, evaluator–optimiser. | Routing picks the cheapest worker that can answer. An evaluator scores each answer before a person sees it. |
| Anthropic | Tools need clear contracts. Test agents in a sandbox. Keep a person in the loop for actions that are hard to reverse. | Every worker has a typed input and output. Posting is never an agent action. |
| Google ADK | Workflow agents (sequential, parallel, loop) next to LLM agents; shared session state. | The graph below uses the same three shapes. State is the workspace file. |
| Google ADK | Callbacks before and after each model or tool call, for guardrails. | `pre` and `post` hooks mask data, enforce budgets and log each call to the audit chain. |
| Google ADK | Evaluation sets that score the final answer and the steps taken. | The eval set is the rows a person labelled. L4 scores the answer; R9 records the steps. |

## 3. The internal agent: VF-Core

VF-Core is not a chat bot. It is a small set of deterministic workers with one optional model step, run by a fixed graph.

```
             ┌──────────── INPUT ────────────┐
             │ bank row / invoice / 2B line  │
             └──────────────┬────────────────┘
                            ▼
                    [ Router ]  (cheapest first)
        ┌───────────┬───────┴─────┬──────────────┐
        ▼           ▼             ▼              ▼
   Rule worker  Memory worker  Similarity     Model worker
   (exact)      (key match)    worker (F1)    (optional, masked)
        └───────────┴──────┬──────┴──────────────┘
                           ▼
                    [ Evaluator ]  confidence, conflicts, guardrails
                           ▼
              ┌──── OUTPUT ────┐
              │ ledger + basis │ → person approves → correction → Learner
              └────────────────┘
```

| Part | Definition in VoucherFlow |
|---|---|
| **Context** | The workspace only: rules, accepted memory, corrections, the Tally ledger list and the client's GSTIN. No other client's data is in scope. |
| **Harness** | The Rust process. It owns the session token, the masking layer, the budget for model calls and the audit chain. Workers cannot reach the network; only the model worker can, and only through the harness. |
| **Loop** | One pass per row: route, answer, evaluate. A second pass runs only if the evaluator rejects the first answer and a cheaper worker has not been tried. There is no open-ended loop. |
| **Graph** | Sequential: import → check → classify → evaluate → present. Parallel: the rule, memory and similarity workers can run together on a batch. Loop: the learner runs after each save, up to the proposal step. |
| **Evals** | Golden set = rows a person classified. Metrics: precision, coverage, override rate per rule, and conflicts (L4). Release gate for any learner change: precision must not fall, and coverage must not fall by more than 2 points, on the stored set. |
| **Src (sources of truth)** | Statement rows and their file hash, the corrections table, the Tally ledger list. Every answer cites one of these in its basis. |
| **Guardrails** | No Suspense posting. No ledger that is not in Tally. No model output used without the evaluator. Masking before any network call. A cap on model calls per batch. Every model call goes to R9 with its masked prompt hash. |
| **Swarm** | Not used for posting. For classification, the workers are independent voters. When two or more agree, confidence rises; when they disagree, the row goes to a person with both answers shown. |
| **Input** | Typed records: `BankRow`, `Doc`, `ReconLine`. Never free text from the client. |
| **Output** | Typed: ledger, voucher type, basis, confidence, evidence. Never a direct write to Tally. |

## 4. v2 work items

| # | Item | Done means |
|---|---|---|
| F1 | **Similarity worker.** Token-set similarity on the cleaned narration (order-free, with edit distance 1 for words of 5 or more letters). Proposes a known key for a new spelling. | On the eval set, coverage rises and precision does not fall. |
| F2 | **Features beyond words.** Amount band, day of month, and the UPI handle or IFSC as separate signals. | The memory can tell salary from a vendor paid on the same date. |
| F3 | **Rule ageing.** Each rule keeps its last hit and its override count. A rule with no hits for 12 months, or with precision under 80% over 3 or more overrides, shows "Review" in L4 (the display is built) and is not applied until a person confirms it. | No rule below the threshold applies without a person. |
| F4 | **Split proposals.** When corrections split by amount or by direction, propose two narrower rules. | Conflicts in L4 fall. |
| F5 | **Learn from P1, P2 and P3.** Ledger overrides on invoices and accepted fuzzy matches in P3 become corrections of their own kind. | P3 PROPOSED lines that a person accepts teach the matcher a tolerance. |
| F6 | **Firm library.** A person can export approved rules without client data (patterns and ledger names only) and import them into another client. | The library grows from real use. No narration or amount leaves a workspace. |
| F7 | **Model worker (optional).** For Suspense residue only, after the local workers. Masked input; the answer must name a ledger from the Tally list; the evaluator scores it; a person approves it. | Zero model calls when AI is off. Each call is in R9. |

## 5. Compliance mapping

| Framework | Requirement | Where it is met |
|---|---|---|
| DPDP Act 2023 | Purpose limitation; data minimisation; reasonable security safeguards. | Learning stays in the client's workspace. Masking before any model call. No cross-client data. |
| EU AI Act (principles) | Human oversight, transparency, logging, accuracy measurement. | L2 approval; basis on every row; R9 chain; L4 metrics. |
| ISACA AI audit guidance | Governance, model inventory, performance monitoring, change control. | Rule origin and history; L4 as the monitor; the eval gate before a learner change ships. |

## 6. Status at 0.3.0

- **Similarity worker: built.** Suspense rows get the ledger of confirmed rows with 60% or more token overlap; basis "Similar n%".
- **Rule ageing: built.** A rule is suspended when fewer than 60% of 5 or more decisions kept it, or when it has not matched for 180 days.
- **Model worker (F7): built.** Masked prompt with an amount band; the answer must name a ledger on the allow-list (party ledgers excluded) with confidence 0.5 or more. Every call goes to `ai_log` and the audit chain. Posting stays blocked until a person confirms.
- **Split proposals: not built.**
