"""uBlock Origin Lite (MV3, declarativeNetRequest) rulesets -> WebKit content-blocker JSON.

    python tools/ubol-to-wk.py app/extensions/ubol out/rules.json

Reads the rulesets the extension turns on by default (manifest `rule_resources`, enabled) and
keeps what WebKit can express: block and allow rules on url patterns, resource types,
third-party, and initiator domains. Redirects, header changes and regex filters are left out
(WebKit's regex is much smaller than RE2). Allow rules go last as `ignore-previous-rules`.
"""
import json
import re
import sys
from pathlib import Path

MAX_RULES = 150_000  # WebKit's limit for one list

# scheme and any subdomains; WebKit's regex has no `|` and no negated classes
HOST = r"^[a-z][a-z0-9.+-]*://([a-z0-9-]+\.)*"

TYPES = {
    "main_frame": "document",
    "sub_frame": "document",
    "stylesheet": "style-sheet",
    "script": "script",
    "image": "image",
    "font": "font",
    "object": "media",
    "xmlhttprequest": "fetch",
    "ping": "ping",
    "csp_report": "ping",
    "media": "media",
    "websocket": "websocket",
    "other": "other",
}

SPECIAL = set(".+?()[]{}|\\$")


def url_regex(f: str) -> str | None:
    """ABP-style urlFilter (`||host^`, `|`, `*`, `^`) -> WebKit url-filter regex."""
    if not f or not f.isascii():
        return None
    out = ""
    i = 0
    if f.startswith("||"):
        out = HOST
        i = 2
    elif f.startswith("|"):
        out = "^"
        i = 1
    end = len(f)
    anchored_end = f.endswith("|") and end > i
    if anchored_end:
        end -= 1
    while i < end:
        c = f[i]
        if c == "*":
            out += ".*"
        elif c == "^":
            # separator; at the end it may also be the end of the url, which WebKit can't say
            # together with a class (no `|`), so a trailing one is left out
            if i < end - 1 or anchored_end:
                out += "[/:?=&]"
        elif c in SPECIAL:
            out += "\\" + c
        else:
            out += c
        i += 1
    if anchored_end:
        out += "$"
    if out in ("", "^", ".*"):
        return ".*"
    return out


def domains(ds):
    return ["*" + d.lower() for d in ds if d and d.isascii()]


def convert(rule):
    action = rule.get("action", {}).get("type")
    if action not in ("block", "allow", "allowAllRequests"):
        return None
    cond = rule.get("condition", {})
    if "regexFilter" in cond or "requestDomains" in cond and "urlFilter" in cond:
        return None
    if "urlFilter" in cond:
        rx = url_regex(cond["urlFilter"])
    elif "requestDomains" in cond:
        ds = [re.escape(d.lower()) for d in cond["requestDomains"] if d.isascii()]
        if not ds:
            return None
        if len(ds) > 1:
            # one rule per domain keeps the regex inside WebKit's limits
            return [conv_one(rule, cond, HOST + d + "[/:]", action) for d in ds]
        rx = HOST + ds[0] + "[/:]"
    else:
        rx = ".*"
    if rx is None:
        return None
    return [conv_one(rule, cond, rx, action)]


def conv_one(rule, cond, rx, action):
    trigger = {"url-filter": rx}
    if cond.get("isUrlFilterCaseSensitive"):
        trigger["url-filter-is-case-sensitive"] = True
    types = sorted({TYPES[t] for t in cond.get("resourceTypes", []) if t in TYPES})
    if types:
        trigger["resource-type"] = types
    if cond.get("domainType") == "thirdParty":
        trigger["load-type"] = ["third-party"]
    elif cond.get("domainType") == "firstParty":
        trigger["load-type"] = ["first-party"]
    inc = domains(cond.get("initiatorDomains", []))
    exc = domains(cond.get("excludedInitiatorDomains", []))
    if inc:
        trigger["if-domain"] = inc
    elif exc:
        trigger["unless-domain"] = exc
    kind = "block" if action == "block" else "ignore-previous-rules"
    return {"trigger": trigger, "action": {"type": kind}}


def main(src: Path, dst: Path):
    manifest = json.loads((src / "manifest.json").read_text(encoding="utf-8"))
    resources = manifest.get("declarative_net_request", {}).get("rule_resources", [])
    blocks, allows, skipped = [], [], 0
    for res in resources:
        if not res.get("enabled"):
            continue
        rules = json.loads((src / res["path"]).read_text(encoding="utf-8"))
        for r in rules:
            out = convert(r)
            if not out:
                skipped += 1
                continue
            for o in out:
                (blocks if o["action"]["type"] == "block" else allows).append(o)
    rules = blocks[: MAX_RULES - min(len(allows), MAX_RULES // 10)]
    rules += allows[: MAX_RULES - len(rules)]
    dst.parent.mkdir(parents=True, exist_ok=True)
    dst.write_text(json.dumps(rules, separators=(",", ":")), encoding="utf-8")
    print(f"{len(rules)} rules ({len(blocks)} block, {len(allows)} allow, {skipped} skipped) -> {dst}")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main(Path(sys.argv[1]), Path(sys.argv[2]))
