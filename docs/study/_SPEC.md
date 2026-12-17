# Study material: format spec (shared by every part)

Reader: a chartered accountant who builds Excel/VBA/Python tools and wants to learn this codebase well enough to change it.
Repository root: /home/user/VOUCHERFLOW. Code is at commit ffae14e. Read docs/09_Development_Handoff.md and docs/10_Components_Rust_and_Python.md first for context.

## File layout of your part
1. Title line `# Study <n> · <part name>` and one paragraph on what this part covers.
2. **Syntax primer** for the language of your part (only if your brief says so): a table `Syntax | Meaning | Example from this codebase` with 15-30 rows, every example copied from the repository.
3. One section per file (module) in your brief: `## <file path>`
   - **What it does:** 2-4 sentences.
   - **Function map:** table `Function / item | Lines | Purpose (one line)` listing EVERY function, struct, const and route group in the file.
   - Then one subsection per **code part** (a function, or a coherent block of a long function). Cover every function of 8 lines or more; shorter ones may be grouped into one part. For a function longer than ~80 lines, split it into consecutive parts of 20-60 lines.

## Format of each code part (exactly this order)
```
### <file>: <function or block name> (lines A–B)

**Purpose:** `// one comment line saying what this code is for, in plain words`

**Flow:**
‹fenced text block: an ASCII flow diagram of what the code does, boxes/arrows, e.g.
  request ──► check input ──► [ok?] ──no──► error to screen
                                 │yes
                                 ▼
                           write to database ──► audit entry ──► reply›

**Code (verbatim, lines A–B of <file>):**
‹fenced block with the language tag (rust / javascript / html / python), the code copied EXACTLY›

**How it works, part by part:**
1. `<short quoted fragment>` — what it does, and the syntax it uses explained for a learner (e.g. `?` returns the error to the caller; `&str` is a borrowed piece of text; `|r| ...` is a closure, a small unnamed function).
2. … one item per line or per small group of lines, in order, until the whole block is explained.

**To change it safely:** 1-3 bullets (what else depends on it, which test covers it).
```

## Rules
- Copy code ONLY with the shell, e.g. `sed -n 'A,Bp' <file>`, and paste the output unchanged. Never retype code from memory. Line numbers must match the file at this commit.
- Fences: if the code itself contains ``` use ~~~~ fences for that block.
- Plain English, short sentences, active voice, British spelling. No marketing words. Explain accounting terms only when the code depends on them (Tally voucher, GSTR-2B, ITC, paise).
- Write in pieces: create the file, then append section by section (cat >> file <<'EOF'). Do not build the whole document in one command.
- Do not edit any file outside docs/study/. Do not run cargo or the app.
- Before finishing: check every file in your brief has a section and every function of 8+ lines appears in a code part; run `grep -c '^### ' <your file>` and report it.
- Reply in under 80 words: file path, number of code parts, word count (wc -w), any gaps.
