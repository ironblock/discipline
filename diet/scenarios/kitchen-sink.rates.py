"""The kitchen sink's own MCP server (#1184), which speaks over standard input and output: what an hour of a worker costs.

It knows Ada's. For a name that it does not know it reports an error. It ends when it is asked for Ben's, as a server does
that cannot go on.
"""

import json
import sys

RATE = {
    "name": "rate",
    "title": "What an hour costs",
    "description": "Gives what an hour of a worker costs, in euros.",
    "inputSchema": {"type": "object", "properties": {"worker": {"type": "string"}}, "required": ["worker"]},
}


def rate(worker):
    if worker == "Ben":
        print("The rates are locked by another program.", file=sys.stderr, flush=True)
        sys.exit(3)
    if worker != "Ada":
        return {"content": [{"type": "text", "text": f"Nobody is called {worker}. There are Ada and Ben."}], "isError": True}
    return {"content": [{"type": "text", "text": "An hour of Ada costs 40 euros."}]}


for line in sys.stdin:
    asked = json.loads(line)
    # What has no id is a notice, which nobody answers.
    if "id" not in asked:
        continue
    given = asked.get("params", {})
    if asked["method"] == "initialize":
        program = {"name": "rates", "version": "1.0.0"}
        result = {"protocolVersion": given["protocolVersion"], "capabilities": {"tools": {}}, "serverInfo": program}
    elif asked["method"] == "tools/list":
        result = {"tools": [RATE]}
    else:
        result = rate(given["arguments"]["worker"])
    print(json.dumps({"jsonrpc": "2.0", "id": asked["id"], "result": result}), flush=True)
