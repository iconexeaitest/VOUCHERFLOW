# 08 · Tally proof kit

The tests prove that VoucherFlow sends the same XML each time (golden files) and that it handles Tally's answers (stand-in server). They do not prove that a real TallyPrime company accepts the XML. This kit does that, in a test company, in about 20 minutes.

## 1. What you need

- TallyPrime 4.x or later, with a **new test company**. Do not use a client company.
- The three golden files in `prototype/tests/golden/`: `purchase.xml`, `sales.xml`, `bank_payment.xml`.
- VoucherFlow 0.3.0 on the same PC.

## 2. Make the test company

1. Create company "VF Proof Test", state Tamil Nadu, GST on, GSTIN of your choice (test data only).
2. Set the financial year to begin on 01-04-2026.
3. In VoucherFlow, load the demo workspace (C1). Open S2. Set the host to this PC, port 9000. Click **Test connection**, then **Fetch ledger list**.
4. Click **Create party masters**. Then create the other ledgers that the P1, P2 and B1 checks name as missing.

## 3. Import the golden vouchers

Each golden file holds one `<VOUCHER>` element. Tally imports a full envelope, so wrap each file:

```xml
<ENVELOPE><HEADER><TALLYREQUEST>Import Data</TALLYREQUEST></HEADER><BODY><IMPORTDATA>
<REQUESTDESC><REPORTNAME>Vouchers</REPORTNAME><STATICVARIABLES><SVCURRENTCOMPANY>VF Proof Test</SVCURRENTCOMPANY></STATICVARIABLES></REQUESTDESC>
<REQUESTDATA><TALLYMESSAGE xmlns:UDF="TallyUDF"> ...golden VOUCHER here... </TALLYMESSAGE></REQUESTDATA>
</IMPORTDATA></BODY></ENVELOPE>
```

Import it in TallyPrime with Import → Transactions, or post the same vouchers from P2, P1 and B1 in VoucherFlow.

## 4. Record the result

| Check | Expected | Result |
|---|---|---|
| Purchase SLC/101 created | CREATED 1, no line error | |
| Sales invoice created | CREATED 1 | |
| Bank payment created | CREATED 1 | |
| GST tax ledgers carry the amounts in the XML | Same to the paisa | |
| Bill-wise reference on the party | New Ref with the bill number | |
| S2 **Verify postings** | Each posting verified | |
| R15 after **Pull bank book from Tally** | Bank payment matched | |
| Second post of the same voucher | Refused as duplicate in R7 | |

Send the filled table and any Tally line error with your Notepad feedback. A line error names the tag to change; the golden test will then be updated on purpose, not by accident.

## 5. Why this order

Every module posts through Tally. Until a real company accepts these three vouchers, no figure in R7, R8 or R15 is proven outside the stand-in.
