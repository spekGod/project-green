"""What each green agent did, from its log: scripts, output tokens and time.

    python3 bench/hard/usage.py LOGS_DIR BENCH_DIR [NAME ...]    NAME also prints that try's scripts
"""
import glob, json, re, sys
from datetime import datetime
T, B = sys.argv[1:3]
for f in sorted(glob.glob(T + "/*.output")):
    try: rows = [json.loads(l) for l in open(f) if l.strip()]
    except ValueError: continue  # not an agent's log
    tokens, times = {}, []
    name, ids, first, tally, notes = None, set(), None, dict(make=0, edit=0, check=0), []
    for r in rows:
        c = (r.get("message") or {}).get("content")
        if name is None:
            h = re.search(re.escape(B) + r"/green/(\w+)/task\.txt", c if isinstance(c, str) else json.dumps(c))
            name = h and h.group(1)
        # Rows before the task can be copied from an older conversation, so time starts with the task.
        if name and r.get("type") in ("user", "assistant") and r.get("timestamp"):
            times.append(datetime.fromisoformat(r["timestamp"].replace("Z", "+00:00")))
        m = r.get("message") or {}
        if m.get("role") == "assistant" and m.get("usage"):
            tokens[m.get("id")] = max(tokens.get(m.get("id"), 0), m["usage"].get("output_tokens", 0))
        for x in c if isinstance(c, list) else []:
            if not isinstance(x, dict) or x.get("type") != "tool_use" or x["id"] in ids: continue
            ids.add(x["id"])
            s = x["input"].get("command", "") if x["name"] == "Bash" else ""
            script = re.search(r"\b(python3?|node|perl|ruby|awk)\b", s)
            writes = re.search(r"open-write (create|overwrite|replace|apply|append)", s) and "json" in s
            if writes and first is None: first = "script" if script and re.search(r"(python3?|node|perl|ruby|awk)[\s\S]*\|\s*open-write|json\.dump", s) else "by hand"; made = True
            else: made = False
            if script:
                kind = "make" if made and first == "script" else "edit" if re.search(r"json\.(dump|load)|model\.json", s) and "struct" not in s else "check"
                tally[kind] += 1; notes.append((kind, s))
    if name and name[-1] in "123":
        print(name, "| first JSON:", first, "|", tally, "|", sum(tokens.values()), "tokens |", round((max(times) - min(times)).total_seconds()), "s")
        if name in sys.argv[3:]:
            for k, s in notes: print("  ", k, ">", s[:1100].replace("\n", "\n        "))
