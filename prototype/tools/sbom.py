"""Write a CycloneDX 1.5 JSON SBOM from `cargo metadata` (no network, no extra tools).
Usage: python3 tools/sbom.py [out.json]   (run in prototype/)"""
import json, subprocess, sys, uuid, datetime
meta = json.loads(subprocess.check_output(["cargo", "metadata", "--format-version", "1", "--locked"]))
root = meta["resolve"]["root"]
pk = {p["id"]: p for p in meta["packages"]}
def ref(p): return f'pkg:cargo/{p["name"]}@{p["version"]}'
def comp(p):
    c = {"type": "application" if p["id"] == root else "library", "bom-ref": ref(p), "name": p["name"],
         "version": p["version"], "purl": ref(p)}
    if p.get("license"): c["licenses"] = [{"expression": p["license"]}]
    if p.get("source", "") and "crates.io" in p["source"]: c["externalReferences"] = [{"type": "distribution", "url": f'https://crates.io/crates/{p["name"]}/{p["version"]}'}]
    return c
nodes = meta["resolve"]["nodes"]
bom = {"bomFormat": "CycloneDX", "specVersion": "1.5", "serialNumber": f"urn:uuid:{uuid.uuid4()}", "version": 1,
       "metadata": {"timestamp": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
                    "component": comp(pk[root]), "tools": {"components": [{"type": "application", "name": "tools/sbom.py"}]}},
       "components": [comp(pk[n["id"]]) for n in nodes if n["id"] != root],
       "dependencies": [{"ref": ref(pk[n["id"]]), "dependsOn": sorted({ref(pk[d]) for d in n["dependencies"]})} for n in nodes]}
out = sys.argv[1] if len(sys.argv) > 1 else "sbom.cdx.json"
open(out, "w").write(json.dumps(bom, indent=1))
print(f"{out}: {len(bom['components'])} components")
