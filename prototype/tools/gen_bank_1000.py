"""Writes tests/data/bank_1000.csv: a fixed 1,000-row synthetic bank statement (fictional parties).
Deterministic (seeded), so the classifier regression test can freeze its counts. Run from prototype/."""
import random
r = random.Random(20260401)
narrs = [("NEFT CR-KKBK0000958-TIRUPUR GARMENTS EXPORTS-HDFCN5202604{:07d}", "cr"), ("UPI/{:012d}/ramesh.elec@okicici/Electricals", "dr"),
         ("ATM CASH WDL CHENNAI {:06d}", "dr"), ("BY CASH DEPOSIT BR {:04d}", "cr"), ("BANK CHARGES GST {:04d}", "dr"), ("INT CR SB {:04d}", "cr"),
         ("TNEB ELECTRICITY BILL {:08d}", "dr"), ("EPFO CHALLAN {:08d}", "dr"), ("NEFT DR-SALARY APR BATCH {:04d}", "dr"), ("RENT FOR GODOWN {:04d}", "dr"),
         ("IMPS/{:012d}/GOKUL TEXTILES", "cr"), ("CHQ {:06d} COIMBATORE YARN TRADERS", "dr"), ("GST PAYMENT CBIC {:010d}", "dr"), ("RTGS CR-SBIN0001234-BENGALURU FABRIX-SBINR5202604{:07d}", "cr")]
bal = 2500000_00
rows = ["Date,Narration,Chq./Ref.No.,Withdrawal Amt.,Deposit Amt.,Closing Balance"]
for k in range(1000):
    day = 1 + (k * 30) // 1000
    t, d = narrs[r.randrange(len(narrs))]
    if d == "dr" and bal < 300000_00:
        t, d = narrs[0]
    amt = r.randrange(500_00, 300000_00) if d == "cr" else r.randrange(100_00, min(200000_00, bal - 1))
    if d == "dr":
        bal -= amt
    else:
        bal += amt
    a = f"{amt // 100}.{amt % 100:02d}"
    rows.append(f"{day:02d}/04/2026,{t.format(r.randrange(10**6))},,{a if d=='dr' else ''},{a if d=='cr' else ''},{bal // 100}.{bal % 100:02d}")
open("tests/data/bank_1000.csv", "w").write("\n".join(rows) + "\n")
print("rows", len(rows) - 1)
